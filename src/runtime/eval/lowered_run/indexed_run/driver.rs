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
            // Exercise real checked driver instructions with the storage
            // switch in internal tests only. Production still tracks values.
            #[cfg(test)]
            if self.canonical_root_map_admissions.is_some()
                && slot.mutable
                && slot.kind == LoweredType::Map
                && let Some(Binding { value: LoweredValue::Map(_), revision, mutable: true }) =
                    self.binding_values.get(identity)
            {
                crate::runtime::eval::RootBinding::track(
                    &mut bindings, slot, identity, &self.binding_values, self.binding_keys_revision, *revision,
                );
                bindings[slot.slot].as_mut().expect("tracked canonical map slot").map_in_store = true;
                slots[slot.slot] = LoweredValue::CanonicalMapSlot;
                *self.canonical_root_map_admissions.as_mut().expect("canonical map test is running") += 1;
                continue;
            }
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
                crate::runtime::eval::RootBinding::track(&mut bindings, slot, identity, &self.binding_values, self.binding_keys_revision, binding.revision);
            }
        }
        let previous_root_slots = self
            .indexed_root_slots
            .replace(super::super::super::IndexedRootSlots {
                faults: Vec::new(),
                address: slots.as_ptr() as usize,
                scope_revision: self.scope_write_revision,
                bindings,
            });
        self.root_refresh_pending = false;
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
                    for child_view in child_steps {
                        if child_view.tag() == FullDriverTag::Defer {
                            continue;
                        }
                        let child_span = child_view
                            .source_span()
                            .map_err(|error| indexed_error(error, span))?;
                        let mut modules_before = Vec::new();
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
                                ty: check.ty.materialize()?,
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
                        if matches!(&check.ty, Type::Map(_, _)) && lowered_is_empty_record(&value) {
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
                    self.assign_binding_identity(&identity, value, span)?;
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
        self.indexed_root_slots = previous_root_slots;
        self.update_root_refresh_pending();
        match (result, publication) {
            (Err(error), _) => Err(error),
            (Ok(_), Err(error)) => Err(error),
            (Ok(flow), Ok(())) => Ok(flow),
        }
    }

    pub(in crate::runtime::eval) fn share_indexed_root_value(value: LoweredValue) -> LoweredValue {
        match value {
            LoweredValue::List(values) => LoweredValue::SharedList(Arc::new(values)),
            value => value,
        }
    }

    // This borrow never passes to general value operations. Read the exact
    // lexical binding belonging to this live frame or report its refresh fault.
    fn canonical_root_map(
        &self, slots: &[LoweredValue], slot: usize, span: Span,
    ) -> Result<(&crate::runtime::eval::RuntimeBindingIdentity, &LoweredValue), RuntimeError> {
        use crate::runtime::eval::RootRefreshFault;
        let invalid = || RuntimeError::new("indexed-ir", "canonical map slot has no live root binding").with_span(span);
        if !matches!(slots.get(slot), Some(LoweredValue::CanonicalMapSlot)) { return Err(invalid()); }
        let root = self.indexed_root_slots.as_ref()
            .filter(|root| root.address == slots.as_ptr() as usize).ok_or_else(invalid)?;
        let binding = root.bindings.get(slot).and_then(Option::as_ref)
            .filter(|binding| binding.kind == LoweredType::Map && binding.map_in_store)
            .ok_or_else(invalid)?;
        if let Some(error) = root.fault(span) { return Err(error); }
        let handle = if binding.keys_revision == self.binding_keys_revision {
            Some(binding.index)
        } else {
            self.binding_values.get_index_of(&binding.identity)
        };
        let (identity, stored) = handle.and_then(|handle| self.binding_values.get_index(handle))
            .filter(|(identity, _)| *identity == &binding.identity)
            .ok_or_else(|| RootRefreshFault::Missing.error(binding, span))?;
        if root.scope_revision != self.scope_write_revision || stored.revision != binding.write_revision {
            return Err(RuntimeError::new("indexed-ir", "canonical map slot was not synchronized").with_span(span));
        }
        if !stored.mutable || !matches!(&stored.value, LoweredValue::Map(_)) {
            return Err(RootRefreshFault::WrongType {
                revision: stored.revision, actual: stored.value.type_name(),
            }.error(binding, span));
        }
        Ok((identity, &stored.value))
    }

    fn own_canonical_map_projection(
        &self, identity: &crate::runtime::eval::RuntimeBindingIdentity, mut value: LoweredValue,
    ) -> LoweredValue {
        // As in binding_by_identity, no graph row means that the stored
        // payload has no internal callable owners to promote. Do not walk
        // unrelated entries merely to establish that again.
        if self.binding_values.graph.contains_key(identity) {
            self.promote_lowered_binding_value(&mut value);
        }
        value
    }

    /// A point index owns only the selected entry, not an externalized
    /// copy of the entire map. The indexed callers admit eager keys only.
    pub(super) fn read_canonical_map_entry(
        &self, slots: &[LoweredValue], slot: usize, key: &LoweredValue, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let (identity, map) = self.canonical_root_map(slots, slot, span)?;
        let selected = crate::runtime::eval::lowered_ops::lowered_index_borrowed(map, key, span)
            .expect("canonical root map has a borrowed index")?;
        Ok(self.own_canonical_map_projection(identity, selected))
    }

    /// Whole-value reads are snapshot boundaries. Materialize a map in the
    /// ordinary value representation and promote its internal callable owners
    /// before letting the value outlive the binding.
    pub(super) fn snapshot_canonical_map_slot(
        &self, slots: &[LoweredValue], slot: usize, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let (identity, map) = self.canonical_root_map(slots, slot, span)?;
        Ok(self.own_canonical_map_projection(identity, map.clone()))
    }

    /// A predicate observes the map while keeping all stored callable owners
    /// internal. Only its boolean result escapes.
    pub(super) fn indexed_slot_contains(
        &self, slots: &[LoweredValue], slot: usize, needle: &LoweredValue, span: Span,
    ) -> Result<bool, RuntimeError> {
        let value = if matches!(slots[slot], LoweredValue::CanonicalMapSlot) {
            self.canonical_root_map(slots, slot, span)?.1
        } else {
            &slots[slot]
        };
        super::lowered_contains_value(value, needle, span)
    }

    pub(super) fn indexed_slot_equals(
        &self, slots: &[LoweredValue], slot: usize, other: &LoweredValue, span: Span,
    ) -> Result<bool, RuntimeError> {
        let value = if matches!(slots[slot], LoweredValue::CanonicalMapSlot) {
            self.canonical_root_map(slots, slot, span)?.1
        } else {
            &slots[slot]
        };
        Ok(crate::runtime::eval::lowered_values_semantically_equal(value, other))
    }

    /// A copied frame does not own the live root's locations. Resolve those
    /// slots to value snapshots before they cross an asynchronous boundary.
    pub(super) fn indexed_slots_for_escape<'s>(
        &self, slots: &'s [LoweredValue], span: Span,
    ) -> Result<std::borrow::Cow<'s, [LoweredValue]>, RuntimeError> {
        let Some(first) = slots.iter().position(|value| matches!(value, LoweredValue::CanonicalMapSlot)) else {
            return Ok(std::borrow::Cow::Borrowed(slots));
        };
        let mut snapshot = Vec::with_capacity(slots.len());
        snapshot.extend_from_slice(&slots[..first]);
        for (slot, value) in slots.iter().enumerate().skip(first) {
            snapshot.push(if matches!(value, LoweredValue::CanonicalMapSlot) {
                self.snapshot_canonical_map_slot(slots, slot, span)?
            } else {
                value.clone()
            });
        }
        Ok(std::borrow::Cow::Owned(snapshot))
    }

    /// Use ordinary owned-slot assignment for an edit that the root map
    /// transaction doesn't implement. This is a post-RHS read, not the
    /// pre-argument snapshot of a receiver expression.
    pub(super) fn materialize_map_slot_for_write(
        &mut self, slots: &mut [LoweredValue], slot: usize, span: Span,
    ) -> Result<(), RuntimeError> {
        if !matches!(slots[slot], LoweredValue::CanonicalMapSlot) { return Ok(()); }
        self.sync_indexed_root_slots(slots, span)?;
        if !matches!(slots[slot], LoweredValue::CanonicalMapSlot) { return Ok(()); }
        let value = self.snapshot_canonical_map_slot(slots, slot, span)?;
        self.indexed_root_slots.as_mut().expect("canonical map frame")
            .bindings[slot].as_mut().expect("canonical map binding").map_in_store = false;
        slots[slot] = value;
        Ok(())
    }

    /// Commit one already context-checked map entry assignment to the live
    /// binding. Selector/RHS evaluation happens before entering this function.
    pub(super) fn commit_canonical_map_entry(
        &mut self,
        slots: &[LoweredValue],
        slot: usize,
        key: crate::map_key::MapKey,
        mut value: LoweredValue,
        check: Option<&LoweredTypeCheck>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        use crate::runtime::eval::{BindingTargets, ResourceTransferWorklist, apply_map_edge_edits, prepare_map_edge_edits};
        use super::super::module_utils::{internal_map_entry_namespaces, internalize_lowered_binding_value, retain_map_edit_external_leases};
        let (_, LoweredValue::Map(map)) = self.canonical_root_map(slots, slot, span)? else {
            unreachable!("root map location resolved to a map");
        };
        crate::runtime::eval::lowered_ops::require_lowered_map_key_domain(map, key.as_ref(), span)?;
        if let Some(check) = check { super::assignments::validate_indexed_assignment(&value, check, span)?; }

        let binding = self.indexed_root_slots.as_ref().expect("root map frame exists")
            .bindings[slot].as_ref().expect("root map is tracked");
        let identity = binding.identity.clone();
        // Old roots can acquire canonical storage with legacy flat targets.
        // Count their installed entries once, not once per subsequent write.
        let initial_counts = if matches!(self.binding_values.graph.get(&identity), Some(BindingTargets::Value(_))) {
            let mut counts = std::collections::BTreeMap::new();
            for entry in map.values() {
                for namespace in internal_map_entry_namespaces(entry) {
                    *counts.entry(namespace).or_default() += 1;
                }
            }
            Some(counts)
        } else {
            None
        };
        let old = map.get(&key).map_or_else(smallvec::SmallVec::new, internal_map_entry_namespaces);
        crate::runtime::eval::lowered_ops::normalize_binding_item(&mut value);
        let mut resources = ResourceTransferWorklist::default();
        if !self.owned_scope_counts.is_empty() {
            self.collect_lowered_resources(&value, &mut resources);
        }

        let leases = retain_map_edit_external_leases(&value);
        let mut new = smallvec::SmallVec::<[u64; 4]>::new();
        internalize_lowered_binding_value(&mut value, &mut new);
        new.sort_unstable();
        new.dedup();
        let counts = initial_counts.as_ref().or(match self.binding_values.graph.get(&identity) {
            Some(BindingTargets::Map(counts)) => Some(counts),
            _ => None,
        });
        let edges = prepare_map_edge_edits(counts, &old, &new).ok_or_else(|| {
            RuntimeError::new("indexed-ir", "canonical map entry has inconsistent namespace counts").with_span(span)
        })?;

        // The prepared edit has no user code or failing validation after here.
        // Keep the old entry and incoming leases alive through publication.
        let binding_store = Arc::make_mut(&mut self.binding_values);
        let removed = {
            let stored = binding_store.entries.get_mut(&identity).expect("resolved root still exists");
            let LoweredValue::Map(map) = &mut stored.value else { unreachable!("resolved root is still a map"); };
            let removed = Arc::make_mut(map).insert(key, value);
            stored.revision = stored.revision.wrapping_add(1);
            let root = self.indexed_root_slots.as_mut().expect("root map frame exists");
            root.bindings[slot].as_mut().expect("root map is tracked").write_revision = stored.revision;
            self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
            root.scope_revision = self.scope_write_revision;
            removed
        };
        if initial_counts.is_some() || !edges.is_empty() {
            let graph = Arc::make_mut(&mut binding_store.graph);
            let targets = graph.entry(identity.clone()).or_insert_with(|| BindingTargets::Map(std::collections::BTreeMap::new()));
            if let Some(counts) = initial_counts { *targets = BindingTargets::Map(counts); }
            let BindingTargets::Map(counts) = targets else { unreachable!("map commit has counted targets"); };
            apply_map_edge_edits(counts, edges);
            if counts.is_empty() { graph.remove(&identity); }
        }
        if !resources.resources.is_empty() || !resources.streams.is_empty() {
            self.apply_resource_transfer_worklist(resources, self.scope_ids[0]);
        }
        drop(removed);
        drop(leases);
        Ok(())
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
        let has_edges = (!self.binding_values.graph.is_empty()
            || self.binding_namespace_leases.callback_count.load(std::sync::atomic::Ordering::Acquire) != 0)
            && suffix.iter().any(|value| super::super::module_utils::lowered_reaches_callable(
                value, &|callable| callable.has_binding_lease_state(),
            ));
        let mut resources = crate::runtime::eval::ResourceTransferWorklist::default();
        if !self.owned_scope_counts.is_empty() {
            for value in &suffix { self.collect_lowered_resources(value, &mut resources); }
        }
        if allow_take
            && let Some(root) = &mut self.indexed_root_slots
            && root.address == slots.as_ptr() as usize
            && root.scope_revision == self.scope_write_revision
            && let Some(binding) = root.bindings.get_mut(slot).and_then(Option::as_mut)
            && let Some(handle) = binding.store_index(&self.binding_values, self.binding_keys_revision)
            && let Some(store) = Arc::get_mut(&mut self.binding_values)
            && let Some((_, stored)) = store.entries.get_index_mut(handle)
            && stored.mutable
            && let LoweredValue::SharedList(items) = &mut stored.value
            && binding.write_revision == stored.revision
            && (Arc::ptr_eq(items, &prefix)
                || (matches!(&slots[slot], LoweredValue::SharedList(current) if Arc::ptr_eq(current, &prefix))
                    && store.graph.contains_key(&binding.identity)))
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
                        let graph = Arc::make_mut(&mut store.graph);
                        let targets = graph.entry(binding.identity.clone())
                            .or_insert_with(|| crate::runtime::eval::BindingTargets::Value(Vec::new()));
                        let crate::runtime::eval::BindingTargets::Value(targets) = targets else {
                            unreachable!("list binding has flat namespace targets");
                        };
                        for edge in edges {
                            if let Err(index) = targets.binary_search(&edge) { targets.insert(index, edge); }
                        }
                    }
                }
                Arc::make_mut(items).append(&mut internal);
                Arc::make_mut(&mut prefix).append(&mut suffix);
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
                    .filter(|binding| !self.binding_values.graph.contains_key(&binding.identity))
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
        if (!self.binding_values.graph.is_empty()
            || self.binding_namespace_leases.callback_count.load(std::sync::atomic::Ordering::Acquire) != 0)
            && super::super::module_utils::lowered_reaches_callable(&incoming, &|callable| callable.has_binding_lease_state())
        {
            return Ok(RootUpdate::Declined(incoming));
        }
        crate::runtime::eval::lowered_ops::normalize_binding_item(&mut incoming);
        let mut resources = crate::runtime::eval::ResourceTransferWorklist::default();
        if !self.owned_scope_counts.is_empty() {
            self.collect_lowered_resources(&incoming, &mut resources);
        }
        let (_, stored) = Arc::get_mut(&mut self.binding_values)
            .and_then(|store| store.entries.get_index_mut(handle))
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
            && stored.mutable && self.binding_values.graph.is_empty()
        {
            let (_, stored) = Arc::make_mut(&mut self.binding_values).entries.get_index_mut(handle).expect("cloned binding map retains indices");
            stored.value = slots[slot].clone();
            stored.revision = stored.revision.wrapping_add(1);
            binding.write_revision = stored.revision;
            binding.map_in_store = false;
            if self.root_refresh_pending {
                root.clear_fault(slot);
                self.root_refresh_pending = !current || !root.faults.is_empty();
            }
            self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
            if current { root.scope_revision = self.scope_write_revision; }
            return Ok(());
        }
        let identity = binding.identity.clone();
        let value = crate::runtime::eval::lowered_ops::stored_binding_value(std::mem::replace(&mut slots[slot], LoweredValue::Unit));
        slots[slot] = value.clone();
        self.assign_binding_identity(&identity, value, span)?;
        let root = self.indexed_root_slots.as_mut().expect("assignment retains the driver frame");
        let binding = root.bindings[slot].as_mut().expect("root slot was resolved");
        let (_, entry) = self.binding_values.get_index(handle).expect("assignment retains binding indices");
        binding.write_revision = entry.revision;
        if binding.map_in_store {
            if matches!(entry.value, LoweredValue::Map(_)) {
                slots[slot] = LoweredValue::CanonicalMapSlot;
            } else {
                binding.map_in_store = false;
            }
        }
        root.clear_fault(slot);
        if current { root.scope_revision = self.scope_write_revision; }
        self.root_refresh_pending = !current || !root.faults.is_empty();
        Ok(())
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
        if identity != &binding.identity { return Err(RootRefreshFault::Missing); }
        if binding.map_in_store && entry.mutable && matches!(&entry.value, LoweredValue::Map(_)) {
            *slot = LoweredValue::CanonicalMapSlot;
            binding.write_revision = entry.revision;
            return Ok(());
        }
        let stored = self.binding_by_identity(identity).ok_or(RootRefreshFault::Missing)?;
        let value = lowered_binding_for_kind(&stored.value, binding.kind).ok_or_else(|| RootRefreshFault::WrongType {
            revision: stored.revision, actual: stored.value.type_name(),
        })?;
        *slot = Self::share_indexed_root_value(value);
        binding.write_revision = stored.revision;
        binding.map_in_store = false;
        Ok(())
    }

}
