use super::{
    Arc, AssignOp, Binding, ControlFlow, Evaluator, Flow, FullDriverTag,
    LoweredFunctionKey, LoweredTopLevelSlot, LoweredType, LoweredTypeCheck, LoweredValue,
    RecordMap, RuntimeError, Span, StmtFlow, Type, Value,
    bind_lowered_comp_target, compound_assignment_value, indexed_error,
    lowered_stmt_flow_to_flow, lowered_type_name,
    lowered_value_from_runtime_any, runtime_error_from_value,
    ValueView, value_matches_static_type,
};
use crate::runtime::eval::lowered_ops::{lowered_binding_for_kind, lowered_is_empty_record};
use crate::symbol::QualifiedName;
use crate::runtime::eval::indexed::full::schema::DriverPayloadView;

pub(super) enum SlotAssignment {
    Published,
    Pending(LoweredValue),
}

/// The container a root assignment's receiver read, kept while the statement
/// evaluates its arguments. The operation itself ran on an empty container, so
/// its result holds only the entries this statement adds.
pub(super) enum RootPrefix {
    List(Arc<Vec<LoweredValue>>),
    Map(Arc<std::collections::BTreeMap<crate::map_key::MapKey, LoweredValue>>),
    Set(Arc<std::collections::BTreeSet<crate::map_key::MapKey>>),
}

pub(super) enum RootUpdate {
    Committed,
    Declined(LoweredValue),
}

/// Add the entries a map `set` or set `add` produced to the container it was
/// called on. The receiver's key domain was checked before the call.
pub(super) fn insert_root_entries(target: &mut LoweredValue, entries: LoweredValue) -> Result<(), RuntimeError> {
    match (target, entries) {
        (LoweredValue::Map(target), LoweredValue::Map(entries)) => {
            Arc::make_mut(target).extend(Arc::unwrap_or_clone(entries));
        }
        (LoweredValue::Set(target), LoweredValue::Set(entries)) => {
            Arc::make_mut(target).extend(Arc::unwrap_or_clone(entries));
        }
        _ => unreachable!("a map set returns a map and a set add returns a set"),
    }
    Ok(())
}

impl Evaluator {
    // Expression transport retains the statement target separately from its payload.
    // In particular, callback returns and loop controls must cross retry and cleanup.
    pub(super) fn indexed_driver_expression_escape(&mut self, value: LoweredValue, span: Span) -> Flow {
        match self
            .pending_value_block_flow
            .take()
            .unwrap_or(StmtFlow::Propagate(value))
        {
            StmtFlow::Propagate(value) => self.question_flow(value.into_value(), span),
            flow => lowered_stmt_flow_to_flow(flow),
        }
    }

    pub(in crate::runtime::eval) fn eval_indexed_driver_step(
        &mut self,
        index: usize,
        call_span: Span,
    ) -> Option<Result<Option<Flow>, RuntimeError>> {
        let program = Arc::clone(self.indexed_program.as_ref()?);
        let _symbols = program.symbol_owner().enter();
        let view = match program.driver_step_view(index) {
            Ok(view) => view,
            Err(error) => return Some(Err(indexed_error(error, call_span))),
        };
        if !matches!(
            view.tag(),
            FullDriverTag::Skip
                | FullDriverTag::Use
                | FullDriverTag::Let
                | FullDriverTag::LetRecord
                | FullDriverTag::Assign
                | FullDriverTag::Discard
                | FullDriverTag::Stmt
                | FullDriverTag::Expr
                | FullDriverTag::Defer
                | FullDriverTag::SignalHook
        ) {
            return None;
        }
        // A top-level statement starts only once any earlier `Err` was handled.
        self.pending_traceback = None;
        Some(self.eval_indexed_driver_step_inner(view, call_span))
    }

    pub(super) fn eval_indexed_driver_step_inner(
        &mut self,
        view: crate::runtime::eval::indexed::full::FullDriverStepView<'_>,
        call_span: Span,
    ) -> Result<Option<Flow>, RuntimeError> {
        let execution = view
            .execution()
            .map_err(|error| indexed_error(error, call_span))?;
        if self.coverage.is_some() && !matches!(view.tag(), FullDriverTag::Skip | FullDriverTag::Stmt) {
            let span = view.source_span().map_err(|error| indexed_error(error, call_span))?;
            self.coverage_hit(execution.sources(), span, None);
        }
        let payload = view
            .payload()
            .map_err(|error| indexed_error(error, call_span))?;
        let top_level_slots = view
            .slots()
            .map_err(|error| indexed_error(error, call_span))?;
        let mut slots = vec![LoweredValue::Unit; view.slot_count()];
        let mut bindings = Vec::new();
        for slot in &top_level_slots {
            let identity = slot.runtime_identity.as_ref().ok_or_else(|| {
                RuntimeError::new("indexed-ir", "driver slot has no lexical binding identity")
                    .with_span(call_span)
            })?;
            let binding = self.binding_by_identity(identity).ok_or_else(|| {
                RuntimeError::new(
                    "unknown-name",
                    format!("unknown captured binding `{}`", slot.name),
                )
                .with_span(call_span)
            })?;
            let value = lowered_binding_for_kind(&binding.value, slot.kind).ok_or_else(|| {
                RuntimeError::new(
                    "type-error",
                    format!("driver binding `{}` no longer matches its checked type", slot.name),
                )
                .with_span(call_span)
            })?;
            if identity.is_script_args()
                && slot.checked_type.as_ref().is_some_and(|ty| !self.script_arguments.matches(ty))
            {
                return Err(RuntimeError::new(
                    "type-error",
                    "script arguments do not match their checked type",
                )
                .with_span(call_span));
            }
            slots[slot.slot] = Self::share_indexed_root_value(value);
            if slot.mutable {
                crate::runtime::eval::RootBinding::track(&mut bindings, slot, identity, &self.binding_values, self.binding_keys_revision);
            }
        }
        self.bind_root_slots(&slots, bindings);
        let result = (|| {
            let row = view
                .decode_payload(&execution, payload)
                .map_err(|error| indexed_error(error, call_span))?;
            let flow = match row {
                DriverPayloadView::Skip {} => Flow::Continue(Value::Unit),
                DriverPayloadView::Use {
                    key, alias, path, namespace, exports, child_program, span,
                } => {
                    if path.len() == 0 {
                        return Err(RuntimeError::new("unknown-module", "empty module path")
                            .with_span(span));
                    }
                    let import_name = alias.unwrap_or(namespace);
                    let program = Arc::clone(
                        self.indexed_program
                            .as_ref()
                            .expect("indexed driver retains its program"),
                    );
                    let child_steps = program
                        .driver_program_step_views(child_program)
                        .map_err(|error| indexed_error(error, span))?;
                    let mut modules_before = Vec::new();
                    for child_view in child_steps {
                        if child_view.tag() == FullDriverTag::Defer {
                            continue;
                        }
                        let child_span = child_view
                            .source_span()
                            .map_err(|error| indexed_error(error, span))?;
                        modules_before.clear();
                        if let Some(scope) = self.scopes.last() {
                            for (&name, identity) in scope {
                                if let Some(binding) = self.binding_values.get(identity)
                                    && matches!(binding.value, LoweredValue::Module(_))
                                {
                                    modules_before.push((name, binding.value.clone(), identity.clone()));
                                }
                            }
                        }
                        match self.eval_indexed_driver_step_inner(child_view, child_span)? {
                            Some(Flow::Continue(_)) | None => {}
                            Some(Flow::Propagate(propagation)) => {
                                return Err(runtime_error_from_value(
                                    propagation.error,
                                    child_span,
                                ));
                            }
                            Some(_) => {
                                return Err(RuntimeError::new(
                                    "module-load",
                                    format!("invalid control flow while importing {key}"),
                                )
                                .with_span(child_span));
                            }
                        }
                        for (name, module, identity) in &modules_before {
                            if let Some(binding) = self.lookup(*name)
                                && !matches!(&binding.value, LoweredValue::Module(_))
                            {
                                self.define(
                                    *name,
                                    identity.clone(),
                                    Binding {
                                        revision: 0,
                                        value: module.clone(),
                                        mutable: false,
                                    },
                                );
                            }
                        }
                    }
                    let mut modules_protected = Vec::new();
                    if let Some(scope) = self.scopes.last() {
                        for (&name, identity) in scope {
                            if let Some(binding) = self.binding_values.get(identity)
                                && matches!(binding.value, LoweredValue::Module(_))
                            {
                                modules_protected.push((name, binding.value.clone(), identity.clone()));
                            }
                        }
                    }
                    let mut record_fields = Vec::with_capacity(exports.len());
                    for export in exports {
                        let export = export
                            .map_err(|error| indexed_error(error, call_span))?;
                        let (name, value) = match export {
                            crate::runtime::eval::LoweredModuleExport::Value {
                                name,
                                binding: crate::runtime::eval::LoweredModuleExportBinding::Encoded(raw),
                            } => {
                                let identity = program.runtime_binding_identity(raw)
                                    .map_err(|error| indexed_error(error, span))?;
                                let value = self.binding_by_identity(&identity)
                                    .map(|binding| binding.value.clone().into_value())
                                    .ok_or_else(|| {
                                        RuntimeError::new(
                                            "missing-field",
                                            format!("module export `{name}` was not materialized"),
                                        )
                                        .with_span(span)
                                    })?;
                                (name, value)
                            }
                            crate::runtime::eval::LoweredModuleExport::Value {
                                binding: crate::runtime::eval::LoweredModuleExportBinding::Semantic(_),
                                ..
                            } => {
                                return Err(RuntimeError::new(
                                    "indexed-ir",
                                    "module export binding was not encoded",
                                ).with_span(span));
                            }
                            crate::runtime::eval::LoweredModuleExport::Callable { kind, name, function_namespace }
                            | crate::runtime::eval::LoweredModuleExport::GenericCallable { kind, name, function_namespace } => {
                                let qualified = QualifiedName::new(function_namespace, name);
                                let function = crate::runtime::value::FunctionName::qualified(qualified);
                                let callable = match program.dynamic_callable_identity(LoweredFunctionKey::Qualified(qualified), kind)
                                    .map_err(|error| indexed_error(error, span))? {
                                    Some(owner) => crate::runtime::value::CallableValue::named_with_owner(kind, function, Arc::clone(owner)),
                                    None => crate::runtime::value::CallableValue::named(kind, function),
                                };
                                (name, Value::Callable(callable))
                            }
                        };
                        record_fields.push((name, value));
                    }
                    for (name, module, identity) in modules_protected {
                        if let Some(binding) = self.lookup(name)
                            && !matches!(&binding.value, LoweredValue::Module(_))
                        {
                            self.define(
                                name,
                                identity,
                                Binding {
                                    revision: 0,
                                    value: module,
                                    mutable: false,
                                },
                            );
                        }
                    }
                    let module = Value::Module(RecordMap::from_name_values(record_fields));
                    let identity = view
                        .writer_identity(import_name, None)
                        .map_err(|error| indexed_error(error, span))?;
                    self.define(
                        import_name,
                        identity,
                        Binding {
                            revision: 0,
                            value: lowered_value_from_runtime_any(&module)
                                .expect("module export values are lowerable"),
                            mutable: false,
                        },
                    );
                    Flow::Continue(Value::Unit)
                }
                DriverPayloadView::Let {
                    target, ty, validation, annotation: _, mutable, value, value_span,
                } => {
                    let ty = ty
                        .map(|ty| ty.materialize_lowered())
                        .transpose()
                        .map_err(|error| indexed_error(error, call_span))?;
                    let validation = validation
                        .map(|check| {
                            Ok(LoweredTypeCheck {
                                ty: Arc::new(check.ty.materialize()?),
                                name: Arc::from(check.name),
                                schema: check.schema.map(Arc::clone),
                            })
                        })
                        .transpose()
                        .map_err(|error| indexed_error(error, call_span))?;
                    let mut value =
                        match self.eval_indexed_expr(&execution, value.raw(), &mut slots, call_span)? {
                            ControlFlow::Continue(value) => value,
                            ControlFlow::Break(value) => {
                                return Ok(Some(
                                    self.indexed_driver_expression_escape(value, call_span),
                                ));
                            }
                        };
                    if let Some(check) = &validation {
                        if matches!(check.ty.as_ref(), Type::Map(_, _)) && lowered_is_empty_record(&value) {
                            value = LoweredValue::Map(Arc::default());
                        }
                        let runtime = value.clone().into_value();
                        if !value_matches_static_type(ValueView::Runtime(&runtime), &check.ty) {
                            return Err(RuntimeError::new(
                                "type-error",
                                format!("expected {}, found {}", check.name, runtime.type_name()),
                            )
                            .with_span(value_span));
                        }
                    } else if let Some(ty) = ty
                        && lowered_binding_for_kind(&value, ty).is_none()
                    {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("expected {}", lowered_type_name(ty)),
                        )
                        .with_span(value_span));
                    }
                    if validation.is_none()
                        && ty == Some(LoweredType::Map)
                        && lowered_is_empty_record(&value)
                    {
                        value = LoweredValue::Map(Arc::default());
                    }
                    let identity = view
                        .writer_identity(target, None)
                        .map_err(|error| indexed_error(error, call_span))?;
                    self.define(target, identity, Binding { revision: 0, value, mutable });
                    Flow::Continue(Value::Unit)
                }
                DriverPayloadView::Assign {
                    target,
                    binding_identity,
                    op,
                    value,
                    span,
                } => {
                    let identity = view
                        .assignment_identity(target, binding_identity)
                        .map_err(|error| indexed_error(error, call_span))?;
                    let value =
                        match self.eval_indexed_expr(&execution, value.raw(), &mut slots, call_span)? {
                            ControlFlow::Continue(value) => value,
                            ControlFlow::Break(value) => {
                                return Ok(Some(
                                    self.indexed_driver_expression_escape(value, call_span),
                                ));
                            }
                        };
                    let value = if op == AssignOp::Set {
                        value
                    } else {
                        let current = self
                            .binding_by_identity(&identity)
                            .map(|binding| binding.value.clone().into_value())
                            .ok_or_else(|| {
                                RuntimeError::new("unresolved-name", target).with_span(span)
                            })?;
                        let value = compound_assignment_value(op, current, value.into_value(), span)?;
                        lowered_value_from_runtime_any(&value)
                            .expect("compound assignment results are lowerable")
                    };
                    self.assign_binding_identity(&identity, crate::runtime::eval::lowered_ops::stored_binding_value(value), span)?;
                    Flow::Continue(Value::Unit)
                }
                DriverPayloadView::LetRecord {
                    source, mut fields, target, mutable, span,
                } => {
                    let target = target
                        .materialize()
                        .map_err(|error| indexed_error(error, call_span))?;
                    let source =
                        match self.eval_indexed_expr(&execution, source.raw(), &mut slots, call_span)? {
                            ControlFlow::Continue(value) => value,
                            ControlFlow::Break(value) => {
                                return Ok(Some(
                                    self.indexed_driver_expression_escape(value, call_span),
                                ));
                            }
                        };
                    bind_lowered_comp_target(&target, source, &mut slots, span)?;
                    for field in fields.by_ref() {
                        let (name, slot) = field.map_err(|error| indexed_error(error, call_span))?;
                        let identity = view
                            .writer_identity(name, Some(slot))
                            .map_err(|error| indexed_error(error, call_span))?;
                        self.define(
                            name,
                            identity,
                            Binding {
                                revision: 0,
                                value: slots[slot].clone(),
                                mutable,
                            },
                        );
                    }
                    Flow::Continue(Value::Unit)
                }
                DriverPayloadView::Discard { value, span } => {
                    match self.eval_indexed_expr(&execution, value.raw(), &mut slots, span)? {
                        ControlFlow::Continue(_) => Flow::Continue(Value::Unit),
                        ControlFlow::Break(value) => {
                            return Ok(Some(self.indexed_driver_expression_escape(value, span)));
                        }
                    }
                }
                DriverPayloadView::Stmt { statement } => {
                    let flow = self.eval_indexed_top_level_statement(
                        &execution, statement.raw(), &mut slots, call_span,
                    )?;
                    match flow {
                        StmtFlow::Propagate(value) => {
                            self.indexed_driver_expression_escape(value, call_span)
                        }
                        flow => lowered_stmt_flow_to_flow(flow),
                    }
                }
                DriverPayloadView::Expr { value } => {
                    let value =
                        match self.eval_indexed_expr(&execution, value.raw(), &mut slots, call_span)? {
                            ControlFlow::Continue(value) => value.into_value(),
                            ControlFlow::Break(value) => {
                                return Ok(Some(
                                    self.indexed_driver_expression_escape(value, call_span),
                                ));
                            }
                        };
                    if matches!(value, Value::Result(_)) {
                        self.question_flow(value, call_span)
                    } else {
                        Flow::Continue(value)
                    }
                }
                DriverPayloadView::Defer { value, on_error: _, span } => {
                    // Whether the action runs at all is the driver's decision,
                    // made before it reaches this step.
                    self.eval_indexed_deferred_expr(&execution, value.raw(), &mut slots, span)?;
                    Flow::Continue(Value::Unit)
                }
                DriverPayloadView::SignalHook {
                    signal, pre_cancel, body, slots: mut hook_slots, slot_count, span,
                } => {
                    let mut materialized_slots: Vec<LoweredTopLevelSlot> =
                        Vec::with_capacity(hook_slots.len());
                    let driver_slots = view
                        .slots()
                        .map_err(|error| indexed_error(error, call_span))?;
                    for slot in hook_slots.by_ref() {
                        let slot = slot
                            .map_err(|error| indexed_error(error, call_span))?
                            .materialize()
                            .map_err(|error| indexed_error(error, call_span))?;
                        let driver_slot = driver_slots
                            .iter()
                            .find(|driver_slot| {
                                driver_slot.slot == slot.slot && driver_slot.name == slot.name
                            })
                            .ok_or_else(|| {
                                RuntimeError::new(
                                    "indexed-ir",
                                    "signal hook slot has no driver slot authority",
                                )
                                .with_span(call_span)
                            })?;
                        let identity = driver_slot.runtime_identity.clone()
                            .ok_or_else(|| {
                                RuntimeError::new(
                                    "indexed-ir",
                                    "signal hook slot has no lexical binding identity",
                                )
                                .with_span(call_span)
                            })?;
                        materialized_slots.push(LoweredTopLevelSlot {
                            runtime_identity: Some(identity),
                            checked_type: driver_slot.checked_type.clone(),
                            ..slot
                        });
                    }
                    let program = Arc::clone(
                        self.indexed_program
                            .as_ref()
                            .expect("indexed driver retains its program"),
                    );
                    self.register_indexed_signal_hook(
                        &signal.as_str(),
                        pre_cancel,
                        program,
                        view.index(),
                        body.block_id(),
                        materialized_slots,
                        slot_count,
                        span,
                    )?;
                    Flow::Continue(Value::Unit)
                }
            };
            Ok(Some(flow))
        })();
        let publication = self.sync_indexed_root_slots(&mut slots, call_span);
        self.settle_root_bindings(&slots);
        self.unbind_root_slots(&slots);
        match (result, publication) {
            (Err(error), _) => Err(error),
            (Ok(_), Err(error)) => Err(error),
            (Ok(flow), Ok(())) => Ok(flow),
        }
    }

    pub(in crate::runtime::eval) fn share_indexed_root_value(value: LoweredValue) -> LoweredValue {
        match value {
            LoweredValue::List(values) if values.is_empty() => LoweredValue::SharedList(crate::runtime::eval::empty_shared_list()),
            LoweredValue::List(values) => LoweredValue::SharedList(Arc::new(values)),
            value => value,
        }
    }

    /// Whether an expression that reads only slots must still synchronize the
    /// script's root bindings first: scopes were written since the last
    /// synchronization. A signal hook reads the bindings captured when it
    /// was armed, never the live ones, and a trace reads none.
    pub(super) fn indexed_root_publication_pending(&self) -> bool {
        self.root_refresh_pending
    }

    pub(in crate::runtime::eval) fn update_root_refresh_pending(&mut self) {
        self.root_refresh_pending = self.indexed_root_slots.as_ref()
            .is_some_and(|root| root.scope_revision != self.scope_write_revision || !root.faults.is_empty());
    }

    pub(super) fn append_root_list(
        &mut self,
        slots: &mut [LoweredValue],
        slot: usize,
        mut prefix: Arc<Vec<LoweredValue>>,
        mut suffix: Vec<LoweredValue>,
        allow_take: bool,
    ) -> SlotAssignment {
        for item in &mut suffix {
            crate::runtime::eval::lowered_ops::normalize_binding_item(item);
        }
        let has_edges = (!self.binding_graph_edges.is_empty()
            || self.binding_namespace_leases.callback_count.load(std::sync::atomic::Ordering::Acquire) != 0)
            && suffix.iter().any(|value| super::super::module_utils::lowered_reaches_callable(
                value, &|callable| callable.has_binding_lease_state(),
            ));
        let mut resources = crate::runtime::eval::ResourceTransferWorklist::default();
        if self.may_own_below(self.scope_ids[0]) {
            for value in &suffix { self.collect_lowered_resources(value, &mut resources); }
        }
        if allow_take
            && let Some(root) = &mut self.indexed_root_slots
            && root.address == slots.as_ptr() as usize
            && root.scope_revision == self.scope_write_revision
            && let Some(binding) = root.bindings.get_mut(slot).and_then(Option::as_mut)
            && let Some(handle) = binding.store_index(&self.binding_values, self.binding_keys_revision)
            && let Some((_, stored)) = Arc::get_mut(&mut self.binding_values).and_then(|store| store.get_index_mut(handle))
            && stored.mutable
            && let LoweredValue::SharedList(items) = &mut stored.value
            && binding.write_revision == stored.revision
            && (Arc::ptr_eq(items, &prefix)
                || (matches!(&slots[slot], LoweredValue::SharedList(current) if Arc::ptr_eq(current, &prefix))
                    && self.binding_graph_edges.contains_key(binding.identity.as_ref())))
        {
            slots[slot] = LoweredValue::List(Vec::new());
            if !has_edges && Arc::ptr_eq(items, &prefix) {
                drop(prefix);
                crate::runtime::eval::append_shared_list(items, &mut suffix);
                slots[slot] = LoweredValue::SharedList(Arc::clone(items));
            } else {
                let mut internal = suffix.clone();
                if has_edges {
                    let mut edges = Vec::new();
                    for item in &mut internal {
                        super::super::module_utils::internalize_lowered_binding_value(item, &mut edges);
                    }
                    if !edges.is_empty() {
                        let graph = Arc::make_mut(&mut self.binding_graph_edges);
                        let targets = graph.entry(binding.identity.as_ref().clone()).or_default();
                        for edge in edges {
                            if let Err(index) = targets.binary_search(&edge) { targets.insert(index, edge); }
                        }
                    }
                }
                crate::runtime::eval::make_mut_shared_list(items).0.append(&mut internal);
                crate::runtime::eval::make_mut_shared_list(&mut prefix).0.append(&mut suffix);
                slots[slot] = LoweredValue::SharedList(prefix);
            }
            stored.revision = stored.revision.wrapping_add(1);
            binding.write_revision = stored.revision;
            if self.root_refresh_pending {
                root.clear_fault(slot);
                self.root_refresh_pending = !root.faults.is_empty();
            }
            self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
            root.scope_revision = self.scope_write_revision;
            if !resources.resources.is_empty() || !resources.streams.is_empty() {
                self.apply_resource_transfer_worklist(resources, self.scope_ids[0]);
            }
            return SlotAssignment::Published;
        }
        Arc::make_mut(&mut prefix).append(&mut suffix);
        SlotAssignment::Pending(LoweredValue::SharedList(prefix))
    }

    /// Apply `update` to the container a root slot shares with its published
    /// binding, through the binding store, so neither side copies it. Only
    /// `incoming`, the value the update adds, is normalized and given an owner.
    /// A failed update leaves the binding unchanged.
    pub(super) fn update_root_container(
        &mut self,
        slots: &mut [LoweredValue],
        slot: usize,
        mut incoming: LoweredValue,
        update: impl FnOnce(&mut LoweredValue, LoweredValue) -> Result<(), RuntimeError>,
    ) -> Result<RootUpdate, RuntimeError> {
        let handle = match &mut self.indexed_root_slots {
            Some(root) if root.address == slots.as_ptr() as usize && root.scope_revision == self.scope_write_revision => {
                root.bindings.get_mut(slot).and_then(Option::as_mut)
                    .filter(|binding| !self.binding_graph_edges.contains_key(binding.identity.as_ref()))
                    .and_then(|binding| {
                        let handle = binding.store_index(&self.binding_values, self.binding_keys_revision)?;
                        let (_, stored) = self.binding_values.get_index(handle)?;
                        (stored.mutable
                            && stored.revision == binding.write_revision
                            && super::lowered_shares_backing(&stored.value, &slots[slot]))
                            .then_some(handle)
                    })
            }
            _ => None,
        };
        let Some(handle) = handle.filter(|_| Arc::get_mut(&mut self.binding_values).is_some()) else {
            return Ok(RootUpdate::Declined(incoming));
        };
        if (!self.binding_graph_edges.is_empty()
            || self.binding_namespace_leases.callback_count.load(std::sync::atomic::Ordering::Acquire) != 0)
            && super::super::module_utils::lowered_reaches_callable(&incoming, &|callable| callable.has_binding_lease_state())
        {
            return Ok(RootUpdate::Declined(incoming));
        }
        crate::runtime::eval::lowered_ops::normalize_binding_item(&mut incoming);
        let mut resources = crate::runtime::eval::ResourceTransferWorklist::default();
        if self.may_own_below(self.scope_ids[0]) {
            self.collect_lowered_resources(&incoming, &mut resources);
        }
        let (_, stored) = Arc::get_mut(&mut self.binding_values)
            .and_then(|store| store.get_index_mut(handle))
            .expect("checked exclusive binding store");
        slots[slot] = LoweredValue::Unit;
        let updated = update(&mut stored.value, incoming);
        slots[slot] = stored.value.clone();
        updated?;
        stored.revision = stored.revision.wrapping_add(1);
        let revision = stored.revision;
        let root = self.indexed_root_slots.as_mut().expect("checked root frame");
        root.bindings[slot].as_mut().expect("checked root binding").write_revision = revision;
        if self.root_refresh_pending {
            root.clear_fault(slot);
            self.root_refresh_pending = !root.faults.is_empty();
        }
        self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
        root.scope_revision = self.scope_write_revision;
        if !resources.resources.is_empty() || !resources.streams.is_empty() {
            self.apply_resource_transfer_worklist(resources, self.scope_ids[0]);
        }
        Ok(RootUpdate::Committed)
    }

    /// Whether `slot` holds a script binding that is also visible through scopes.
    pub(super) fn indexed_root_binds(&self, slots: &[LoweredValue], slot: usize) -> bool {
        self.indexed_root_slots.as_ref().is_some_and(|root| {
            root.address == slots.as_ptr() as usize
                && root.bindings.get(slot).is_some_and(Option::is_some)
        })
    }

    /// Stores what a statement assigned to `slot` in the binding it is bound to.
    pub(super) fn publish_indexed_root_assignment(
        &mut self, slots: &mut [LoweredValue], slot: usize, span: Span,
    ) -> Result<(), RuntimeError> {
        let Some(root) = &mut self.indexed_root_slots else { return Ok(()) };
        if root.address != slots.as_ptr() as usize { return Ok(()) }
        let Some(binding) = root.bindings.get_mut(slot).and_then(Option::as_mut) else { return Ok(()) };
        let handle = binding.store_index(&self.binding_values, self.binding_keys_revision).ok_or_else(|| {
            RuntimeError::new("unknown-name", binding.identity.name.to_string()).with_span(span)
        })?;
        let current = root.scope_revision == self.scope_write_revision;
        let (_, stored) = self.binding_values.get_index(handle).expect("resolved binding index");
        if let (LoweredValue::SharedList(left), LoweredValue::SharedList(right)) = (&slots[slot], &stored.value)
            && Arc::ptr_eq(left, right)
        {
            if !root.faults.is_empty() {
                root.clear_fault(slot);
                self.update_root_refresh_pending();
            }
            return Ok(());
        }
        if matches!(slots[slot], LoweredValue::Int(_) | LoweredValue::Bool(_))
            && stored.mutable && self.binding_graph_edges.is_empty()
        {
            let (_, stored) = Arc::make_mut(&mut self.binding_values).get_index_mut(handle).expect("cloned binding map retains indices");
            stored.value = slots[slot].clone();
            stored.revision = stored.revision.wrapping_add(1);
            binding.write_revision = stored.revision;
            if self.root_refresh_pending {
                root.clear_fault(slot);
                self.root_refresh_pending = !current || !root.faults.is_empty();
            }
            self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
            if current { root.scope_revision = self.scope_write_revision; }
            return Ok(());
        }
        let identity = binding.identity.clone();
        binding.unsettled = matches!(stored.value, LoweredValue::UnavailableBinding);
        let value = std::mem::replace(&mut slots[slot], LoweredValue::Unit);
        let value = if binding.unsettled {
            Self::share_indexed_root_value(value)
        } else {
            crate::runtime::eval::lowered_ops::stored_binding_value(value)
        };
        slots[slot] = value.clone();
        self.assign_binding_identity(&identity, value, span)?;
        let root = self.indexed_root_slots.as_mut().expect("assignment retains the driver frame");
        root.bindings[slot].as_mut().expect("root slot was resolved").write_revision =
            self.binding_values.get_index(handle).expect("assignment retains binding indices").1.revision;
        root.clear_fault(slot);
        if current { root.scope_revision = self.scope_write_revision; }
        self.root_refresh_pending = !current || !root.faults.is_empty();
        Ok(())
    }

    pub(in crate::runtime::eval) fn bind_root_slots(
        &mut self, slots: &[LoweredValue], bindings: Vec<Option<crate::runtime::eval::RootBinding>>,
    ) {
        self.root_refresh_pending = false;
        if bindings.is_empty() { return; }
        let caller = self.indexed_root_slots.take();
        self.indexed_root_slots = Some(Box::new(crate::runtime::eval::IndexedRootSlots {
            faults: Vec::new(),
            address: slots.as_ptr() as usize,
            scope_revision: self.scope_write_revision,
            bindings,
            caller,
        }));
    }

    /// Ends the binding of `slots`, if they have one, once their frame is done.
    pub(super) fn unbind_root_slots(&mut self, slots: &[LoweredValue]) {
        if let Some(root) = &mut self.indexed_root_slots
            && root.address == slots.as_ptr() as usize
        {
            self.indexed_root_slots = root.caller.take();
        }
        self.update_root_refresh_pending();
    }

    /// Binds the slots of a function frame that hold captured variables.
    pub(super) fn bind_captured_variables(&mut self, captures: &[LoweredTopLevelSlot], slots: &mut [LoweredValue]) {
        let mut bindings = Vec::new();
        for capture in captures.iter().filter(|capture| capture.mutable) {
            let identity = capture.runtime_identity.as_ref().expect("a hydrated capture has a binding identity");
            crate::runtime::eval::RootBinding::track(&mut bindings, capture, identity, &self.binding_values, self.binding_keys_revision);
            let value = std::mem::replace(&mut slots[capture.slot], LoweredValue::Unit);
            slots[capture.slot] = Self::share_indexed_root_value(value);
        }
        self.bind_root_slots(slots, bindings);
    }

    /// Takes a value whose only later use is the assignment that replaces it out
    /// of `slot` and its binding.
    pub(super) fn take_root_value(&mut self, slots: &mut [LoweredValue], slot: usize) -> Option<LoweredValue> {
        let root = self.indexed_root_slots.as_mut()?;
        // The next line of an interactive session can read what a failed one left.
        if self.interactive || root.scope_revision != self.scope_write_revision { return None; }
        let binding = root.bindings.get_mut(slot)?.as_mut()?;
        if self.binding_graph_edges.contains_key(binding.identity.as_ref()) { return None; }
        let handle = binding.store_index(&self.binding_values, self.binding_keys_revision)?;
        let (_, stored) = Arc::make_mut(&mut self.binding_values).get_index_mut(handle)?;
        if !stored.mutable || stored.revision != binding.write_revision { return None; }
        stored.value = LoweredValue::UnavailableBinding;
        Some(std::mem::replace(&mut slots[slot], LoweredValue::UnavailableBinding))
    }

    /// Puts the values this script step threaded through calls in stored form.
    /// Doing so after every call would walk the whole value each time.
    fn settle_root_bindings(&mut self, slots: &[LoweredValue]) {
        let Some(root) = &mut self.indexed_root_slots else { return };
        if root.address != slots.as_ptr() as usize { return }
        for binding in root.bindings.iter_mut().flatten().filter(|binding| binding.unsettled) {
            let Some(handle) = binding.store_index(&self.binding_values, self.binding_keys_revision) else { continue };
            let Some((_, stored)) = Arc::make_mut(&mut self.binding_values).get_index_mut(handle) else { continue };
            if !matches!(stored.value, LoweredValue::UnavailableBinding) {
                crate::runtime::eval::lowered_ops::normalize_binding_item(&mut stored.value);
            }
        }
    }

    /// Gives up the collections the running frame's slots share with the binding
    /// store, so that code about to run can change them in place. The slots
    /// reload before the frame reads them again.
    pub(super) fn lend_root_slots(&mut self, slots: &mut [LoweredValue]) {
        let Some(root) = &mut self.indexed_root_slots else { return };
        if root.address != slots.as_ptr() as usize { return }
        let mut lent = false;
        for (slot, binding) in slots.iter_mut().zip(&mut root.bindings) {
            let Some(binding) = binding else { continue };
            if !matches!(slot, LoweredValue::SharedList(_) | LoweredValue::DenseList(_) | LoweredValue::Map(_) | LoweredValue::Set(_)
                    | LoweredValue::Record(_) | LoweredValue::RecordVec(_) | LoweredValue::Tag(_))
                || self.binding_graph_edges.contains_key(binding.identity.as_ref())
            {
                continue;
            }
            *slot = LoweredValue::UnavailableBinding;
            binding.write_revision = binding.write_revision.wrapping_sub(1);
            lent = true;
        }
        if lent {
            root.scope_revision = self.scope_write_revision.wrapping_sub(1);
            self.root_refresh_pending = true;
        }
    }

    pub(in crate::runtime::eval) fn sync_indexed_root_slots(
        &mut self,
        slots: &mut [LoweredValue],
        span: Span,
    ) -> Result<(), RuntimeError> {
        let Some(mut root) = self.indexed_root_slots.take() else {
            return Ok(());
        };
        if root.address != slots.as_ptr() as usize {
            self.indexed_root_slots = Some(root);
            return Ok(());
        }
        let mut result = Ok(());
        if root.scope_revision != self.scope_write_revision {
            root.scope_revision = self.scope_write_revision;
            for (index, (slot, binding)) in slots.iter_mut().zip(&mut root.bindings).enumerate() {
                let Some(binding) = binding else { continue };
                let previous = root.faults.iter().position(|&(failed, _)| failed == index);
                match self.refresh_root_binding(binding, slot, previous.is_some()) {
                    Ok(()) => {
                        if let Some(at) = previous { root.faults.remove(at); }
                    }
                    Err(fault) => {
                        *slot = LoweredValue::UnavailableBinding;
                        if let Some(at) = previous {
                            if root.faults[at].1 == fault { continue; }
                            root.faults[at].1 = fault;
                        } else {
                            root.faults.push((index, fault));
                        }
                        let error = fault.error(binding, span);
                        if result.is_ok() { result = Err(error); }
                        else { self.report_cleanup_error(&error, span); }
                    }
                }
            }
        }
        self.indexed_root_slots = Some(root);
        self.update_root_refresh_pending();
        result
    }
    fn refresh_root_binding(
        &self, binding: &mut crate::runtime::eval::RootBinding, slot: &mut LoweredValue, recovering: bool,
    ) -> Result<(), crate::runtime::eval::RootRefreshFault> {
        use crate::runtime::eval::RootRefreshFault;
        let handle = binding.store_index(&self.binding_values, self.binding_keys_revision).ok_or(RootRefreshFault::Missing)?;
        let (identity, entry) = self.binding_values.get_index(handle).ok_or(RootRefreshFault::Missing)?;
        if !recovering && entry.revision == binding.write_revision { return Ok(()); }
        if *identity != *binding.identity { return Err(RootRefreshFault::Missing); }
        let stored = self.binding_by_identity(identity).ok_or(RootRefreshFault::Missing)?;
        let value = lowered_binding_for_kind(&stored.value, binding.kind).ok_or_else(|| RootRefreshFault::WrongType {
            revision: stored.revision, actual: stored.value.type_name(),
        })?;
        *slot = Self::share_indexed_root_value(value);
        binding.write_revision = stored.revision;
        Ok(())
    }

}
