use super::{
    Arc, AssignOp, Binding, ControlFlow, Evaluator, ExprView, Flow, FullDriverTag, FullExecution,
    FullTag, LoweredFunctionKey, LoweredTopLevelSlot, LoweredType, LoweredTypeCheck, LoweredValue,
    RecordMap, RuntimeError, Span, StmtFlow, Type, Value,
    bind_lowered_comp_target, compound_assignment_value, indexed_error, indexed_value,
    lowered_stmt_flow_to_flow, lowered_type_name,
    lowered_value_from_runtime_any, runtime_error_from_value,
    ValueView, value_matches_static_type,
};
use crate::runtime::eval::lowered_ops::{lowered_binding_for_kind, lowered_is_empty_record};
use crate::symbol::QualifiedName;
use crate::runtime::eval::indexed::full::schema::{DriverPayloadView, StmtView};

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
        }
        let previous_root_slots = self
            .indexed_root_slots
            .replace(super::super::super::IndexedRootSlots {
                address: slots.as_ptr() as usize,
                scope_revision: self.scope_write_revision,
                bindings: top_level_slots
                    .iter()
                    .filter(|slot| slot.mutable)
                    .map(|slot| (slot.clone(), Some(slots[slot.slot].clone())))
                    .collect(),
            });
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
                    self.define(target, identity, Binding { value, mutable });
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

    pub(super) fn indexed_root_value_unchanged(value: &LoweredValue, previous: &LoweredValue) -> bool {
        match (value, previous) {
            (LoweredValue::SharedList(value), LoweredValue::SharedList(previous)) => {
                Arc::ptr_eq(value, previous)
            }
            (LoweredValue::Map(value), LoweredValue::Map(previous)) => Arc::ptr_eq(value, previous),
            (LoweredValue::Record(value), LoweredValue::Record(previous)) => {
                Arc::ptr_eq(value, previous)
            }
            (LoweredValue::RecordVec(value), LoweredValue::RecordVec(previous)) => {
                Arc::ptr_eq(value, previous)
            }
            _ => value == previous,
        }
    }

    /// Whether an expression that reads only slots must still synchronize the
    /// script's root bindings first: scopes were written since the last
    /// synchronization, or a signal hook or trace may read bindings mid-run.
    pub(super) fn indexed_root_publication_pending(&self) -> bool {
        self.trace_enabled
            || !self.signal_hooks.is_empty()
            || self
                .indexed_root_slots
                .as_ref()
                .is_some_and(|root| root.scope_revision != self.scope_write_revision)
    }

    pub(super) fn indexed_root_statement_reads_only_slots(
        &self,
        execution: &FullExecution<'_>,
        statement: u32,
        slots: &[LoweredValue],
        span: Span,
    ) -> Result<bool, RuntimeError> {
        if self.force_frames {
            return Ok(false);
        }
        let (tag, payload) = indexed_value(execution.instruction_id(statement), span)?;
        if !matches!(tag, FullTag::StmtAssign | FullTag::StmtLet | FullTag::StmtIf | FullTag::StmtIfBool) {
            return Ok(false);
        }
        let value = match StmtView::decode(execution, tag, payload)
            .map_err(|error| indexed_error(error, span))?
        {
            StmtView::Assign { value, .. } => value.raw(),
            StmtView::Let { value, .. } => return Ok(execution.is_in_place(value.raw())),
            StmtView::If { branches, .. } => {
                for branch in branches {
                    let (condition, _) = branch.map_err(|error| indexed_error(error, span))?;
                    if !execution.is_in_place(condition.raw()) {
                        return Ok(false);
                    }
                }
                return Ok(true);
            }
            StmtView::IfBool { branches, .. } => {
                for branch in branches {
                    let (condition, _) = branch.map_err(|error| indexed_error(error, span))?;
                    if !execution.is_in_place(condition.raw()) {
                        return Ok(false);
                    }
                }
                return Ok(true);
            }
            _ => unreachable!("statement tag has its typed view"),
        };
        if execution.is_in_place(value) {
            return Ok(true);
        }
        let (tag, payload) = indexed_value(execution.instruction_id(value), span)?;
        if tag != FullTag::ExprMethod || execution.registered_call_plan(value).is_some() {
            return Ok(false);
        }
        let ExprView::Method { receiver, name, args, .. } = ExprView::decode(execution, tag, payload)
            .map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("method tag has a method view")
        };
        if !matches!(&*name, "push" | "extend") || !execution.is_in_place(receiver.raw()) {
            return Ok(false);
        }
        let (tag, payload) = indexed_value(execution.instruction_id(receiver.raw()), span)?;
        let ExprView::Param(slot) = ExprView::decode(execution, tag, payload)
            .map_err(|error| indexed_error(error, span))?
        else {
            return Ok(false);
        };
        if !matches!(slots.get(slot), Some(LoweredValue::List(_) | LoweredValue::SharedList(_))) {
            return Ok(false);
        }
        for arg in args {
            let arg = arg.map_err(|error| indexed_error(error, span))?;
            if !execution.is_in_place(arg.raw()) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn reclaim_indexed_root_slot(&mut self, slots: &[LoweredValue], slot: usize) {
        let Some(root) = self
            .indexed_root_slots
            .as_mut()
            .filter(|root| root.address == slots.as_ptr() as usize)
        else {
            return;
        };
        let Some((binding, previous)) = root
            .bindings
            .iter_mut()
            .find(|(binding, _)| binding.slot == slot)
        else {
            return;
        };
        if previous.take().is_none() {
            return;
        }
        if let Some(identity) = &binding.runtime_identity
            && let Some(bindings) = Arc::get_mut(&mut self.binding_values)
            && let Some(stored) = bindings.get_mut(identity)
            && super::lowered_shares_backing(&stored.value, &slots[slot])
        {
            stored.value = LoweredValue::Unit;
        }
    }

    /// Whether `slot` holds a script binding that is also visible through scopes.
    pub(super) fn indexed_root_binds(&self, slots: &[LoweredValue], slot: usize) -> bool {
        self.indexed_root_slots.as_ref().is_some_and(|root| {
            root.address == slots.as_ptr() as usize
                && root
                    .bindings
                    .iter()
                    .any(|(binding, _)| binding.slot == slot)
        })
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
        let result = (|| {
            let scope_changed = root.scope_revision != self.scope_write_revision;
            for (binding, previous) in &mut root.bindings {
                let slot = &mut slots[binding.slot];
                if !previous
                    .as_ref()
                    .is_some_and(|previous| Self::indexed_root_value_unchanged(slot, previous))
                {
                    *slot =
                        Self::share_indexed_root_value(std::mem::replace(slot, LoweredValue::Unit));
                    let value = slot.clone();
                    let identity = binding.runtime_identity.as_ref().ok_or_else(|| {
                        RuntimeError::new(
                            "indexed-ir",
                            "driver slot has no lexical binding identity",
                        )
                        .with_span(span)
                    })?;
                    self.assign_binding_identity(identity, value, span)?;
                } else if scope_changed {
                    let identity = binding.runtime_identity.as_ref().ok_or_else(|| {
                        RuntimeError::new(
                            "indexed-ir",
                            "driver slot has no lexical binding identity",
                        )
                        .with_span(span)
                    })?;
                    let stored = self.binding_by_identity(identity).ok_or_else(|| {
                        RuntimeError::new(
                            "unknown-name",
                            format!("unknown captured binding `{}`", binding.name),
                        )
                        .with_span(span)
                    })?;
                    let value = lowered_binding_for_kind(&stored.value, binding.kind).ok_or_else(|| {
                        RuntimeError::new(
                            "type-error",
                            format!("driver binding `{}` no longer matches its checked type", binding.name),
                        )
                        .with_span(span)
                    })?;
                    *slot = Self::share_indexed_root_value(value);
                } else if matches!(slot, LoweredValue::Path(_)) {
                    continue;
                }
                *previous = Some(slot.clone());
            }
            root.scope_revision = self.scope_write_revision;
            Ok(())
        })();
        self.indexed_root_slots = Some(root);
        result
    }
}
