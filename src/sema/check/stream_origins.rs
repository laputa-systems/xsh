use super::{EffectDeclarationId, Name, Type};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum StreamProjection {
    Success,
    Field(Name),
    Element,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
struct ProjectionPath(Vec<StreamProjection>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StreamOriginBoundaryError {
    Boundary,
    TypeDepth,
    TypeSize,
}

impl ProjectionPath {
    fn new(path: Vec<StreamProjection>) -> Result<Self, StreamOriginBoundaryError> {
        if path.len() > crate::sema::constraints::MAX_TYPE_DEPTH { return Err(StreamOriginBoundaryError::TypeDepth); }
        Ok(Self(path))
    }

    fn prefix(&self, step: StreamProjection) -> Result<Self, StreamOriginBoundaryError> {
        let mut path = Vec::with_capacity(self.0.len() + 1);
        path.push(step);
        path.extend_from_slice(&self.0);
        Self::new(path)
    }

    fn append(&self, steps: &[StreamProjection]) -> Result<Self, StreamOriginBoundaryError> {
        let mut path = self.0.clone();
        path.extend_from_slice(steps);
        Self::new(path)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum StreamOrigin {
    Error,
    Opaque,
    Pending(EffectDeclarationId),
    Callable(EffectDeclarationId),
    OriginalApplication { reference: crate::sema::constraints::CallableApplicationReference, projection: ProjectionPath },
    BinderApplication { owner: EffectDeclarationId, ordinal: u32, projection: ProjectionPath },
    DeferredApplication { owner: EffectDeclarationId, target: EffectDeclarationId, span: Span, ordinal: u32, projection: ProjectionPath },
    Formal { owner: EffectDeclarationId, parameter: usize, projection: ProjectionPath, opaque_root: bool },
    OpaqueFormal { owner: EffectDeclarationId, parameter: usize, projection: ProjectionPath },
}

impl StreamOrigin {
    fn occupied(&self) -> Self {
        match self { Self::Pending(target) => Self::Pending(*target), _ => Self::Opaque }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct OriginTransferId(u32);

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum TransferUse {
    Projected { transfer: OriginTransferId, projection: ProjectionPath },
    Overflowed(OriginTransferId),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct StreamOrigins(BTreeSet<(ProjectionPath, StreamOrigin)>, TransferSet);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct TransferSet(BTreeSet<(TransferUse, ProjectionPath)>);

impl TransferSet {
    fn iter(&self) -> impl Iterator<Item = (&ProjectionPath, &TransferUse)> { self.0.iter().map(|(transfer, path)| (path, transfer)) }

    fn insert(&mut self, path: ProjectionPath, transfer: TransferUse) { self.0.insert((transfer, path)); }

    fn extend(&mut self, other: &Self) { self.0.extend(other.0.iter().cloned()); }

    fn is_empty(&self) -> bool { self.0.is_empty() }

    fn clear(&mut self) { self.0.clear(); }
}

impl FromIterator<(ProjectionPath, TransferUse)> for TransferSet {
    fn from_iter<I: IntoIterator<Item = (ProjectionPath, TransferUse)>>(iter: I) -> Self { Self(iter.into_iter().map(|(path, transfer)| (transfer, path)).collect()) }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct ProjectionDomain {
    paths: std::sync::Arc<BTreeSet<ProjectionPath>>,
    opaque: std::sync::Arc<BTreeSet<ProjectionPath>>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct StreamReturnSummary {
    returned: StreamOrigins,
    defaults: BTreeMap<usize, StreamOrigins>,
    output: ProjectionDomain,
    parameters: Vec<ProjectionDomain>,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct StreamLoopId {
    owner: Option<EffectDeclarationId>,
    namespace: Option<Name>,
    block: crate::syntax::arena::BlockId,
    body: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StreamLoopKind { For(crate::syntax::arena::ExprId), While(crate::syntax::arena::ExprId), Loop }

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum StreamFlow {
    #[default]
    Live,
    Dead,
}

#[derive(Clone, Copy)]
pub(super) enum StreamLoopTransfer { Backedge, Break }

#[derive(Clone)]
pub(super) struct StreamLoopFrame {
    identity: StreamLoopId,
    kind: StreamLoopKind,
    enclosing_flow: StreamFlow,
    body_flow: StreamFlow,
    types: BTreeMap<super::BindingId, Type>,
    header: BTreeMap<super::BindingId, StreamOrigins>,
    breaks: BTreeMap<super::BindingId, StreamOrigins>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct StreamOriginSummaries {
    declarations: BTreeMap<EffectDeclarationId, std::sync::Arc<StreamReturnSummary>>,
    loops: BTreeMap<StreamLoopId, BTreeMap<super::BindingId, StreamOrigins>>,
}

impl StreamOriginSummaries {
    pub(super) fn new() -> Self { Self::default() }

    #[cfg(test)]
    fn extend(&mut self, other: Self) {
        self.declarations.extend(other.declarations);
        self.loops.extend(other.loops);
    }

    pub(super) fn publish(&self, destination: &mut Self) {
        use super::PublishFacts;
        self.declarations.publish(&mut destination.declarations);
        self.loops.publish(&mut destination.loops);
    }

    pub(super) fn reject_declarations(&mut self, rejected: &BTreeSet<EffectDeclarationId>) {
        self.declarations.retain(|owner, _| !rejected.contains(owner));
        self.loops.retain(|identity, _| identity.owner.is_none_or(|owner| !rejected.contains(&owner)));
    }
}

#[derive(Clone, Debug)]
enum OriginTransfer {
    Call { target: EffectDeclarationId, actuals: Option<BTreeMap<usize, StreamOrigins>>, mismatched_applications: bool },
    LoopHeader { identity: StreamLoopId, binding: super::BindingId },
    Substitution { source: TransferUse, arguments: std::sync::Arc<BTreeMap<usize, StreamOrigins>> },
    Occupied(StreamOrigins),
    Union(Vec<TransferUse>),
    Storage { source: TransferUse, at: ProjectionPath, domain: std::sync::Arc<ProjectionDomain> },
    Summary { source: TransferUse, at: ProjectionPath, owner: EffectDeclarationId, output: std::sync::Arc<ProjectionDomain>, parameters: std::sync::Arc<[ProjectionDomain]> },
}

#[derive(Debug, Default)]
pub(super) struct StreamOriginTransfers {
    recording: bool,
    transfers: std::sync::Mutex<Vec<OriginTransfer>>,
    closure_rejected: std::sync::atomic::AtomicBool,
    untracked_reads: std::sync::Mutex<BTreeSet<EffectDeclarationId>>,
}

impl StreamOriginTransfers {
    fn record(&self, transfer: OriginTransfer) -> OriginTransferId {
        let mut transfers = self.transfers.lock().expect("stream origin transfers are recorded by one checking pass");
        let id = OriginTransferId(u32::try_from(transfers.len()).expect("stream origin transfers fit their identifier"));
        transfers.push(transfer);
        id
    }

    fn inspect<R>(&self, transfer: OriginTransferId, inspect: impl FnOnce(&OriginTransfer) -> R) -> R {
        inspect(&self.transfers.lock().expect("stream origin transfers are recorded by one checking pass")[transfer.0 as usize])
    }

    fn reject_closure(&self) { self.closure_rejected.store(true, std::sync::atomic::Ordering::Relaxed); }

    fn closure_rejected(&self) -> bool { self.closure_rejected.load(std::sync::atomic::Ordering::Relaxed) }

    fn decide(&self, origin: &StreamOrigins) {
        if origin.has_transfers() { self.reject_closure(); }
    }

    pub(super) fn decide_root(&self, origin: &StreamOrigins) {
        if origin.has_root_transfer() { self.reject_closure(); }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct StreamOriginProbe {
    pub(super) provisional: StreamOriginSummaries,
    pub(super) record_transfers: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct StreamOriginInputs {
    dependencies: std::sync::Arc<StreamOriginSummaries>,
    provisional: StreamOriginSummaries,
    transfers: std::sync::Arc<StreamOriginTransfers>,
    pub(super) flow_memo: super::stmt::FlowMemo,
    record_domains: std::collections::VecDeque<(crate::sema::types::RecordFields, ProjectionDomain)>,
}

const RECORD_DOMAIN_CAPACITY: usize = 16;

impl StreamOriginInputs {
    pub(super) fn new(dependencies: std::sync::Arc<StreamOriginSummaries>, provisional: StreamOriginSummaries) -> Self {
        Self { dependencies, provisional, transfers: std::sync::Arc::default(), flow_memo: Default::default(), record_domains: Default::default() }
    }

    pub(super) fn for_probe(dependencies: std::sync::Arc<StreamOriginSummaries>, probe: StreamOriginProbe) -> Self {
        let transfers = StreamOriginTransfers { recording: probe.record_transfers, ..StreamOriginTransfers::default() };
        Self { dependencies, provisional: probe.provisional, transfers: std::sync::Arc::new(transfers), flow_memo: Default::default(), record_domains: Default::default() }
    }

    fn declaration(&self, owner: &EffectDeclarationId) -> Option<&StreamReturnSummary> {
        self.provisional.declarations.get(owner).or_else(|| self.dependencies.declarations.get(owner)).map(|summary| &**summary)
    }

    fn loop_header(&self, identity: &StreamLoopId) -> Option<&BTreeMap<super::BindingId, StreamOrigins>> {
        self.provisional.loops.get(identity).or_else(|| self.dependencies.loops.get(identity))
    }

    fn tracks_declaration(&self, owner: EffectDeclarationId) -> bool {
        if !self.transfers.recording { return false; }
        if self.provisional.declarations.contains_key(&owner) || !self.dependencies.declarations.contains_key(&owner) { return true; }
        self.transfers.untracked_reads.lock().expect("stream origin transfers are recorded by one checking pass").insert(owner);
        false
    }

    pub(super) fn transfers(&self) -> &StreamOriginTransfers { &self.transfers }
}

impl ProjectionDomain {
    fn from_type(ty: &Type) -> Result<Self, StreamOriginBoundaryError> {
        let mut paths = BTreeSet::new();
        let mut opaque = BTreeSet::new();
        let mut pending = vec![(ty, ProjectionPath::default(), 0usize)];
        while let Some((ty, path, depth)) = pending.pop() {
            if depth > crate::sema::constraints::MAX_TYPE_DEPTH { return Err(StreamOriginBoundaryError::TypeDepth); }
            paths.insert(path.clone());
            match ty {
                Type::Result(ok, _) => pending.push((ok, path.append(&[StreamProjection::Success])?, depth + 1)),
                Type::List(item) | Type::Set(item) | Type::Stream(item) => pending.push((item, path.append(&[StreamProjection::Element])?, depth + 1)),
                Type::Map(_, value) => pending.push((value, path.append(&[StreamProjection::Element])?, depth + 1)),
                Type::Record(fields) => for (&name, value) in fields.iter() {
                    pending.push((value, path.append(&[StreamProjection::Field(name)])?, depth + 1));
                },
                Type::Optional(value) => pending.push((value, path, depth + 1)),
                Type::Validated(value) => pending.push((value.base(), path, depth + 1)),
                Type::Any | Type::Unknown | Type::Invalid | Type::Inference(_) | Type::BuiltinParameter(_)
                    | Type::Tag(_) | Type::ErasedRecord | Type::DynamicModule => { opaque.insert(path); }
                _ => {}
            }
        }
        Ok(Self { paths: std::sync::Arc::new(paths), opaque: std::sync::Arc::new(opaque) })
    }

    fn boundary(&self, path: &ProjectionPath) -> Result<Option<ProjectionPath>, StreamOriginBoundaryError> {
        if self.paths.contains(path) { return Ok(None); }
        if let Some(prefix) = self.opaque.iter().find(|prefix| path.0.starts_with(&prefix.0)) { return Ok(Some(prefix.clone())); }
        Err(StreamOriginBoundaryError::Boundary)
    }
}

impl StreamOrigins {
    pub(super) fn unproven(ty: &Type) -> Self {
        if ty.may_hold_resource() { Self::opaque() } else { Self::default() }
    }

    pub(super) fn formal(owner: EffectDeclarationId, parameter: usize, opaque_root: bool) -> Self {
        Self([(ProjectionPath::default(), StreamOrigin::Formal { owner, parameter, projection: ProjectionPath::default(), opaque_root })].into_iter().collect(), TransferSet::default())
    }

    pub(super) fn application(reference: crate::sema::constraints::CallableApplicationReference) -> Self {
        Self([(ProjectionPath::default(), StreamOrigin::OriginalApplication { reference, projection: ProjectionPath::default() })].into_iter().collect(), TransferSet::default())
    }

    pub(super) fn return_applications(&self) -> BTreeSet<Option<crate::sema::constraints::CallableApplicationReference>> {
        let mut applications = self.0.iter().map(|(path, origin)| match origin {
            StreamOrigin::OriginalApplication { reference, projection } if path.0.is_empty() && projection.0.is_empty() => Some(*reference),
            _ => None,
        }).collect::<BTreeSet<_>>();
        if applications.is_empty() { applications.insert(None); }
        applications
    }

    fn specialize_applications(&self, source: EffectDeclarationId, instances: Option<&[crate::sema::constraints::CallableApplicationId]>, constraints: &crate::sema::constraints::TypeConstraints, pending: Option<&super::PendingFunctionSig>, deferred_call: Option<(EffectDeclarationId, Span)>) -> Result<Self, StreamOriginBoundaryError> {
        let application = |ordinal: u32, projection: &ProjectionPath| {
            if let Some(instances) = instances {
                let id = *instances.get(ordinal as usize).ok_or(StreamOriginBoundaryError::Boundary)?;
                return Ok(StreamOrigin::OriginalApplication { reference: constraints.callable_application_reference(id).map_err(|_| StreamOriginBoundaryError::Boundary)?, projection: projection.clone() });
            }
            let (owner, span) = deferred_call.ok_or(StreamOriginBoundaryError::Boundary)?;
            Ok(StreamOrigin::DeferredApplication { owner, target: source, span, ordinal, projection: projection.clone() })
        };
        let mut output = Self::default();
        for (path, origin) in &self.0 {
            let origin = match origin {
                StreamOrigin::OriginalApplication { reference, projection } => {
                    let pending = pending.ok_or(StreamOriginBoundaryError::Boundary)?;
                    let ordinal = constraints.generalized_application_ordinal(*reference, source, pending.generalized().ok_or(StreamOriginBoundaryError::Boundary)?, pending.generalized_scope().ok_or(StreamOriginBoundaryError::Boundary)?)
                        .map_err(|_| StreamOriginBoundaryError::Boundary)?.ok_or(StreamOriginBoundaryError::Boundary)?;
                    application(ordinal, projection)?
                }
                StreamOrigin::BinderApplication { owner, ordinal, projection } => {
                    if *owner != source { return Err(StreamOriginBoundaryError::Boundary); }
                    application(*ordinal, projection)?
                }
                origin => origin.clone(),
            };
            output.0.insert((path.clone(), origin));
        }
        output.1.extend(&self.1);
        Ok(output)
    }

    fn expand_selected_applications(&self, selected: &BTreeMap<crate::sema::constraints::CallableApplicationReference, Self>) -> Result<Self, StreamOriginBoundaryError> {
        let mut output = Self::default();
        for (path, origin) in &self.0 {
            let StreamOrigin::OriginalApplication { reference, projection } = origin else {
                output.0.insert((path.clone(), origin.clone()));
                continue;
            };
            let Some(replacement) = selected.get(reference) else {
                output.0.insert((path.clone(), origin.clone()));
                continue;
            };
            let mut projected = replacement.project(&projection.0)?;
            for step in path.0.iter().rev() { projected = projected.prefix(step.clone())?; }
            output.join(&projected);
        }
        output.1.extend(&self.1);
        Ok(output)
    }

    fn normalize_applications(&self, owner: EffectDeclarationId, constraints: &crate::sema::constraints::TypeConstraints, pending: Option<&super::PendingFunctionSig>) -> Result<Self, StreamOriginBoundaryError> {
        let mut output = Self::default();
        for (path, origin) in &self.0 {
            let origin = match origin {
                StreamOrigin::OriginalApplication { reference, projection } => {
                    let pending = pending.ok_or(StreamOriginBoundaryError::Boundary)?;
                    let translated = constraints.generalized_application_ordinal(*reference, owner, pending.generalized().ok_or(StreamOriginBoundaryError::Boundary)?, pending.generalized_scope().ok_or(StreamOriginBoundaryError::Boundary)?);
                    let ordinal = translated.map_err(|_| StreamOriginBoundaryError::Boundary)?.ok_or(StreamOriginBoundaryError::Boundary)?;
                    StreamOrigin::BinderApplication { owner, ordinal, projection: projection.clone() }
                }
                StreamOrigin::BinderApplication { owner: actual_owner, ordinal, .. } => {
                    if *actual_owner != owner || pending.and_then(|pending| pending.generalized()).and_then(|callable| callable.requirements().applications.get(*ordinal as usize)).is_none() {
                        return Err(StreamOriginBoundaryError::Boundary);
                    }
                    origin.clone()
                }
                StreamOrigin::DeferredApplication { .. } => return Err(StreamOriginBoundaryError::Boundary),
                origin => origin.clone(),
            };
            output.0.insert((path.clone(), origin));
        }
        output.1.extend(&self.1);
        Ok(output)
    }

    fn resolve_applications(&self, owner: EffectDeclarationId, constraints: &crate::sema::constraints::TypeConstraints,
        calls: &BTreeMap<crate::sema::schemes::InstantiationSite<Span>, super::PendingInstantiation>, edges: &BTreeMap<Span, (EffectDeclarationId, super::FunctionDeclarationId)>,
    ) -> Result<Self, StreamOriginBoundaryError> {
        let mut output = Self::default();
        for (path, origin) in &self.0 {
            let origin = match origin {
                StreamOrigin::DeferredApplication { owner: actual_owner, target, span, ordinal, projection } => {
                    if *actual_owner != owner || edges.get(span) != Some(&(owner, super::FunctionDeclarationId::new(*target))) {
                        return Err(StreamOriginBoundaryError::Boundary);
                    }
                    let (callable, instance) = calls.get(&crate::sema::schemes::InstantiationSite::call(*span)).and_then(|evidence| evidence.invocation()).ok_or(StreamOriginBoundaryError::Boundary)?;
                    if instance.applications.len() != callable.requirements().applications.len() { return Err(StreamOriginBoundaryError::Boundary); }
                    let id = *instance.applications.get(*ordinal as usize).ok_or(StreamOriginBoundaryError::Boundary)?;
                    StreamOrigin::OriginalApplication { reference: constraints.callable_application_reference(id).map_err(|_| StreamOriginBoundaryError::Boundary)?, projection: projection.clone() }
                }
                origin => origin.clone(),
            };
            output.0.insert((path.clone(), origin));
        }
        output.1.extend(&self.1);
        Ok(output)
    }

    fn has_unresolved_applications(&self) -> bool {
        self.0.iter().any(|(_, origin)| matches!(origin, StreamOrigin::OriginalApplication { .. } | StreamOrigin::DeferredApplication { .. }))
    }

    pub(super) fn callable(target: EffectDeclarationId) -> Self {
        Self([(ProjectionPath::default(), StreamOrigin::Callable(target))].into_iter().collect(), TransferSet::default())
    }

    pub(super) fn pending(target: EffectDeclarationId) -> Self {
        Self([(ProjectionPath::default(), StreamOrigin::Pending(target))].into_iter().collect(), TransferSet::default())
    }

    fn has_unknown_callable(&self) -> bool {
        self.0.iter().any(|(path, origin)| path.0.is_empty() && !matches!(origin, StreamOrigin::Callable(_)))
    }

    fn replace_projection(&self, root: &Type, path: &[StreamProjection], value: &Self) -> Result<Self, StreamOriginBoundaryError> {
        ProjectionPath::new(path.to_vec())?;
        let Some((head, remaining)) = path.split_first() else { return Ok(value.clone()) };
        if let StreamProjection::Field(selected) = head
            && let Type::Record(fields) = root.unvalidated()
        {
            let mut output = Self::default();
            for (&name, ty) in fields.iter() {
                let field = StreamProjection::Field(name);
                let mut origin = self.project(std::slice::from_ref(&field))?;
                if name == *selected { origin = origin.replace_projection(ty, remaining, value)?; }
                output.join(&origin.prefix(field)?);
            }
            return Ok(output);
        }
        let mut output = self.clone();
        let mut value = value.clone();
        for step in path.iter().rev() { value = value.prefix(step.clone())?; }
        output.join(&value);
        Ok(output)
    }

    pub(super) fn targets(&self) -> impl Iterator<Item = EffectDeclarationId> + '_ {
        self.0.iter().filter_map(|(path, origin)| match origin {
            StreamOrigin::Callable(target) if path.0.is_empty() => Some(*target),
            StreamOrigin::Callable(_) | StreamOrigin::Error | StreamOrigin::Opaque | StreamOrigin::Pending(_) | StreamOrigin::OriginalApplication { .. } | StreamOrigin::BinderApplication { .. } | StreamOrigin::DeferredApplication { .. }
                | StreamOrigin::Formal { .. } | StreamOrigin::OpaqueFormal { .. } => None,
        })
    }

    fn selected_callable_targets(&self) -> Option<BTreeSet<EffectDeclarationId>> {
        if self.0.is_empty() { return None; }
        self.0.iter().try_fold(BTreeSet::new(), |mut targets, (path, origin)| {
            if !path.0.is_empty() { return None; }
            let StreamOrigin::Callable(target) = origin else { return None; };
            targets.insert(*target);
            Some(targets)
        })
    }

    fn has_application_dependency(&self) -> bool {
        self.0.iter().any(|(_, origin)| matches!(origin,
            StreamOrigin::OriginalApplication { .. } | StreamOrigin::BinderApplication { .. } | StreamOrigin::DeferredApplication { .. }))
    }

    pub(super) fn error() -> Self {
        Self([(ProjectionPath::default(), StreamOrigin::Error)].into_iter().collect(), TransferSet::default())
    }

    pub(super) fn opaque() -> Self {
        Self([(ProjectionPath::default(), StreamOrigin::Opaque)].into_iter().collect(), TransferSet::default())
    }

    pub(super) fn join(&mut self, other: &Self) -> bool {
        let previous = self.0.len();
        self.0.extend(other.0.iter().cloned());
        self.1.extend(&other.1);
        self.0.len() != previous
    }

    pub(super) fn prefix(&self, step: StreamProjection) -> Result<Self, StreamOriginBoundaryError> {
        let known = self.0.iter().map(|(path, source)| Ok((path.prefix(step.clone())?, source.clone()))).collect::<Result<BTreeSet<_>, _>>()?;
        let transfers = self.1.iter().map(|(path, transfer)| match (transfer, path.prefix(step.clone())) {
            (TransferUse::Projected { .. }, Ok(path)) => (path, transfer.clone()),
            _ => (ProjectionPath::default(), TransferUse::Overflowed(transfer.transfer())),
        }).collect();
        Ok(Self(known, transfers))
    }

    pub(super) fn project(&self, requested: &[StreamProjection]) -> Result<Self, StreamOriginBoundaryError> {
        let requested = ProjectionPath::new(requested.to_vec())?;
        let mut output = Self::default();
        for (path, source) in &self.0 {
            if let Some(remaining) = path.0.strip_prefix(requested.0.as_slice()) {
                output.0.insert((ProjectionPath::new(remaining.to_vec())?, source.clone()));
            } else if let Some(remaining) = requested.0.strip_prefix(path.0.as_slice()) {
                let projected = match source {
                    StreamOrigin::Formal { owner, parameter, projection, opaque_root } => StreamOrigin::Formal {
                        owner: *owner, parameter: *parameter, projection: projection.append(remaining)?, opaque_root: *opaque_root,
                    },
                    StreamOrigin::OpaqueFormal { owner, parameter, projection } => StreamOrigin::OpaqueFormal { owner: *owner, parameter: *parameter, projection: projection.clone() },
                    StreamOrigin::OriginalApplication { reference, projection } => StreamOrigin::OriginalApplication { reference: *reference, projection: projection.append(remaining)? },
                    StreamOrigin::BinderApplication { owner, ordinal, projection } => StreamOrigin::BinderApplication { owner: *owner, ordinal: *ordinal, projection: projection.append(remaining)? },
                    StreamOrigin::DeferredApplication { owner, target, span, ordinal, projection } => StreamOrigin::DeferredApplication { owner: *owner, target: *target, span: *span, ordinal: *ordinal, projection: projection.append(remaining)? },
                    StreamOrigin::Opaque => StreamOrigin::Opaque,
                    StreamOrigin::Pending(target) => StreamOrigin::Pending(*target),
                    StreamOrigin::Error | StreamOrigin::Callable(_) => continue,
                };
                output.0.insert((ProjectionPath::default(), projected));
            }
        }
        for (path, transfer) in self.1.iter() {
            if let Some(remaining) = path.0.strip_prefix(requested.0.as_slice()) {
                output.1.insert(ProjectionPath(remaining.to_vec()), transfer.clone());
            } else if let Some(remaining) = requested.0.strip_prefix(path.0.as_slice()) {
                let projected = match transfer {
                    TransferUse::Projected { transfer, projection } => match projection.append(remaining) {
                        Ok(projection) => TransferUse::Projected { transfer: *transfer, projection },
                        Err(_) => TransferUse::Overflowed(*transfer),
                    },
                    TransferUse::Overflowed(transfer) => TransferUse::Overflowed(*transfer),
                };
                output.1.insert(ProjectionPath::default(), projected);
            }
        }
        Ok(output)
    }

    pub(super) fn substitute(&self, arguments: &BTreeMap<usize, Self>, transfers: &StreamOriginTransfers) -> Result<Self, StreamOriginBoundaryError> {
        let mut output = Self::default();
        for (path, source) in &self.0 {
            match source {
                StreamOrigin::Error | StreamOrigin::Opaque | StreamOrigin::Callable(_) | StreamOrigin::Pending(_) | StreamOrigin::OriginalApplication { .. } | StreamOrigin::BinderApplication { .. } | StreamOrigin::DeferredApplication { .. } => { output.0.insert((path.clone(), source.clone())); }
                StreamOrigin::Formal { parameter, projection, .. } | StreamOrigin::OpaqueFormal { parameter, projection, .. } => {
                    let argument = arguments.get(parameter).cloned().unwrap_or_else(Self::opaque);
                    let mut value = argument.project(&projection.0)?;
                    if matches!(source, StreamOrigin::OpaqueFormal { .. }) {
                        let mut occupied = value.occupied();
                        if !occupied.0.iter().any(|(_, origin)| *origin == StreamOrigin::Opaque) && !value.1.is_empty() {
                            occupied.join(&Self::transferred(transfers.record(OriginTransfer::Occupied(value))));
                        }
                        value = occupied;
                    }
                    for step in path.0.iter().rev() { value = value.prefix(step.clone())?; }
                    output.join(&value);
                }
            }
        }
        if !self.1.is_empty() {
            let arguments = std::sync::Arc::new(arguments.clone());
            for (path, source) in self.1.iter() {
                let transfer = transfers.record(OriginTransfer::Substitution { source: source.clone(), arguments: std::sync::Arc::clone(&arguments) });
                output.1.insert(path.clone(), TransferUse::whole(transfer));
            }
        }
        Ok(output)
    }

    pub(super) fn may_fail(&self) -> bool {
        self.0.iter().any(|(path, source)| path.0.is_empty() && matches!(source, StreamOrigin::Error | StreamOrigin::Opaque | StreamOrigin::Formal { .. } | StreamOrigin::OpaqueFormal { .. } | StreamOrigin::OriginalApplication { .. } | StreamOrigin::BinderApplication { .. } | StreamOrigin::DeferredApplication { .. }))
    }

    fn occupied(&self) -> Self {
        Self(self.0.iter().map(|(_, origin)| (ProjectionPath::default(), origin.occupied())).collect(), TransferSet::default())
    }

    fn has_pending(&self) -> bool {
        self.0.iter().any(|(_, origin)| matches!(origin, StreamOrigin::Pending(_)))
    }

    fn pending_targets(&self) -> impl Iterator<Item = EffectDeclarationId> + '_ {
        self.0.iter().filter_map(|(_, origin)| match origin { StreamOrigin::Pending(target) => Some(*target), _ => None })
    }

    fn settle_pending(&mut self, declarations: &BTreeSet<EffectDeclarationId>) {
        self.0.retain(|(_, origin)| !matches!(origin, StreamOrigin::Pending(target) if declarations.contains(target)));
    }

    fn validate_storage(&self, domain: &ProjectionDomain, transfers: &StreamOriginTransfers) -> Result<Self, StreamOriginBoundaryError> {
        let mut output = Self::default();
        for (path, origin) in &self.0 {
            match domain.boundary(path)? {
                Some(prefix) => { output.0.insert((prefix, origin.occupied())); }
                None => {
                    // Store projected Any formals at their opaque source root,
                    // rather than growing the source path on every backedge.
                    let origin = match origin {
                        StreamOrigin::Formal { owner, parameter, projection, opaque_root: true }
                            if !projection.0.is_empty() && domain.opaque.contains(&ProjectionPath::default()) => StreamOrigin::OpaqueFormal {
                                owner: *owner, parameter: *parameter, projection: ProjectionPath::default(),
                            },
                        _ => origin.clone(),
                    };
                    output.0.insert((path.clone(), origin));
                }
            }
        }
        if !self.1.is_empty() {
            let domain = std::sync::Arc::new(domain.clone());
            output.1 = self.bounded_transfers(&domain, transfers,
                |transfer, path| matches!(transfer, OriginTransfer::Storage { at, domain: bound, .. } if at == path && bound == &domain),
                |source, at| OriginTransfer::Storage { source, at, domain: std::sync::Arc::clone(&domain) });
        }
        Ok(output)
    }

    fn validate(&self, owner: EffectDeclarationId, output_domain: &ProjectionDomain, parameters: &[ProjectionDomain], transfers: &StreamOriginTransfers) -> Result<Self, StreamOriginBoundaryError> {
        let mut output = Self::default();
        for (path, source) in &self.0 {
            if let Some(prefix) = output_domain.boundary(path)? {
                output.0.insert((prefix, source.occupied()));
                continue;
            }
            let source = match source {
                StreamOrigin::OriginalApplication { .. } => source.clone(),
                StreamOrigin::DeferredApplication { owner: actual_owner, .. } => {
                    if *actual_owner != owner { return Err(StreamOriginBoundaryError::Boundary); }
                    source.clone()
                }
                StreamOrigin::BinderApplication { owner: actual_owner, .. } => {
                    if *actual_owner != owner { return Err(StreamOriginBoundaryError::Boundary); }
                    source.clone()
                }
                StreamOrigin::Formal { owner: source_owner, parameter, projection, .. }
                | StreamOrigin::OpaqueFormal { owner: source_owner, parameter, projection } => {
                    if *source_owner != owner { output.0.insert((path.clone(), StreamOrigin::Opaque)); continue; }
                    let domain = parameters.get(*parameter).ok_or(StreamOriginBoundaryError::Boundary)?;
                    match domain.boundary(projection)? {
                        Some(prefix) => StreamOrigin::OpaqueFormal { owner, parameter: *parameter, projection: prefix },
                        None => source.clone(),
                    }
                }
                _ => source.clone(),
            };
            output.0.insert((path.clone(), source));
        }
        if !self.1.is_empty() {
            let output_domain = std::sync::Arc::new(output_domain.clone());
            let parameters: std::sync::Arc<[ProjectionDomain]> = parameters.into();
            output.1 = self.bounded_transfers(&output_domain, transfers,
                |transfer, path| matches!(transfer, OriginTransfer::Summary { at, owner: bound_owner, output: bound, parameters: bound_parameters, .. }
                    if at == path && *bound_owner == owner && bound == &output_domain && bound_parameters == &parameters),
                |source, at| OriginTransfer::Summary { source, at, owner, output: std::sync::Arc::clone(&output_domain), parameters: std::sync::Arc::clone(&parameters) });
        }
        Ok(output)
    }

    fn bounded_transfers(&self, domain: &ProjectionDomain, transfers: &StreamOriginTransfers,
        bound: impl Fn(&OriginTransfer, &ProjectionPath) -> bool, bounded: impl Fn(TransferUse, ProjectionPath) -> OriginTransfer,
    ) -> TransferSet {
        let mut output = TransferSet::default();
        for (path, source) in self.1.iter() {
            let checked = match source {
                TransferUse::Overflowed(_) => true,
                TransferUse::Projected { transfer, projection } => projection.0.is_empty() && transfers.inspect(*transfer, |transfer| bound(transfer, path)),
            };
            if checked { output.insert(path.clone(), source.clone()); continue; }
            match domain.boundary(path) {
                Ok(None) => { output.insert(path.clone(), TransferUse::whole(transfers.record(bounded(source.clone(), path.clone())))); }
                Ok(Some(prefix)) => {
                    let occupied = Self(BTreeSet::new(), [(ProjectionPath::default(), source.clone())].into_iter().collect());
                    output.insert(prefix, TransferUse::whole(transfers.record(OriginTransfer::Occupied(occupied))));
                }
                Err(_) => transfers.reject_closure(),
            }
        }
        output
    }

    fn transferred(transfer: OriginTransferId) -> Self {
        Self(BTreeSet::new(), [(ProjectionPath::default(), TransferUse::whole(transfer))].into_iter().collect())
    }

    fn has_transfers(&self) -> bool { !self.1.is_empty() }

    pub(super) fn compact_transfers(&mut self, transfers: &StreamOriginTransfers) {
        let mut groups = BTreeMap::<&ProjectionPath, Vec<TransferUse>>::new();
        for (path, transfer) in self.1.iter() { groups.entry(path).or_default().push(transfer.clone()); }
        if groups.len() == self.1.0.len() { return; }
        let compacted = groups.into_iter().map(|(path, mut uses)| {
            let transfer = if uses.len() == 1 { uses.pop().expect("one transfer use") } else { TransferUse::whole(transfers.record(OriginTransfer::Union(uses))) };
            (path.clone(), transfer)
        }).collect();
        self.1 = compacted;
    }

    fn has_root_transfer(&self) -> bool { self.1.iter().any(|(path, _)| path.0.is_empty()) }

    pub(super) fn without_transfers(&mut self) { self.1.clear(); }
}

impl TransferUse {
    fn whole(transfer: OriginTransferId) -> Self { Self::Projected { transfer, projection: ProjectionPath::default() } }

    fn transfer(&self) -> OriginTransferId {
        match self { Self::Projected { transfer, .. } | Self::Overflowed(transfer) => *transfer }
    }
}


#[derive(Clone, Copy, Debug)]
struct ClosureUnavailable;

impl From<StreamOriginBoundaryError> for ClosureUnavailable {
    fn from(_: StreamOriginBoundaryError) -> Self { Self }
}

type SharedArguments = rustc_hash::FxHashMap<*const BTreeMap<usize, StreamOrigins>, Result<BTreeMap<usize, StreamOrigins>, ClosureUnavailable>>;

enum TransferSlot<'a> {
    Returned(EffectDeclarationId),
    Default(EffectDeclarationId, usize),
    Header(&'a StreamLoopId, super::BindingId),
}

pub(super) struct StreamOriginTransferClosure {
    transfers: std::sync::Arc<StreamOriginTransfers>,
    recorded: StreamOriginSummaries,
    input: StreamOriginSummaries,
    dependencies: std::sync::Arc<StreamOriginSummaries>,
    settled: BTreeSet<EffectDeclarationId>,
}

impl StreamOriginTransferClosure {
    pub(super) fn available(&self) -> bool {
        let untracked = self.transfers.untracked_reads.lock().expect("stream origin transfers are recorded by one checking pass");
        !self.transfers.closure_rejected() && !untracked.iter().any(|owner| self.recorded.declarations.contains_key(owner))
    }

    pub(super) fn close(&self, published: &StreamOriginSummaries) -> (StreamOriginSummaries, bool) {
        let transfers = self.transfers.transfers.lock().expect("stream origin transfers are recorded by one checking pass");
        let reachable = self.reachable(&transfers);
        let slots = self.slots();
        let reproduced = {
            let mut replayed = published.clone();
            let mut values = vec![Err(ClosureUnavailable); transfers.len()];
            let dirty = self.evaluate(&transfers, &reachable, &mut values, &self.input, None);
            self.extend_slots(&slots, &values, &dirty, &mut replayed)
                .is_some_and(|(declarations, loops)| declarations.is_empty() && loops.is_empty())
        };
        if !reproduced { return (published.clone(), false); }
        let mut current = published.clone();
        let mut values = vec![Err(ClosureUnavailable); transfers.len()];
        let mut dirty = self.evaluate(&transfers, &reachable, &mut values, &current, None);
        loop {
            let Some((declarations, loops)) = self.extend_slots(&slots, &values, &dirty, &mut current) else { return (published.clone(), false) };
            if declarations.is_empty() && loops.is_empty() { return (current, true); }
            dirty = self.evaluate(&transfers, &reachable, &mut values, &current, Some((&declarations, &loops)));
        }
    }

    pub(super) fn resolve_checked_origins(&self, closed: &StreamOriginSummaries, checked: [&mut rustc_hash::FxHashMap<Span, StreamOrigins>; 2]) -> bool {
        let transfers = self.transfers.transfers.lock().expect("stream origin transfers are recorded by one checking pass");
        let mut reachable = vec![false; transfers.len()];
        for origin in checked.iter().flat_map(|origins| origins.values()) {
            for (_, transfer) in origin.1.iter() { reachable[transfer.transfer().0 as usize] = true; }
        }
        for id in (0..transfers.len()).rev() {
            if reachable[id] { Self::visit_dependencies(&transfers[id], |dependency| reachable[dependency.0 as usize] = true); }
        }
        let mut values = vec![Err(ClosureUnavailable); transfers.len()];
        self.evaluate(&transfers, &reachable, &mut values, closed, None);
        let mut resolved = [Vec::new(), Vec::new()];
        for (origins, resolved) in checked.iter().zip(&mut resolved) {
            for (&span, origin) in origins.iter().filter(|(_, origin)| origin.has_transfers()) {
                let Ok(mut value) = Self::resolve_transfers(origin, &values) else { return false };
                value.settle_pending(&self.settled);
                if value.has_application_dependency() { return false; }
                resolved.push((span, value));
            }
        }
        for (origins, resolved) in checked.into_iter().zip(resolved) {
            for (span, value) in resolved {
                let origin = origins.get_mut(&span).expect("resolved checked origins keep their span");
                origin.0.extend(value.0);
                origin.1.clear();
            }
            for origin in origins.values_mut() { origin.settle_pending(&self.settled); }
        }
        true
    }

    fn slots(&self) -> Vec<(TransferSlot<'_>, &StreamOrigins)> {
        let mut slots = Vec::new();
        for (owner, summary) in &self.recorded.declarations {
            if summary.returned.has_transfers() { slots.push((TransferSlot::Returned(*owner), &summary.returned)); }
            for (&position, origin) in summary.defaults.iter().filter(|(_, origin)| origin.has_transfers()) {
                slots.push((TransferSlot::Default(*owner, position), origin));
            }
        }
        for (identity, header) in &self.recorded.loops {
            for (&binding, origin) in header.iter().filter(|(_, origin)| origin.has_transfers()) {
                slots.push((TransferSlot::Header(identity, binding), origin));
            }
        }
        slots
    }

    fn extend_slots(&self, slots: &[(TransferSlot, &StreamOrigins)], values: &[Result<StreamOrigins, ClosureUnavailable>], dirty: &[bool], current: &mut StreamOriginSummaries)
        -> Option<(BTreeSet<EffectDeclarationId>, BTreeSet<StreamLoopId>)>
    {
        let mut declarations = BTreeSet::new();
        let mut loops = BTreeSet::new();
        for (slot, origin) in slots {
            let mut resolved = StreamOrigins::default();
            for (path, transfer) in origin.1.iter().filter(|(_, transfer)| dirty[transfer.transfer().0 as usize]) {
                resolved.join(&Self::resolve_use(transfer, values).and_then(|value| Self::rooted(value, path)).ok()?);
            }
            if resolved.0.is_empty() { continue; }
            resolved.settle_pending(&self.settled);
            if resolved.has_application_dependency() { return None; }
            let target = match slot {
                TransferSlot::Returned(owner) => &mut std::sync::Arc::make_mut(current.declarations.get_mut(owner).expect("published stream origins keep every recorded declaration")).returned,
                TransferSlot::Default(owner, position) => current.declarations.get_mut(owner).and_then(|summary| std::sync::Arc::make_mut(summary).defaults.get_mut(position)).expect("published stream origins keep every recorded default"),
                TransferSlot::Header(identity, binding) => current.loops.get_mut(*identity).and_then(|header| header.get_mut(binding)).expect("published loop headers keep every recorded binding"),
            };
            if target.join(&resolved) {
                match slot {
                    TransferSlot::Returned(owner) | TransferSlot::Default(owner, _) => { declarations.insert(*owner); }
                    TransferSlot::Header(identity, _) => { loops.insert((*identity).clone()); }
                }
            }
        }
        Some((declarations, loops))
    }

    fn reachable(&self, transfers: &[OriginTransfer]) -> Vec<bool> {
        let mut reachable = vec![false; transfers.len()];
        let mark = |origin: &StreamOrigins, reachable: &mut Vec<bool>| for (_, transfer) in origin.1.iter() { reachable[transfer.transfer().0 as usize] = true; };
        for summary in self.recorded.declarations.values() {
            mark(&summary.returned, &mut reachable);
            for origin in summary.defaults.values() { mark(origin, &mut reachable); }
        }
        for origin in self.recorded.loops.values().flat_map(BTreeMap::values) { mark(origin, &mut reachable); }
        for id in (0..transfers.len()).rev() {
            if !reachable[id] { continue; }
            Self::visit_dependencies(&transfers[id], |dependency| reachable[dependency.0 as usize] = true);
        }
        reachable
    }

    fn visit_dependencies(transfer: &OriginTransfer, mut visit: impl FnMut(OriginTransferId)) {
        let (source, origins): (Option<&TransferUse>, Vec<&StreamOrigins>) = match transfer {
            OriginTransfer::Call { actuals, .. } => (None, actuals.iter().flat_map(BTreeMap::values).collect()),
            OriginTransfer::LoopHeader { .. } => (None, Vec::new()),
            OriginTransfer::Substitution { source, arguments } => (Some(source), arguments.values().collect()),
            OriginTransfer::Occupied(origin) => (None, vec![origin]),
            OriginTransfer::Union(uses) => {
                for transfer in uses { visit(transfer.transfer()); }
                (None, Vec::new())
            }
            OriginTransfer::Storage { source, .. } | OriginTransfer::Summary { source, .. } => (Some(source), Vec::new()),
        };
        if let Some(source) = source { visit(source.transfer()); }
        for (_, transfer) in origins.into_iter().flat_map(|origin| origin.1.iter()) { visit(transfer.transfer()); }
    }

    fn evaluate(&self, transfers: &[OriginTransfer], reachable: &[bool], values: &mut [Result<StreamOrigins, ClosureUnavailable>], input: &StreamOriginSummaries,
        changed: Option<(&BTreeSet<EffectDeclarationId>, &BTreeSet<StreamLoopId>)>,
    ) -> Vec<bool> {
        let inert = StreamOriginTransfers::default();
        let mut arguments = SharedArguments::default();
        let mut dirty = vec![false; transfers.len()];
        for (id, transfer) in transfers.iter().enumerate() {
            if !reachable[id] { continue; }
            if let Some((declarations, loops)) = changed {
                let mut affected = match transfer {
                    OriginTransfer::Call { target, .. } => declarations.contains(target),
                    OriginTransfer::LoopHeader { identity, .. } => loops.contains(identity),
                    _ => false,
                };
                Self::visit_dependencies(transfer, |dependency| affected |= dirty[dependency.0 as usize]);
                if !affected { continue; }
            }
            let value = self.resolve_transfer(transfer, input, values, &mut arguments, &inert);
            let grown = match (&value, &values[id]) {
                (Ok(value), Ok(previous)) => value.0.len() != previous.0.len(),
                (Err(_), Err(_)) => false,
                _ => true,
            };
            if changed.is_none() || grown {
                dirty[id] = true;
                values[id] = value;
            }
        }
        dirty
    }

    fn resolve_use(transfer: &TransferUse, values: &[Result<StreamOrigins, ClosureUnavailable>]) -> Result<StreamOrigins, ClosureUnavailable> {
        match transfer {
            TransferUse::Projected { transfer, projection } => Ok(values[transfer.0 as usize].as_ref().map_err(|error| *error)?.project(&projection.0)?),
            TransferUse::Overflowed(transfer) => {
                if values[transfer.0 as usize].as_ref().map_err(|error| *error)?.0.is_empty() { Ok(StreamOrigins::default()) } else { Err(ClosureUnavailable) }
            }
        }
    }

    fn resolve_transfers(origin: &StreamOrigins, values: &[Result<StreamOrigins, ClosureUnavailable>]) -> Result<StreamOrigins, ClosureUnavailable> {
        let mut output = StreamOrigins::default();
        for (path, transfer) in origin.1.iter() {
            output.join(&Self::rooted(Self::resolve_use(transfer, values)?, path)?);
        }
        Ok(output)
    }

    fn resolve_origin(origin: &StreamOrigins, values: &[Result<StreamOrigins, ClosureUnavailable>]) -> Result<StreamOrigins, ClosureUnavailable> {
        let mut output = Self::resolve_transfers(origin, values)?;
        output.0.extend(origin.0.iter().cloned());
        Ok(output)
    }

    fn resolve_arguments(arguments: &BTreeMap<usize, StreamOrigins>, values: &[Result<StreamOrigins, ClosureUnavailable>]) -> Result<BTreeMap<usize, StreamOrigins>, ClosureUnavailable> {
        arguments.iter().map(|(&slot, origin)| Ok((slot, Self::resolve_origin(origin, values)?))).collect()
    }

    fn rooted(mut origin: StreamOrigins, path: &ProjectionPath) -> Result<StreamOrigins, ClosureUnavailable> {
        for step in path.0.iter().rev() { origin = origin.prefix(step.clone())?; }
        Ok(origin)
    }

    fn unrooted(origin: StreamOrigins, path: &ProjectionPath) -> Result<StreamOrigins, ClosureUnavailable> {
        let known = origin.0.into_iter().map(|(full, source)| {
            full.0.strip_prefix(path.0.as_slice()).map(|remaining| (ProjectionPath(remaining.to_vec()), source)).ok_or(ClosureUnavailable)
        }).collect::<Result<BTreeSet<_>, _>>()?;
        Ok(StreamOrigins(known, TransferSet::default()))
    }

    fn resolve_transfer(&self, transfer: &OriginTransfer, input: &StreamOriginSummaries, values: &[Result<StreamOrigins, ClosureUnavailable>],
        arguments: &mut SharedArguments, inert: &StreamOriginTransfers,
    ) -> Result<StreamOrigins, ClosureUnavailable> {
        match transfer {
            OriginTransfer::Call { target, actuals, mismatched_applications } => {
                let Some(summary) = input.declarations.get(target).or_else(|| self.dependencies.declarations.get(target)) else { return Ok(StreamOrigins::pending(*target)) };
                if *mismatched_applications || summary.returned.has_application_dependency() { return Err(ClosureUnavailable); }
                let mut arguments = Self::resolve_arguments(actuals.as_ref().ok_or(ClosureUnavailable)?, values)?;
                for (&position, origin) in &summary.defaults { arguments.entry(position).or_insert_with(|| origin.clone()); }
                Ok(summary.returned.substitute(&arguments, inert)?)
            }
            OriginTransfer::LoopHeader { identity, binding } => Ok(input.loops.get(identity).or_else(|| self.dependencies.loops.get(identity))
                .and_then(|header| header.get(binding)).cloned().unwrap_or_default()),
            OriginTransfer::Substitution { source, arguments: shared } => {
                let resolved = arguments.entry(std::sync::Arc::as_ptr(shared)).or_insert_with(|| Self::resolve_arguments(shared, values));
                let resolved = resolved.as_ref().map_err(|error| *error)?;
                Ok(Self::resolve_use(source, values)?.substitute(resolved, inert)?)
            }
            OriginTransfer::Occupied(origin) => Ok(Self::resolve_transfers(origin, values)?.occupied()),
            OriginTransfer::Union(uses) => {
                let mut output = StreamOrigins::default();
                for transfer in uses { output.join(&Self::resolve_use(transfer, values)?); }
                Ok(output)
            }
            OriginTransfer::Storage { source, at, domain } => {
                let checked = Self::rooted(Self::resolve_use(source, values)?, at)?.validate_storage(domain, inert)?;
                Self::unrooted(checked, at)
            }
            OriginTransfer::Summary { source, at, owner, output, parameters } => {
                let checked = Self::rooted(Self::resolve_use(source, values)?, at)?.validate(*owner, output, parameters, inert)?;
                Self::unrooted(checked, at)
            }
        }
    }
}

impl StreamOriginSummaries {
    fn without_transfers(&mut self) {
        for summary in self.declarations.values_mut() {
            // The retained transfer-recording snapshot shares these Arcs.
            // A summary with no transfer metadata needs no write or deep clone.
            if summary.returned.1.is_empty() && summary.defaults.values().all(|origin| origin.1.is_empty()) {
                continue;
            }
            let summary = std::sync::Arc::make_mut(summary);
            summary.returned.without_transfers();
            for origin in summary.defaults.values_mut() { origin.without_transfers(); }
        }
        for header in self.loops.values_mut() {
            for origin in header.values_mut() { origin.without_transfers(); }
        }
    }
}

use super::{Checker, CheckedResultConstructor, Span};
use crate::syntax::arena::{ArenaProgram, ArenaExprKind, ArenaStmtKind, ArenaExprOrRun, ArenaCallArgKind, ExprId, StmtId, BlockId};

impl Checker {
    pub(super) fn resolve_stream_origin_applications(&mut self,
        members: &BTreeMap<EffectDeclarationId, crate::syntax::arena::FunctionDefId>, calls: &BTreeMap<crate::sema::schemes::InstantiationSite<Span>, super::PendingInstantiation>,
    ) -> Result<(), (EffectDeclarationId, StreamOriginBoundaryError)> {
        let mut resolved = self.stream_origin_outputs.clone();
        for (&owner, summary) in &mut resolved.declarations {
            if !members.contains_key(&owner) { continue; }
            let summary = std::sync::Arc::make_mut(summary);
            summary.returned = summary.returned.resolve_applications(owner, &self.type_constraints, calls, &self.provisional_function_calls).map_err(|error| (owner, error))?;
            for origin in summary.defaults.values_mut() {
                *origin = origin.resolve_applications(owner, &self.type_constraints, calls, &self.provisional_function_calls).map_err(|error| (owner, error))?;
            }
        }
        for (identity, header) in &mut resolved.loops {
            let Some(owner) = identity.owner.filter(|owner| members.contains_key(owner)) else { continue };
            for origin in header.values_mut() {
                *origin = origin.resolve_applications(owner, &self.type_constraints, calls, &self.provisional_function_calls).map_err(|error| (owner, error))?;
            }
        }
        self.stream_origin_outputs = resolved;
        Ok(())
    }

    pub(super) fn normalize_stream_origin_applications(&mut self) -> Result<(), (EffectDeclarationId, StreamOriginBoundaryError)> {
        let mut normalized = self.stream_origin_outputs.clone();
        for (&owner, summary) in &mut normalized.declarations {
            let summary = std::sync::Arc::make_mut(summary);
            let pending = self.declaration_inference.pending(super::FunctionDeclarationId::new(owner));
            summary.returned = summary.returned.normalize_applications(owner, &self.type_constraints, pending).map_err(|error| (owner, error))?;
            for origin in summary.defaults.values_mut() {
                *origin = origin.normalize_applications(owner, &self.type_constraints, pending).map_err(|error| (owner, error))?;
            }
        }
        for (identity, header) in &mut normalized.loops {
            let owner = identity.owner.unwrap_or(EffectDeclarationId { namespace: identity.namespace, body: identity.body });
            let pending = identity.owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner)));
            for origin in header.values_mut() {
                *origin = origin.normalize_applications(owner, &self.type_constraints, pending).map_err(|error| (owner, error))?;
            }
        }
        self.stream_origin_outputs = normalized;
        Ok(())
    }

    pub(super) fn take_stream_origin_transfers(&mut self, external: &std::sync::Arc<StreamOriginSummaries>) -> Option<StreamOriginTransferClosure> {
        let recorded = self.stream_origin_inputs.transfers.recording.then(|| self.stream_origin_outputs.clone());
        self.stream_origin_outputs.without_transfers();
        let recorded = recorded?;
        let settled = external.declarations.keys().chain(recorded.declarations.keys()).copied().collect();
        Some(StreamOriginTransferClosure {
            transfers: std::sync::Arc::clone(&self.stream_origin_inputs.transfers),
            recorded,
            input: self.stream_origin_inputs.provisional.clone(),
            dependencies: std::sync::Arc::clone(external),
            settled,
        })
    }

    pub(super) fn discard_stream_origin_transfers(&mut self) {
        self.stream_origin_outputs.without_transfers();
        for origin in self.stream_expr_origins.values_mut().chain(self.stream_stmt_origins.values_mut()) { origin.without_transfers(); }
        for scope in &mut self.scopes {
            for (_, binding) in scope { binding.stream_origins.without_transfers(); }
        }
        for scopes in self.block_exit_bindings.values_mut() {
            for scope in scopes {
                for binding in scope.values_mut() { binding.stream_origins.without_transfers(); }
            }
        }
    }

    pub(super) fn validate_published_stream_origins(&self) -> Result<(), (EffectDeclarationId, StreamOriginBoundaryError)> {
        for (&owner, summary) in &self.stream_origin_outputs.declarations {
            if summary.returned.has_unresolved_applications() || summary.defaults.values().any(StreamOrigins::has_unresolved_applications) {
                return Err((owner, StreamOriginBoundaryError::Boundary));
            }
        }
        for (identity, header) in &self.stream_origin_outputs.loops {
            if header.values().any(StreamOrigins::has_unresolved_applications) {
                return Err((identity.owner.unwrap_or(EffectDeclarationId { namespace: identity.namespace, body: identity.body }), StreamOriginBoundaryError::Boundary));
            }
        }
        Ok(())
    }

    pub(super) fn project_stream_origin(&mut self, origin: &StreamOrigins, path: &[StreamProjection], span: Span) -> StreamOrigins {
        match origin.project(path) {
            Ok(origin) => origin,
            Err(error) => { self.report_stream_origin_failure(span, error); StreamOrigins::opaque() }
        }
    }

    pub(super) fn stream_success_origin(&mut self, arena: &ArenaProgram, expression: ExprId, ty: &Type) -> StreamOrigins {
        let origin = self.stream_expr_origin(arena, expression);
        if ty.is_result() { self.project_stream_origin(&origin, &[StreamProjection::Success], arena.arena.expr_span(expression)) } else { origin }
    }

    pub(super) fn stream_binding_initializer(&mut self, arena: &ArenaProgram, initializer: ArenaExprOrRun, binding_type: &Type) -> StreamOrigins {
        match initializer {
            ArenaExprOrRun::Expr(expression) => {
                let ty = self.expr_types.get_expr(arena, expression).cloned().unwrap_or(Type::Unknown);
                self.stream_success_origin(arena, expression, &ty)
            }
            ArenaExprOrRun::Run(_) => StreamOrigins::unproven(binding_type),
        }
    }

    pub(super) fn stream_iteration_origin(&mut self, arena: &ArenaProgram, expression: ExprId, ty: &Type) -> StreamOrigins {
        let origin = self.stream_success_origin(arena, expression, ty);
        let item = self.project_stream_origin(&origin, &[StreamProjection::Element], arena.arena.expr_span(expression));
        if matches!(ty.result_ok().unwrap_or(ty).unvalidated(), Type::Map(_, _)) {
            match item.prefix(StreamProjection::Field(Name::intern("value"))) {
                Ok(item) => item,
                Err(error) => { self.report_stream_origin_failure(arena.arena.expr_span(expression), error); StreamOrigins::opaque() }
            }
        } else { item }
    }

    pub(super) fn report_stream_origin_boundary(&mut self, span: Span) {
        self.report_stream_origin_failure(span, StreamOriginBoundaryError::Boundary);
    }

    pub(super) fn report_stream_origin_failure(&mut self, span: Span, error: StreamOriginBoundaryError) {
        self.stream_origin_inputs.transfers.reject_closure();
        let (message, code) = match error {
            StreamOriginBoundaryError::Boundary => ("stream return provenance exceeds its checked projection boundary", crate::diagnostic::DiagnosticCode::CheckLocalInference),
            StreamOriginBoundaryError::TypeDepth => ("type exceeds the supported nesting depth", crate::diagnostic::DiagnosticCode::CheckLocalInference),
            StreamOriginBoundaryError::TypeSize => ("type exceeds the supported size", crate::diagnostic::DiagnosticCode::CheckTypeSize),
        };
        self.error(span, message, code);
    }

    pub(super) fn stream_expr_origin(&self, arena: &ArenaProgram, expression: ExprId) -> StreamOrigins {
        let span = arena.arena.expr_span(expression);
        self.stream_expr_origins.get(&span).cloned().unwrap_or_else(|| {
            StreamOrigins::unproven(self.expr_types.get(&span).unwrap_or(&Type::Unknown))
        })
    }

    pub(super) fn stream_block_origin(&self, arena: &ArenaProgram, block: BlockId) -> StreamOrigins {
        let Some(statement) = arena.arena.stmt_ids(arena.arena.block(block).statements).last() else { return StreamOrigins::default() };
        let span = arena.arena.stmt_span(arena.arena.core_stmt_id(statement));
        self.stream_stmt_origins.get(&span).cloned().unwrap_or_else(|| StreamOrigins::unproven(self.expr_types.get(&span).unwrap_or(&Type::Unknown)))
    }

    pub(super) fn record_stream_parameter_default(&mut self, arena: &ArenaProgram, definition: &crate::syntax::arena::ArenaFunctionDef, parameter: usize, expression: ExprId) {
        let owner = self.effect_declaration_id(arena, definition.body);
        let origin = self.stream_expr_origin(arena, expression);
        std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default()).defaults.insert(parameter, origin);
    }

    pub(super) fn record_stream_producer_effects(&mut self, owner: EffectDeclarationId) {
        let origin = match self.signature_declaration_effects(Some(owner)) {
            super::DeclarationEffects::Pending(target) => StreamOrigins::pending(target),
            super::DeclarationEffects::Checked(effects) => match effects.concrete() {
                Ok(Some(effects)) if !effects.contains(&super::Effect::Error) => return,
                _ => StreamOrigins::error(),
            },
        };
        std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default()).returned.join(&origin);
    }

    pub(super) fn settle_stream_origin_dependencies(&mut self, external: &StreamOriginSummaries) {
        let declarations = external.declarations.keys().chain(self.stream_origin_outputs.declarations.keys()).copied().collect::<BTreeSet<_>>();
        for summary in self.stream_origin_outputs.declarations.values_mut() {
            let summary = std::sync::Arc::make_mut(summary);
            summary.returned.settle_pending(&declarations);
            for origin in summary.defaults.values_mut() { origin.settle_pending(&declarations); }
        }
        for header in self.stream_origin_outputs.loops.values_mut() {
            for origin in header.values_mut() { origin.settle_pending(&declarations); }
        }
        for origin in self.stream_expr_origins.values_mut() {
            origin.settle_pending(&declarations);
        }
    }

    pub(super) fn validate_stream_expression_origins(&mut self, program: &ArenaProgram) {
        let mut generalized = BTreeMap::<Span, bool>::new();
        let mut nonmaterial = BTreeSet::new();
        let mut noncompleting = BTreeSet::new();
        for (declaration, pending) in self.declaration_inference.pending_entries() {
            if pending.generalized_body_types().is_none() && pending.generalized_tail_types().is_none() {
                continue;
            }
            let target = pending.definition_target().expect("generalized body facts retain their declaration source");
            let owner = declaration.effect_declaration();
            let definition = program.arena.function_def(target.definition);
            assert_eq!(owner.namespace, target.namespace);
            assert_eq!(owner.body, program.arena.span(program.arena.block(definition.body).span));
            for &expression in pending.generalized_noncompleting_expressions().into_iter().flatten() {
                let span = program.arena.expr_span(expression);
                assert!(owner.body.source_id == span.source_id && owner.body.start() <= span.start() && span.end() <= owner.body.end());
                noncompleting.insert(span);
            }
            for (&expression, &kind) in pending.generalized_constructor_producers().into_iter().flatten() {
                assert!(super::scheme_body::matches_constructor_producer(program, expression, kind));
                let span = program.arena.expr_span(expression);
                assert!(owner.body.source_id == span.source_id && owner.body.start() <= span.start() && span.end() <= owner.body.end());
                nonmaterial.insert(span);
                if kind == crate::sema::schemes::NonmaterialConstructor::EmptyMap {
                    let ArenaExprKind::Call { callee, .. } = program.arena.expr_kind(expression) else { unreachable!() };
                    let ArenaExprKind::Field { base, .. } = program.arena.expr_kind(callee) else { unreachable!() };
                    nonmaterial.insert(program.arena.expr_span(callee));
                    nonmaterial.insert(program.arena.expr_span(base));
                }
            }
            for (&expression, ty) in pending.generalized_body_types().into_iter().flatten() {
                let resource = ty.may_hold_resource();
                generalized.entry(program.arena.expr_span(expression))
                    .and_modify(|previous| *previous |= resource).or_insert(resource);
            }
            for (&statement, ty) in pending.generalized_tail_types().into_iter().flatten() {
                let resource = ty.may_hold_resource();
                generalized.entry(program.arena.stmt_span(statement))
                    .and_modify(|previous| *previous |= resource).or_insert(resource);
            }
        }
        let failures = self.stream_expr_origins.iter().filter_map(|(&span, origin)| {
            if origin.0.is_empty() || nonmaterial.contains(&span) || noncompleting.contains(&span) { return None; }
            // A declaration whose inference failed with a reported error publishes no
            // stream summary, so a call to it never settles. That error already
            // explains the call; a provenance error here would only repeat it.
            if origin.has_pending() && origin.pending_targets().all(|target| self.has_diagnosed_ungeneralized_declaration(target)) { return None; }
            let resource = self.expr_types.get(&span).map(Type::may_hold_resource)
                .or_else(|| generalized.get(&span).copied());
            match resource {
                Some(resource) if !resource || !origin.has_pending() => None,
                _ => Some(span),
            }
        }).collect::<Vec<_>>();
        for span in failures {
            self.error(span, "selected declaration has no settled Stream return provenance", crate::diagnostic::DiagnosticCode::CheckLocalInference);
        }
    }

    fn stream_origin_id(&self, arena: &ArenaProgram, target: super::CheckedFunctionTarget) -> EffectDeclarationId {
        let definition = arena.arena.function_def(target.definition);
        EffectDeclarationId { namespace: target.namespace, body: arena.arena.span(arena.arena.block(definition.body).span) }
    }

    fn opaque_stream_value_overflows(ty: &Type) -> bool {
        let mut successes = 0usize;
        let mut current = ty;
        loop {
            match current {
                Type::Result(ok, _) => {
                    successes += 1;
                    current = ok;
                }
                Type::Optional(value) => current = value,
                Type::Validated(value) => current = value.base(),
                value => return successes > crate::sema::constraints::MAX_TYPE_DEPTH && value.may_hold_resource(),
            }
        }
    }

    fn opaque_stream_value(ty: &Type) -> Result<StreamOrigins, StreamOriginBoundaryError> {
        match ty {
            Type::Result(ok, _) => Self::opaque_stream_value(ok)?.prefix(StreamProjection::Success),
            Type::Optional(value) => Self::opaque_stream_value(value),
            Type::Validated(value) => Self::opaque_stream_value(value.base()),
            value if value.may_hold_resource() => Ok(StreamOrigins::opaque()),
            _ => Ok(StreamOrigins::default()),
        }
    }

    fn stream_call_actuals(&self, arena: &ArenaProgram, args: super::ArenaRange, span: Span, target: EffectDeclarationId, summary: &StreamReturnSummary) -> Result<BTreeMap<usize, StreamOrigins>, StreamOriginBoundaryError> {
        let mut output = self.stream_call_explicit_actuals(arena, args, span, target)?;
        for (&position, origin) in &summary.defaults { output.entry(position).or_insert_with(|| origin.clone()); }
        Ok(output)
    }

    fn stream_call_explicit_actuals(&self, arena: &ArenaProgram, args: super::ArenaRange, span: Span, target: EffectDeclarationId) -> Result<BTreeMap<usize, StreamOrigins>, StreamOriginBoundaryError> {
        use crate::sema::arguments::{ArgumentValueSource, expand_named_arguments};
        let entries = arena.arena.call_args(args);
        let expanded = expand_named_arguments(arena, entries, |expression| self.expr_types.get_expr(arena, expression).cloned());
        let Ok(expanded) = expanded else { return Ok(BTreeMap::new()) };
        let slots = self.argument_bindings.get(&span);
        let definition = self.stream_target_definitions.get(&target).map(|target| arena.arena.function_def(target.definition));
        let params = definition.map(|definition| arena.arena.params(definition.params));
        let mut output = BTreeMap::<usize, StreamOrigins>::new();
        for (position, argument) in expanded.iter().enumerate() {
            let slot = slots.and_then(|slots| slots.argument_slots.get(position).copied()).unwrap_or_else(|| {
                params.and_then(|params| params.last().filter(|param| param.rest).map(|_| position.min(params.len() - 1))).unwrap_or(position)
            });
            let rest = params.and_then(|params| params.get(slot)).is_some_and(|param| param.rest);
            let origin = match argument.value {
                ArgumentValueSource::Expression(expression) => {
                    let origin = self.stream_expr_origin(arena, expression);
                    if rest { origin.prefix(StreamProjection::Element)? } else { origin }
                }
                ArgumentValueSource::RecordField { record, field } => self.stream_expr_origin(arena, record).project(&[StreamProjection::Field(field)])?,
                ArgumentValueSource::PositionalSplice(expression) => self.stream_expr_origin(arena, expression),
                ArgumentValueSource::CheckedType => StreamOrigins::opaque(),
            };
            output.entry(slot).or_default().join(&origin);
        }
        Ok(output)
    }

    fn stream_target_summary(&self, target: EffectDeclarationId) -> Option<&StreamReturnSummary> {
        let current = (target.namespace == self.current_namespace)
            .then(|| self.declaration_inference.pending(super::FunctionDeclarationId::new(target)))
            .flatten()
            .and_then(super::PendingFunctionSig::generalized)
            .and_then(|_| self.stream_origin_outputs.declarations.get(&target)).map(|summary| &**summary);
        if current.is_none() && target.namespace == self.current_namespace {
            self.provisional_stream_origins_read.set(true);
            self.provisional_stream_declarations_read.set(true);
        }
        if current.is_none() && self.stream_origin_inputs.tracks_declaration(target) { self.stream_origin_inputs.transfers.reject_closure(); }
        current.or_else(|| self.stream_origin_inputs.declaration(&target))
    }

    fn stream_formal_slots(callable: &crate::sema::schemes::CallableScheme) -> BTreeMap<crate::sema::schemes::SchemeTypeParameterId, Option<usize>> {
        let mut slots = BTreeMap::new();
        for (slot, formal) in callable.params().iter().enumerate() {
            let crate::sema::schemes::SchemeType::Parameter(parameter) = formal.ty else { continue; };
            match slots.get_mut(&parameter) {
                Some(slot) => *slot = None,
                None => { slots.insert(parameter, Some(slot)); }
            }
        }
        slots
    }

    fn direct_stream_formal_slot(
        slots: &BTreeMap<crate::sema::schemes::SchemeTypeParameterId, Option<usize>>,
        ty: &crate::sema::schemes::SchemeType,
    ) -> Option<usize> {
        let crate::sema::schemes::SchemeType::Parameter(parameter) = ty else { return None; };
        slots.get(parameter).copied().flatten()
    }

    fn source_formal_bindings(
        &self,
        arena: &crate::syntax::arena::ArenaProgram,
        source: EffectDeclarationId,
    ) -> Option<BTreeMap<super::BindingId, usize>> {
        let target = self.stream_target_definitions.get(&source)?;
        if target.namespace != source.namespace { return None; }
        let definition = arena.arena.function_def(target.definition);
        if arena.arena.span(arena.arena.block(definition.body).span) != source.body { return None; }
        let mut bindings = BTreeMap::new();
        for (slot, parameter) in arena.arena.params(definition.params).iter().enumerate() {
            let site = (arena.arena.span(parameter.span), parameter.name);
            let binding = *self.resolved_bindings.declaration_sites.get(&site)?;
            if bindings.insert(binding, slot).is_some() { return None; }
        }
        Some(bindings)
    }

    fn source_argument_bindings(
        &self,
        arena: &crate::syntax::arena::ArenaProgram,
        source: EffectDeclarationId,
        requested: &BTreeSet<crate::source::Span>,
    ) -> BTreeMap<crate::source::Span, Option<super::BindingId>> {
        if requested.is_empty() { return BTreeMap::new(); }
        let resolved_bindings = std::sync::Arc::clone(&self.resolved_bindings);
        let mut cache = self.stream_argument_binding_cache.borrow_mut();
        cache
            .retain(|_, (bindings, _)| std::sync::Arc::ptr_eq(bindings, &resolved_bindings));
        if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(source.body.source_id) {
            let mut bindings = BTreeMap::new();
            for expression in arena.arena.source_rows().expr_ids(source.body.source_id) {
                match &arena.arena.expr_kind(expression) {
                    crate::syntax::arena::ArenaExprKind::Ident(_) => {
                        let span = arena.arena.expr_span(expression);
                        let Some(binding) = resolved_bindings.expressions.get(&expression).copied() else { continue; };
                        bindings.entry(span).and_modify(|previous| *previous = None).or_insert(Some(binding));
                    }
                    crate::syntax::arena::ArenaExprKind::Call { args, .. } => {
                        for argument in arena.arena.call_args(*args) {
                            let crate::syntax::arena::ArenaCallArgKind::Splice { value, span } = &argument.kind else { continue; };
                            if !matches!(&arena.arena.expr_kind(*value), crate::syntax::arena::ArenaExprKind::Ident(_)) { continue; }
                            let Some(binding) = resolved_bindings.expressions.get(value).copied() else { continue; };
                            bindings.entry(arena.arena.span(*span)).and_modify(|previous| *previous = None).or_insert(Some(binding));
                        }
                    }
                    _ => {}
                }
            }
            entry.insert((resolved_bindings, std::sync::Arc::new(bindings)));
        }
        let Some((_, source_bindings)) = cache.get(&source.body.source_id) else { return BTreeMap::new(); };
        requested.iter().map(|span| (*span, source_bindings.get(span).copied().flatten())).collect()
    }

    fn source_argument_origins(
        &self,
        source: EffectDeclarationId,
        span: crate::source::Span,
        actuals: &BTreeMap<usize, StreamOrigins>,
        formal_bindings: Option<&BTreeMap<super::BindingId, usize>>,
        expression_bindings: &BTreeMap<crate::source::Span, Option<super::BindingId>>,
    ) -> Option<StreamOrigins> {
        if span.source_id != source.body.source_id || source.body.start() > span.start() || span.end() > source.body.end() {
            return None;
        }
        if let Some(origin) = self.stream_expr_origins.get(&span) {
            self.stream_origin_inputs.transfers.decide(origin);
            if origin.0.is_empty() || origin.0.iter().any(|(_, origin)| !matches!(origin,
                StreamOrigin::Formal { owner, parameter, .. } | StreamOrigin::OpaqueFormal { owner, parameter, .. }
                    if *owner == source && actuals.contains_key(parameter)
            )) { return None; }
            return origin.substitute(actuals, &self.stream_origin_inputs.transfers).ok();
        }
        let formal_bindings = formal_bindings?;
        let binding = expression_bindings.get(&span).copied().flatten()?;
        let slot = formal_bindings.get(&binding)?;
        actuals.get(slot).cloned()
    }

    fn selected_stream_application_origins(
        &self,
        arena: &ArenaProgram,
        source: EffectDeclarationId,
        returned: &StreamOrigins,
        callable: &crate::sema::schemes::CallableScheme,
        instance: &crate::sema::constraints::InstantiatedScheme,
        actuals: &BTreeMap<usize, StreamOrigins>,
    ) -> Result<BTreeMap<crate::sema::constraints::CallableApplicationReference, StreamOrigins>, StreamOriginBoundaryError> {
        let requirements = &callable.requirements().applications;
        if instance.applications.len() != requirements.len() { return Err(StreamOriginBoundaryError::Boundary); }
        let formal_slots = Self::stream_formal_slots(callable);
        let mut ordinals = BTreeSet::new();
        for (_, origin) in &returned.0 {
            match origin {
                StreamOrigin::OriginalApplication { reference, .. } => {
                    let pending = self.declaration_inference.pending(super::FunctionDeclarationId::new(source))
                        .ok_or(StreamOriginBoundaryError::Boundary)?;
                    let generalized = pending.generalized().ok_or(StreamOriginBoundaryError::Boundary)?;
                    let scope = pending.generalized_scope().ok_or(StreamOriginBoundaryError::Boundary)?;
                    let ordinal = self.type_constraints.generalized_application_ordinal(
                        *reference, source, generalized, scope,
                    ).map_err(|_| StreamOriginBoundaryError::Boundary)?.ok_or(StreamOriginBoundaryError::Boundary)?;
                    ordinals.insert(ordinal);
                }
                StreamOrigin::BinderApplication { owner, ordinal, .. } if *owner == source => {
                    ordinals.insert(*ordinal);
                }
                StreamOrigin::BinderApplication { .. } => return Err(StreamOriginBoundaryError::Boundary),
                _ => {}
            }
        }
        let requested_argument_spans = ordinals.iter()
            .filter_map(|ordinal| requirements.get(*ordinal as usize))
            .flat_map(|requirement| requirement.arguments().iter())
            .filter(|argument| !matches!(&argument.ty, crate::sema::schemes::SchemeType::Parameter(_)))
            .map(|argument| argument.span)
            .filter(|span| span.source_id == source.body.source_id && source.body.start() <= span.start() && span.end() <= source.body.end())
            .collect::<BTreeSet<_>>();
        let missing_argument_origins = requested_argument_spans.iter()
            .filter(|span| !self.stream_expr_origins.contains_key(*span))
            .copied()
            .collect::<BTreeSet<_>>();
        let source_formal_bindings = (!missing_argument_origins.is_empty())
            .then(|| self.source_formal_bindings(arena, source)).flatten();
        let source_argument_bindings = self.source_argument_bindings(arena, source, &missing_argument_origins);
        let mut selected = BTreeMap::new();
        for ordinal in ordinals {
            let requirement = requirements.get(ordinal as usize).and_then(crate::sema::callable_application::CallableApplication::invocation).ok_or(StreamOriginBoundaryError::Boundary)?;
            let id = *instance.applications.get(ordinal as usize).ok_or(StreamOriginBoundaryError::Boundary)?;
            let Some(layout) = self.type_constraints.settled_callable_application_binding(id)
                .map_err(|_| StreamOriginBoundaryError::Boundary)? else { continue; };
            let Some(callee_slot) = Self::direct_stream_formal_slot(&formal_slots, &requirement.callee) else { continue; };
            let Some(callee_origins) = actuals.get(&callee_slot) else { continue; };
            self.stream_origin_inputs.transfers.decide(callee_origins);
            let Some(targets) = callee_origins.selected_callable_targets() else { continue; };
            if layout.argument_slots.len() != requirement.arguments.len() { continue; }
            let mut expanded = StreamOrigins::default();
            let mut complete = true;
            for target in targets {
                let Some(callback_summary) = self.stream_target_summary(target) else { complete = false; break; };
                self.stream_origin_inputs.transfers.decide(&callback_summary.returned);
                if callback_summary.returned.has_application_dependency() || callback_summary.returned.has_pending() { complete = false; break; }
                let Some(target_definition) = self.stream_target_definitions.get(&target) else { complete = false; break; };
                let definition = arena.arena.function_def(target_definition.definition);
                let parameters = arena.arena.params(definition.params);
                if callback_summary.parameters.len() != parameters.len()
                    || layout.argument_slots.iter().any(|slot| *slot >= parameters.len())
                    || layout.omitted_slots.iter().any(|slot| {
                        *slot >= parameters.len()
                            || parameters[*slot].default.is_none()
                    })
                { complete = false; break; }
                let mut callback_actuals = BTreeMap::<usize, StreamOrigins>::new();
                for (argument, &slot) in requirement.arguments.iter().zip(&layout.argument_slots) {
                    let origin = if let Some(source_slot) = Self::direct_stream_formal_slot(&formal_slots, &argument.ty) {
                        actuals.get(&source_slot).cloned()
                    } else {
                        self.source_argument_origins(
                            source, argument.span, actuals, source_formal_bindings.as_ref(), &source_argument_bindings,
                        ).or_else(|| matches!(&argument.ty, crate::sema::schemes::SchemeType::Ground(ty) if !ty.may_hold_resource()).then(StreamOrigins::default))
                    };
                    let Some(mut origin) = origin else { complete = false; break; };
                    if parameters[slot].rest
                        && !matches!(argument.kind, crate::sema::arguments::StaticArgumentKind::Splice)
                    {
                        origin = origin.prefix(StreamProjection::Element)?;
                    }
                    callback_actuals.entry(slot).or_default().join(&origin);
                }
                if !complete { break; }
                for &slot in &layout.omitted_slots {
                    let Some(default) = callback_summary.defaults.get(&slot) else { complete = false; break; };
                    self.stream_origin_inputs.transfers.decide(default);
                    if callback_actuals.contains_key(&slot) || default.has_application_dependency() || default.has_pending() { complete = false; break; }
                    callback_actuals.insert(slot, default.clone());
                }
                if !complete { break; }
                let Ok(returned) = callback_summary.returned.substitute(&callback_actuals, &self.stream_origin_inputs.transfers) else { complete = false; break; };
                expanded.join(&returned);
            }
            if complete {
                let reference = self.type_constraints.callable_application_reference(id).map_err(|_| StreamOriginBoundaryError::Boundary)?;
                selected.insert(reference, expanded);
            }
        }
        Ok(selected)
    }

    pub(super) fn record_checked_stream_origin(&mut self, arena: &ArenaProgram, expression: ExprId, ty: &Type) {
        if self.argument_projection_types.contains_key(&expression) { return; }
        let span = arena.arena.expr_span(expression);
        if matches!(ty, Type::Invalid) && self.invocation_return_is_rejected(span) {
            self.stream_expr_origins.insert(span, StreamOrigins::opaque());
            return;
        }
        let resolved = if ty.contains_inference() {
            match self.type_constraints.resolve(ty) {
                Ok(ty) => Some(ty),
                Err(error) => {
                    let error = match error {
                        crate::sema::constraints::ConstraintResolutionError::TypeDepth => StreamOriginBoundaryError::TypeDepth,
                        crate::sema::constraints::ConstraintResolutionError::TypeSize => StreamOriginBoundaryError::TypeSize,
                        crate::sema::constraints::ConstraintResolutionError::ForeignVariable => StreamOriginBoundaryError::Boundary,
                    };
                    self.report_stream_origin_failure(span, error);
                    self.stream_expr_origins.insert(span, StreamOrigins::opaque());
                    return;
                }
            }
        } else { None };
        let ty = resolved.as_ref().unwrap_or(ty);
        let result = self.derive_checked_stream_origin(arena, expression, ty);
        let origin = match result {
            Ok(origin) => origin,
            Err(error) => { self.report_stream_origin_failure(span, error); StreamOrigins::opaque() }
        };
        if !self.collecting_effects && self.authoritative_effect_graph && origin.has_pending() && ty.may_hold_resource() {
            self.error(span, "selected declaration has no settled Stream return provenance", crate::diagnostic::DiagnosticCode::CheckLocalInference);
        }
        self.stream_expr_origins.insert(span, origin);
    }

    fn derive_checked_stream_origin(&mut self, arena: &ArenaProgram, expression: ExprId, ty: &Type) -> Result<StreamOrigins, StreamOriginBoundaryError> {
        let span = arena.arena.expr_span(expression);
        if !ty.may_hold_resource() || self.builtin_calls.get(&span) == Some(&super::CheckedBuiltinCall::Range) { return Ok(StreamOrigins::default()); }
        let application_scope = self.stream_origin_owner.map_or(crate::sema::constraints::CallableApplicationScope::Invocation, crate::sema::constraints::CallableApplicationScope::Declaration);
        if let Some(reference) = self.type_constraints.source_callable_application_reference(application_scope, span).map_err(|_| StreamOriginBoundaryError::Boundary)? {
            return Ok(StreamOrigins::application(reference));
        }
        if self.selected_function_value_references.contains(&span)
            && let Some(target) = self.selected_function_calls.get(&span).copied()
        {
            let id = self.stream_origin_id(arena, target);
            self.stream_target_definitions.insert(id, target);
            return Ok(StreamOrigins::callable(id));
        }
        let origin = match arena.arena.expr_kind(expression) {
            ArenaExprKind::Ident(_) | ArenaExprKind::Item => self.lookup_value_binding_for_expr(arena, expression).binding().map(|binding| binding.stream_origins.clone()),
            ArenaExprKind::List(elements) => {
                let mut origin = StreamOrigins::default();
                for element in arena.arena.list_elements(elements) {
                    let value = self.stream_expr_origin(arena, element.value);
                    origin.join(&if element.splice_span.is_some() { value } else { value.prefix(StreamProjection::Element)? });
                }
                Some(origin)
            }
            ArenaExprKind::Record(fields) => {
                let mut origin = StreamOrigins::default();
                for field in arena.arena.record_fields(fields) {
                    use crate::syntax::arena::ArenaRecordFieldKind as Field;
                    let value = match &field.kind {
                        Field::Spread { expr, .. } => self.stream_expr_origin(arena, *expr),
                        Field::Named { name, value, .. } => {
                            let step = if matches!(ty.unvalidated(), Type::Map(_, _)) { StreamProjection::Element } else { StreamProjection::Field(*name) };
                            self.stream_expr_origin(arena, *value).prefix(step)?
                        }
                        Field::Shorthand { name, span } => {
                            let value = self.lookup_value_binding_at(*name, arena.arena.span(*span)).binding().map(|binding| binding.stream_origins.clone()).unwrap_or_else(StreamOrigins::opaque);
                            let step = if matches!(ty.unvalidated(), Type::Map(_, _)) { StreamProjection::Element } else { StreamProjection::Field(*name) };
                            value.prefix(step)?
                        }
                        Field::Computed { value, .. } => self.stream_expr_origin(arena, *value).prefix(StreamProjection::Element)?,
                        Field::Path { path, value, .. } => {
                            let mut value = self.stream_expr_origin(arena, *value);
                            for name in arena.arena.names(*path).collect::<Vec<_>>().into_iter().rev() { value = value.prefix(StreamProjection::Field(name))?; }
                            value
                        }
                    };
                    origin.join(&value);
                }
                Some(origin)
            }
            ArenaExprKind::Try(value) => Some(self.stream_expr_origin(arena, value).project(&[StreamProjection::Success])?),
            ArenaExprKind::Require { value, .. } | ArenaExprKind::Convert { value, .. } => Some(self.stream_expr_origin(arena, value)),
            ArenaExprKind::Field { base, name } | ArenaExprKind::NullSafeField { base, name } => Some(self.stream_expr_origin(arena, base).project(&[StreamProjection::Field(name)])?),
            ArenaExprKind::Index { base, .. } => Some(self.stream_expr_origin(arena, base).project(&[StreamProjection::Element])?),
            ArenaExprKind::ValueBlock(block) | ArenaExprKind::ErrorContext { block, .. } => Some(self.stream_block_origin(arena, block)),
            ArenaExprKind::Capture(block) => Some(self.stream_block_origin(arena, block).prefix(StreamProjection::Success)?),
            ArenaExprKind::If { branches, else_value } => {
                let mut origin = self.stream_expr_origin(arena, else_value);
                for branch in arena.arena.if_expr_branches(branches) { origin.join(&self.stream_expr_origin(arena, branch.value)); }
                Some(origin)
            }
            ArenaExprKind::Match { arms, .. } => {
                let mut origin = StreamOrigins::default();
                for arm in arena.arena.match_expr_arms(arms) { origin.join(&self.stream_expr_origin(arena, arm.value)); }
                Some(origin)
            }
            ArenaExprKind::Call { callee, args } => {
                if self.result_constructors.get(&span) == Some(&CheckedResultConstructor::Ok) {
                    let argument = arena.arena.call_args(args).first().and_then(|argument| match argument.kind {
                        ArenaCallArgKind::Positional(value) | ArenaCallArgKind::Named { value, .. } => Some(value),
                        _ => None,
                    });
                    Some(argument.map(|value| self.stream_expr_origin(arena, value)).unwrap_or_default().prefix(StreamProjection::Success)?)
                } else if self.result_constructors.get(&span) == Some(&CheckedResultConstructor::Err) {
                    Some(StreamOrigins::default())
                } else {
                    let callee_origin = self.stream_expr_origin(arena, callee);
                    if !self.selected_function_calls.contains_key(&span) && callee_origin.has_root_transfer() { self.stream_origin_inputs.transfers.reject_closure(); }
                    let mut targets = callee_origin.targets().collect::<BTreeSet<_>>();
                    if let Some(target) = self.selected_function_calls.get(&span).copied() {
                        let id = self.stream_origin_id(arena, target);
                        self.stream_target_definitions.insert(id, target);
                        targets.clear();
                        targets.insert(id);
                    }
                    if targets.is_empty() { None } else {
                        let mut origin = if !self.selected_function_calls.contains_key(&span) && callee_origin.has_unknown_callable() { Self::opaque_stream_value(ty)? } else { StreamOrigins::default() };
                        for target in targets {
                            let same_namespace = target.namespace == self.current_namespace;
                            let current_summary = same_namespace
                                .then(|| self.declaration_inference.pending(super::FunctionDeclarationId::new(target)))
                                .flatten()
                                .and_then(super::PendingFunctionSig::generalized)
                                .and_then(|_| self.stream_origin_outputs.declarations.get(&target)).map(|summary| &**summary);
                            if current_summary.is_none() && same_namespace {
                                self.provisional_stream_origins_read.set(true);
                                self.provisional_stream_declarations_read.set(true);
                            }
                            let call_instance = self.pending_call_instantiations.get(&crate::sema::schemes::InstantiationSite::call(span)).and_then(|evidence| evidence.invocation());
                            let transferred = current_summary.is_none() && self.stream_origin_inputs.tracks_declaration(target);
                            let explicit = transferred.then(|| self.stream_call_explicit_actuals(arena, args, span, target));
                            if transferred {
                                let transfers = &self.stream_origin_inputs.transfers;
                                let mismatched_applications = call_instance.is_some_and(|(callable, instance)| instance.applications.len() != callable.requirements().applications.len());
                                let transfer = transfers.record(OriginTransfer::Call { target, actuals: explicit.clone().and_then(Result::ok), mismatched_applications });
                                origin.1.insert(ProjectionPath::default(), TransferUse::whole(transfer));
                            }
                            if let Some(summary) = current_summary.or_else(|| self.stream_origin_inputs.declaration(&target)) {
                                if transferred && summary.returned.has_application_dependency() { self.stream_origin_inputs.transfers.reject_closure(); }
                                let arguments = match explicit {
                                    Some(explicit) => {
                                        let mut arguments = explicit?;
                                        for (&position, origin) in &summary.defaults { arguments.entry(position).or_insert_with(|| origin.clone()); }
                                        arguments
                                    }
                                    None => self.stream_call_actuals(arena, args, span, target, summary)?,
                                };
                                let instances = call_instance.map(|(_, instance)| instance.applications.as_slice());
                                let pending = self.declaration_inference.pending(super::FunctionDeclarationId::new(target));
                                let deferred_call = self.provisional_function_calls.get(&span).filter(|(owner, callee)| Some(*owner) == self.stream_origin_owner && callee.effect_declaration() == target).map(|(owner, _)| (*owner, span));
                                let returned = summary.returned.specialize_applications(target, instances, &self.type_constraints, pending, deferred_call)?;
                                let returned = returned.substitute(&arguments, &self.stream_origin_inputs.transfers)?;
                                if let Some((callable, instance)) = call_instance {
                                    let selected = self.selected_stream_application_origins(arena, target, &summary.returned, callable, instance, &arguments)?;
                                    origin.join(&returned.expand_selected_applications(&selected)?);
                                } else {
                                    origin.join(&returned);
                                }
                            } else { origin.join(&StreamOrigins::pending(target)); }
                        }
                        Some(origin)
                    }
                }
            }
            ArenaExprKind::Null | ArenaExprKind::Bool(..) | ArenaExprKind::Int(..) | ArenaExprKind::Float(..) | ArenaExprKind::Duration(..) | ArenaExprKind::Str(..) | ArenaExprKind::PathStr(..) | ArenaExprKind::GlobStr(..) | ArenaExprKind::FmtString(..) | ArenaExprKind::PathFmtString(..) | ArenaExprKind::Bytes(..) | ArenaExprKind::Regex(..) | ArenaExprKind::ListComp { .. } | ArenaExprKind::MapComp { .. } | ArenaExprKind::PatternTest { .. } | ArenaExprKind::PatternCondition { .. } | ArenaExprKind::Unary { .. } | ArenaExprKind::Binary { .. } | ArenaExprKind::ValuePipelineCall { .. } | ArenaExprKind::Slice { .. } | ArenaExprKind::EnvString(..) | ArenaExprKind::EnvPathList | ArenaExprKind::Pipeline { .. } | ArenaExprKind::StructuredPipeline { .. } | ArenaExprKind::Run(..) | ArenaExprKind::Spawn(..) | ArenaExprKind::Wait(..) | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Collect { .. } | ArenaExprKind::Loop { .. } | ArenaExprKind::Retry { .. } | ArenaExprKind::ContextScope { .. } | ArenaExprKind::TempDirScope { .. } | ArenaExprKind::ResourceScope { .. } => None,
        };
        let mut origin = match origin {
            Some(_) if Self::opaque_stream_value_overflows(ty) => return Err(StreamOriginBoundaryError::TypeDepth),
            Some(origin) => origin,
            None => Self::opaque_stream_value(ty)?,
        };
        if matches!(ty.unvalidated(), Type::Stream(_)) && self.latent_stream_error_spans.contains(&span) { origin.join(&StreamOrigins::error()); }
        Ok(origin)
    }

    pub(super) fn record_checked_stream_tail(&mut self, arena: &ArenaProgram, statement: StmtId, ty: &Type) {
        let statement = arena.arena.core_stmt_id(statement);
        let node = arena.arena.stmt(statement);
        let mut origin = StreamOrigins::default();
        let mut result = ty.is_result();
        match node.kind {
            ArenaStmtKind::Expr(expression) => { origin = self.stream_expr_origin(arena, expression); }
            ArenaStmtKind::TailBareIdent(name) => {
                if let Some(binding) = self.lookup_value_binding_at(name, node.span).binding() {
                    origin = binding.stream_origins.clone();
                    result = binding.ty.is_result();
                } else { origin = StreamOrigins::opaque(); }
            }
            ArenaStmtKind::If { branches, else_block } => {
                for branch in arena.arena.if_branches(branches) { origin.join(&self.stream_block_origin(arena, branch.block)); }
                if let Some(block) = else_block { origin.join(&self.stream_block_origin(arena, block)); }
            }
            ArenaStmtKind::Match { arms, .. } => {
                for arm in arena.arena.match_arms(arms) { origin.join(&self.stream_block_origin(arena, arm.block)); }
            }
            _ => {}
        }
        if self.selected_function_value_references.contains(&node.span)
            && let Some(target) = self.selected_function_calls.get(&node.span).copied()
        {
            let target_id = self.stream_origin_id(arena, target);
            self.stream_target_definitions.insert(target_id, target);
            origin = StreamOrigins::callable(target_id);
        }
        self.stream_stmt_origins.insert(node.span, origin);
        if result { self.stream_stmt_results.insert(node.span); }
        else { self.stream_stmt_results.remove(&node.span); }
    }

    pub(super) fn stream_mutable_state(&self) -> BTreeMap<super::BindingId, StreamOrigins> {
        let mut state = BTreeMap::new();
        for scope in self.scopes.iter().rev() {
            for binding in scope.values().filter(|binding| binding.mutable && binding.ty.may_hold_resource()) {
                if let Some(identity) = binding.id { state.entry(identity).or_insert_with(|| binding.stream_origins.clone()); }
            }
        }
        state
    }

    pub(super) fn restore_stream_mutable_state(&mut self, state: &BTreeMap<super::BindingId, StreamOrigins>) {
        if state.is_empty() { return; }
        for scope in &mut self.scopes {
            if !scope.values().any(|binding| binding.id.is_some_and(|identity| state.contains_key(&identity))) {
                continue;
            }
            for binding in scope.values_mut() {
                if let Some(origin) = binding.id.and_then(|identity| state.get(&identity)) { binding.stream_origins = origin.clone(); }
            }
        }
    }

    pub(super) fn join_stream_mutable_states(&mut self, states: &[BTreeMap<super::BindingId, StreamOrigins>]) {
        let mut joined = BTreeMap::<_, StreamOrigins>::new();
        for state in states { for (&identity, origin) in state { joined.entry(identity).or_default().join(origin); } }
        for origin in joined.values_mut() { origin.compact_transfers(&self.stream_origin_inputs.transfers); }
        self.restore_stream_mutable_state(&joined);
    }

    pub(super) fn enter_stream_loop(&mut self, arena: &ArenaProgram, block: BlockId, kind: StreamLoopKind) {
        let identity = StreamLoopId { owner: self.stream_origin_owner, namespace: self.current_namespace, block, body: arena.arena.span(arena.arena.block(block).span) };
        let mut header = self.stream_mutable_state();
        let enclosing_flow = self.boundary.stream_flow;
        let body_flow = if enclosing_flow == StreamFlow::Live && self.stream_loop_body_may_enter(arena, kind) { StreamFlow::Live } else { StreamFlow::Dead };
        let mut types = BTreeMap::new();
        for scope in self.scopes.iter().rev() {
            for binding in scope.values() {
                if let Some(identity) = binding.id.filter(|identity| header.contains_key(identity)) {
                    types.entry(identity).or_insert_with(|| binding.unrefined_ty.as_ref().unwrap_or(&binding.ty).clone());
                }
            }
        }
        if body_flow == StreamFlow::Live && let Some(previous) = self.stream_origin_inputs.loop_header(&identity) {
            for (&binding, origin) in previous {
                if let Some(current) = header.get_mut(&binding) && current.join(origin) { self.provisional_stream_origins_read.set(true); }
            }
        }
        for (&binding, origin) in &mut header {
            match self.projection_domain(&types[&binding]).and_then(|domain| origin.validate_storage(&domain, &self.stream_origin_inputs.transfers)) {
                Ok(checked) => *origin = checked,
                Err(error) => { self.report_stream_origin_failure(identity.body, error); *origin = StreamOrigins::opaque(); }
            }
        }
        if body_flow == StreamFlow::Live && self.stream_origin_inputs.transfers.recording {
            for (&binding, origin) in &mut header {
                let transfer = self.stream_origin_inputs.transfers.record(OriginTransfer::LoopHeader { identity: identity.clone(), binding });
                origin.1.insert(ProjectionPath::default(), TransferUse::whole(transfer));
            }
        }
        self.restore_stream_mutable_state(&header);
        self.boundary.stream_loops.push(StreamLoopFrame { identity, kind, enclosing_flow, body_flow, types, header, breaks: BTreeMap::new() });
        self.boundary.stream_flow = body_flow;
    }

    pub(super) fn record_stream_loop_control(&mut self, transfer: StreamLoopTransfer) {
        if self.boundary.stream_flow == StreamFlow::Dead { return; }
        let state = self.stream_mutable_state();
        let Some(frame) = self.boundary.stream_loops.last_mut() else { return };
        let destination = if matches!(transfer, StreamLoopTransfer::Break) { &mut frame.breaks } else { &mut frame.header };
        for (identity, origin) in state {
            if frame.types.contains_key(&identity) {
                let changed = destination.entry(identity).or_default().join(&origin);
                if changed && matches!(transfer, StreamLoopTransfer::Backedge) {
                    self.provisional_stream_origins_read.set(true);
                    self.stream_loop_header_widened.set(true);
                }
            }
        }
    }

    pub(super) fn record_stream_while_condition(&mut self, arena: &ArenaProgram, condition: ExprId) {
        if !self.stream_expr_may_complete(arena, condition) { self.boundary.stream_flow = StreamFlow::Dead; return; }
        let state = self.stream_mutable_state();
        let false_edge = self.stream_condition_may_be_false(arena, condition);
        let Some(frame) = self.boundary.stream_loops.last_mut() else { return };
        if frame.enclosing_flow == StreamFlow::Live && false_edge {
            for (identity, origin) in state {
                if frame.types.contains_key(&identity) { frame.breaks.entry(identity).or_default().join(&origin); }
            }
        }
    }

    pub(super) fn leave_stream_loop(&mut self, arena: &ArenaProgram, block: BlockId) {
        if self.boundary.stream_loops.last().is_some_and(|frame| frame.body_flow == StreamFlow::Live) && self.stream_block_may_complete(arena, block) {
            self.record_stream_loop_control(StreamLoopTransfer::Backedge);
        }
        let Some(mut frame) = self.boundary.stream_loops.pop() else { return };
        for (&binding, origin) in &mut frame.header {
            match self.projection_domain(&frame.types[&binding]).and_then(|domain| origin.validate_storage(&domain, &self.stream_origin_inputs.transfers)) {
                Ok(checked) => *origin = checked,
                Err(error) => { self.report_stream_origin_failure(frame.identity.body, error); *origin = StreamOrigins::opaque(); }
            }
        }
        self.stream_origin_outputs.loops.insert(frame.identity, frame.header.clone());
        let mut exits = vec![frame.breaks];
        if !matches!(frame.kind, StreamLoopKind::Loop) { exits.push(frame.header); }
        self.join_stream_mutable_states(&exits);
        self.boundary.stream_flow = frame.enclosing_flow;
    }

    pub(super) fn assign_stream_origin(&mut self, arena: &ArenaProgram, target: crate::syntax::arena::AssignTargetId, selected: &super::Binding, value: ArenaExprOrRun, span: Span) {
        use crate::syntax::arena::ArenaAssignTargetKind as Target;
        let mut current = target;
        let mut path = Vec::new();
        let name = loop {
            if path.len() > crate::sema::constraints::MAX_TYPE_DEPTH { self.report_stream_origin_failure(span, StreamOriginBoundaryError::TypeDepth); return; }
            match arena.arena.assign_target(current).kind {
                Target::Name(name) => break name,
                Target::Field { base, name } => { path.push(StreamProjection::Field(name)); current = base; }
                Target::Index { base, .. } => { path.push(StreamProjection::Element); current = base; }
                Target::Env(_) => return,
            }
        };
        path.reverse();
        let value = match value { ArenaExprOrRun::Expr(value) => self.stream_expr_origin(arena, value), ArenaExprOrRun::Run(_) => StreamOrigins::default() };
        let root = selected.unrefined_ty.as_ref().unwrap_or(&selected.ty);
        let origin = match selected.stream_origins.replace_projection(root, &path, &value) {
            Ok(origin) => origin,
            Err(error) => { self.report_stream_origin_failure(span, error); return; }
        };
        if let Some(scope) = self.binding_scope(name, selected)
            && let Some(binding) = self.scopes[scope].get_mut(&name)
        { binding.stream_origins = origin; }
    }

    pub(super) fn record_stream_yield_origin(&mut self, origin: StreamOrigins, span: Span) {
        let Some(owner) = self.stream_origin_owner else { return };
        match origin.prefix(StreamProjection::Element) {
            Ok(origin) => { std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default()).returned.join(&origin); }
            Err(error) => self.report_stream_origin_failure(span, error),
        }
    }

    pub(super) fn record_stream_delegated_origin(&mut self, arena: &ArenaProgram, expression: ExprId) {
        let Some(owner) = self.stream_origin_owner else { return };
        let origin = self.stream_expr_origin(arena, expression);
        std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default()).returned.join(&origin);
    }

    pub(super) fn record_stream_return(&mut self, arena: &ArenaProgram, value: Option<ArenaExprOrRun>, actual: &Type, expected: &Type, span: Span) {
        let origin = match value { Some(ArenaExprOrRun::Expr(value)) => self.stream_expr_origin(arena, value), _ => StreamOrigins::default() };
        self.record_stream_return_origin(origin, actual, expected, span);
    }

    pub(super) fn record_stream_return_origin(&mut self, mut origin: StreamOrigins, actual: &Type, expected: &Type, span: Span) {
        let Some(owner) = self.stream_origin_owner else { return };
        let expected = self.boundary.proc_completion.as_ref()
            .filter(|completion| completion.owner == owner)
            .map_or(expected, |completion| &completion.return_ty);
        if expected.is_result() && !actual.is_result() {
            match origin.prefix(StreamProjection::Success) { Ok(value) => origin = value, Err(error) => { self.report_stream_origin_failure(span, error); return; } }
        }
        std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default()).returned.join(&origin);
    }

    pub(super) fn finish_stream_return_summary(&mut self, arena: &ArenaProgram, definition: &crate::syntax::arena::ArenaFunctionDef, expected: &Type) {
        let owner = self.effect_declaration_id(arena, definition.body);
        let mut origin = self.stream_block_origin(arena, definition.body);
        if !definition.return_ty_defaulted && !type_may_carry_stream_origin(expected) { origin = StreamOrigins::default(); }
        let tail = arena.arena.stmt_ids(arena.arena.block(definition.body).statements).last().map(|statement| arena.arena.stmt_span(arena.arena.core_stmt_id(statement)));
        if expected.is_result() && tail.is_some_and(|span| !self.stream_stmt_results.contains(&span)) {
            match origin.prefix(StreamProjection::Success) { Ok(value) => origin = value, Err(error) => { self.report_stream_origin_failure(owner.body, error); return; } }
        }
        std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default()).returned.join(&origin);
        self.finish_recorded_stream_return_summary(arena, definition, expected);
    }

    pub(super) fn finish_stream_producer_summary(&mut self, arena: &ArenaProgram, definition: &crate::syntax::arena::ArenaFunctionDef, expected: &Type) {
        self.finish_recorded_stream_return_summary(arena, definition, expected);
    }

    fn projection_domain(&mut self, ty: &Type) -> Result<ProjectionDomain, StreamOriginBoundaryError> {
        let Type::Record(fields) = ty else { return ProjectionDomain::from_type(ty) };
        let memo = &mut self.stream_origin_inputs.record_domains;
        if let Some(index) = memo.iter().position(|(known, _)| crate::sema::types::Composite::ptr_eq(known, fields))
            && let Some(entry) = memo.remove(index)
        {
            let domain = entry.1.clone();
            memo.push_back(entry);
            return Ok(domain);
        }
        let domain = ProjectionDomain::from_type(ty)?;
        if memo.len() == RECORD_DOMAIN_CAPACITY { memo.pop_front(); }
        memo.push_back((fields.clone(), domain.clone()));
        Ok(domain)
    }

    fn parameter_projection_domains(&mut self, arena: &ArenaProgram, definition: &crate::syntax::arena::ArenaFunctionDef) -> Result<Vec<ProjectionDomain>, StreamOriginBoundaryError> {
        let mut domains = Vec::new();
        for param in arena.arena.params(definition.params) {
            let span = arena.arena.span(param.span);
            let ty = self.parameter_types.get(&span).cloned().unwrap_or(Type::Unknown);
            let ty = self.type_constraints.resolve(&ty).unwrap_or(Type::Unknown);
            domains.push(self.projection_domain(&ty)?);
        }
        Ok(domains)
    }

    pub(super) fn finish_recorded_stream_return_summary(&mut self, arena: &ArenaProgram, definition: &crate::syntax::arena::ArenaFunctionDef, expected: &Type) {
        let owner = self.effect_declaration_id(arena, definition.body);
        let shape = self.projection_domain(expected);
        let parameters = self.parameter_projection_domains(arena, definition);
        let (output, parameters) = match (shape, parameters) {
            (Ok(output), Ok(parameters)) => (output, parameters),
            (Err(error), _) | (_, Err(error)) => { self.report_stream_origin_failure(owner.body, error); return; }
        };
        let summary = std::sync::Arc::make_mut(self.stream_origin_outputs.declarations.entry(owner).or_default());
        summary.output = output;
        summary.parameters = parameters;
        match summary.returned.validate(owner, &summary.output, &summary.parameters, &self.stream_origin_inputs.transfers) {
            Ok(origins) => summary.returned = origins,
            Err(error) => self.report_stream_origin_failure(owner.body, error),
        }
    }
}

fn type_may_carry_stream_origin(ty: &Type) -> bool {
    match ty {
        Type::Null | Type::Bool | Type::Int | Type::UInt | Type::Float | Type::Duration | Type::Str | Type::Bytes
        | Type::Digest | Type::FsTree | Type::Regex | Type::Path | Type::Status | Type::EnvPathList | Type::Error | Type::ErrorFamily(_)
        | Type::ErrorVariant { .. } | Type::ErrorFacet(_) | Type::ProcessError | Type::Command | Type::ProcessHandle
        | Type::NetJob | Type::FsRoot | Type::FsFile | Type::SharedMap | Type::FsLock | Type::SshSession | Type::SqliteDb | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection | Type::Unit => false,
        Type::List(item) | Type::Set(item) | Type::Optional(item) => type_may_carry_stream_origin(item),
        Type::Map(_, item) => type_may_carry_stream_origin(item),
        Type::Result(ok, error) => type_may_carry_stream_origin(ok) || type_may_carry_stream_origin(error),
        Type::Record(fields) => fields.values().any(type_may_carry_stream_origin),
        Type::Union(members) => members.iter().any(type_may_carry_stream_origin),
        Type::Validated(validated) => type_may_carry_stream_origin(validated.base()),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::{StreamOrigins, StreamProjection};
    use std::collections::BTreeMap;

    #[test]
    fn resolved_origin_domains_preserve_resource_dependencies_and_resolution_errors() {
        use super::super::{CheckBundleView, CheckOptions, Checker, ResolvedBindings};
        use crate::sema::types::Type;
        use crate::source::SourceId;
        use crate::syntax::parser::Parser;
        use std::sync::Arc;

        for (source, dependency) in [
            ("pure identity(value) { value }\npure choose() -> Int { identity(7) }\n", false),
            ("stream values() [] -> Stream[Int] { yield 7 }\nlet items = values()\nlet _ = items.collect()\n", false),
            ("type Row = {items: Stream[Int]}\npure identity(value) { value }\npure choose(input: Row) -> Row { identity(input) }\n", false),
            ("pure identity(value) { value }\npure forward(value) { identity(value) }\n", false),
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
            parsed.arena.symbol_owner().with_current(|| {
                let program = &parsed.arena;
                let view = CheckBundleView::for_root(program, program.statements, None, Some(SourceId::new(0)));
                let statements = program.statement_ids().collect::<Vec<_>>();
                let mut checker = Checker::new(CheckOptions::for_execution());
                checker.resolved_bindings = Arc::new(ResolvedBindings::collect(program));
                checker.effect_graph = super::super::infer_effects::EffectGraph::declarations_for_root(&view);
                checker.authoritative_effect_graph = true;
                checker.collecting_effects = true;
                checker.record_effects = true;
                checker.defer_effect_diagnostics = true;
                checker.collect_definitions_arena(program, Arc::new(program.clone()), source, statements.iter().copied());
                checker.infer_default_parameter_types(program, source, &statements);
                checker.infer_local_pure_returns(&view, source, &statements);
                for statement in statements { checker.check_stmt_arena(program, source, statement); }
                assert!(checker.diagnostics.is_empty(), "{source}: {:?}", checker.diagnostics);
                if source.starts_with("stream values()") {
                    let definition = program.statement_ids().find_map(|statement| match program.arena.stmt_kind(statement) {
                        crate::syntax::arena::ArenaStmtKind::StreamDef(definition) => Some(program.arena.function_def(definition)),
                        _ => None,
                    }).expect("the checked stream declaration exists");
                    let owner = checker.effect_declaration_id(program, definition.body);
                    let summary = checker.stream_origin_outputs.declarations.get(&owner).expect("the checked stream publishes its canonical summary");
                    assert!(summary.returned.0.is_empty());
                    assert!(summary.output.paths.contains(&super::ProjectionPath::default().append(&[StreamProjection::Element]).unwrap()));
                }
                if source.starts_with("type Row =") || source.starts_with("pure identity(value) { value }\npure forward") {
                    let name = if source.starts_with("type Row =") { "choose" } else { "forward" };
                    let definition = program.statement_ids().find_map(|statement| match program.arena.stmt_kind(statement) {
                        crate::syntax::arena::ArenaStmtKind::PureDef(definition) => {
                            let definition = program.arena.function_def(definition);
                            (definition.name.as_str().as_str() == name).then_some(definition)
                        }
                        _ => None,
                    }).expect("the checked generic forwarding declaration exists");
                    let owner = checker.effect_declaration_id(program, definition.body);
                    let summary = checker.stream_origin_outputs.declarations.get(&owner).expect("the checked forwarder publishes its canonical summary");
                    assert!(summary.returned.0.iter().any(|(_, origin)| matches!(origin,
                        super::StreamOrigin::Formal { owner: source, parameter: 0, .. }
                        | super::StreamOrigin::OpaqueFormal { owner: source, parameter: 0, .. }
                        if *source == owner
                    )), "{source}: {summary:?}");
                    if name == "choose" {
                        let items = crate::symbol::Name::intern("items");
                        assert!(summary.output.paths.contains(&super::ProjectionPath::default().append(&[StreamProjection::Field(items)]).unwrap()));
                    }
                }
                assert_eq!(checker.provisional_stream_origins_read.get(), dependency, "{source}");
            });
        }

        let parsed = Parser::parse_source_arena_only(SourceId::new(0), "7\n");
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.arena.symbol_owner().with_current(|| {
            let program = &parsed.arena;
            let view = CheckBundleView::for_root(program, program.statements, None, Some(SourceId::new(0)));
            let expression = view.expr_ids().into_iter().next().unwrap();
            let span = program.arena.expr_span(expression);
            let mut checker = Checker::new(CheckOptions::for_execution());
            let actual = checker.type_constraints.fresh(span);
            checker.type_constraints.constrain(&actual, &Type::Int, span).unwrap();
            checker.record_checked_stream_origin(program, expression, &actual);
            assert!(checker.diagnostics.is_empty(), "{:?}", checker.diagnostics);
            assert_eq!(checker.stream_expr_origins[&span], StreamOrigins::default());

            let mut foreign = crate::sema::constraints::TypeConstraints::default();
            let variable = foreign.fresh(span);
            let mut deep = variable.clone();
            for _ in 0..300 { deep = Type::List(Box::new(deep)); }
            for actual in [variable, deep] {
                let mut checker = Checker::new(CheckOptions::for_execution());
                checker.record_checked_stream_origin(program, expression, &actual);
                assert_eq!(checker.diagnostics.len(), 1);
                assert!(checker.diagnostics[0].labels.iter().any(|label| label.span == span));
                assert_eq!(checker.stream_expr_origins[&span], StreamOrigins::opaque());
            }
        });
    }

    #[test]
    fn named_spread_forwarding_preserves_stream_failure_provenance() {
        for local in [false, true] {
            for fallible in [false, true] {
                let forwarding = if local { "let arguments = {flag: true, items: items}; select(...arguments)" } else { "select(...{flag: true, items: items})" };
                let target = if fallible { "failing" } else { "safe" };
                let source = format!(
                    "error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\n\
                    stream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] {{ let _ = other; yield 7 }}\n\
                    stream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] {{ yield other? }}\n\
                    pure select(items: Stream[Int], flag: Bool) -> Stream[Int] {{ let _ = flag; items }}\n\
                    pure relay(items: Stream[Int]) -> Stream[Int] {{ {forwarding} }}\n\
                    proc captured(other: Result[Int, OtherFailure]) [error] -> Result[Int, CaptureFailure] {{ try {{ for item in relay({target}(other)) {{ let _ = item }}; 7 }} }}\n"
                );
                let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
                let checked = super::Checker::check_arena(&parsed.arena, &source);
                let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).collect::<Vec<_>>();
                if fallible {
                    assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                    assert_eq!(errors[0].code, Some(crate::diagnostic::DiagnosticCode::CheckTypeMismatch), "{source}\n{errors:?}");
                    assert!(errors[0].labels.iter().any(|label| label.message.as_deref() == Some("expected CaptureFailure, found Error")), "{source}\n{errors:?}");
                } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
            }
        }
    }

    #[test]
    fn transfer_free_origin_summaries_keep_shared_identity_when_stripped() {
        use std::sync::Arc;
        // Original path, including unconditional Arc::make_mut, is the value oracle.
        fn reference(summaries: &mut super::StreamOriginSummaries) {
            for summary in summaries.declarations.values_mut() {
                let summary = std::sync::Arc::make_mut(summary);
                summary.returned.without_transfers();
                for origin in summary.defaults.values_mut() { origin.without_transfers(); }
            }
            for header in summaries.loops.values_mut() {
                for origin in header.values_mut() { origin.without_transfers(); }
            }
        }

        crate::symbol::SymbolOwner::new().with_current(|| {
            let body = crate::source::Span::new(crate::source::SourceId::new(0), 0, 1);
            let owners = ["clean", "returned", "default", "both"].map(|name| super::EffectDeclarationId {
                namespace: Some(crate::symbol::Name::intern(name)), body,
            });
            let path = super::ProjectionPath::default();
            let domain = super::ProjectionDomain::from_type(&super::Type::Stream(Box::new(super::Type::Int))).unwrap();
            let transfers = super::StreamOriginTransfers::default();
            let transfer = transfers.record(super::OriginTransfer::Occupied(StreamOrigins::opaque()));
            let use_transfer = |origin: &mut StreamOrigins| {
                origin.1.insert(path.clone(), super::TransferUse::whole(transfer));
            };
            let mut initial = super::StreamOriginSummaries::new();
            for (index, owner) in owners.into_iter().enumerate() {
                // Checked known origins, including an error, must survive metadata stripping.
                let mut returned = if index == 3 { StreamOrigins::error() } else { StreamOrigins::formal(owner, 0, false) };
                let mut default = StreamOrigins::opaque();
                if index == 1 || index == 3 { use_transfer(&mut returned); }
                if index == 2 || index == 3 { use_transfer(&mut default); }
                initial.declarations.insert(owner, Arc::new(super::StreamReturnSummary {
                    returned,
                    defaults: BTreeMap::from([(0, default), (1, StreamOrigins::error())]),
                    output: domain.clone(), parameters: vec![domain.clone(), domain.clone()],
                }));
                let loop_id = super::StreamLoopId {
                    owner: Some(owner), namespace: owner.namespace,
                    block: crate::syntax::arena::BlockId::from_index(0), body,
                };
                let mut loop_origin = StreamOrigins::error();
                if index != 0 { use_transfer(&mut loop_origin); }
                initial.loops.insert(loop_id, BTreeMap::from([(super::super::BindingId::args(), loop_origin)]));
            }

            let recorded = initial.clone();
            let mut expected = initial.clone();
            reference(&mut expected);
            let mut actual = initial.clone();
            actual.without_transfers();
            assert_eq!(actual, expected, "published origins match original stripping");
            assert_eq!(recorded, initial, "the retained transfer snapshot is untouched");
            assert!(Arc::ptr_eq(&actual.declarations[&owners[0]], &recorded.declarations[&owners[0]]));
            for (index, owner) in owners.into_iter().enumerate().skip(1) {
                let kept = &recorded.declarations[&owner];
                assert!(!Arc::ptr_eq(&actual.declarations[&owner], kept));
                assert_eq!(!kept.returned.1.is_empty(), index == 1 || index == 3);
                assert_eq!(!kept.defaults[&0].1.is_empty(), index == 2 || index == 3);
                assert!(actual.declarations[&owner].returned.1.is_empty());
                assert!(actual.declarations[&owner].defaults.values().all(|origin| origin.1.is_empty()));
            }
            assert!(recorded.loops.values().flat_map(|header| header.values()).any(|origin| !origin.1.is_empty()));
            assert!(actual.loops.values().flat_map(|header| header.values()).all(|origin| origin.1.is_empty()));

            // A second discard of already stripped summaries keeps all the shared rows.
            let published = actual.clone();
            actual.without_transfers();
            reference(&mut expected);
            assert_eq!(actual, expected);
            for owner in owners {
                assert!(Arc::ptr_eq(&actual.declarations[&owner], &published.declarations[&owner]));
            }
        });
    }

    #[test]
    fn borrowed_module_origin_publication_matches_owned_last_wins() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let body = crate::source::Span::new(crate::source::SourceId::new(0), 0, 1);
            let owners = ["old", "shared", "new"].map(|name| super::EffectDeclarationId {
                namespace: Some(crate::symbol::Name::intern(name)), body,
            });
            let domain = super::ProjectionDomain::from_type(&super::Type::Stream(Box::new(super::Type::Int))).unwrap();
            let mut first = super::StreamOriginSummaries::new();
            let mut second = super::StreamOriginSummaries::new();
            for (summary, owners, opaque) in [
                (&mut first, [owners[0], owners[1]], false),
                (&mut second, [owners[1], owners[2]], true),
            ] {
                for owner in owners {
                    let returned = StreamOrigins::formal(owner, 0, opaque);
                    summary.declarations.insert(owner, std::sync::Arc::new(super::StreamReturnSummary {
                        returned, defaults: BTreeMap::new(), output: domain.clone(), parameters: vec![domain.clone()],
                    }));
                    let loop_id = super::StreamLoopId {
                        owner: Some(owner), namespace: owner.namespace, block: crate::syntax::arena::BlockId::from_index(0), body,
                    };
                    summary.loops.insert(loop_id, BTreeMap::from([(super::super::BindingId::args(),
                        if opaque { StreamOrigins::error() } else { StreamOrigins::default() })]));
                }
            }
            assert_ne!(first.declarations[&owners[1]], second.declarations[&owners[1]]);
            for initial in [super::StreamOriginSummaries::new(), first.clone()] {
                let mut expected = initial.clone();
                expected.extend(second.clone());
                let mut actual = initial;
                second.publish(&mut actual);
                assert_eq!(actual, expected);
                assert!(std::sync::Arc::ptr_eq(&actual.declarations[&owners[1]], &second.declarations[&owners[1]]));
                assert!(std::sync::Arc::ptr_eq(&actual.declarations[&owners[2]], &second.declarations[&owners[2]]));
                for (key, value) in &second.loops { assert_eq!(&actual.loops[key], value); }
            }
            assert_ne!(first.declarations[&owners[1]], second.declarations[&owners[1]]);
        });
    }

    #[test]
    fn rejected_declarations_remove_only_their_stream_facts() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let body = crate::source::Span::new(crate::source::SourceId::new(0), 0, 1);
            let owners = ["first", "second"].map(|name| super::EffectDeclarationId { namespace: Some(crate::symbol::Name::intern(name)), body });
            let domain = super::ProjectionDomain::from_type(&super::Type::Stream(Box::new(super::Type::Int))).unwrap();
            let mut summaries = super::StreamOriginSummaries::new();
            for owner in owners {
                let returned = StreamOrigins::formal(owner, 0, false);
                assert_eq!(returned.validate(owner, &domain, std::slice::from_ref(&domain), &super::StreamOriginTransfers::default()).unwrap(), returned);
                summaries.declarations.insert(owner, std::sync::Arc::new(super::StreamReturnSummary {
                    returned, defaults: BTreeMap::new(), output: domain.clone(), parameters: vec![domain.clone()],
                }));
            }
            for owner in [Some(owners[0]), Some(owners[1]), None] {
                summaries.loops.insert(super::StreamLoopId {
                    owner, namespace: None, block: crate::syntax::arena::BlockId::from_index(0), body,
                }, BTreeMap::from([(super::super::BindingId::args(), StreamOrigins::error())]));
            }
            let original = summaries.clone();
            summaries.reject_declarations(&Default::default());
            assert_eq!(summaries, original);
            summaries.reject_declarations(&[owners[0]].into_iter().collect());
            assert_eq!(summaries.declarations.len(), 1);
            assert_eq!(summaries.declarations[&owners[1]], original.declarations[&owners[1]]);
            assert_eq!(summaries.loops.len(), 2);
            for (identity, header) in &summaries.loops {
                assert_ne!(identity.owner, Some(owners[0]));
                assert_eq!(header, &original.loops[identity]);
            }
            let retained = summaries.clone();
            summaries.reject_declarations(&[owners[0]].into_iter().collect());
            assert_eq!(summaries, retained);
            summaries.reject_declarations(&[owners[1]].into_iter().collect());
            assert!(summaries.declarations.is_empty());
            assert_eq!(summaries.loops.len(), 1);
            let (identity, header) = summaries.loops.first_key_value().unwrap();
            assert_eq!(identity.owner, None);
            assert_eq!(header, &original.loops[identity]);
        });
    }

    #[test]
    fn missing_projected_actual_remains_unknown() {
        let dependency = StreamOrigins::formal(super::EffectDeclarationId { namespace: None, body: crate::source::Span::new(crate::source::SourceId::new(0), 0, 0) }, 0, false).project(&[StreamProjection::Success]).unwrap();
        assert!(dependency.substitute(&BTreeMap::new(), &super::StreamOriginTransfers::default()).unwrap().may_fail());
        assert!(StreamOrigins::opaque().project(&[StreamProjection::Success, StreamProjection::Element]).unwrap().may_fail());
    }

    #[test]
    fn projecting_an_any_formal_stabilizes_without_losing_pull_error() {
        let owner = super::EffectDeclarationId { namespace: None, body: crate::source::Span::new(crate::source::SourceId::new(0), 0, 0) };
        let formal = StreamOrigins::formal(owner, 0, true);
        let transfers = super::StreamOriginTransfers::default();
        let domain = super::ProjectionDomain::from_type(&crate::sema::types::Type::Any).unwrap();
        assert_eq!(formal.validate_storage(&domain, &transfers).unwrap(), formal);
        let path = [StreamProjection::Element];
        let projected = formal.project(&path).unwrap().validate_storage(&domain, &transfers).unwrap();
        assert_eq!(projected.project(&path).unwrap(), projected);
        let precise = StreamOrigins::formal(owner, 0, false).project(&path).unwrap();
        assert_eq!(precise.validate_storage(&domain, &transfers).unwrap(), precise);
        let clean = BTreeMap::from([(0, StreamOrigins::default())]);
        assert!(!projected.substitute(&clean, &transfers).unwrap().may_fail());
        let fallible = BTreeMap::from([(0, StreamOrigins::error().prefix(StreamProjection::Element).unwrap())]);
        assert!(projected.substitute(&fallible, &transfers).unwrap().may_fail());
    }

    #[test]
    fn callable_requirement_return_origins_distinguish_whole_results_from_data() {
        crate::symbol::SymbolOwner::new().with_current(|| {
        let owner = super::EffectDeclarationId { namespace: None, body: crate::source::Span::new(crate::source::SourceId::new(0), 0, 1) };
        let reference = crate::sema::constraints::CallableApplicationReference {
            scope: crate::sema::constraints::CallableApplicationScope::Declaration(owner), ordinal: 0,
        };
        let application = StreamOrigins::application(reference);
        assert_eq!(application.return_applications(), [Some(reference)].into_iter().collect());
        let field = crate::symbol::Name::intern("item");
        let wrapped = application.prefix(StreamProjection::Field(field)).unwrap();
        assert_eq!(wrapped.return_applications(), [None].into_iter().collect());
        assert_eq!(wrapped.project(&[StreamProjection::Field(field)]).unwrap(), application);
        for projection in [StreamProjection::Success, StreamProjection::Element, StreamProjection::Field(field)] {
            assert_eq!(application.project(&[projection]).unwrap().return_applications(), [None].into_iter().collect());
        }
        let mut mixed = application;
        mixed.join(&StreamOrigins::formal(owner, 0, false));
        assert_eq!(mixed.return_applications(), [None, Some(reference)].into_iter().collect());
        assert!(mixed.may_fail());
        });
    }

    #[test]
    fn proc_record_completions_keep_their_result_envelope() {
        for completion in [
            "{actual}",
            "return {actual}",
            "if flag { return {actual} }; {actual}",
            "return if flag { {actual} } else { {actual} }",
            "return match flag { true => {actual}; false => {actual} }",
        ] {
            let source = format!(
                "proc side(value: Int) [error] -> Int {{ assert value > 0; value }}\n\
                 proc relay(action, value) {{ action(value) }}\n\
                 proc number(flag: Bool) [error] {{ let actual = relay(side, 7); {completion} }}\n"
            );
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let checked = super::Checker::check_arena(&parsed.arena, &source);
            assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
            let declaration = checked.checked_declarations.functions.values()
                .find(|declaration| declaration.name.as_str().as_str() == "number").unwrap();
            let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
            let result = &checked.function_return_types[&declaration.body];
            let super::Type::Result(ok, _) = result else { panic!("the Proc retains its Result envelope: {result:?}") };
            let super::Type::Record(fields) = ok.as_ref() else { panic!("the success value retains its record: {result:?}") };
            let actual = crate::symbol::Name::intern("actual");
            assert_eq!(fields.get(&actual), Some(&super::Type::Result(Box::new(super::Type::Int), Box::new(super::Type::Error))));
            let summary = &checked.stream_origin_summaries.declarations[&owner];
            assert!(!summary.returned.0.is_empty(), "the returned call retains its source dependency");
            for (path, _) in &summary.returned.0 {
                assert!(path.0.starts_with(&[StreamProjection::Success, StreamProjection::Field(actual)]), "{source}\n{summary:?}");
            }
        }
    }

    #[test]
    fn inferred_proc_tail_branches_keep_one_result_origin_envelope() {
        for (annotation, completion) in [
            ("", "if flag { Ok(value) } else { Ok(value) }"),
            ("", "if flag { value } else { Ok(value) }"),
            ("", "match flag { true => Ok(value); false => Ok(value) }"),
            ("", "if flag { return Ok(value) }; value"),
            ("", "value"),
            (" -> Result[Stream[Int], Error]", "if flag { Ok(value) } else { Ok(value) }"),
            (" -> Result[Stream[Int], Error]", "return Ok(value)"),
        ] {
            let source = format!("proc relay(flag: Bool, value: Stream[Int]){annotation} {{ {completion} }}");
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let (work, checked) = crate::sema::inference_work::collect(|| super::Checker::check_arena(&parsed.arena, &source));
            assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
            assert_eq!(work.function_body_check_entries, 1, "{source}");
            assert_eq!(checked.function_body_check_entries, 1, "{source}");
            let declaration = checked.checked_declarations.functions.values().next().unwrap();
            assert_eq!(checked.function_return_types[&declaration.body], super::Type::Result(Box::new(super::Type::Stream(Box::new(super::Type::Int))), Box::new(super::Type::Error)), "{source}");
            let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
            let summary = &checked.stream_origin_summaries.declarations[&owner];
            assert!(!summary.returned.0.is_empty(), "{source}\n{summary:?}");
            for (path, origin) in &summary.returned.0 {
                assert_eq!(path.0, [StreamProjection::Success], "{source}\n{summary:?}");
                assert!(matches!(origin, super::StreamOrigin::Formal { owner: source, parameter: 1, projection, .. } if *source == owner && projection.0.is_empty()), "{source}\n{summary:?}");
            }
        }
    }

    #[test]
    fn same_signature_callback_selection_keeps_the_selected_stream_projection() {
        use crate::sema::check::Checker;
        use crate::source::SourceId;
        use crate::syntax::parser::Parser;

        let source = "type Pair = {left: Stream[Int], right: Stream[Int]}\n\
            type Callback = pure(value: Pair) -> Stream[Int]\n\
            pure left(value: Pair) -> Stream[Int] { value.left }\n\
            pure right(value: Pair) -> Stream[Int] { value.right }\n\
            let left_callback: Callback = left\n\
            let right_callback: Callback = right\n\
            pure select(first, second, value) { second(value) }\n\
            pure relay_left(value: Pair) -> Stream[Int] { select(right, left, value) }\n\
            pure relay_right(value: Pair) -> Stream[Int] { select(left, right, value) }\n\
            pure relay_union(value: Pair, choose: Bool) -> Stream[Int] { select(left, if choose { left_callback } else { right_callback }, value) }\n\
            ";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = Checker::check_arena_with_options(&parsed.arena, source, crate::sema::check::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        for (relay, parameter, field) in [
            ("relay_left", 0, "left"), ("relay_right", 0, "right"),
        ] {
            let declaration = checked.checked_declarations.functions.values()
                .find(|declaration| declaration.name.as_str().as_str() == relay)
                .expect("the forwarding declaration is checked");
            let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
            let field = crate::symbol::Name::intern(field);
            let summary = &checked.stream_origin_summaries.declarations[&owner];
            let expected = [(
                super::ProjectionPath::default(),
                super::StreamOrigin::Formal {
                    owner,
                    parameter,
                    projection: super::ProjectionPath(vec![StreamProjection::Field(field)]),
                    opaque_root: false,
                },
            )].into_iter().collect::<std::collections::BTreeSet<_>>();
            assert_eq!(summary.returned.0, expected, "{relay} selects only Pair.{field}");
        }

        let union = checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str().as_str() == "relay_union")
            .expect("the finite callback union is checked");
        let owner = super::EffectDeclarationId { namespace: None, body: union.body };
        let summary = &checked.stream_origin_summaries.declarations[&owner];
        let expected = ["left", "right"].into_iter().map(|field| (
            super::ProjectionPath::default(),
            super::StreamOrigin::Formal {
                owner,
                parameter: 0,
                projection: super::ProjectionPath(vec![StreamProjection::Field(crate::symbol::Name::intern(field))]),
                opaque_root: false,
            },
        )).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(summary.returned.0, expected, "a finite callback union keeps both exact projections");

        drop(_symbols);
        let mixed_source = "type Pair = {left: Stream[Int], right: Stream[Int]}\n\
            type Callback = pure(value: Pair) -> Stream[Int]\n\
            pure right(value: Pair) -> Stream[Int] { value.right }\n\
            let known: Callback = right\n\
            pure select(first, second, value) { second(value) }\n\
            pure relay(value: Pair, unknown: Callback, choose: Bool) -> Stream[Int] {\n\
                select(known, if choose { known } else { unknown }, value)\n\
            }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), mixed_source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = Checker::check_arena_with_options(&parsed.arena, mixed_source, crate::sema::check::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let declaration = checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str().as_str() == "relay")
            .expect("the mixed callback forwarder is checked");
        let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
        let summary = &checked.stream_origin_summaries.declarations[&owner];
        assert!(summary.returned.0.iter().any(|(_, origin)| matches!(origin,
            super::StreamOrigin::BinderApplication { owner: application_owner, .. } if *application_owner == owner
        )), "the unknown callback remains a forwarded application: {summary:?}");
        assert!(!summary.returned.0.iter().any(|(_, origin)| matches!(origin,
            super::StreamOrigin::Formal { owner: source, parameter: 0, projection, .. }
                if *source == owner && projection.0 == [StreamProjection::Field(crate::symbol::Name::intern("right"))]
        )), "the known branch cannot replace the mixed callback target: {summary:?}");
    }

    #[test]
    fn selected_callback_defaults_match_the_direct_default_origin() {
        use crate::sema::check::Checker;
        use crate::source::SourceId;
        use crate::syntax::parser::Parser;

        let source = "type Pair = {left: Stream[Int], right: Stream[Int]}\n\
            pure fresh_values() -> Stream[Int] { range(31, 32) }\n\
            pure defaulted(head: Pair, value: Stream[Int] = fresh_values()) -> Stream[Int] { value }\n\
            pure select(first, second, head: Pair) -> Stream[Int] { second(head) }\n\
            pure direct(head: Pair) -> Stream[Int] { defaulted(head) }\n\
            pure relay(head: Pair) -> Stream[Int] { select(defaulted, defaulted, head) }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = Checker::check_arena_with_options(&parsed.arena, source, crate::sema::check::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let defaulted_declaration = checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str().as_str() == "defaulted")
            .expect("the defaulted stream callable is checked");
        let defaulted_owner = super::EffectDeclarationId { namespace: None, body: defaulted_declaration.body };
        let summaries = ["defaulted", "direct", "relay"].into_iter().map(|name| {
            let declaration = checked.checked_declarations.functions.values()
                .find(|declaration| declaration.name.as_str().as_str() == name)
                .expect("the defaulted stream callable is checked");
            let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
            (name, &checked.stream_origin_summaries.declarations[&owner])
        }).collect::<BTreeMap<_, _>>();
        assert_eq!(summaries["defaulted"].defaults.get(&1), Some(&StreamOrigins::default()));
        assert_eq!(summaries["defaulted"].returned.0, [(
            super::ProjectionPath::default(),
            super::StreamOrigin::Formal { owner: defaulted_owner, parameter: 1, projection: super::ProjectionPath::default(), opaque_root: false },
        )].into_iter().collect());
        assert_eq!(summaries["direct"].returned, *summaries["defaulted"].defaults.get(&1).unwrap());
        assert_eq!(summaries["relay"].returned, summaries["direct"].returned);
    }

    #[test]
    fn explicitly_typed_callback_arguments_keep_their_formal_stream_projection() {
        use crate::sema::check::Checker;
        use crate::source::SourceId;
        use crate::syntax::parser::Parser;

        let source = "type Pair = {left: Stream[Int], right: Stream[Int]}\n\
            pure left(value: Pair) -> Stream[Int] { value.left }\n\
            pure right(value: Pair) -> Stream[Int] { value.right }\n\
            pure select(first, second, value: Pair) -> Stream[Int] { second(value) }\n\
            pure relay(value: Pair) -> Stream[Int] { select(left, right, value) }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = Checker::check_arena_with_options(&parsed.arena, source, crate::sema::check::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let declaration = checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str().as_str() == "relay")
            .expect("the typed-argument forwarder is checked");
        let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
        let expected = [(
            super::ProjectionPath::default(),
            super::StreamOrigin::Formal {
                owner,
                parameter: 0,
                projection: super::ProjectionPath(vec![StreamProjection::Field(crate::symbol::Name::intern("right"))]),
                opaque_root: false,
            },
        )].into_iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(checked.stream_origin_summaries.declarations[&owner].returned.0, expected);
    }

    #[test]
    fn selected_rest_callbacks_preserve_item_and_splice_projections() {
        use crate::sema::check::Checker;
        use crate::source::SourceId;
        use crate::syntax::parser::Parser;

        let source = r#"type Pair = {left: Stream[Int], right: Stream[Int]}
pure rest_left(head: Pair, ...rows: List[Pair]) -> Stream[Int] { rows[0].left }
pure rest_right(head: Pair, ...rows: List[Pair]) -> Stream[Int] { rows[0].right }
pure select_items(first, second, head: Pair, left_row: Pair, right_row: Pair) {
  second(head, left_row, right_row)
}
pure select_splice(first, second, head: Pair, rows: List[Pair]) {
  second(head, @rows)
}
pure relay_items_left(head: Pair, left_row: Pair, right_row: Pair) -> Stream[Int] {
  select_items(rest_right, rest_left, head, left_row, right_row)
}
pure relay_items_right(head: Pair, left_row: Pair, right_row: Pair) -> Stream[Int] {
  select_items(rest_left, rest_right, head, left_row, right_row)
}
pure relay_splice_left(head: Pair, rows: List[Pair]) -> Stream[Int] {
  select_splice(rest_right, rest_left, head, rows)
}
pure relay_splice_right(head: Pair, rows: List[Pair]) -> Stream[Int] {
  select_splice(rest_left, rest_right, head, rows)
}
"#;
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = Checker::check_arena_with_options(&parsed.arena, source, crate::sema::check::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        for (relay, parameters, field, list_projection) in [
            ("relay_items_left", vec![1, 2], "left", false),
            ("relay_items_right", vec![1, 2], "right", false),
            ("relay_splice_left", vec![1], "left", true),
            ("relay_splice_right", vec![1], "right", true),
        ] {
            let declaration = checked.checked_declarations.functions.values()
                .find(|declaration| declaration.name.as_str().as_str() == relay)
                .expect("the forwarding declaration is checked");
            let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
            let mut projection = Vec::new();
            if list_projection { projection.push(StreamProjection::Element); }
            projection.push(StreamProjection::Field(crate::symbol::Name::intern(field)));
            let expected = parameters.into_iter().map(|parameter| (
                super::ProjectionPath::default(),
                super::StreamOrigin::Formal {
                    owner,
                    parameter,
                    projection: super::ProjectionPath(projection.clone()),
                    opaque_root: false,
                },
            )).collect::<std::collections::BTreeSet<_>>();
            let summary = &checked.stream_origin_summaries.declarations[&owner];
            assert_eq!(summary.returned.0, expected, "{relay} preserves only its selected rest-item origins");
        }
    }

    #[test]
    fn imported_typed_callback_arguments_keep_their_formal_stream_projection() {
        use crate::sema::check::module_driver::CheckSession;
        use crate::sema::check::CheckOptions;
        use crate::source::SourceMap;
        use crate::syntax::arena::ArenaProgramBuilder;
        use crate::syntax::parser::Parser;
        use std::sync::Arc;

        let root_source = "use shared\n\
            pure relay(value: shared.Pair) -> Stream[Int] { shared.select(shared.left, shared.right, value) }\n";
        let module_source = "##! Stream callback helpers.\n\
            ## A pair of stream projections.\n\
            export type Pair = {left: Stream[Int], right: Stream[Int]}\n\
            ## Select a stream with a callback.\n\
            export pure select(first, second, value: Pair) -> Stream[Int] { second(value) }\n\
            ## Select the left stream.\n\
            export pure left(value: Pair) -> Stream[Int] { value.left }\n\
            ## Select the right stream.\n\
            export pure right(value: Pair) -> Stream[Int] { value.right }\n";
        let mut sources = SourceMap::new();
        let mut builder = ArenaProgramBuilder::with_token_capacity(256);
        let root_source_id = sources.add_file("entry.xsh", root_source);
        let root = Parser::parse_source_into_arena_builder(root_source_id, root_source, &mut builder);
        assert!(root.diagnostics.is_empty(), "{:?}", root.diagnostics);
        let module_source_id = sources.add_file("shared.xsh", module_source);
        let module = Parser::parse_source_into_arena_builder(module_source_id, module_source, &mut builder);
        assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
        let module_name = builder.symbol_owner().intern("shared");
        builder.push_arena_module("shared".to_string(), module_name, module.source_id(), module.statements);
        for statement in builder.statement_ids(root.statements) {
            if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                builder.set_use_resolved(use_id, Arc::from("shared"));
            }
        }
        let program = Arc::new(builder.finish_with_statements(root.statements));
        let checked = CheckSession::new(program, Arc::new(sources))
            .check(root.statements, root_source_id, CheckOptions::default());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let declaration = checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str().as_str() == "relay")
            .expect("the root forwarder is checked");
        let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
        let expected = [(
            super::ProjectionPath::default(),
            super::StreamOrigin::Formal {
                owner,
                parameter: 0,
                projection: super::ProjectionPath(vec![StreamProjection::Field(crate::symbol::Name::intern("right"))]),
                opaque_root: false,
            },
        )].into_iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(checked.stream_origin_summaries.declarations[&owner].returned.0, expected);
    }

    #[test]
    fn recursive_valueless_procs_keep_their_unit_boundary() {
        for (inferred, authored) in [
            ("proc again() [error, io] { if false { again() } }", "proc again() [error, io] -> Result[Unit] { if false { again() } }"),
            ("proc again(flag: Bool) [error, io] { if flag { again(false) } }", "proc again(flag: Bool) [error, io] -> Result[Unit] { if flag { again(false) } }"),
            ("proc left(flag: Bool) [error, io] { if flag { right(false) } }\nproc right(flag: Bool) [error, io] { if flag { left(false) } }", "proc left(flag: Bool) [error, io] -> Result[Unit] { if flag { right(false) } }\nproc right(flag: Bool) [error, io] -> Result[Unit] { if flag { left(false) } }"),
        ] {
            let check = |source: &str| {
                let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
                assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
                let _symbols = parsed.arena.symbol_owner().enter();
                crate::sema::inference_work::collect(|| super::Checker::check_arena(&parsed.arena, source))
            };
            let (inferred_work, inferred_output) = check(inferred);
            let (authored_work, authored_output) = check(authored);
            assert!(inferred_output.diagnostics.is_empty() && authored_output.diagnostics.is_empty(), "inferred: {inferred}\n{:?}\nauthored: {authored}\n{:?}\nbody entries: {} / {}", inferred_output.diagnostics, authored_output.diagnostics, inferred_work.function_body_check_entries, authored_work.function_body_check_entries);
            assert_eq!(inferred_work.function_body_check_entries, authored_work.function_body_check_entries);
            assert!(inferred_work.function_body_check_entries >= inferred_output.checked_declarations.functions.len() as u64);
            for output in [inferred_output, authored_output] {
                for declaration in output.checked_declarations.functions.values() {
                    assert_eq!(output.function_return_types[&declaration.body], super::Type::Result(Box::new(super::Type::Unit), Box::new(super::Type::Error)));
                    let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
                    assert!(!output.stream_origin_summaries.declarations[&owner].returned.has_pending());
                }
            }
        }
    }

    #[test]
    fn recursive_value_procs_preserve_completion_constraints() {
        for (source, accepted) in [
            ("proc count(value: Int) { if value == 0 { return 7 }; count(value - 1) }", true),
            ("proc count(flag: Bool) { if flag { return 7 }; if false { count(false) } }", false),
        ] {
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let checked = super::Checker::check_arena(&parsed.arena, source);
            if accepted {
                assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
                let declaration = checked.checked_declarations.functions.values().next().unwrap();
                assert_eq!(checked.function_return_types[&declaration.body], super::Type::Result(Box::new(super::Type::Int), Box::new(super::Type::Error)));
            } else {
                assert!(checked.diagnostics.iter().any(|diagnostic| matches!(diagnostic.code, Some(crate::diagnostic::DiagnosticCode::CheckTypeMismatch | crate::diagnostic::DiagnosticCode::CheckIfValueElse))), "{source}\n{:?}", checked.diagnostics);
            }
        }
    }

    #[test]
    fn recursive_record_map_returns_publish_stream_origins() {
        let source = r#"type Stats = {blanks: Int, code: Int, comments: Int, blobs: Map[Any]}
pure zero_stats() -> Stats {
  {blanks: 0, code: 0, comments: 0, blobs: map.empty()}
}
pure blob_deep(stats: Stats) -> Stats {
  var blanks = stats.blanks
  var code = stats.code
  var comments = stats.comments
  for key in stats.blobs.keys() {
    let nested = {
      let lookup_receiver = stats.blobs
      let lookup_index = key
      let lookup_fallback = zero_stats()
      lookup_receiver.get(lookup_index) ?? lookup_fallback
    }.require(Stats) ?? zero_stats()
    let deep = blob_deep(nested)
    blanks += deep.blanks
    code += deep.code
    comments += deep.comments
  }
  {blanks, code, comments, blobs: map.empty()}
}
"#;
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = super::Checker::check_arena(&parsed.arena, source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        for declaration in checked.checked_declarations.functions.values() {
            let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
            let summary = &checked.stream_origin_summaries.declarations[&owner];
            assert!(!summary.returned.has_pending(), "{summary:?}");
            let super::Type::Record(fields) = &checked.function_return_types[&declaration.body] else { panic!("the recursive result retains its checked Stats shape") };
            assert_eq!(fields.len(), 4);
            assert_eq!(fields.get(&crate::symbol::Name::intern("blobs")), Some(&super::Type::Map(Box::new(super::Type::Str), Box::new(super::Type::Any))));
        }
    }

    #[test]
    fn recursive_return_completeness_preserves_authored_and_inferred_domains() {
        for (source, expected_error, expected_reason) in [
            ("pure again(value: Any, count: Int) -> Any { if count == 0 { return value }; again(value, count - 1) }", None, None),
            ("type Row = {value: Int, blobs: Map[Any]}\npure again(count: Int) -> Row { if count == 0 { return {value: \"wrong\", blobs: map.empty()} }; again(count - 1) }", Some(crate::diagnostic::DiagnosticCode::CheckTypeMismatch), None),
            ("pure again(value: Any, count: Int) { if count == 0 { return value }; again(value, count - 1) }", Some(crate::diagnostic::DiagnosticCode::CheckInferReturn), None),
            ("pure again(count: Int) { if count == 0 { return [] }; again(count - 1) }", Some(crate::diagnostic::DiagnosticCode::CheckLocalInference), Some("material type needs an annotation")),
        ] {
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let checked = super::Checker::check_arena(&parsed.arena, source);
            if let Some(expected_error) = expected_error {
                assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(expected_error)), "{source}\n{:?}", checked.diagnostics);
                if let Some(reason) = expected_reason {
                    assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(expected_error) && diagnostic.message.contains(reason)), "{source}\n{:?}", checked.diagnostics);
                } else if expected_error == crate::diagnostic::DiagnosticCode::CheckLocalInference {
                    assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(expected_error) && diagnostic.message == "generic function body has a type outside its checked scheme"), "{source}\n{:?}", checked.diagnostics);
                }
            } else {
                assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
                let declaration = checked.checked_declarations.functions.values().next().unwrap();
                assert_eq!(checked.function_return_types[&declaration.body], super::Type::Any);
                let owner = super::EffectDeclarationId { namespace: None, body: declaration.body };
                assert!(!checked.stream_origin_summaries.declarations[&owner].returned.has_pending());
            }
        }
    }

    #[test]
    fn inferred_dynamic_returns_require_authored_types() {
        for source in [
            "pure forward(value: Any) { value }\n",
            "pure forward(value: Any) { [value] }\n",
            "pure again(value: Any, count: Int) { if count == 0 { return value }; again(value, count - 1) }\n",
            "pure again(value: Any, count: Int) { if count == 0 { return [value] }; again(value, count - 1) }\n",
            "pure again(value: Any, count: Int) { if count == 0 { return value }; if count == 1 { return 1 }; again(value, count - 1) }\n",
        ] {
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let checked = super::Checker::check_arena(&parsed.arena, source);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckInferReturn)), "{source}\n{:?}", checked.diagnostics);
        }

        for source in [
            "pure forward(value: Any) -> Any { value }\n",
            "pure forward(value: Any) -> List[Any] { [value] }\n",
            "pure again(value: Any, count: Int) -> Any { if count == 0 { return value }; again(value, count - 1) }\n",
            "pure again(value: Any, count: Int) -> List[Any] { if count == 0 { return [value] }; again(value, count - 1) }\n",
        ] {
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let checked = super::Checker::check_arena(&parsed.arena, source);
            assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        }

        let concrete_from_any = "pure number(value: Any) { value.require(Int) ?? 0 }\n";
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), concrete_from_any);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = super::Checker::check_arena(&parsed.arena, concrete_from_any);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let declaration = checked.checked_declarations.functions.values().next().unwrap();
        assert_eq!(checked.function_return_types[&declaration.body], super::Type::Int);

        let rank_one = concat!(
            "pure again(value, count: Int) { if count == 0 { return value }; again(value, count - 1) }\n",
            "let integer: Int = again(7, 0)\n",
            "let text: Str = again(\"ok\", 0)\n",
        );
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), rank_one);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let checked = super::Checker::check_arena(&parsed.arena, rank_one);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    }

    #[test]
    fn seeded_nested_loop_headers_settle_without_a_confirmation_round() {
        let source = "pure pick(first: Stream[Int], second: Stream[Int]) -> Int {\n\
            var chosen = first\n\
            for _ in [1, 2] {\n\
                for x in [1] { let _ = chosen }\n\
                chosen = second\n\
            }\n\
            0\n\
        }\n";
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let (work, checked) = crate::sema::inference_work::collect(|| super::Checker::check_arena(&parsed.arena, source));
        assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        assert_eq!(work.function_body_check_entries, 1, "the closed first round is the fixpoint, so no second body check runs");
    }

    #[test]
    fn opaque_fallback_overflow_matches_its_construction() {
        use super::Type;
        let owner = crate::symbol::SymbolOwner::new();
        let record = Type::Record(crate::sema::types::Composite::new(BTreeMap::from([(owner.intern("child"), Type::Int)])));
        for payload in [Type::Int, Type::Str, record, Type::Stream(Box::new(Type::Int)), Type::Error] {
            for depth in [0, 1, crate::sema::constraints::MAX_TYPE_DEPTH, crate::sema::constraints::MAX_TYPE_DEPTH + 1] {
                for optional in [false, true] {
                    let ty = (0..depth).fold(payload.clone(), |ty, level| {
                        let inner = if optional && level % 2 == 0 { Type::Optional(Box::new(ty)) } else { ty };
                        Type::Result(Box::new(inner), Box::new(Type::Error))
                    });
                    assert_eq!(super::Checker::opaque_stream_value_overflows(&ty), super::Checker::opaque_stream_value(&ty).is_err(), "{payload:?} at depth {depth}");
                }
            }
        }
    }

    #[test]
    fn shared_record_domains_match_their_derivation() {
        use super::{ProjectionDomain, Type};
        use crate::sema::types::Composite;
        let owner = crate::symbol::SymbolOwner::new();
        let fields = |items: Type| BTreeMap::from([
            (owner.intern("items"), items),
            (owner.intern("extra"), Type::Any),
            (owner.intern("label"), Type::Optional(Box::new(Type::Str))),
        ]);
        let row = Type::Record(Composite::new(fields(Type::Stream(Box::new(Type::Int)))));
        let rebuilt = Type::Record(Composite::new(fields(Type::Stream(Box::new(Type::Int)))));
        let other = Type::Record(Composite::new(fields(Type::Int)));
        let deep = (0..=crate::sema::constraints::MAX_TYPE_DEPTH).fold(Type::Int, |ty, _| Type::List(Box::new(ty)));
        let too_deep = Type::Record(Composite::new(BTreeMap::from([(owner.intern("nested"), deep)])));
        let mut checker = super::Checker::new(super::super::CheckOptions::for_execution());
        for _ in 0..2 {
            for ty in [&row, &rebuilt, &other, &too_deep] {
                assert_eq!(checker.projection_domain(ty), ProjectionDomain::from_type(ty), "{ty:?}");
            }
        }
        assert!(ProjectionDomain::from_type(&too_deep).is_err());
        assert_ne!(ProjectionDomain::from_type(&row), ProjectionDomain::from_type(&other));
        let first = checker.projection_domain(&row).unwrap();
        let again = checker.projection_domain(&row.clone()).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first.paths, &again.paths));
    }

    #[test]
    fn record_domain_reuse_keeps_a_bounded_recent_set() {
        use super::{ProjectionDomain, Type, RECORD_DOMAIN_CAPACITY};
        use crate::sema::types::Composite;
        let owner = crate::symbol::SymbolOwner::new();
        let shared = Type::Record(Composite::new(BTreeMap::from([(owner.intern("shared"), Type::Str)])));
        let mut checker = super::Checker::new(super::super::CheckOptions::for_execution());
        let first = checker.projection_domain(&shared).unwrap();
        for index in 0..RECORD_DOMAIN_CAPACITY * 3 {
            let fresh = Type::Record(Composite::new(BTreeMap::from([(owner.intern(&format!("field_{index}")), Type::Int)])));
            assert_eq!(checker.projection_domain(&fresh), ProjectionDomain::from_type(&fresh));
            assert!(checker.stream_origin_inputs.record_domains.len() <= RECORD_DOMAIN_CAPACITY);
            let again = checker.projection_domain(&shared).unwrap();
            assert!(std::sync::Arc::ptr_eq(&first.paths, &again.paths), "a record in recent use keeps its domain");
        }
        for index in 0..RECORD_DOMAIN_CAPACITY {
            let fresh = Type::Record(Composite::new(BTreeMap::from([(owner.intern(&format!("evict_{index}")), Type::Int)])));
            checker.projection_domain(&fresh).unwrap();
        }
        assert_eq!(checker.stream_origin_inputs.record_domains.len(), RECORD_DOMAIN_CAPACITY);
        let rederived = checker.projection_domain(&shared).unwrap();
        assert_eq!(rederived, first);
        assert!(!std::sync::Arc::ptr_eq(&first.paths, &rederived.paths), "an evicted record derives its domain again");
    }

    #[test]
    fn projection_construction_preserves_the_type_depth_bound() {
        let mut value = StreamOrigins::error();
        for _ in 0..crate::sema::constraints::MAX_TYPE_DEPTH { value = value.prefix(StreamProjection::Success).unwrap(); }
        assert!(value.prefix(StreamProjection::Success).is_err());
    }
}
