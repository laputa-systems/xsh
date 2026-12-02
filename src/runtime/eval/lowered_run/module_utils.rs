use super::{
    Evaluator, ControlFlow, LoweredFunctionKey, LoweredValue,
    NativeArgumentValues, RuntimeError, RuntimeOp, Span, TraceKind, TracePayload,
    lowered_value_from_runtime_any, utils_cache_key,
};
use crate::runtime::eval::type_view::{RetainedValueContract, ValueView, value_matches_type_with_contracts};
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
        let LoweredValue::List(args) = values.remove(0) else {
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

fn has_guard_calls(requirements: &crate::sema::schemes::CallableRequirements) -> bool {
    let mut pending = vec![requirements];
    while let Some(requirements) = pending.pop() {
        if !requirements.guard_calls.is_empty() { return true; }
        pending.extend(requirements.guards.iter().map(|guard| guard.requirements.as_ref()));
    }
    false
}

pub(super) fn has_unowned_callable(value: &LoweredValue) -> bool {
    match value {
        LoweredValue::Callable(callable) => callable.instance().is_none(),
        LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields.values().any(has_unowned_callable),
        LoweredValue::RecordVec(fields) => fields.iter().any(|(_, value)| has_unowned_callable(value)),
        LoweredValue::List(values) => values.iter().any(has_unowned_callable),
        LoweredValue::SharedList(values) => values.iter().any(has_unowned_callable),
        LoweredValue::Map(values) => values.values().any(has_unowned_callable),
        LoweredValue::Tag(tag) => tag.fields.iter().any(has_unowned_callable),
        LoweredValue::ResultOk(value) => has_unowned_callable(value),
        LoweredValue::ResultErr(value) | LoweredValue::Error(value) => runtime_has_unowned_callable(value),
        _ => false,
    }
}

fn runtime_has_unowned_callable(value: &Value) -> bool {
    value.resource_reachable_values().any(|value| matches!(value, Value::Callable(callable) if callable.instance().is_none()))
}

struct ModuleCallableInstance {
    program: Arc<FullProgram>,
    function: LoweredFunctionKey,
    expected: crate::sema::types::TypedCallable,
    bindings: PreparedInvocationBindings,
}

struct ActualCallableTarget<'a> {
    program: &'a FullProgram,
    function: usize,
    invocation: Option<&'a PreparedInvocationBindings>,
}

impl Evaluator {
    pub(super) fn retain_cross_program_values(
        &self, owner: &Arc<FullProgram>, target: &FullProgram, values: &mut [LoweredValue], span: Span,
    ) -> Result<(), RuntimeError> {
        if std::ptr::eq(owner.as_ref(), target) { return Ok(()); }
        for value in values { self.retain_forwarded_callable_owners(owner, value, span)?; }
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
            LoweredValue::List(values) => for value in values { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::SharedList(values) => for value in Arc::make_mut(values) { self.retain_forwarded_callable_owners(owner, value, span)?; },
            LoweredValue::Map(values) => for value in Arc::make_mut(values).values_mut() { self.retain_forwarded_callable_owners(owner, value, span)?; },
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
        if callable.instance().is_some() { return Ok(()); }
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
        let prepared = Arc::new(crate::runtime::eval::PreparedCallable {
            program, function, kind,
            state: crate::runtime::eval::PreparedCallableState::Instance(PreparedInvocationBindings::default()),
        });
        *callable = callable.reprepare_with_identity(identity, prepared);
        Ok(())
    }

    fn retain_runtime_callable_owners(&self, owner: &Arc<FullProgram>, value: &mut Value, span: Span) -> Result<(), RuntimeError> {
        if !runtime_has_unowned_callable(value) { return Ok(()); }
        match value {
            Value::Callable(callable) => self.retain_forwarded_callable(owner, callable, span)?,
            Value::List(values) => for value in values { self.retain_runtime_callable_owners(owner, value, span)?; },
            Value::Map(values) => for value in values.values_mut() { self.retain_runtime_callable_owners(owner, value, span)?; },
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
        let identity = match function {
            LoweredFunctionKey::Name(name) => crate::runtime::value::FunctionName::name(name),
            LoweredFunctionKey::Qualified(name) => crate::runtime::value::FunctionName::qualified(name),
        };
        if let Some(instance) = instances.iter().find(|instance|
            Arc::ptr_eq(&instance.program, &program) && instance.function == function && instance.expected == *expected)
        {
            let prepared = Arc::new(crate::runtime::eval::PreparedCallable {
                program, function, kind, state: crate::runtime::eval::PreparedCallableState::Instance(instance.bindings.clone()),
            });
            return Ok(callable.reprepare_with_identity(identity, prepared));
        }
        let Some(scheme) = scheme else { return Ok(callable); };
        if scheme.kind() != expected.kind || scheme.params().len() != expected.sig.params.len()
            || scheme.return_schema().is_some() || scheme.params().iter().any(|parameter| parameter.schema_expectation.is_some())
            || has_guard_calls(scheme.callable().requirements())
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
        let Some(bindings) = program.external_invocation(target, &evidence, expected)
            .map_err(|error| super::indexed_run::indexed_error(error, span))? else { return Ok(callable); };
        instances.push(ModuleCallableInstance { program: Arc::clone(&program), function, expected: expected.clone(), bindings: bindings.clone() });
        let prepared = Arc::new(crate::runtime::eval::PreparedCallable {
            program, function, kind,
            state: crate::runtime::eval::PreparedCallableState::Instance(bindings),
        });
        Ok(callable.reprepare_with_identity(identity, prepared))
    }

    fn specialize_module_value(&self, value: LoweredValue, ty: &Type, instances: &mut Vec<ModuleCallableInstance>, span: Span) -> Result<LoweredValue, RuntimeError> {
        if !ty.contains_typed_callable() { return Ok(value); }
        Ok(match (value, ty) {
            (LoweredValue::Callable(callable), Type::Callable(expected)) => LoweredValue::Callable(self.specialize_module_callable(callable, expected, instances, span)?),
            (LoweredValue::Record(fields), Type::Record(types)) => {
                let mut fields = (*fields).clone();
                for (name, ty) in types.iter() {
                    if let Some(value) = fields.get_mut::<str>(name.as_str().as_str()) {
                        *value = self.specialize_module_value(value.clone(), ty, instances, span)?;
                    }
                }
                LoweredValue::Record(Arc::new(fields))
            }
            (LoweredValue::RecordVec(fields), Type::Record(types)) => {
                let mut fields = (*fields).clone();
                for (name, value) in &mut fields {
                    if let Some(ty) = types.get(name) { *value = self.specialize_module_value(value.clone(), ty, instances, span)?; }
                }
                LoweredValue::RecordVec(Arc::new(fields))
            }
            (LoweredValue::List(values), Type::List(ty)) => LoweredValue::List(values.into_iter().map(|value| self.specialize_module_value(value, ty, instances, span)).collect::<Result<_, _>>()?),
            (LoweredValue::SharedList(values), Type::List(ty)) => LoweredValue::SharedList(Arc::new(values.iter().cloned().map(|value| self.specialize_module_value(value, ty, instances, span)).collect::<Result<_, _>>()?)),
            (LoweredValue::Map(values), Type::Map(_, ty)) => LoweredValue::Map(Arc::new(values.iter().map(|(key, value)| Ok((key.clone(), self.specialize_module_value(value.clone(), ty, instances, span)?))).collect::<Result<_, RuntimeError>>()?)),
            (value, Type::Optional(ty)) if !matches!(value, LoweredValue::Null) => self.specialize_module_value(value, ty, instances, span)?,
            (LoweredValue::ResultOk(value), Type::Result(ty, _)) => LoweredValue::ResultOk(Box::new(self.specialize_module_value(*value, ty, instances, span)?)),
            (value, _) => value,
        })
    }

    pub(in crate::runtime::eval) fn specialize_module_contract(&self, value: LoweredValue, ty: &Type, span: Span) -> Result<LoweredValue, RuntimeError> {
        let (LoweredValue::Module(module), Type::Module(contract)) = (&value, ty) else { return Ok(value); };
        let mut module = (**module).clone();
        let mut instances = Vec::new();
        for (name, expected) in contract.iter() {
            if let crate::sema::types::ModuleExportType::Value { ty, .. } = expected
                && let Some(value) = module.get_mut::<str>(name.as_str().as_str())
            { *value = self.specialize_module_value(value.clone(), ty, &mut instances, span)?; }
        }
        Ok(LoweredValue::Module(Arc::new(module)))
    }

    pub(in crate::runtime::eval) fn module_value_matches(
        &self, value: super::ValueView<'_>, ty: &Type, span: Span,
    ) -> Result<bool, RuntimeError> {
        let context = self.indexed_program.as_deref();
        let mut proof_error = None;
        let matches = value_matches_type_with_contracts(value, ty, &mut |value, contract| {
            let result = match contract {
                RetainedValueContract::Callable(expected) => {
                    match self.actual_callable_target(context, value, span) {
                        Ok(Some(target)) => {
                            match target.program.function_requires_invocation(target.function) {
                                Ok(true) if target.invocation.is_none() => Ok(false),
                                Ok(_) => {
                                    let empty = PreparedInvocationBindings::default();
                                    target.program.invocation_callable_type(target.function, target.invocation.unwrap_or(&empty))
                                        .map(|actual| expected.accepts(&actual))
                                        .map_err(|error| super::indexed_run::indexed_error(error, span))
                                }
                                Err(error) => Err(super::indexed_run::indexed_error(error, span)),
                            }
                        }
                        Ok(None) => Ok(false),
                        Err(error) => Err(error),
                    }
                }
                RetainedValueContract::GenericCallable(kind) => self.retained_generic_callable_matches(context, value, kind, span),
                RetainedValueContract::SchemeCallable(id) => match context {
                    Some(program) => self.prepared_scheme_callable_matches(program, value, id, span),
                    None => Ok(false),
                },
                RetainedValueContract::Stream(_) => Ok(value.stream().is_some()),
                RetainedValueContract::EnvironmentPathList => Ok(value.environment_path_snapshot().is_some()),
            };
            match result {
                Ok(matches) => matches,
                Err(error) => { proof_error = Some(error); false }
            }
        });
        if matches { Ok(true) } else { proof_error.map_or(Ok(false), Err) }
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
        let mut proof_error = None;
        let accepted = value_matches_type_with_contracts(value, ty, &mut |value, contract| {
            let result = match contract {
                RetainedValueContract::SchemeCallable(id) => self.prepared_scheme_callable_matches(program, value, id, span),
                RetainedValueContract::Callable(callable) => self.prepared_callable_matches(program, value, callable, span),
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
        values: &[LoweredValue], span: Span,
    ) -> Result<(), RuntimeError> {
        let Some(types) = program.invocation_parameter_types(target, invocation)
            .map_err(|error| super::indexed_run::indexed_error(error, span))? else { return Ok(()); };
        let header = program.function_view_at(target).ok_or_else(|| RuntimeError::new("indexed-ir", "prepared target is absent").with_span(span))?
            .header().map_err(|error| super::indexed_run::indexed_error(error, span))?;
        let slots = self.bind_lowered_values(&header, values, span)?;
        let result = types.iter().zip(&slots).enumerate().try_for_each(|(slot, (ty, value))| {
            if matches!(value, LoweredValue::OmittedArgument)
                || self.prepared_value_matches(program, ValueView::Lowered(value), ty, span)?
            {
                Ok(())
            } else {
                Err(RuntimeError::new("type-error", format!("argument {} violates its prepared callable type", slot + 1)).with_span(span))
            }
        });
        self.recycle_lowered_slots(slots);
        result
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
        self.validate_prepared_arguments(&program, target, &invocation, &args, span)?;
        self.eval_indexed_with_invocation(&program, function, kind, args, invocation, span)
    }

    pub(super) fn eval_lowered_utils_cache_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let (callee, mut args, encoded) = utils_cache_arguments(values, span)?;
        let (program, function, kind, target, invocation) = self.resolve_callable_invocation(&callee, span)?;
        if let Some(owner) = self.indexed_program.as_ref() { self.retain_cross_program_values(owner, &program, &mut args, span)?; }
        self.validate_prepared_arguments(&program, target, &invocation, &args, span)?;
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

#[cfg(test)]
mod tests {
    use super::super::{Evaluator, LoweredFunctionKey, NativeArgumentValues};
    use crate::runtime::eval::FullBuilder;
    use crate::runtime::value::{ResultValue, Value};
    use crate::sema::check::Checker;
    use crate::sema::types::CallableKind;
    use crate::source::{SourceMap, Span};
    use crate::symbol::Name;
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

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
