use super::{
    Evaluator, ControlFlow, LoweredFunctionKey, LoweredValue,
    NativeArgumentValues, RuntimeError, RuntimeOp, Span, TraceKind, TracePayload,
    lowered_value_from_runtime_any, utils_cache_key,
};
use crate::runtime::eval::lower::take_shared;
use crate::runtime::eval::type_view::{CallableContractView, ContractPath, RetainedValueContract, ValueView, value_matches_type_with_contract_paths};
use crate::runtime::value::Value;
use crate::sema::types::Type;

use crate::runtime::eval::indexed::full::{FullProgram, PreparedInvocationBindings};
use std::sync::Arc;
use std::hash::{Hash, Hasher};

#[derive(Clone)]
pub(in crate::runtime::eval) struct UtilsCacheKey {
    program: Arc<FullProgram>,
    target: usize,
    invocation: PreparedInvocationBindings,
    arguments: String,
}

impl PartialEq for UtilsCacheKey {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.program, &other.program) && self.target == other.target
            && self.invocation == other.invocation && self.arguments == other.arguments
    }
}
impl Eq for UtilsCacheKey {}
impl Hash for UtilsCacheKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.program).hash(state);
        self.target.hash(state);
        self.arguments.hash(state);
    }
}

impl UtilsCacheKey {
    pub(in crate::runtime::eval) fn new(
        program: Arc<FullProgram>, target: usize, invocation: PreparedInvocationBindings, arguments: String,
    ) -> Self { Self { program, target, invocation, arguments } }
}

pub(super) fn utils_cache_arguments(
    mut values: NativeArgumentValues, span: Span,
) -> Result<(LoweredValue, Vec<LoweredValue>, String), RuntimeError> {
    let callee = values.remove(0);
    let function = match &callee {
        LoweredValue::Callable(function) => function.identity(),
        other => return Err(RuntimeError::new("type-error", format!("utils.cache expected a callable, found {}", other.type_name())).with_span(span)),
    };
    let args = if values.is_empty() { Vec::new() } else {
        let Some(args) = values.remove(0).into_list_items() else {
            return Err(RuntimeError::new("type-error", "utils.cache expected List args").with_span(span));
        };
        args
    };
    let runtime = args.iter().cloned().map(LoweredValue::into_value).collect::<Vec<_>>();
    let key = utils_cache_key(&function.display_name(), &runtime).map_err(|bad_type| {
        RuntimeError::new("cache-key-error", format!("args contains a {bad_type}, which cannot be used as a cache key")).with_span(span)
    })?;
    Ok((callee, args, key))
}

fn has_program_record_keys(value: &LoweredValue) -> bool {
    match value {
        LoweredValue::RecordVec(fields) => fields.iter().any(|(name, value)| !name.is_preloaded() || has_program_record_keys(value)),
        LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields.values().any(has_program_record_keys),
        LoweredValue::List(items) => items.iter().any(has_program_record_keys),
        LoweredValue::SharedList(items) => items.iter().any(has_program_record_keys),
        LoweredValue::StatsBlob(stats) => stats.blobs.values().any(has_program_record_keys),
        LoweredValue::Map(fields) => fields.values().any(has_program_record_keys),
        LoweredValue::Tag(tag) => tag.fields.iter().any(has_program_record_keys),
        LoweredValue::ResultOk(item) => has_program_record_keys(item),
        _ => false,
    }
}

pub(super) fn own_cross_program_record_keys(value: &mut LoweredValue) {
    if !has_program_record_keys(value) { return; }
    if let LoweredValue::RecordVec(fields) = value
        && fields.iter().any(|(name, _)| !name.is_preloaded())
    {
        let entries = take_shared(std::mem::take(fields)).into_iter().map(|(name, mut item)| {
            own_cross_program_record_keys(&mut item);
            (name.as_str().into_arc(), item)
        }).collect();
        *value = LoweredValue::Record(Arc::new(entries));
    } else {
        value.visit_children_mut(&mut own_cross_program_record_keys, &mut |_| {});
    }
}

pub(super) fn has_unowned_callable(value: &LoweredValue) -> bool {
    match value {
        LoweredValue::Callable(callable) => callable.module_generation().is_none(),
        LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields.values().any(has_unowned_callable),
        LoweredValue::RecordVec(fields) => fields.iter().any(|(_, value)| has_unowned_callable(value)),
        LoweredValue::List(values) => values.iter().any(has_unowned_callable),
        LoweredValue::SharedList(values) => values.iter().any(has_unowned_callable),
        LoweredValue::Map(values) => values.values().any(has_unowned_callable),
        LoweredValue::Stream(stream) => stream.items.iter().any(|item| runtime_has_unowned_callable(&item.value)),
        LoweredValue::Tag(tag) => tag.fields.iter().any(has_unowned_callable),
        LoweredValue::ResultOk(value) => has_unowned_callable(value),
        LoweredValue::ResultErr(value) | LoweredValue::Error(value) => runtime_has_unowned_callable(value),
        _ => false,
    }
}

fn runtime_has_unowned_callable(value: &Value) -> bool {
    value.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if callable.module_generation().is_none()))
}

pub(super) fn error_has_unowned_callable(error: &RuntimeError) -> bool {
    if error.payload.is_empty() && error.cause.is_none() { return false; }
    error.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if callable.module_generation().is_none()))
}

pub(in crate::runtime::eval) fn internalize_binding_value(value: &mut Value, edges: &mut Vec<u64>) {
    if !matches!(value, Value::Callable(_) | Value::List(_) | Value::Map(_) | Value::Stream(_)
        | Value::Record(_) | Value::Module(_) | Value::Tag { .. } | Value::Result(_) | Value::Error(_) | Value::RunError(_)) { return; }
    if !value.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if callable.has_binding_lease_state())) { return; }
    match value {
        Value::Callable(callable) => if let Some(namespace) = callable.internalize_binding_lease() { edges.push(namespace); },
        Value::List(values) => for value in values { internalize_binding_value(value, edges); },
        Value::Map(values) => for value in values.values_mut() { internalize_binding_value(value, edges); },
        Value::Stream(stream) => for item in &mut stream.items { internalize_binding_value(&mut item.value, edges); },
        Value::Record(fields) | Value::Module(fields) => fields.for_each_value_mut(|value| internalize_binding_value(value, edges)),
        Value::Tag { fields, .. } => for value in fields { internalize_binding_value(value, edges); },
        Value::Result(crate::runtime::value::ResultValue::Ok(value) | crate::runtime::value::ResultValue::Err(value)) => internalize_binding_value(value, edges),
        Value::Error(_) | Value::RunError(_) => {
            let mut current = value;
            loop {
                let cause = match current {
                    Value::Error(error) => {
                        error.payload.for_each_value_mut(|value| internalize_binding_value(value, edges));
                        &mut error.cause
                    }
                    Value::RunError(error) => &mut error.cause,
                    _ => { internalize_binding_value(current, edges); return; }
                };
                let Some(cause) = cause else { return; };
                current = cause.as_value_mut();
            }
        }
        _ => {}
    }
}

pub(super) fn lowered_reaches_callable(value: &LoweredValue, matches: &impl Fn(&crate::runtime::value::CallableValue) -> bool) -> bool {
    lowered_any_callable(value, &mut |callable| matches(callable))
}

fn lowered_any_callable(value: &LoweredValue, matches: &mut impl FnMut(&crate::runtime::value::CallableValue) -> bool) -> bool {
    fn runtime(
        value: &Value, matches: &mut impl FnMut(&crate::runtime::value::CallableValue) -> bool,
    ) -> bool {
        value.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if matches(callable)))
    }
    match value {
        LoweredValue::Callable(callable) => matches(callable),
        LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields.values().any(|value| lowered_any_callable(value, matches)),
        LoweredValue::RecordVec(fields) => fields.iter().any(|(_, value)| lowered_any_callable(value, matches)),
        LoweredValue::StatsBlob(stats) => stats.blobs.values().any(|value| lowered_any_callable(value, matches)),
        LoweredValue::List(values) => values.iter().any(|value| lowered_any_callable(value, matches)),
        LoweredValue::SharedList(values) => values.iter().any(|value| lowered_any_callable(value, matches)),
        LoweredValue::Map(values) => values.values().any(|value| lowered_any_callable(value, matches)),
        LoweredValue::Stream(stream) => stream.items.iter().any(|item| runtime(&item.value, matches)),
        LoweredValue::Tag(tag) => tag.fields.iter().any(|value| lowered_any_callable(value, matches)),
        LoweredValue::ResultOk(value) => lowered_any_callable(value, matches),
        LoweredValue::ResultErr(value) | LoweredValue::Error(value) => runtime(value, matches),
        _ => false,
    }
}

pub(super) fn internal_map_entry_namespaces(value: &LoweredValue) -> smallvec::SmallVec<[u64; 4]> {
    let mut owners = smallvec::SmallVec::new();
    lowered_any_callable(value, &mut |callable| {
        if let Some(namespace) = callable.internal_binding_namespace() { owners.push(namespace); }
        false
    });
    owners.sort_unstable();
    owners.dedup();
    owners
}

pub(super) fn retain_map_edit_external_leases(
    value: &LoweredValue,
) -> smallvec::SmallVec<[Arc<crate::runtime::eval::BindingNamespaceLease>; 4]> {
    let mut leases = smallvec::SmallVec::new();
    lowered_any_callable(value, &mut |callable| {
        if let Some(lease) = callable.binding_lease()
            && !leases.iter().any(|held| Arc::ptr_eq(held, lease))
        {
            leases.push(Arc::clone(lease));
        }
        false
    });
    leases
}

pub(in crate::runtime::eval) fn internalize_lowered_binding_value(value: &mut LoweredValue, edges: &mut impl Extend<u64>) {
    if !lowered_reaches_callable(value, &|callable| callable.has_binding_lease_state()) { return; }
    if let LoweredValue::Callable(callable) = value {
        if let Some(namespace) = callable.internalize_binding_lease() { edges.extend([namespace]); }
        return;
    }
    let mut runtime_edges = Vec::new();
    value.visit_children_mut(
        &mut |value| internalize_lowered_binding_value(value, edges),
        &mut |value| internalize_binding_value(value, &mut runtime_edges),
    );
    edges.extend(runtime_edges);
}

struct ModuleCallableInstance {
    program: Arc<FullProgram>,
    function: LoweredFunctionKey,
    expected: crate::sema::types::TypedCallable,
    requirement: Option<crate::sema::check::CheckedCallableContract>,
    bindings: PreparedInvocationBindings,
}

struct ActualCallableTarget<'a> {
    program: &'a FullProgram,
    function: usize,
    invocation: Option<&'a PreparedInvocationBindings>,
}

fn owned_ground_declaration(
    target: &ActualCallableTarget<'_>, callable: &crate::runtime::value::CallableValue,
) -> Option<crate::sema::check::CheckedCallableContract> {
    use crate::sema::constants::{SchemaComponent, SchemaExpectation};
    let program = target.program;
    program.symbol_owner().with_current(|| {
        let identity = callable.dispatch_identity();
        let key = identity.as_name().map(LoweredFunctionKey::Name)
            .or_else(|| identity.as_qualified().map(LoweredFunctionKey::Qualified))?;
        let kind = callable.kind();
        let sig = program.verified_callable_type(key, kind)?;
        let (parameters, result) = program.verified_ground_schemas(key, kind)?;
        if parameters.len() != sig.params.len() { return None; }
        let mut context = SchemaExpectation::default();
        for (parameter, schema) in sig.params.iter().zip(parameters) {
            if let Some(schema) = schema { context.insert_child(SchemaComponent::CallableParameter(parameter.name), schema); }
        }
        if let Some(schema) = result { context.insert_child(SchemaComponent::CallableReturn, schema); }
        let mut identities = std::collections::BTreeMap::new();
        let mut pending = vec![&context];
        while let Some(schema) = pending.pop() {
            for instance in &schema.instances {
                identities.insert(instance.definition, program.owned_schema_identity(instance.definition)?.clone());
            }
            pending.extend(schema.children.values());
        }
        crate::sema::check::CheckedCallableContract::module_requirement(
            &crate::sema::types::TypedCallable { kind, sig }, &context, Arc::new(identities), program.symbol_owner().clone(),
        )
    })
}

impl Evaluator {
    pub(super) fn retain_runtime_error_callable_owners(&self, owner: &Arc<FullProgram>, error: &mut RuntimeError, span: Span) -> Result<(), RuntimeError> {
        if !error_has_unowned_callable(error) { return Ok(()); }
        self.retain_runtime_record_owners(owner, &mut error.payload, span)?;
        if let Some(cause) = &mut error.cause && runtime_has_unowned_callable(cause.as_value()) {
            self.retain_runtime_callable_owners(owner, cause.as_value_mut(), span)?;
        }
        Ok(())
    }
    pub(in crate::runtime::eval) fn promote_lowered_binding_value(&self, value: &mut LoweredValue) {
        if !lowered_reaches_callable(value, &|callable| callable.internal_binding_namespace().is_some()) { return; }
        if let LoweredValue::Callable(callable) = value {
            if let Some(namespace) = callable.internal_binding_namespace() {
                assert!(callable.instance().is_some_and(|instance| instance.program.binding_namespace() == namespace));
                callable.retain_binding_lease(Arc::new(self.retain_callback_namespace(namespace)));
            }
            return;
        }
        value.visit_children_mut(
            &mut |value| self.promote_lowered_binding_value(value),
            &mut |value| self.promote_binding_value(value),
        );
    }

    pub(in crate::runtime::eval) fn promote_binding_value(&self, value: &mut Value) {
        if !value.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if callable.internal_binding_namespace().is_some())) { return; }
        match value {
            Value::Callable(callable) => if let Some(namespace) = callable.internal_binding_namespace() {
                assert!(callable.instance().is_some_and(|instance| instance.program.binding_namespace() == namespace));
                callable.retain_binding_lease(Arc::new(self.retain_callback_namespace(namespace)));
            },
            Value::List(values) => for value in values { self.promote_binding_value(value); },
            Value::Map(values) => for value in values.values_mut() { self.promote_binding_value(value); },
            Value::Stream(stream) => for item in &mut stream.items { self.promote_binding_value(&mut item.value); },
            Value::Record(fields) | Value::Module(fields) => fields.for_each_value_mut(|value| self.promote_binding_value(value)),
            Value::Tag { fields, .. } => for value in fields { self.promote_binding_value(value); },
            Value::Result(crate::runtime::value::ResultValue::Ok(value) | crate::runtime::value::ResultValue::Err(value)) => self.promote_binding_value(value),
            Value::Error(_) | Value::RunError(_) => {
                let mut current = value;
                loop {
                    let cause = match current {
                        Value::Error(error) => {
                            error.payload.for_each_value_mut(|value| self.promote_binding_value(value));
                            &mut error.cause
                        }
                        Value::RunError(error) => &mut error.cause,
                        _ => { self.promote_binding_value(current); return; }
                    };
                    let Some(cause) = cause else { return; };
                    current = cause.as_value_mut();
                }
            }
            _ => {}
        }
    }

    pub(super) fn retain_cross_program_values(
        &self, owner: &Arc<FullProgram>, target: &FullProgram, values: &mut [LoweredValue], span: Span,
    ) -> Result<(), RuntimeError> {
        if std::ptr::eq(owner.as_ref(), target) { return Ok(()); }
        for value in values {
            own_cross_program_record_keys(value);
            self.retain_forwarded_callable_owners(owner, value, span)?;
        }
        Ok(())
    }

    pub(super) fn retain_forwarded_callable_owners(
        &self, owner: &Arc<FullProgram>, value: &mut LoweredValue, span: Span,
    ) -> Result<(), RuntimeError> {
        if !has_unowned_callable(value) { return Ok(()); }
        match value {
            LoweredValue::Callable(callable) => self.retain_forwarded_callable(owner, callable, span)?,
            LoweredValue::Record(fields) | LoweredValue::Module(fields) => for value in Arc::make_mut(fields).values_mut() { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::RecordVec(fields) => for (_, value) in Arc::make_mut(fields) { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::List(values) => for value in values {
            own_cross_program_record_keys(value);
            self.retain_forwarded_callable_owners(owner, value, span)?;
        },
            LoweredValue::SharedList(values) => for value in Arc::make_mut(values) { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::Map(values) => for value in Arc::make_mut(values).values_mut() { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::Stream(stream) => for item in &mut stream.items { self.retain_runtime_callable_owners(owner, &mut item.value, span)?; },
            LoweredValue::Tag(tag) => for value in &mut tag.fields { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::ResultOk(value) => self.retain_forwarded_callable_owners(owner, value, span)?,
            LoweredValue::ResultErr(value) | LoweredValue::Error(value) => self.retain_runtime_callable_owners(owner, value, span)?,
            _ => {}
        }
        Ok(())
    }

    fn retain_forwarded_callable(
        &self, owner: &Arc<FullProgram>, callable: &mut crate::runtime::value::CallableValue, span: Span,
    ) -> Result<(), RuntimeError> {
        if callable.module_generation().is_some() { return Ok(()); }
        if let Some(instance) = callable.instance() {
            let program = Arc::clone(&instance.program);
            let function = instance.function;
            if callable.binding_lease().is_none() {
                let lease = Arc::new(self.retain_callback_namespace(program.binding_namespace()));
                callable.retain_binding_lease(lease);
            }
            self.retain_callable_logical_owner(callable, &program, function, span)?;
            return Ok(());
        }
        let identity = callable.dispatch_identity();
        let mut function = identity.as_name().map(LoweredFunctionKey::Name)
            .or_else(|| identity.as_qualified().map(LoweredFunctionKey::Qualified))
            .ok_or_else(|| RuntimeError::new("indexed-ir", "callable identity is not interned").with_span(span))?;
        let kind = callable.kind();
        let mut program = Arc::clone(owner);
        if program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?.is_none()
            && let LoweredFunctionKey::Qualified(name) = function
            && let Some(dynamic) = self.indexed_dynamic_functions.get(&name)
            && dynamic.kind == kind
        {
            program = Arc::clone(&dynamic.program);
            function = dynamic.function;
        }
        let target = program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "forwarded callable owner is missing").with_span(span))?;
        if program.function_requires_invocation(target.index()).map_err(|error| super::indexed_run::indexed_error(error, span))? {
            return Err(RuntimeError::new("indexed-ir", "generic callable has no checked invocation instance").with_span(span));
        }
        let identity = match function {
            LoweredFunctionKey::Name(name) => crate::runtime::value::FunctionName::name(name),
            LoweredFunctionKey::Qualified(name) => crate::runtime::value::FunctionName::qualified(name),
        };
        let lease = Arc::new(self.retain_callback_namespace(program.binding_namespace()));
        let owner = Arc::clone(&program);
        let prepared = Arc::new(crate::runtime::eval::PreparedCallable {
            program, function, kind,
            state: crate::runtime::eval::PreparedCallableState::Instance(PreparedInvocationBindings::default()),
            binding_lease: None, declaration: None,
        });
        *callable = callable.reprepare_with_identity(identity, prepared);
        callable.retain_binding_lease(lease);
        self.retain_callable_logical_owner(callable, &owner, function, span)?;
        Ok(())
    }

    fn retain_callable_logical_owner(&self, callable: &mut crate::runtime::value::CallableValue, program: &Arc<FullProgram>, function: LoweredFunctionKey, span: Span) -> Result<(), RuntimeError> {
        if let Some(identity) = program.dynamic_callable_identity(function, callable.kind()).map_err(|error| super::indexed_run::indexed_error(error, span))? {
            if let Some(declaration) = identity.declaration() { callable.retain_declaration(declaration); }
        }
        Ok(())
    }

    fn retain_runtime_callable_owners(&self, owner: &Arc<FullProgram>, value: &mut Value, span: Span) -> Result<(), RuntimeError> {
        if !runtime_has_unowned_callable(value) { return Ok(()); }
        match value {
            Value::Callable(callable) => self.retain_forwarded_callable(owner, callable, span)?,
            Value::List(values) => for value in values { self.retain_runtime_callable_owners(owner, value, span)?; },
            Value::Map(values) => for value in values.values_mut() { self.retain_runtime_callable_owners(owner, value, span)?; },
            Value::Stream(stream) => for item in &mut stream.items { self.retain_runtime_callable_owners(owner, &mut item.value, span)?; },
            Value::Record(fields) | Value::Module(fields) => self.retain_runtime_record_owners(owner, fields, span)?,
            Value::Tag { fields, .. } => for value in fields { self.retain_runtime_callable_owners(owner, value, span)?; },
            Value::Result(crate::runtime::value::ResultValue::Ok(value) | crate::runtime::value::ResultValue::Err(value)) => self.retain_runtime_callable_owners(owner, value, span)?,
            Value::Error(_) | Value::RunError(_) => self.retain_error_chain_owners(owner, value, span)?,
            _ => {}
        }
        Ok(())
    }

    fn retain_error_chain_owners(&self, owner: &Arc<FullProgram>, value: &mut Value, span: Span) -> Result<(), RuntimeError> {
        let mut current = value;
        loop {
            let cause = match current {
                Value::Error(error) => {
                    self.retain_runtime_record_owners(owner, &mut error.payload, span)?;
                    &mut error.cause
                }
                Value::RunError(error) => &mut error.cause,
                _ => return self.retain_runtime_callable_owners(owner, current, span),
            };
            let Some(cause) = cause else { return Ok(()); };
            current = cause.as_value_mut();
        }
    }

    fn retain_runtime_record_owners(&self, owner: &Arc<FullProgram>, fields: &mut crate::runtime::value::RecordMap, span: Span) -> Result<(), RuntimeError> {
        if !fields.values().any(runtime_has_unowned_callable) { return Ok(()); }
        let mut result = Ok(());
        fields.for_each_value_mut(|value| {
            if result.is_ok() { result = self.retain_runtime_callable_owners(owner, value, span); }
        });
        result
    }

    fn actual_callable_target<'a>(
        &'a self, context: Option<&'a FullProgram>, value: super::ValueView<'a>, span: Span,
    ) -> Result<Option<ActualCallableTarget<'a>>, RuntimeError> {
        let callable = match value {
            super::ValueView::Runtime(Value::Callable(callable)) | super::ValueView::Lowered(LoweredValue::Callable(callable)) => callable,
            _ => return Ok(None),
        };
        let kind = callable.kind();
        let identity = callable.dispatch_identity();
        let mut function = identity.as_name().map(LoweredFunctionKey::Name)
            .or_else(|| identity.as_qualified().map(LoweredFunctionKey::Qualified))
            .ok_or_else(|| RuntimeError::new("indexed-ir", "callable identity is not interned").with_span(span))?;
        let (program, invocation) = if let Some(instance) = callable.instance() {
            if instance.kind != kind || instance.function != function {
                return Err(RuntimeError::new("indexed-ir", "prepared callable identity disagrees with its owner").with_span(span));
            }
            (instance.program.as_ref(), instance.applications())
        } else {
            let mut program = context;
            let present = match program {
                Some(program) => program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?.is_some(),
                None => false,
            };
            if !present && let LoweredFunctionKey::Qualified(name) = function
                && let Some(dynamic) = self.indexed_dynamic_functions.get(&name)
            {
                if dynamic.kind != kind { return Err(RuntimeError::new("indexed-ir", "callable kind differs from its dynamic target").with_span(span)); }
                program = Some(&dynamic.program);
                function = dynamic.function;
            }
            (program.ok_or_else(|| RuntimeError::new("indexed-ir", "callable has no owning program").with_span(span))?, None)
        };
        let function = program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "callable signature target is absent").with_span(span))?.index();
        Ok(Some(ActualCallableTarget { program, function, invocation }))
    }

    pub(in crate::runtime::eval) fn retained_callable_lacks_instance(
        &self, context: Option<&FullProgram>, value: super::ValueView<'_>, span: Span,
    ) -> Result<bool, RuntimeError> {
        let Some(target) = self.actual_callable_target(context, value, span)? else { return Ok(false) };
        if target.invocation.is_some() { return Ok(false); }
        target.program.function_requires_invocation(target.function).map_err(|error| super::indexed_run::indexed_error(error, span))
    }

    pub(in crate::runtime::eval) fn module_export_schema_requirement<'r>(
        &self, context: Option<&FullProgram>, value: ValueView<'_>, requirement: Option<&'r crate::sema::check::CheckedCallableContract>, span: Span,
    ) -> Result<Option<&'r crate::sema::check::CheckedCallableContract>, RuntimeError> {
        let Some(requirement) = requirement else { return Ok(None) };
        if requirement.names_schema_instance_arguments() { return Ok(Some(requirement)); }
        let (ValueView::Runtime(Value::Callable(callable)) | ValueView::Lowered(LoweredValue::Callable(callable))) = value else { return Ok(None) };
        let Some(target) = self.actual_callable_target(context, value, span)? else { return Ok(None) };
        if !target.program.function_requires_invocation(target.function).map_err(|error| super::indexed_run::indexed_error(error, span))? {
            return Ok(None);
        }
        let scheme = callable.identity().as_qualified().and_then(|name| self.indexed_dynamic_functions.get(&name)).and_then(|dynamic| dynamic.scheme.as_deref());
        Ok(specialization_retains_schema(requirement, scheme).then_some(requirement))
    }

    /// A callable export keeps every requirement a generalized export needs,
    /// and also one where the contract or the export names a retained
    /// schema; where neither does, the ground types imply every schema and
    /// the entry is checked by type alone.
    pub(in crate::runtime::eval) fn value_callable_schema_requirement<'r>(
        &self, context: Option<&FullProgram>, value: ValueView<'_>, requirement: Option<&'r crate::sema::check::CheckedCallableContract>, span: Span,
    ) -> Result<Option<&'r crate::sema::check::CheckedCallableContract>, RuntimeError> {
        if let Some(requirement) = self.module_export_schema_requirement(context, value, requirement, span)? { return Ok(Some(requirement)); }
        let declaration = match value {
            ValueView::Runtime(Value::Callable(callable)) | ValueView::Lowered(LoweredValue::Callable(callable))
                if callable.module_generation().is_none() => {
                    let Some(requirement) = requirement else { return Ok(None); };
                    if requirement.keeps_schemas_of(None) { return Ok(Some(requirement)); }
                    let Some(target) = self.actual_callable_target(context, value, span)? else { return Ok(None); };
                    if !target.program.function_is_ground(target.function) { return Ok(None); }
                    // Absence from the dynamic module ledger tells us nothing
                    // about an owned declaration's schemas. Decode its existing
                    // verified ground signature with the actual owning program.
                    let declaration = owned_ground_declaration(&target, callable);
                    return Ok((declaration.is_none() || requirement.keeps_schemas_of(declaration.as_ref())).then_some(requirement));
                }
            ValueView::Runtime(Value::Callable(callable)) | ValueView::Lowered(LoweredValue::Callable(callable)) => callable.identity().as_qualified()
                .and_then(|name| self.indexed_dynamic_functions.get(&name))
                .and_then(|dynamic| dynamic.checked_contract.as_ref()),
            _ => None,
        };
        Ok(requirement.filter(|requirement| requirement.keeps_schemas_of(declaration)))
    }

    pub(in crate::runtime::eval) fn retained_callable_type(
        &self, context: Option<&FullProgram>, value: super::ValueView<'_>, span: Span,
    ) -> Result<Option<crate::sema::types::TypedCallable>, RuntimeError> {
        let Some(target) = self.actual_callable_target(context, value, span)? else { return Ok(None) };
        if target.invocation.is_none() && target.program.function_requires_invocation(target.function).map_err(|error| super::indexed_run::indexed_error(error, span))? {
            return Err(RuntimeError::new("indexed-ir", "generic callable has no checked invocation instance").with_span(span));
        }
        let empty = PreparedInvocationBindings::default();
        target.program.invocation_callable_type(target.function, target.invocation.unwrap_or(&empty))
            .map(Some).map_err(|error| super::indexed_run::indexed_error(error, span))
    }

    fn specialize_module_callable(
        &self, callable: crate::runtime::value::CallableValue, expected: &crate::sema::types::TypedCallable,
        requirement: Option<&crate::sema::check::CheckedCallableContract>,
        instances: &mut Vec<ModuleCallableInstance>, span: Span,
    ) -> Result<crate::runtime::value::CallableValue, RuntimeError> {
        use crate::sema::constraints::TypeConstraints;
        use crate::sema::types::CallableKind;
        if callable.kind() != expected.kind || expected.kind == CallableKind::Stream { return Ok(callable); }
        let Some(generation) = callable.module_generation() else { return Ok(callable); };
        let (program, function, kind, relationship) = if let Some(prepared) = callable.instance() {
            let crate::runtime::eval::PreparedCallableState::SchemeValue(relationship) = prepared.state else { return Ok(callable); };
            (Arc::clone(&prepared.program), prepared.function, prepared.kind, Some(relationship))
        } else {
            let Some(qualified) = callable.identity().as_qualified() else { return Ok(callable); };
            let Some(dynamic) = self.indexed_dynamic_functions.get(&qualified) else { return Ok(callable); };
            (Arc::clone(&dynamic.program), dynamic.function, dynamic.kind, None)
        };
        let target = program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "external callable target is absent").with_span(span))?.index();
        if let Some(relationship) = relationship {
            program.validate_scheme_callable_target(relationship, target, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?;
        }
        let Some(qualified) = callable.identity().as_qualified() else { return Ok(callable); };
        if let LoweredFunctionKey::Name(name) = function
            && qualified != crate::symbol::QualifiedName::new(generation.namespace, name)
        { return Ok(callable); }
        let Some(dynamic) = self.indexed_dynamic_functions.get(&qualified) else { return Ok(callable); };
        let Some(actual_generation) = dynamic.generation.as_ref().and_then(std::sync::Weak::upgrade) else { return Ok(callable); };
        if !Arc::ptr_eq(&actual_generation, generation) || !Arc::ptr_eq(&dynamic.program, &program)
            || dynamic.function != function || dynamic.kind != kind
        { return Ok(callable); }
        let scheme = dynamic.scheme.as_ref();
        let requirement = requirement.filter(|requirement| specialization_retains_schema(requirement, scheme.map(Arc::as_ref)));
        let identity = match function {
            LoweredFunctionKey::Name(name) => crate::runtime::value::FunctionName::name(name),
            LoweredFunctionKey::Qualified(name) => crate::runtime::value::FunctionName::qualified(name),
        };
        if let Some(instance) = instances.iter().find(|instance|
            Arc::ptr_eq(&instance.program, &program) && instance.function == function && instance.expected == *expected
                && match (instance.requirement.as_ref(), requirement) {
                    (Some(left), Some(right)) => left.same_requirement(right),
                    (None, None) => true,
                    _ => false,
                })
        {
            let prepared = Arc::new(crate::runtime::eval::PreparedCallable {
                program, function, kind, state: crate::runtime::eval::PreparedCallableState::Instance(instance.bindings.clone()), binding_lease: None, declaration: None,
            });
            return Ok(callable.reprepare_with_identity(identity, prepared));
        }
        let Some(scheme) = scheme else { return Ok(callable); };
        if scheme.kind() != expected.kind || scheme.params().len() != expected.sig.params.len()
            || (requirement.is_none() && (scheme.return_schema().is_some_and(|schema| !schema.is_vacuous())
                || scheme.params().iter().any(|parameter| parameter.schema_expectation.as_ref().is_some_and(|schema| !schema.is_vacuous()))))
        { return Ok(callable); }
        let mut constraints = TypeConstraints::default();
        let Ok(instance) = constraints.instantiate_callable(scheme.callable(), 1, span, crate::sema::constraints::CallableApplicationScope::Invocation) else { return Ok(callable); };
        for (actual, expected) in instance.params.iter().zip(&expected.sig.params) {
            if constraints.constrain_annotation(actual, &expected.ty, span).is_err() { return Ok(callable); }
        }
        if constraints.constrain_annotation(&instance.return_type, &expected.sig.return_ty, span).is_err()
            || constraints.solve_callable_applications().is_err() || constraints.solve_sealed_operations().is_err()
            || constraints.solve_wrapper_operations().is_err() || constraints.finish_effect_constraints().is_err()
        { return Ok(callable); }
        let Ok(evidence) = constraints.resolve_call_instantiation(scheme.callable(), &instance) else { return Ok(callable); };
        let bindings = if let Some(requirement) = requirement {
            let Some(declaration) = dynamic.checked_contract.as_ref() else { return Ok(callable); };
            program.external_schema_invocation(target, &evidence, expected, requirement, declaration)
        } else {
            program.external_invocation(target, &evidence, expected)
        };
        let Ok(Some(bindings)) = bindings.map_err(|error| super::indexed_run::indexed_error(error, span)) else { return Ok(callable); };
        instances.push(ModuleCallableInstance { program: Arc::clone(&program), function, expected: expected.clone(), requirement: requirement.cloned(), bindings: bindings.clone() });
        let prepared = Arc::new(crate::runtime::eval::PreparedCallable {
            program, function, kind,
            state: crate::runtime::eval::PreparedCallableState::Instance(bindings),
            binding_lease: None, declaration: None,
        });
        Ok(callable.reprepare_with_identity(identity, prepared))
    }

    fn specialize_module_value(&self, value: LoweredValue, ty: &Type, instances: &mut Vec<ModuleCallableInstance>,
        contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
        path: &mut ContractPath, span: Span) -> Result<LoweredValue, RuntimeError> {
        use crate::sema::constants::SchemaComponent;
        if !ty.contains_typed_callable() && !ty.reaches_module_callable_export() { return Ok(value); }
        Ok(match (value, ty) {
            (LoweredValue::Module(module), Type::Module(contract)) => self.specialize_module_exports(&module, contract, instances, contracts, path, span)?,
            (LoweredValue::Callable(callable), Type::Callable(expected)) => LoweredValue::Callable(self.specialize_module_callable(callable, expected, contracts.get(path.as_slice()), instances, span)?),
            (LoweredValue::Record(fields), Type::Record(types)) => {
                let mut fields = (*fields).clone();
                for (name, ty) in types.iter() {
                    if let Some(value) = fields.get_mut::<str>(name.as_str().as_str()) {
                        path.push(SchemaComponent::Field(*name));
                        *value = self.specialize_module_value(value.clone(), ty, instances, contracts, path, span)?;
                        path.pop();
                    }
                }
                LoweredValue::Record(Arc::new(fields))
            }
            (LoweredValue::RecordVec(fields), Type::Record(types)) => {
                let mut fields = (*fields).clone();
                for (name, value) in &mut fields {
                    if let Some(ty) = types.get(name) {
                        path.push(SchemaComponent::Field(*name));
                        *value = self.specialize_module_value(value.clone(), ty, instances, contracts, path, span)?;
                        path.pop();
                    }
                }
                LoweredValue::RecordVec(Arc::new(fields))
            }
            (LoweredValue::List(values), Type::List(ty)) => {
                path.push(SchemaComponent::Item);
                let result = values.into_iter().map(|value| self.specialize_module_value(value, ty, instances, contracts, path, span)).collect::<Result<_, _>>()?;
                path.pop(); LoweredValue::List(result)
            }
            (LoweredValue::SharedList(values), Type::List(ty)) => {
                path.push(SchemaComponent::Item);
                let result = values.iter().cloned().map(|value| self.specialize_module_value(value, ty, instances, contracts, path, span)).collect::<Result<_, _>>()?;
                path.pop(); LoweredValue::SharedList(Arc::new(result))
            }
            (LoweredValue::Map(values), Type::Map(_, ty)) => {
                path.push(SchemaComponent::Value);
                let result = values.iter().map(|(key, value)| Ok((key.clone(), self.specialize_module_value(value.clone(), ty, instances, contracts, path, span)?))).collect::<Result<_, RuntimeError>>()?;
                path.pop(); LoweredValue::Map(Arc::new(result))
            }
            (value, Type::Optional(ty)) if !matches!(value, LoweredValue::Null) => {
                path.push(SchemaComponent::Optional); let result = self.specialize_module_value(value, ty, instances, contracts, path, span)?; path.pop(); result
            }
            (LoweredValue::ResultOk(value), Type::Result(ty, _)) => {
                path.push(SchemaComponent::Success); let result = self.specialize_module_value(*value, ty, instances, contracts, path, span)?; path.pop(); LoweredValue::ResultOk(Box::new(result))
            }
            (LoweredValue::ResultErr(value), Type::Result(_, ty)) if ty.contains_typed_callable() => {
                let payload = super::lowered_runtime_value(*value, span)?;
                path.push(SchemaComponent::Error);
                let result = self.specialize_module_value(payload, ty, instances, contracts, path, span)?;
                path.pop();
                LoweredValue::ResultErr(Box::new(result.into_value()))
            }
            (value, Type::Validated(validated)) => self.specialize_module_value(value, validated.base(), instances, contracts, path, span)?,
            (value, Type::Union(members)) => {
                let mut chosen = None;
                for (index, member) in members.iter().enumerate() {
                    if self.module_value_matches(ValueView::Lowered(&value), member, span)? { chosen = Some((index, member)); break; }
                }
                match chosen {
                    Some((index, member)) => {
                        path.push(SchemaComponent::UnionMember(index as u32));
                        let result = self.specialize_module_value(value, member, instances, contracts, path, span)?;
                        path.pop();
                        result
                    }
                    None => value,
                }
            }
            (value, _) => value,
        })
    }

    pub(in crate::runtime::eval) fn specialize_module_contract(&self, value: LoweredValue, ty: &Type,
        contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>, span: Span) -> Result<LoweredValue, RuntimeError> {
        self.specialize_module_value(value, ty, &mut Vec::new(), contracts, &mut ContractPath::new(), span)
    }

    fn specialize_module_exports(&self, module: &std::collections::BTreeMap<Arc<str>, LoweredValue>, contract: &crate::sema::types::ModuleType,
        instances: &mut Vec<ModuleCallableInstance>,
        contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
        path: &mut ContractPath, span: Span) -> Result<LoweredValue, RuntimeError> {
        use crate::sema::constants::SchemaComponent;
        let mut module = module.clone();
        for (name, expected) in contract.iter() {
            let Some(value) = module.get_mut::<str>(name.as_str().as_str()) else { continue };
            path.push(SchemaComponent::Field(*name));
            match expected {
                crate::sema::types::ModuleExportType::Value { ty, .. } => {
                    *value = self.specialize_module_value(value.clone(), ty, instances, contracts, path, span)?;
                }
                crate::sema::types::ModuleExportType::Callable { kind, sig, .. } => {
                    let expected = crate::sema::types::TypedCallable { kind: *kind, sig: sig.clone() };
                    let requirement = self.module_export_schema_requirement(self.indexed_program.as_deref(), ValueView::Lowered(value), contracts.get(path.as_slice()), span)?;
                    if let LoweredValue::Callable(callable) = value {
                        *callable = self.specialize_module_callable(callable.clone(), &expected, requirement, instances, span)?;
                    }
                }
                crate::sema::types::ModuleExportType::GenericCallable { .. } => {}
            }
            path.pop();
        }
        Ok(LoweredValue::Module(Arc::new(module)))
    }

    pub(in crate::runtime::eval) fn module_value_matches(
        &self, value: super::ValueView<'_>, ty: &Type, span: Span,
    ) -> Result<bool, RuntimeError> {
        self.module_value_matches_with_contracts(value, ty, &std::collections::BTreeMap::new(), &mut ContractPath::new(), span)
    }

    pub(in crate::runtime::eval) fn module_value_matches_with_contracts(
        &self, value: super::ValueView<'_>, ty: &Type,
        contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>,
        path: &mut ContractPath, span: Span,
    ) -> Result<bool, RuntimeError> {
        let context = self.indexed_program.as_deref();
        let mut proof_error = None;
        let matches = value_matches_type_with_contract_paths(value, ty, path, &mut |value, contract, path| {
            let result = match contract {
                RetainedValueContract::Callable(expected) => self.checked_callable_matches(context, value, expected, contracts.get(path), span),
                RetainedValueContract::GenericCallable(kind) => self.retained_generic_callable_matches(context, value, kind, span),
                RetainedValueContract::SchemeCallable(id) => match context {
                    Some(program) => self.prepared_scheme_callable_matches(program, value, id, span),
                    None => Ok(false),
                },
                RetainedValueContract::Stream(item) => self.module_stream_matches(value, item, span),
                RetainedValueContract::EnvironmentPathList => Ok(value.environment_path_snapshot().is_some()),
            };
            match result {
                Ok(matches) => matches,
                Err(error) => { proof_error = Some(error); false }
            }
        });
        if matches { Ok(true) } else { proof_error.map_or(Ok(false), Err) }
    }

    fn module_stream_matches(&self, value: ValueView<'_>, expected: &Type, span: Span) -> Result<bool, RuntimeError> {
        let Some(stream) = value.stream() else { return Ok(false); };
        if !self.owns_stream(stream) { return Ok(false); }
        if let Some(contract) = &stream.contract {
            return contract.matches(expected).map_err(|error| super::indexed_run::indexed_error(error, span));
        }
        if stream.script.is_some() || stream.source.is_some() {
            return Ok(false);
        }
        for item in &stream.items {
            if !self.module_value_matches(ValueView::Runtime(&item.value), expected, span)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Every pull checks the stream's owner, so only a stream this evaluator
    /// owns can be consumed here.
    fn owns_stream(&self, stream: &crate::runtime::value::StreamValue) -> bool {
        stream.owner().is_some_and(|owner| Arc::ptr_eq(&owner.evaluator, &self.resource_owner))
    }

    /// Whether `value` holds a stream another evaluator owns, such as one a
    /// module made while `module.load` ran it.
    pub(in crate::runtime::eval) fn holds_foreign_stream(&self, value: &LoweredValue) -> bool {
        match value {
            LoweredValue::Stream(stream) => !self.owns_stream(stream) || stream.items.iter().any(|item| self.runtime_value_holds_foreign_stream(&item.value)),
            LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields.values().any(|value| self.holds_foreign_stream(value)),
            LoweredValue::RecordVec(fields) => fields.iter().any(|(_, value)| self.holds_foreign_stream(value)),
            LoweredValue::List(values) => values.iter().any(|value| self.holds_foreign_stream(value)),
            LoweredValue::SharedList(values) => values.iter().any(|value| self.holds_foreign_stream(value)),
            LoweredValue::Map(values) => values.values().any(|value| self.holds_foreign_stream(value)),
            LoweredValue::StatsBlob(stats) => stats.blobs.values().any(|value| self.holds_foreign_stream(value)),
            LoweredValue::ResultOk(value) => self.holds_foreign_stream(value),
            LoweredValue::Tag(tag) => tag.fields.iter().any(|value| self.holds_foreign_stream(value)),
            LoweredValue::ResultErr(value) | LoweredValue::Error(value) => self.runtime_value_holds_foreign_stream(value),
            _ => false,
        }
    }

    /// Inspect only dependencies of loaded callables, not other exports.
    pub(in crate::runtime::eval) fn loaded_callable_reaches_foreign_stream(
        &self, value: &LoweredValue, span: Span,
    ) -> Result<bool, RuntimeError> {
        let callables = std::cell::RefCell::new(Vec::new());
        lowered_reaches_callable(value, &|callable| {
            if callable.module_generation().is_some() {
                callables.borrow_mut().push((self.indexed_program.clone(), callable.clone()));
            }
            false
        });
        let mut visited = rustc_hash::FxHashSet::default();
        let mut functions = Vec::new();
        loop {
            if let Some((program, function)) = functions.pop() {
                let program: Arc<FullProgram> = program;
                if !visited.insert((program.binding_namespace(), function)) { continue; }
                let _symbols = program.symbol_owner().enter();
                let view = program.function_view_at(function).ok_or_else(|| RuntimeError::new("indexed-ir", "capture target is absent").with_span(span))?;
                let header = view.header().map_err(|error| super::indexed_run::indexed_error(error, span))?;
                for capture in &header.captures {
                    let Some(identity) = &capture.runtime_identity else { continue; };
                    let Some(binding) = self.binding_by_identity(identity) else { continue; };
                    if self.holds_foreign_stream(&binding.value) { return Ok(true); }
                    lowered_reaches_callable(&binding.value, &|callable| {
                        callables.borrow_mut().push((Some(Arc::clone(&program)), callable.clone()));
                        false
                    });
                }
                for (owner, target) in view.referenced_functions().map_err(|error| super::indexed_run::indexed_error(error, span))? {
                    functions.push((owner.unwrap_or_else(|| Arc::clone(&program)), target));
                }
            } else {
                let Some((context, callable)) = callables.borrow_mut().pop() else { break; };
                let value = Value::Callable(callable.clone());
                let Some(target) = self.actual_callable_target(context.as_deref(), ValueView::Runtime(&value), span)? else { continue; };
                // Preserve the owner of each queued target, including prepared
                // callables and dynamically loaded generations.
                let program = context.as_ref().filter(|program| std::ptr::eq(program.as_ref(), target.program)).cloned()
                    .or_else(|| callable.instance().map(|instance| Arc::clone(&instance.program)))
                    .or_else(|| callable.dispatch_identity().as_qualified().and_then(|name| self.indexed_dynamic_functions.get(&name)).map(|function| Arc::clone(&function.program)))
                    .ok_or_else(|| RuntimeError::new("indexed-ir", "capture target has no owning program").with_span(span))?;
                functions.push((program, target.function));
            }
        }
        Ok(false)
    }

    fn runtime_value_holds_foreign_stream(&self, value: &Value) -> bool {
        value.resource_reachable_values().any(|value| matches!(value, Value::Stream(stream) if !self.owns_stream(stream)))
    }

    fn checked_callable_matches(
        &self, context: Option<&FullProgram>, value: ValueView<'_>, expected: CallableContractView<'_>,
        requirement: Option<&crate::sema::check::CheckedCallableContract>, span: Span,
    ) -> Result<bool, RuntimeError> {
        let export;
        let (expected, requirement) = match expected {
            CallableContractView::Export { kind, sig } => match self.value_callable_schema_requirement(context, value, requirement, span)? {
                Some(requirement) => {
                    export = crate::sema::types::TypedCallable { kind, sig: sig.clone() };
                    (CallableContractView::Value(&export), Some(requirement))
                }
                None => (expected, None),
            },
            CallableContractView::Value(_) => (expected, self.value_callable_schema_requirement(context, value, requirement, span)?),
        };
        match self.actual_callable_target(context, value, span) {
            Ok(Some(target)) => {
                match target.program.function_requires_invocation(target.function) {
                    Ok(true) if target.invocation.is_none() => Ok(false),
                    Ok(_) => {
                        let empty = PreparedInvocationBindings::default();
                        let invocation = target.invocation.unwrap_or(&empty);
                        let schema = match (requirement, expected, value) {
                            (Some(requirement), CallableContractView::Value(expected), ValueView::Runtime(Value::Callable(callable)) | ValueView::Lowered(LoweredValue::Callable(callable))) => {
                                callable.identity().as_qualified().and_then(|name| self.indexed_dynamic_functions.get(&name))
                                    .filter(|dynamic| std::ptr::eq(dynamic.program.as_ref(), target.program)
                                        && dynamic.program.function_view(dynamic.function, dynamic.kind).ok().flatten().is_some_and(|function| function.index() == target.function)
                                        && dynamic.generation.as_ref().and_then(std::sync::Weak::upgrade)
                                            .zip(callable.module_generation()).is_some_and(|(actual, generation)| Arc::ptr_eq(&actual, generation)))
                                    .and_then(|dynamic| dynamic.checked_contract.as_ref().map(|declaration| (requirement, declaration, expected)))
                            }
                            _ => None,
                        };
                        if let Some((requirement, declaration, expected)) = schema {
                            target.program.schema_invocation_matches(target.function, invocation, expected, requirement, declaration)
                                .map_err(|error| super::indexed_run::indexed_error(error, span))
                        } else if let (Some(requirement), CallableContractView::Value(expected),
                            ValueView::Runtime(Value::Callable(callable)) | ValueView::Lowered(LoweredValue::Callable(callable))) = (requirement, expected, value)
                            && callable.module_generation().is_none()
                        {
                            target.program.schema_owned_invocation_matches(target.function, invocation, expected, requirement)
                                .map_err(|error| super::indexed_run::indexed_error(error, span))
                        } else if requirement.is_some_and(|requirement| requirement.requires_retained_schema()) {
                            Ok(false)
                        } else {
                            target.program.invocation_callable_type(target.function, invocation)
                                .map(|actual| expected.accepts(&actual))
                                .map_err(|error| super::indexed_run::indexed_error(error, span))
                        }
                    }
                    Err(error) => Err(super::indexed_run::indexed_error(error, span)),
                }
            }
            Ok(None) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(in crate::runtime::eval) fn retained_generic_callable_matches(
        &self, context: Option<&FullProgram>, value: super::ValueView<'_>, kind: crate::sema::types::CallableKind, span: Span,
    ) -> Result<bool, RuntimeError> {
        if value.scalar_type() != Some(Type::Function(kind)) { return Ok(false); }
        let Some(target) = self.actual_callable_target(context, value, span)? else { return Ok(false) };
        if target.invocation.is_some() { return Ok(false); }
        target.program.function_has_quantified_contract(target.function).map_err(|error| super::indexed_run::indexed_error(error, span))
    }

    fn prepared_scheme_callable_matches(&self, program: &FullProgram, value: super::ValueView<'_>, id: crate::sema::types::SchemeCallableId, span: Span) -> Result<bool, RuntimeError> {
        let callable = match value { super::ValueView::Runtime(Value::Callable(callable)) | super::ValueView::Lowered(LoweredValue::Callable(callable)) => callable, _ => return Ok(false) };
        let Some(instance) = callable.instance() else { return Ok(false); };
        if !std::ptr::eq(program, instance.program.as_ref()) { return Ok(false); }
        let super::super::PreparedCallableState::SchemeValue(actual) = instance.state else { return Ok(false); };
        let Some(target) = self.actual_callable_target(Some(program), value, span)? else { return Ok(false); };
        program.scheme_callable_value_accepts(id, actual, target.function, callable.kind()).map_err(|error| super::indexed_run::indexed_error(error, span))
    }

    fn prepared_callable_matches(
        &self, context: &FullProgram, value: super::ValueView<'_>,
        expected: crate::runtime::eval::type_view::CallableContractView<'_>, span: Span,
    ) -> Result<bool, RuntimeError> {
        if value.scalar_type() != Some(Type::Function(expected.kind())) { return Ok(false); }
        Ok(self.retained_callable_type(Some(context), value, span)?.is_some_and(|actual| expected.accepts(&actual)))
    }

    fn prepared_stream_matches(
        &self, program: &FullProgram, value: super::ValueView<'_>, expected: &Type, span: Span,
    ) -> Result<bool, RuntimeError> {
        let Some(stream) = value.stream() else { return Ok(false); };
        if let Some(contract) = &stream.contract {
            return contract.matches(expected).map_err(|error| super::indexed_run::indexed_error(error, span));
        }
        if stream.script.is_some() || stream.source.is_some() {
            return Err(RuntimeError::new("indexed-ir", "live stream has no retained item contract").with_span(span));
        }
        for item in &stream.items {
            if !self.prepared_value_matches(program, ValueView::Runtime(&item.value), expected, span)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(in crate::runtime::eval) fn prepared_value_matches(
        &self, program: &FullProgram, value: ValueView<'_>, ty: &Type, span: Span,
    ) -> Result<bool, RuntimeError> {
        self.prepared_value_matches_with_schemas(program, value, ty, &std::collections::BTreeMap::new(), span)
    }

    fn prepared_value_matches_with_schemas(
        &self, program: &FullProgram, value: ValueView<'_>, ty: &Type,
        contracts: &std::collections::BTreeMap<Vec<crate::sema::constants::SchemaComponent>, crate::sema::check::CheckedCallableContract>, span: Span,
    ) -> Result<bool, RuntimeError> {
        let mut proof_error = None;
        let accepted = value_matches_type_with_contract_paths(value, ty, &mut ContractPath::new(), &mut |value, contract, path| {
            let result = match contract {
                RetainedValueContract::SchemeCallable(id) => self.prepared_scheme_callable_matches(program, value, id, span),
                RetainedValueContract::Callable(callable) => if let Some(requirement) = contracts.get(path) {
                    self.checked_callable_matches(Some(program), value, callable, Some(requirement), span)
                } else { self.prepared_callable_matches(program, value, callable, span) },
                RetainedValueContract::GenericCallable(kind) => self.retained_generic_callable_matches(Some(program), value, kind, span),
                RetainedValueContract::Stream(item) => self.prepared_stream_matches(program, value, item, span),
                RetainedValueContract::EnvironmentPathList => Ok(value.environment_path_snapshot().is_some()),
            };
            match result {
                Ok(matches) => matches,
                Err(error) => { proof_error = Some(error); false }
            }
        });
        if accepted { Ok(true) } else { proof_error.map_or(Ok(false), Err) }
    }

    pub(super) fn validate_scheme_callable_value(&self, program: &FullProgram, value: ValueView<'_>, ty: &Type, span: Span) -> Result<(), RuntimeError> {
        if !ty.contains_scheme_callable() || self.prepared_value_matches(program, value, ty, span)? {
            return Ok(());
        }
        Err(RuntimeError::new("type-error", "value violates its retained scheme callable relationship").with_span(span))
    }

    pub(super) fn validate_scheme_callable_slots(&self, program: &FullProgram, target: usize, invocation: &PreparedInvocationBindings, slots: &[LoweredValue], span: Span) -> Result<(), RuntimeError> {
        if !program.has_scheme_callable_values() { return Ok(()); }
        let Some(types) = program.invocation_parameter_types(target, invocation).map_err(|error| super::indexed_run::indexed_error(error, span))? else { return Ok(()); };
        for (ty, value) in types.iter().zip(slots) {
            if !matches!(value, LoweredValue::OmittedArgument) { self.validate_scheme_callable_value(program, super::ValueView::Lowered(value), ty, span)?; }
        }
        Ok(())
    }

    pub(super) fn validate_scheme_callable_return(&self, program: &FullProgram, target: usize, invocation: &PreparedInvocationBindings, value: &LoweredValue, span: Span) -> Result<(), RuntimeError> {
        if !program.has_scheme_callable_values() { return Ok(()); }
        let ty = program.invocation_return_type(target, invocation).map_err(|error| super::indexed_run::indexed_error(error, span))?;
        self.validate_scheme_callable_value(program, super::ValueView::Lowered(value), &ty, span)
    }

    pub(super) fn validate_prepared_arguments(
        &mut self, program: &FullProgram, target: usize, invocation: &PreparedInvocationBindings,
        values: Vec<LoweredValue>, span: Span,
    ) -> Result<(), RuntimeError> {
        let slots = self.bind_and_validate_prepared_arguments(program, target, invocation, values, span)?;
        self.recycle_lowered_slots(slots);
        Ok(())
    }

    pub(super) fn bind_and_validate_prepared_arguments(
        &mut self, program: &FullProgram, target: usize, invocation: &PreparedInvocationBindings,
        values: Vec<LoweredValue>, span: Span,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        let contracts = program.invocation_parameter_contracts(target, invocation)
            .map_err(|error| super::indexed_run::indexed_error(error, span))?;
        let header = program.function_view_at(target).ok_or_else(|| RuntimeError::new("indexed-ir", "prepared target is absent").with_span(span))?
            .header().map_err(|error| super::indexed_run::indexed_error(error, span))?;
        let slots = self.bind_lowered_values_owned(&header, values, span)?;
        let empty = std::collections::BTreeMap::new();
        let result = contracts.types.iter().zip(&slots).enumerate().try_for_each(|(slot, (ty, value))| {
            let contracts = contracts.schemas.get(&slot).unwrap_or(&empty);
            if matches!(value, LoweredValue::OmittedArgument)
                || self.prepared_value_matches_with_schemas(program, ValueView::Lowered(value), ty, contracts, span)?
            {
                Ok(())
            } else {
                Err(RuntimeError::new("type-error", format!("argument {} violates its prepared callable type", slot + 1)).with_span(span))
            }
        });
        match result {
            Ok(()) => Ok(slots),
            Err(error) => { self.recycle_lowered_slots(slots); Err(error) }
        }
    }

    fn resolve_callable_invocation(
        &self, callee: &LoweredValue, span: Span,
    ) -> Result<(Arc<FullProgram>, LoweredFunctionKey, crate::sema::types::CallableKind, usize, PreparedInvocationBindings), RuntimeError> {
        let (mut function, mut kind) = super::indexed_run::indexed_callable_identity(callee, span)?;
        let callable = match callee { LoweredValue::Callable(value) => value, _ => unreachable!() };
        let (program, invocation) = if let Some(instance) = callable.instance() {
            if instance.kind != kind || instance.function != function {
                return Err(RuntimeError::new("indexed-ir", "prepared callable identity disagrees with its owner").with_span(span));
            }
            (Arc::clone(&instance.program), instance.applications().cloned().ok_or_else(|| RuntimeError::new("type-error", "quantified callable requires a checked value-call site").with_span(span))?)
        } else {
            let mut program = self.indexed_program.clone().ok_or_else(|| RuntimeError::new("indexed-ir", "callable target has no executable program").with_span(span))?;
            if program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?.is_none()
                && let LoweredFunctionKey::Qualified(name) = function
                && let Some(dynamic) = self.indexed_dynamic_functions.get(&name)
            {
                if dynamic.kind != kind {
                    return Err(RuntimeError::new("indexed-ir", "callable kind differs from its dynamic target").with_span(span));
                }
                (program, function, kind) = (Arc::clone(&dynamic.program), dynamic.function, dynamic.kind);
            }
            (program, PreparedInvocationBindings::default())
        };
        let target = program.function_view(function, kind).map_err(|error| super::indexed_run::indexed_error(error, span))?
            .ok_or_else(|| RuntimeError::new("unresolved-call", "callable target is absent").with_span(span))?.index();
        if callable.instance().is_none() && program.function_requires_invocation(target).map_err(|error| super::indexed_run::indexed_error(error, span))? {
            return Err(RuntimeError::new("indexed-ir", "generic callable has no checked invocation instance").with_span(span));
        }
        Ok((program, function, kind, target, invocation))
    }

    pub(super) fn eval_lowered_callable_values(
        &mut self, callee: &LoweredValue, mut args: Vec<LoweredValue>, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let (program, function, kind, target, invocation) = self.resolve_callable_invocation(callee, span)?;
        if let Some(owner) = self.indexed_program.as_ref() { self.retain_cross_program_values(owner, &program, &mut args, span)?; }
        self.validate_prepared_arguments(&program, target, &invocation, args.clone(), span)?;
        self.eval_indexed_with_invocation(&program, function, kind, args, invocation, span)
    }

    pub(super) fn eval_lowered_utils_cache_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let (callee, mut args, encoded) = utils_cache_arguments(values, span)?;
        let (program, function, kind, target, invocation) = self.resolve_callable_invocation(&callee, span)?;
        if let Some(owner) = self.indexed_program.as_ref() { self.retain_cross_program_values(owner, &program, &mut args, span)?; }
        self.validate_prepared_arguments(&program, target, &invocation, args.clone(), span)?;
        let key = UtilsCacheKey::new(Arc::clone(&program), target, invocation.clone(), encoded);
        if let Some(value) = self.utils_cache.get(&key) { return Self::lowered_utils_cache_value(value, span).map(ControlFlow::Continue); }
        let value = self.eval_indexed_with_invocation(&program, function, kind, args, invocation, span)?;
        self.finish_lowered_utils_cache_frame(key, value, span).map(ControlFlow::Continue)
    }

    pub(super) fn finish_lowered_utils_cache_frame(
        &mut self, key: UtilsCacheKey, mut value: LoweredValue, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        self.register_returned_lowered_stream(&mut value, span)?;
        let value = value.into_value();
        self.utils_cache.insert(key, value.clone());
        Self::lowered_utils_cache_value(&value, span)
    }

    pub(super) fn trace_lowered_utils_cache_call(&mut self, span: Span) {
        if !self.trace_enabled {
            return;
        }
        let trace_name = crate::modules::signature::api_spec()
            .op_trace_name(RuntimeOp::UtilsCache)
            .map(str::to_string);
        self.trace_enter(
            TraceKind::ModuleCall,
            Some(span),
            trace_name.as_deref(),
            TracePayload::None,
        );
    }

    pub(super) fn trace_lowered_utils_cache_result(&mut self, span: Span) {
        if !self.trace_enabled {
            return;
        }
        let trace_name = crate::modules::signature::api_spec()
            .op_trace_name(RuntimeOp::UtilsCache)
            .map(str::to_string);
        self.trace_exit(
            TraceKind::ModuleResult,
            Some(span),
            trace_name.as_deref(),
            TracePayload::None,
        );
    }
}

impl Evaluator {
    pub(super) fn lowered_utils_cache_value(value: &Value, span: Span) -> Result<LoweredValue, RuntimeError> {
        lowered_value_from_runtime_any(value).ok_or_else(|| {
            RuntimeError::new(
                "type-error",
                format!("utils.cache returned unsupported {}", value.type_name()),
            )
            .with_span(span)
        })
    }
}

fn specialization_retains_schema(requirement: &crate::sema::check::CheckedCallableContract, scheme: Option<&crate::sema::schemes::TypeScheme>) -> bool {
    requirement.names_schema_instance_arguments() || requirement.requires_retained_schema()
        || scheme.is_some_and(|scheme| scheme.return_schema().is_some_and(|schema| !schema.is_vacuous())
            || scheme.params().iter().any(|parameter| parameter.schema_expectation.as_ref().is_some_and(|schema| !schema.is_vacuous())))
}

#[cfg(test)]
mod tests {
    use super::super::{Evaluator, LoweredFunctionKey, LoweredValue, NativeArgumentValues, lowered_value_from_runtime_any};
    use crate::runtime::eval::FullBuilder;
    use crate::runtime::value::{ResultValue, Value};
    use crate::sema::check::Checker;
    use crate::sema::types::CallableKind;
    use crate::source::{SourceMap, Span};
    use crate::symbol::Name;
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    #[test]
    fn error_cause_callback_keeps_namespace_only_while_error_lives() {
        let source = "pure report(value: Str) -> Str { value }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-error-cause.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        program.set_binding_namespace(namespace);
        let program = Arc::new(program);
        let (name, field) = program.symbol_owner().with_current(|| (Name::intern("report"), Name::intern("callback")));
        let callback = Value::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(name),
        ));
        let mut inner = crate::runtime::value::RuntimeError::new("inner", "callback");
        inner.payload = program.symbol_owner().with_current(|| crate::runtime::value::RecordMap::from_name_values(vec![(field, callback)]));
        let error = Value::Error(Box::new(crate::runtime::value::RuntimeError::new("outer", "failure")))
            .with_error_cause(Value::Error(Box::new(inner))).unwrap();
        let Value::Error(mut error) = error else { panic!("expected error"); };
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        let identity = crate::runtime::eval::RuntimeBindingIdentity {
            namespace, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
        };
        evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
            revision: 0,
            value: LoweredValue::Int(1), mutable: false,
        });
        evaluator.retain_runtime_error_callable_owners(&program, &mut error, Span::at(source_id, 0)).unwrap();
        assert!(error.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if callable.has_binding_lease_state())));
        evaluator.prune_binding_values();
        assert!(evaluator.binding_values.keys().any(|identity| identity.namespace == namespace));
        drop(error);
        evaluator.prune_binding_values();
        assert!(!evaluator.binding_values.keys().any(|identity| identity.namespace == namespace));
    }

    #[test]
    fn callback_runtime_layouts() {
        eprintln!("Value={} LoweredValue={} CallableValue={}",
            std::mem::size_of::<Value>(), std::mem::size_of::<super::super::LoweredValue>(),
            std::mem::size_of::<crate::runtime::value::CallableValue>());
        #[cfg(all(target_os = "linux", target_env = "musl", target_arch = "x86_64"))]
        {
            assert_eq!(std::mem::size_of::<super::super::LoweredValue>(), 32);
            assert_eq!(std::mem::size_of::<crate::runtime::value::CallableValue>(), 24);
        }
    }

    #[test]
    fn stored_callback_does_not_keep_its_own_namespace_alive() {
        let source = "pure report(value: Str) -> Str { value }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-lease.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        program.set_binding_namespace(namespace);
        let program = Arc::new(program);
        let name = program.symbol_owner().with_current(|| Name::intern("report"));
        let mut value = crate::runtime::eval::LoweredValue::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(name),
        ));
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        evaluator.retain_forwarded_callable_owners(&program, &mut value, Span::at(source_id, 0)).unwrap();
        let identity = crate::runtime::eval::RuntimeBindingIdentity {
            namespace, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
        };
        evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
            revision: 0,
            value, mutable: false,
        });
        drop(program);
        evaluator.prune_binding_values();
        assert!(!evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "an internal callback must not retain its own namespace");
    }

    #[test]
    fn binding_store_snapshot_keeps_map_and_namespace_edges_at_one_revision() {
        let source = "pure report(value: Str) -> Str { value }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-map-snapshot.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        program.set_binding_namespace(namespace);
        let program = Arc::new(program);
        let name = program.symbol_owner().with_current(|| Name::intern("report"));
        let mut callback = LoweredValue::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(name),
        ));
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        let span = Span::at(source_id, 0);
        evaluator.retain_forwarded_callable_owners(&program, &mut callback, span).unwrap();
        let identity = crate::runtime::eval::RuntimeBindingIdentity {
            namespace: 0, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
        };
        let key = crate::map_key::MapKey::Int(1);
        evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
            revision: 0,
            value: LoweredValue::Map(Arc::new(std::collections::BTreeMap::from([(key.clone(), callback)]))),
            mutable: true,
        });
        let snapshot = Arc::clone(&evaluator.binding_values);
        let empty = LoweredValue::Map(Arc::new(std::collections::BTreeMap::new()));
        evaluator.assign_binding_identity(&identity, empty, span).unwrap();

        let old = snapshot.get(&identity).unwrap();
        let current = evaluator.binding_values.get(&identity).unwrap();
        assert_eq!(old.revision, 0);
        assert_eq!(current.revision, 1);
        let Some(crate::runtime::eval::BindingTargets::Value(targets)) = snapshot.graph.get(&identity) else {
            panic!("expected the original flat binding graph");
        };
        assert_eq!(targets.as_slice(), &[namespace]);
        assert!(!evaluator.binding_values.graph.contains_key(&identity));

        let LoweredValue::Map(old_entries) = &old.value else { panic!("expected original map"); };
        let LoweredValue::Map(current_entries) = &current.value else { panic!("expected replacement map"); };
        let Some(LoweredValue::Callable(stored)) = old_entries.get(&key) else { panic!("expected retained callback"); };
        assert_eq!(stored.internal_binding_namespace(), Some(namespace));
        assert!(current_entries.is_empty());
    }

    #[test]
    fn cross_namespace_callbacks_live_only_while_externally_reachable() {
        let source = "pure report(value: Str) -> Str { value }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-cycle.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut first = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let mut second = first.clone();
        let first_namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        let second_namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        first.set_binding_namespace(first_namespace);
        second.set_binding_namespace(second_namespace);
        let first = Arc::new(first);
        let second = Arc::new(second);
        let name = first.symbol_owner().with_current(|| Name::intern("report"));
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        let callback = || crate::runtime::eval::LoweredValue::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(name),
        ));
        let mut a = callback();
        let mut b = callback();
        evaluator.retain_forwarded_callable_owners(&first, &mut a, Span::at(source_id, 0)).unwrap();
        evaluator.retain_forwarded_callable_owners(&second, &mut b, Span::at(source_id, 0)).unwrap();
        let external = a.clone();
        for (namespace, value) in [(first_namespace, b), (second_namespace, a)] {
            let identity = crate::runtime::eval::RuntimeBindingIdentity {
                namespace, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
            };
            evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
                revision: 0,
                value, mutable: false,
            });
        }
        evaluator.prune_binding_values();
        assert!(evaluator.binding_values.keys().any(|identity| identity.namespace == first_namespace), "the external callback retains its namespace");
        assert!(evaluator.binding_values.keys().any(|identity| identity.namespace == second_namespace), "the external callback retains the reachable namespace");
        drop(external);
        evaluator.prune_binding_values();
        assert!(!evaluator.binding_values.keys().any(|identity| identity.namespace == first_namespace || identity.namespace == second_namespace), "an unreachable callback cycle must be released");
    }

    #[test]
    fn shared_record_keeps_external_callback_lease() {
        let source = "pure report(value: Str) -> Str { value }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-shared-record.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        program.set_binding_namespace(namespace);
        let program = Arc::new(program);
        let (name, field) = program.symbol_owner().with_current(|| (Name::intern("report"), Name::intern("callback")));
        let mut callback = crate::runtime::eval::LoweredValue::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(name),
        ));
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        evaluator.retain_forwarded_callable_owners(&program, &mut callback, Span::at(source_id, 0)).unwrap();
        let external = program.symbol_owner().with_current(|| Value::Record(crate::runtime::value::RecordMap::from_name_values(vec![(field, callback.into_value())])));
        let identity = crate::runtime::eval::RuntimeBindingIdentity {
            namespace, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
        };
        evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
            revision: 0,
            value: lowered_value_from_runtime_any(&external).unwrap(), mutable: false,
        });
        evaluator.prune_binding_values();
        assert!(evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "the external shared record retains its callback");
        drop(external);
        evaluator.prune_binding_values();
        assert!(!evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "the internal copy does not retain the callback");
    }

    #[test]
    fn buffered_stream_keeps_callback_until_external_handle_drops() {
        let source = "pure report(value: Str) -> Str { value }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-buffered-stream.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        program.set_binding_namespace(namespace);
        let program = Arc::new(program);
        let name = program.symbol_owner().with_current(|| Name::intern("report"));
        let mut callback = crate::runtime::eval::LoweredValue::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(name),
        ));
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        evaluator.retain_forwarded_callable_owners(&program, &mut callback, Span::at(source_id, 0)).unwrap();
        let external = Value::stream(crate::runtime::value::StreamValue::from_values(vec![callback.into_value()]));
        let identity = crate::runtime::eval::RuntimeBindingIdentity {
            namespace, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
        };
        evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
            revision: 0,
            value: lowered_value_from_runtime_any(&external).unwrap(), mutable: false,
        });
        evaluator.prune_binding_values();
        assert!(evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "the external stream retains its buffered callback");
        drop(external);
        evaluator.prune_binding_values();
        assert!(!evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "the internal stream does not retain its callback");
    }

    #[test]
    fn live_stream_registry_roots_callbacks_until_scope_closes() {
        let source = "pure report(value: Str) -> Str { value }\nstream callbacks(callback: Pure) -> Stream[Pure] { yield callback }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("callback-live-stream.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let namespace = crate::runtime::eval::indexed::full::FullProgram::fresh_binding_namespace();
        program.set_binding_namespace(namespace);
        let program = Arc::new(program);
        let (report, callbacks) = program.symbol_owner().with_current(|| (Name::intern("report"), Name::intern("callbacks")));
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        evaluator.indexed_program = Some(Arc::clone(&program));
        let mut callback = crate::runtime::eval::LoweredValue::Callable(crate::runtime::value::CallableValue::named(
            CallableKind::Pure, crate::runtime::value::FunctionName::name(report),
        ));
        let span = Span::at(source_id, 0);
        evaluator.retain_forwarded_callable_owners(&program, &mut callback, span).unwrap();
        let scope = evaluator.enter_owned_host_scope();
        let stream = evaluator.call_indexed_direct(LoweredFunctionKey::Name(callbacks), CallableKind::Stream, &[callback.into_value()], span).unwrap().unwrap();
        evaluator.indexed_program = None;
        let identity = crate::runtime::eval::RuntimeBindingIdentity {
            namespace, name: Arc::from("stored"), source: Arc::from(""), start: 0, len: 0, owner: None,
        };
        evaluator.publish_binding_identity(&identity, crate::runtime::eval::Binding {
            revision: 0,
            value: lowered_value_from_runtime_any(&stream).unwrap(), mutable: false,
        });
        drop(program);
        evaluator.prune_binding_values();
        assert!(evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "the live stream registry roots its producer");
        evaluator.release_owned_host_resources(scope).unwrap();
        evaluator.prune_binding_values();
        assert!(!evaluator.binding_values.keys().any(|identity| identity.namespace == namespace), "scope cleanup releases the producer and its callback");
        drop(stream);
    }

    #[test]
    fn prepared_callable_host_adapters_preserve_dynamic_export_targets() {
        std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn(|| {
            let work = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
            std::fs::create_dir_all(&work).unwrap();
            let directory = tempfile::tempdir_in(work).unwrap();
            let module = directory.path().join("dynamic-callable.xsh");
            std::fs::write(&module, "##! Dynamic callable target.\n## Returns the next value.\nexport pure identity(value: Int) -> Int { value + 1 }\n").unwrap();
            let source = format!("type Plugin = module {{ export pure identity(value: Int) -> Int }}\npure direct(handle: Pure) -> Any {{ handle.call(7) }}\nproc cached(handle: Pure) -> Any {{ utils.cache(handle, [7]) }}\nproc load_handle() [fs, error] -> Result[Pure] {{ let plugin = module.load(p{module:?})?.require(Plugin)?; Ok(plugin.identity) }}\n");
            let mut sources = SourceMap::default();
            let source_id = sources.add_file("dynamic-callable-adapters.xsh", source.clone());
            let parsed = Parser::parse_source_arena_only(source_id, &source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            let program = Arc::new(FullBuilder::build_compact(&parsed.arena, &checked, &source, Arc::new(sources.clone()), source_id).unwrap());
            drop(checked);
            drop(parsed);
            for force_frames in [false, true] {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone());
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                let span = Span::at(source_id, 0);
                let (load, direct, cached) = program.symbol_owner().with_current(|| (LoweredFunctionKey::Name(Name::intern("load_handle")), LoweredFunctionKey::Name(Name::intern("direct")), LoweredFunctionKey::Name(Name::intern("cached"))));
                let Value::Result(ResultValue::Ok(handle)) = evaluator.call_indexed_direct(load, CallableKind::Proc, &[], span).unwrap().unwrap() else { panic!("the actual dynamic module exports its callable") };
                assert!(matches!(&*handle, Value::Callable(callable) if callable.kind() == CallableKind::Pure && callable.instance().is_none()));
                evaluator.trace_enabled = true;
                evaluator.trace_events.clear();
                assert_eq!(evaluator.call_indexed_direct(direct, CallableKind::Pure, &[(*handle).clone()], span).unwrap().unwrap(), Value::Int(8), "frames={force_frames}");
                for _ in 0..2 { assert_eq!(evaluator.call_indexed_direct(cached, CallableKind::Proc, &[(*handle).clone()], span).unwrap().unwrap(), Value::Int(8), "frames={force_frames}"); }
                assert_eq!(evaluator.trace_events.iter().filter(|event| event.kind == crate::trace::TraceKind::PureEnter && event.name.as_deref() == Some("identity")).count(), 2);
                let Value::Callable(callable) = &*handle else { unreachable!() };
                let lowered = crate::runtime::eval::LoweredValue::Callable(callable.clone());
                let signature = evaluator.module_export_signatures.get(&callable.identity()).unwrap();
                assert_eq!(signature.kind, CallableKind::Pure);
                assert!(evaluator.prepared_callable_matches(&program, crate::runtime::eval::ValueView::Runtime(&handle), crate::runtime::eval::type_view::CallableContractView::Export { kind: CallableKind::Pure, sig: &signature.sig }, span).unwrap());
                let wrong_kind = crate::runtime::eval::LoweredValue::Callable(crate::runtime::value::CallableValue::named(CallableKind::Proc, callable.identity()));
                let error = evaluator.eval_lowered_callable_values(&wrong_kind, vec![crate::runtime::eval::LoweredValue::Int(7)], span).unwrap_err();
                assert_eq!(error.kind, "indexed-ir");
                assert_eq!(error.message, "callable kind differs from its dynamic target");
                evaluator.utils_cache.clear();
                evaluator.trace_events.clear();
                assert!(matches!(evaluator.eval_lowered_callable_values(&lowered, vec![crate::runtime::eval::LoweredValue::Int(7)], span).unwrap(), crate::runtime::eval::LoweredValue::Int(8)));
                for _ in 0..2 {
                    let values = NativeArgumentValues::new(vec![Some(lowered.clone()), Some(crate::runtime::eval::LoweredValue::List(vec![crate::runtime::eval::LoweredValue::Int(7)]))]);
                    assert!(matches!(evaluator.eval_lowered_utils_cache_values(values, span).unwrap(), std::ops::ControlFlow::Continue(crate::runtime::eval::LoweredValue::Int(8))));
                }
                assert_eq!(evaluator.trace_events.iter().filter(|event| event.kind == crate::trace::TraceKind::PureEnter && event.name.as_deref() == Some("identity")).count(), 2);
            }
        }).unwrap().join().unwrap();
    }

}
