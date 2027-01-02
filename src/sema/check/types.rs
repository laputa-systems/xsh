use crate::sema::types::Composite;
use super::{
    BTreeMap, CallableParamType, CallableType, Checker, ContractParam, Diagnostic, Effect, FixHint,
    Label, ModuleContractEntryKind, ModuleExportType, Span, Type, TypeAnnRef, TypeDefBody,
};
use crate::diagnostic::DiagnosticCode;
use crate::sema::records::standard_record_type;
use crate::sema::wrapper_operation::{WrapperErrorContribution, WrapperRequirementKind};
use crate::symbol::{Name, Symbol};
use crate::syntax::grouping;
use crate::syntax::node::BinaryOp;
use crate::syntax::arena::{
    ArenaExprKind, ArenaProgram, ArenaStmtKind, ArenaTypeExprTag, BlockId, ContextScopeKind, ExprId,
    TypeExprId,
};
use std::collections::BTreeSet;
use crate::modules::api_spec;
use xsh_registry::types::BuiltinTypeName;

// Expand an otherwise indistinguishable diagnostic label, not the type's
// ordinary Display. Refuse the whole expansion on any limit or unsupported
// composite rather than publishing a partial label.
fn expanded_record_mismatch_label(ty: &Type) -> Option<String> {
    use std::fmt::{self, Write as _};
    const MAX_DEPTH: usize = 32;
    const MAX_NODES: usize = 256;
    const MAX_BYTES: usize = 8192;

    struct Bounded {
        text: String,
        nodes: usize,
    }

    impl fmt::Write for Bounded {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            if text.len() > MAX_BYTES - self.text.len() {
                return Err(fmt::Error);
            }
            self.text.push_str(text);
            Ok(())
        }
    }

    fn render(ty: &Type, out: &mut Bounded, depth: usize) -> fmt::Result {
        if depth > MAX_DEPTH || out.nodes >= MAX_NODES {
            return Err(fmt::Error);
        }
        out.nodes += 1;
        match ty {
            Type::Record(fields) => {
                out.write_str("{")?;
                for (index, (name, field)) in fields.iter().enumerate() {
                    if index != 0 { out.write_str(", ")?; }
                    write!(out, "{name}: ")?;
                    render(field, out, depth + 1)?;
                }
                out.write_str("}")
            }
            Type::List(inner) | Type::Stream(inner) | Type::Set(inner) => {
                let prefix = match ty {
                    Type::List(_) => "List[",
                    Type::Stream(_) => "Stream[",
                    _ => "Set[",
                };
                out.write_str(prefix)?;
                render(inner, out, depth + 1)?;
                out.write_str("]")
            }
            Type::Map(key, inner) => {
                out.write_str("Map[")?;
                if key.as_ref() != &Type::Str {
                    render(key, out, depth + 1)?;
                    out.write_str(", ")?;
                }
                render(inner, out, depth + 1)?;
                out.write_str("]")
            }
            Type::Optional(inner) => {
                render(inner, out, depth + 1)?;
                out.write_str("?")
            }
            Type::Result(ok, err) => {
                out.write_str("Result[")?;
                render(ok, out, depth + 1)?;
                out.write_str(", ")?;
                render(err, out, depth + 1)?;
                out.write_str("]")
            }
            Type::Union(members) => {
                out.write_str("Union[")?;
                for (index, member) in members.iter().enumerate() {
                    if index != 0 { out.write_str(", ")?; }
                    render(member, out, depth + 1)?;
                }
                out.write_str("]")
            }
            // These displays can recursively expand unsupported composites.
            // Do not invoke them outside this budget.
            Type::Callable(_) | Type::Validated(_) => Err(fmt::Error),
            // Explicit leaf inventory: any added type must be considered here.
            Type::BuiltinParameter(_) | Type::Inference(_) | Type::Any | Type::Unknown |
            Type::Invalid | Type::Null | Type::Bool | Type::Int | Type::UInt | Type::Float |
            Type::Duration | Type::Str | Type::Bytes | Type::Digest | Type::FsTree | Type::Regex |
            Type::Path | Type::ErasedRecord | Type::Module(_) | Type::DynamicModule |
            Type::Status | Type::EnvPathList | Type::Error | Type::ErrorFamily(_) |
            Type::ErrorVariant { .. } | Type::ErrorFacet(_) | Type::ProcessError | Type::Function(_) |
            Type::Command | Type::ProcessHandle | Type::NetJob | Type::FsRoot | Type::FsLock |
            Type::FsFile | Type::SharedMap | Type::SshSession | Type::SqliteDb |
            Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream |
            Type::Http2Connection | Type::Unit | Type::Tag(_) | Type::SchemeCallable(_) => write!(out, "{ty}"),
        }
    }

    let mut out = Bounded { text: String::new(), nodes: 0 };
    render(ty, &mut out, 0).ok()?;
    Some(out.text)
}

// The generic producer requires the entire payload to fit one error domain.
// Ordinary assignability asks a different question of an un-narrowed union.
pub(super) fn producer_error_domain_fits(actual: &Type, domain: &Type) -> bool {
    match actual.unvalidated() {
        Type::Union(members) => members.iter().all(|member| producer_error_domain_fits(member, domain)),
        actual => actual.matches_expected(domain),
    }
}

/// The `.require(T)` spelling of a target type a dynamic-boundary fix can
/// name. Structural records, nominal errors, handles, and callables have no
/// spelling that is independent of the declaration in scope, so they get none.
fn require_target_spelling(target: &Type) -> Option<String> {
    let spelled = match target {
        Type::Bool
        | Type::Int
        | Type::UInt
        | Type::Float
        | Type::Duration
        | Type::Str
        | Type::Bytes
        | Type::Path => target.to_string(),
        Type::Tag(name) if !name.as_str().contains('.') => name.to_string(),
        Type::List(item) => format!("List[{}]", require_target_spelling(item)?),
        Type::Map(key, value) if **key == Type::Str => {
            format!("Map[{}]", require_target_spelling(value)?)
        }
        Type::Map(key, value) => format!(
            "Map[{}, {}]",
            require_target_spelling(key)?,
            require_target_spelling(value)?
        ),
        Type::Optional(inner) if !matches!(**inner, Type::Optional(_)) => {
            format!("{}?", require_target_spelling(inner)?)
        }
        Type::Any => "Any".to_owned(),
        _ => return None,
    };
    Some(spelled)
}

impl Checker {
    pub(super) fn finish_branch_type(
        &self,
        expectation: Option<TypeExpectation<'_>>,
        inferred: Option<Type>,
        deferred_before: usize,
    ) -> Type {
        if self.local_inference.deferred_optional_assignments != deferred_before
            && let Some(TypeExpectation::Required(expected)) = expectation
            && matches!(expected, Type::Optional(_))
        {
            return expected.clone();
        }
        inferred.unwrap_or(Type::Unknown)
    }

    pub(super) fn declared_error_effect_carries_index_failure(&self) -> bool {
        self.boundary.current_effects.as_ref().is_some_and(|effects| effects.contains(&Effect::Error))
    }

    pub(super) fn propagation_effect_is_permitted(&self) -> bool {
        self.boundary.current_effects.as_ref().is_some_and(|effects| effects.contains(&Effect::Error))
            || self.defer_effect_diagnostics && !self.boundary.in_pure && self.boundary.current_effects.is_none()
                && self.boundary.effect_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner)))
                    .is_some_and(|pending| pending.kind() == crate::sema::types::CallableKind::Proc)
    }

    /// A value that is neither a `Result` nor an `Optional` (nor dynamic,
    /// null, or still unresolved). `?` on one is the value itself, `??` on
    /// one is the value with an unreachable fallback, and `?.` on one is an
    /// ordinary field read.
    pub(super) fn plain_postfix_operand(&self, ty: &Type) -> bool {
        let resolved;
        let ty = if ty.contains_inference() {
            match self.type_constraints.resolve(ty) {
                Ok(ty) => { resolved = ty; &resolved }
                Err(_) => return false,
            }
        } else { ty };
        !ty.contains_inference()
            && !ty.contains_recovery()
            && !matches!(
                ty.unvalidated(),
                Type::Result(..) | Type::Optional(_) | Type::Null | Type::Any | Type::Unknown | Type::Invalid | Type::Inference(_)
            )
    }

    pub(super) fn check_propagation(&mut self, ty: &Type, span: Span) -> Type {
        self.check_propagation_by(ty, span, "`?`")
    }

    pub(super) fn check_propagation_by(&mut self, ty: &Type, span: Span, construct: &str) -> Type {
        self.check_propagation_exit(ty, span, construct, true)
    }

    /// `check_propagation_by` for a pipeline or collector, whose control flow
    /// decides from its stages whether the pull can happen and leave the block.
    pub(super) fn check_pipeline_source_propagation(&mut self, ty: &Type, span: Span, construct: &str) {
        self.check_propagation_exit(ty, span, construct, false);
    }

    fn check_propagation_exit(&mut self, ty: &Type, span: Span, construct: &str, exits: bool) -> Type {
        let resolved;
        let ty = if ty.contains_inference() {
            let resolved_type = match self.type_constraints.resolve(ty) {
                Ok(resolved) => resolved,
                Err(error) => {
                    let (message, code) = match error {
                        crate::sema::constraints::ConstraintResolutionError::ForeignVariable =>
                            ("propagated type belongs to another inference problem", DiagnosticCode::CheckLocalInference),
                        crate::sema::constraints::ConstraintResolutionError::TypeDepth =>
                            ("propagated type exceeds the supported nesting depth", DiagnosticCode::CheckLocalInference),
                        crate::sema::constraints::ConstraintResolutionError::TypeSize =>
                            ("propagated type exceeds the supported size", DiagnosticCode::CheckTypeSize),
                    };
                    self.error(span, message, code);
                    return Type::Invalid;
                }
            };
            resolved = if matches!(&resolved_type, Type::Inference(_)) {
                match self.type_constraints.constrain_result_pattern_subject(&resolved_type, span) {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        self.error(
                            span,
                            &format!("propagated type constraint failed: {error:?}"),
                            DiagnosticCode::CheckLocalInference,
                        );
                        return Type::Invalid;
                    }
                }
            } else {
                resolved_type
            };
            &resolved
        } else { ty };
        if self.boundary.retry_attempt_depth > 0 {
            return self.check_attempt_propagation(ty, span, exits);
        }
        if matches!(ty, Type::Unknown | Type::Invalid) {
            return ty.clone();
        }
        if matches!(ty, Type::Any) {
            self.reject_dynamic_use("a propagated value", None, span);
            return Type::Unknown;
        }
        self.record_required_effect(Effect::Error, span);
        self.check_required_effect_clause(
            Effect::Error,
            span,
            &format!("{construct} requires the `error` effect"),
            construct,
        );
        let Some((ok, err)) = result_types(ty) else {
            self.reject_try_on_plain_value(ty, span);
            return Type::Unknown;
        };
        if matches!(err.unvalidated(), Type::Any) {
            let target = match &self.boundary.current_return {
                Some(super::ReturnContext::Function(Type::Result(_, error))) => Some((**error).clone()),
                Some(super::ReturnContext::Function(Type::Unknown)) if self.inferred_returns.is_some() => None,
                _ => Some(Type::Error),
            };
            if let Some(target) = target
                && !matches!(target.unvalidated(), Type::Any | Type::Unknown)
                && !target.contains_inference()
            {
                self.reject_dynamic_use("a propagated error", Some(&target), span);
                return ok;
            }
        }
        if exits { self.propagating_error_spans.insert(span); }
        self.record_producer_propagation(&err, span);
        let inferring = self.inferred_returns.is_some()
            && self.boundary.current_return == Some(super::ReturnContext::Function(Type::Unknown));
        if inferring {
            self.inferred_propagations.push((err.clone(), span));
        }
        // Any context may propagate. Outside a `Result`-returning function
        // the failure leaves the function the way a proc declared `-> T`
        // fails, a pure function included; the function's signature is
        // unchanged. A declared effect clause without `error` still rejects it.
        if let Some(super::ReturnContext::Function(returned @ Type::Result(_, return_err))) =
            &self.boundary.current_return
            && !err.matches_expected(return_err)
        {
            if err.contains_inference() && !return_err.contains_inference() {
                let returned = returned.clone();
                return self.check_wrapper_requirement(WrapperRequirementKind::Propagation { source: ty.clone(), returned }, span, DiagnosticCode::CheckTryError, ok);
            }
            self.diagnostics.push(
                Diagnostic::error("incompatible propagated error")
                    .with_code(DiagnosticCode::CheckTryError)
                    .with_label(Label::primary(
                        span,
                        format!("cannot propagate {err} from function returning {return_err}"),
                    )),
            );
        }
        ok
    }

    fn check_attempt_propagation(&mut self, ty: &Type, span: Span, exits: bool) -> Type {
        if matches!(ty, Type::Unknown | Type::Invalid) {
            return ty.clone();
        }
        if matches!(ty, Type::Any) {
            self.reject_dynamic_use("a propagated value", None, span);
            return Type::Unknown;
        }
        let Some((ok, err)) = result_types(ty) else {
            self.reject_try_on_plain_value(ty, span);
            return Type::Unknown;
        };
        if exits { self.propagating_error_spans.insert(span); }
        if let Some(errors) = self.boundary.error_boundary_errors.last_mut() {
            errors.push((WrapperErrorContribution::Explicit(err), span));
        }
        ok
    }

    /// `check.try-result`: `?` on a value of type `ty`, which holds no
    /// failure to unwrap.
    fn reject_try_on_plain_value(&mut self, ty: &Type, span: Span) {
        let message = "`?` does not apply to a value that may be null";
        if self.diagnostics.iter().any(|reported| {
            reported.code == Some(DiagnosticCode::CheckTryResult)
                && reported.labels.first().is_some_and(|label| label.span == span)
        }) {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(message)
                .with_code(DiagnosticCode::CheckTryResult)
                .with_label(Label::primary(span, format!("this value has type {ty}, not Result")))
                .with_note(format!(
                    "the rule: `?` unwraps a Result, giving its value or handing its error to the caller, and leaves a plain value as it is; a value of type {ty} may be null, so handle the null with `??` or `?.`"
                )),
        );
    }

    pub(super) fn begin_error_boundary(&mut self, expected: Option<&Type>) {
        self.boundary.retry_attempt_depth += 1;
        self.boundary.error_boundary_errors.push(Vec::new());
        self.boundary.error_boundary_admits.push(match expected {
            Some(expected) if expected.matches_expected(&Type::Error) && !expected.contains_inference() && !expected.contains_recovery() => expected.clone(),
            _ => Type::Error,
        });
    }

    pub(super) fn end_error_boundary(&mut self, expected: Option<&Type>, span: Span) -> Type {
        self.boundary.retry_attempt_depth -= 1;
        self.boundary.error_boundary_admits.pop();
        let errors = self
            .boundary.error_boundary_errors
            .pop()
            .expect("checked error boundary");
        if errors.iter().any(|(error, _)| match error { WrapperErrorContribution::Source(_) | WrapperErrorContribution::KeyValidation(_) | WrapperErrorContribution::KeyValidationBoundary(_) => true, WrapperErrorContribution::Explicit(ty) => ty.contains_inference() }) {
            use crate::sema::wrapper_operation::WrapperRequirementKind;
            let result = expected.cloned().unwrap_or_else(|| self.fresh_wrapper_type(span));
            let contributions = errors.into_iter().map(|(term, _)| term).collect::<Vec<_>>();
            return self.check_wrapper_requirement(WrapperRequirementKind::Capture { contributions: contributions.into(), result: result.clone(), expected: expected.is_some() }, span, DiagnosticCode::CheckTryError, result);
        }
        let errors = errors.into_iter().map(|(error, span)| match error {
            WrapperErrorContribution::Explicit(error) => (error, span),
            WrapperErrorContribution::Source(_) | WrapperErrorContribution::KeyValidation(_) | WrapperErrorContribution::KeyValidationBoundary(_) => unreachable!("deferred wrapper contributions retain their capture relationship"),
        });
        if let Some(expected) = expected {
            for (error, span) in errors { self.expect_type(expected, &error, span); }
            expected.clone()
        } else {
            Type::captured_error_type(errors.map(|(error, _)| error))
        }
    }

    pub(super) fn record_invocation_propagation(
        &mut self,
        effects: &super::InvocationEffects,
        return_ty: &Type,
        span: Span,
        ticket: Option<super::infer_effects::DeferredInvocationTicket>,
    ) {
        if let super::InvocationEffects::Pending(target) = effects {
            self.attach_invocation_return(ticket, *target, return_ty, span);
            return;
        }
        if return_ty.is_result() { return; }
        let super::InvocationEffects::Checked(effects) = effects else { unreachable!() };
        match self.invocation_error_flow(effects, return_ty) {
            Ok(flow) => self.record_callee_error_flow(flow, span),
            Err(_) => {
                self.error(span, "invocation error flow escaped its effect scope", DiagnosticCode::CheckLocalInference);
            }
        }
    }

    pub(super) fn invocation_error_flow(&self, effects: &crate::sema::types::CallableEffects, return_ty: &Type) -> Result<crate::sema::types::CalleeErrorFlow, crate::sema::constraints::ConstraintResolutionError> {
        let may_error = self.invocation_may_error(effects)?;
        Ok(return_ty.callee_error_flow(Some(if may_error { &[Effect::Error] } else { &[] })))
    }

    pub(super) fn invocation_may_error(&self, effects: &crate::sema::types::CallableEffects) -> Result<bool, crate::sema::constraints::ConstraintResolutionError> {
        let contract = self.type_constraints.resolve_effect(effects.contract())?;
        Ok(match contract {
            crate::sema::effects::EffectContract::Unknown => true,
            crate::sema::effects::EffectContract::Known(expression) => expression.direct().contains(Effect::Error)
                || expression.variables().any(|(_, mask)| mask.contains(Effect::Error)),
        })
    }

    fn record_callee_error_flow(&mut self, flow: crate::sema::types::CalleeErrorFlow, span: Span) {
        match flow {
            crate::sema::types::CalleeErrorFlow::None => {}
            crate::sema::types::CalleeErrorFlow::Latent => { self.latent_stream_error_spans.insert(span); }
            crate::sema::types::CalleeErrorFlow::Immediate => {
                self.propagating_error_spans.insert(span);
                self.record_captured_failure(span);
            }
        }
    }

    /// An operation that can fail with any error contributes it to the
    /// `try` around it.
    pub(super) fn record_captured_failure(&mut self, span: Span) {
        if self.boundary.retry_attempt_depth > 0
            && let Some(errors) = self.boundary.error_boundary_errors.last_mut()
        {
            errors.push((WrapperErrorContribution::Explicit(Type::Error), span));
        }
    }

    fn record_producer_propagation(&mut self, error: &Type, span: Span) {
        if matches!(self.boundary.current_return, Some(super::ReturnContext::Producer))
            && let Some(owner) = self.boundary.effect_owner
        {
            let errors = self.producer_propagations.entry(owner).or_default().entry(span).or_default();
            if !errors.contains(error) {
                errors.push(error.clone());
            }
        }
    }

    fn record_statement_propagation_context(
        &mut self,
        error: &Type,
        span: Span,
    ) {
        if self.boundary.current_yield.is_some() {
            return;
        }
        if self.inferred_returns.is_some()
            && self.boundary.current_return == Some(super::ReturnContext::Function(Type::Unknown))
        {
            self.inferred_propagations.push((error.clone(), span));
        }
    }

    pub(super) fn record_statement_error(&mut self, ty: &Type, span: Span) {
        self.record_control_error(
            ty,
            span,
            "statement failure propagation",
        );
    }

    /// A run form's failure on its completion policy or a redirection: it
    /// propagates under the rules of a statement-position `Result[Unit]`,
    /// and `subject` names the cause in the one diagnostic it reports.
    pub(super) fn record_run_completion_error(&mut self, span: Span, subject: &str) {
        self.record_control_error(
            &Type::Result(Box::new(Type::Unit), Box::new(Type::ProcessError)),
            span,
            subject,
        );
    }

    /// A `Result[Bool]` in a control position of a condition propagates its
    /// failure under the rules of a statement-position `Result[Unit]`.
    pub(super) fn record_condition_error(&mut self, ty: &Type, span: Span) {
        self.record_control_error(
            ty,
            span,
            "condition failure propagation",
        );
    }

    /// A `Result` in a control position cannot be a value, so its failure
    /// leaves through the nearest capture or the function.
    fn record_control_error(
        &mut self,
        ty: &Type,
        span: Span,
        subject: &str,
    ) {
        let Type::Result(_, error) = ty else {
            return;
        };
        self.require_effect(Effect::Error, span, subject);
        if self.boundary.retry_attempt_depth == 0 {
            self.record_producer_propagation(error, span);
            self.record_statement_propagation_context(error, span);
            return;
        }
        if let Some(errors) = self.boundary.error_boundary_errors.last_mut() {
            errors.push((WrapperErrorContribution::Explicit(error.as_ref().clone()), span));
        }
    }

    pub(super) fn establish_optional_subject(&mut self, present: &Type, subject: &Type, span: Span) {
        let expected = Type::Optional(Box::new(present.clone()));
        if let Err(conflict) = self.type_constraints.constrain(&expected, subject, span) {
            self.report_inferred_type_conflict(conflict);
        }
    }

    fn defer_record_optional_fields(&mut self, expected: &Type, actual: &Type, span: Span) -> Option<(Type, Type)> {
        if !self.collecting_local_constraints() {
            return None;
        }
        let (Ok(Type::Record(expected_fields)), Ok(actual)) =
            (self.type_constraints.resolve(expected), self.type_constraints.resolve(actual))
        else {
            return None;
        };
        let mut expected_rest = expected_fields.as_ref().clone();
        let mut deferred = false;
        for (name, expected_field) in expected_fields.iter() {
            if !matches!(expected_field, Type::Optional(_)) {
                continue;
            }
            let actual_field = match &actual {
                Type::Record(fields) => fields.get(name).cloned(),
                Type::Inference(_) => self.type_constraints.recorded_field_type(&actual, &[*name]).ok().flatten(),
                _ => None,
            };
            let Some(actual_field) = actual_field else { continue };
            let Ok(actual_field) = self.type_constraints.resolve(&actual_field) else { continue };
            if !matches!(actual_field, Type::Inference(_)) {
                continue;
            }
            if !self.defer_optional_assignment(expected_field, &actual_field, span) {
                continue;
            }
            self.defer_record_field_to_body_end(expected_field, &actual_field, span);
            expected_rest.insert(*name, actual_field);
            deferred = true;
        }
        deferred.then(|| (Type::Record(expected_rest.into()), actual))
    }

    fn constrain_inferred_expectation(
        &mut self,
        expected: &Type,
        actual: &Type,
        span: Span,
    ) -> Result<(), crate::sema::constraints::ConstraintConflict> {
        if let Some((expected_rest, actual_rest)) = self.defer_record_optional_fields(expected, actual, span) {
            return self.constrain_inferred_expectation(&expected_rest, &actual_rest, span);
        }
        match self.method_result_matches_written_path_return(expected, actual) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => return Err(crate::sema::constraints::ConstraintConflict { expected: expected.clone(), actual: actual.clone(), initializer: None, established: None, contribution: span, resolution_error: Some(error) }),
        }
        if self.prepared_nullable_seed(expected).is_some()
            && self.type_constraints.resolve(actual).is_ok_and(|actual| matches!(actual, Type::Inference(_)))
            && self.defer_optional_assignment(expected, actual, span)
        {
            return Ok(());
        }
        if let Some(seed) = self.prepared_nullable_seed(expected) {
            if self.collecting_local_constraints() {
                self.type_constraints
                    .constrain_nullable_seed(seed, actual, span)?;
                self.record_nullable_storage_check(seed, actual, span);
                Ok(())
            } else {
                self.type_constraints
                    .check_nullable_seed(seed, actual, span)
            }
        } else if self.defer_optional_assignment(expected, actual, span) {
            Ok(())
        } else if self.local_list_record_input_context(expected, actual).map_err(|error| crate::sema::constraints::ConstraintConflict {
            expected: expected.clone(), actual: actual.clone(), initializer: None, established: None,
            contribution: span, resolution_error: Some(error),
        })? {
            self.type_constraints.constrain_context(expected, actual, span)
        } else if expected.contains_inference() {
            self.type_constraints.constrain(expected, actual, span)?;
            self.record_unanchored_list_input_check(expected, actual, span);
            Ok(())
        } else {
            self.type_constraints
                .constrain_context(expected, actual, span)
        }
    }

    fn report_rejected_map_key(&mut self, conflict: &crate::sema::constraints::ConstraintConflict) -> bool {
        let Some((origin, value)) = [(&conflict.expected, &conflict.actual), (&conflict.actual, &conflict.expected)]
            .into_iter()
            .find_map(|(variable, value)| self.type_constraints.map_key_requirement_rejecting(variable, value).map(|origin| (origin, value.clone())))
        else {
            return false;
        };
        let seeded = self.seeded_local_inference_type(origin);
        match seeded {
            Some(Type::Set(_)) => self.error(conflict.contribution, &format!("Set elements require Str, Int, UInt, Bool, Bytes, Path, or Duration, not {value}"), DiagnosticCode::CheckSetElementType),
            Some(Type::Map(_, _)) => self.error(conflict.contribution, &format!("unsupported Map key type {value}"), DiagnosticCode::CheckMapKey),
            _ => return false,
        }
        true
    }

    pub(super) fn report_inferred_type_conflict(
        &mut self,
        conflict: crate::sema::constraints::ConstraintConflict,
    ) {
        if !conflict.expected.contains_inference()
            && !conflict.actual.contains_inference()
            && !conflict.expected.contains_recovery()
            && !conflict.actual.contains_recovery()
            && conflict.actual.any_flows_to_concrete(&conflict.expected)
        {
            self.expect_type(&conflict.expected, &conflict.actual, conflict.contribution);
            return;
        }
        if let Some((conversion, value)) = [(&conflict.expected, &conflict.actual), (&conflict.actual, &conflict.expected)]
            .into_iter()
            .find_map(|(variable, value)| self.type_constraints.conversion_requirement_rejecting(variable, value).map(|conversion| (conversion, value.clone())))
        {
            self.error(
                conflict.contribution,
                &format!("{value} cannot be used here: the generic parameter it is bound to is used {}", conversion.requirement()),
                DiagnosticCode::CheckTypeMismatch,
            );
            return;
        }
        if self.type_constraints.excludes_iteration_failure(&conflict.expected, &conflict.actual) {
            let (message, label) = if matches!(conflict.actual.unvalidated(), Type::Stream(_) | Type::Result(_, _)) {
                ("pulling from this value requires the `error` effect of the function that iterates it".to_owned(), format!("found {}, and a pull from it can fail", conflict.actual))
            } else {
                (format!("the function that iterates this value fails only with {}", conflict.expected), format!("expected {}, found {}", conflict.expected, conflict.actual))
            };
            self.diagnostics.push(Diagnostic::error(message)
                .with_code(DiagnosticCode::CheckTypeMismatch)
                .with_label(Label::primary(conflict.contribution, label))
                .with_note("let that function propagate the failure (add `error` to its effect clause, or return a `Result` whose error type admits it), or pass a `List`"));
            return;
        }
        let mut diagnostic = Diagnostic::error("inferred types disagree")
            .with_code(DiagnosticCode::CheckTypeMismatch)
            .with_label(Label::primary(
                conflict.contribution,
                format!("expected {}, found {}", conflict.expected, conflict.actual),
            ));
        if let (Type::Callable(expected), Type::Callable(actual)) = (&conflict.expected, &conflict.actual)
            && expected.kind == actual.kind
            && expected.sig.params.len() == actual.sig.params.len()
            && let Some((index, (expected_param, actual_param))) = expected.sig.params.iter()
                .zip(&actual.sig.params)
                .enumerate()
                .find(|(_, (expected, actual))| expected.name != actual.name)
        {
            diagnostic = diagnostic.with_note(format!(
                "parameter {} is named `{}`, expected `{}`",
                index + 1, actual_param.name, expected_param.name,
            ));
        }
        if let Some(origin) = conflict.initializer {
            diagnostic =
                diagnostic.with_label(Label::secondary(origin, "type inference started here"));
        }
        if let Some(established) = conflict.established {
            diagnostic =
                diagnostic.with_label(Label::secondary(established, "type established here"));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn expect_type(&mut self, expected: &Type, actual: &Type, span: Span) {
        if self.scheme_callable_types_compatible(expected, actual) { return; }
        if expected.contains_inference() || actual.contains_inference() {
            match self.constrain_inferred_expectation(expected, actual, span) {
                Ok(()) => return self.defer_inferred_static_module_contracts(expected, actual, span),
                Err(conflict) => match self
                    .type_constraints
                    .missing_required_open_record_field(expected, actual)
                {
                    Ok(Some(missing)) => {
                        self.report_unknown_field(span, missing, std::iter::empty());
                    }
                    Err(crate::sema::constraints::ConstraintResolutionError::TypeSize) => {
                        self.error(span, "type exceeds the supported size", DiagnosticCode::CheckTypeSize);
                    }
                    Ok(None)
                    | Err(
                        crate::sema::constraints::ConstraintResolutionError::ForeignVariable
                        | crate::sema::constraints::ConstraintResolutionError::TypeDepth,
                    ) => {
                        if !self.report_rejected_map_key(&conflict) {
                            self.report_inferred_type_conflict(conflict);
                        }
                    }
                }
            }
            return;
        }
        if actual == expected {
            return self.defer_static_module_contracts(expected, actual, span);
        }
        let flows_to_concrete = actual.any_flows_to_concrete(expected);
        if flows_to_concrete && expected.contains_typed_callable() {
            // No validation can establish a callable signature, so the
            // report offers no `.require` rewrite.
            self.report_dynamic_boundary(
                format!("unchecked {actual} cannot establish {expected}: a callable signature cannot be validated at run time; keep the value as `Proc` or `Pure` and call it dynamically"),
                None,
                span,
            );
            return;
        }
        if flows_to_concrete {
            let target = (*actual == Type::Any).then_some(expected);
            self.report_dynamic_boundary(
                format!("unchecked {actual} cannot establish {expected}; validate with `.require(Type)` or use a checked type pattern"),
                target,
                span,
            );
            return;
        }
        if !actual.matches_expected(expected) {
            // Two module types print alike; the exports that differ are the
            // useful part of the report.
            let unmet_exports = match (expected, actual) {
                (Type::Module(expected), Type::Module(actual)) => expected.unmet_by(actual),
                _ => Vec::new(),
            };
            let unnarrowed_member = !matches!(expected, Type::Union(_))
                && matches!(actual, Type::Union(members)
                    if members.iter().any(|member| member.matches_expected(expected)));
            // Collections are invariant, so a list of one member is not a
            // list of the union even though each element would fit.
            let member_collection = match (expected, actual) {
                (Type::List(expected), Type::List(actual)) => {
                    matches!(**expected, Type::Union(_)) && actual.matches_expected(expected)
                }
                _ => false,
            };
            let unvalidated = Self::validated_mismatch_note(expected, actual);
            let unwrap_help = match actual {
                Type::Result(ok, _) if !expected.is_result() && matches!(**ok, Type::Unknown) => Some(format!(
                    "`fail` and `Err(...)` give a Result; a function that can fail this way returns `Result[{expected}]`"
                )),
                Type::Result(ok, _) if !expected.is_result() && ok.matches_expected(expected) => {
                    Some(Self::result_unwrap_help(None, ok))
                }
                _ => None,
            };
            let unhandled_items = matches!(
                (expected, actual),
                (Type::List(expected), Type::List(actual))
                    if !expected.is_result()
                        && matches!(actual.as_ref(), Type::Result(ok, _) if ok.matches_expected(expected))
            );
            let general_error =
                matches!((expected, actual), (Type::ErrorFamily(_), Type::Error));
            let duration_note = match (expected, actual) {
                (Type::Duration, Type::Int) => {
                    Some("a Duration is written `30s` or `250ms`; an Int of milliseconds becomes one as `1ms * count`")
                }
                (Type::Duration, Type::Str) => Some("a Duration is written `30s` or `250ms`, without quotes"),
                _ => None,
            };
            let (expected, actual) = self.mismatch_labels(expected, actual);
            let mut unmet_exports = unmet_exports.into_iter();
            // A branching expression takes the type of a branch, and each
            // branch was checked against the same expectation: when one of
            // them reported this mismatch at its own tail, the whole
            // expression has nothing to add.
            let message = match unmet_exports.next() {
                Some(unmet) => format!("expected {expected}, found {actual}: {unmet}"),
                None => format!("expected {expected}, found {actual}"),
            };
            if self.branch_constructs.contains(&span)
                && self.diagnostics.iter().any(|reported| {
                    reported.code == Some(DiagnosticCode::CheckTypeMismatch)
                        && reported.labels.first().is_some_and(|label| {
                            label.span != span
                                && label.span.source_id == span.source_id
                                && span.start() <= label.span.start()
                                && label.span.end() <= span.end()
                                && label.message.as_deref() == Some(message.as_str())
                        })
                })
            {
                return;
            }
            let mut diagnostic = Diagnostic::error("type mismatch")
                .with_code(DiagnosticCode::CheckTypeMismatch)
                .with_label(Label::primary(span, message));
            if let Some(note) = unvalidated {
                diagnostic = diagnostic.with_note(note);
            }
            if unnarrowed_member {
                diagnostic = diagnostic.with_note(format!(
                    "a union value is a {expected} only after `value is {expected}` or a `name is {expected}` match arm proves it"
                ));
            }
            if let Some(help) = unwrap_help {
                diagnostic = diagnostic.with_fix_hint(FixHint::new(help));
            }
            if let Some(note) = duration_note {
                diagnostic = diagnostic.with_note(note);
            }
            if unhandled_items {
                diagnostic = diagnostic.with_note(
                    "each item is still a Result: handle it where the list is built, with `?` or a `match` on the item",
                );
            }
            if member_collection {
                diagnostic = diagnostic.with_note(
                    "a List is invariant in its element type; build the list with the union element type, for example `[item for item in items]` where the union list is expected",
                );
            }
            for reason in unmet_exports {
                diagnostic = diagnostic.with_note(reason);
            }
            if general_error {
                diagnostic = diagnostic.with_note(format!(
                    "a general `Error`, such as the `e` of an `Err(e)` arm, may come from any family; take an `Error` here and match its variants with an `else =>` arm, or match `Err({expected}.Variant {{..}})` on the Result itself"
                ));
            }
            self.diagnostics.push(diagnostic);
        } else {
            self.defer_static_module_contracts(expected, actual, span);
        }
    }

    pub(super) fn operand_subject(source: &str, span: Span) -> Option<&str> {
        source
            .get(span.range())
            .map(|text| text.trim().trim_start_matches('$'))
            .filter(|text| !text.is_empty())
    }

    pub(super) fn reject_context_scope_input(
        &mut self,
        span: Span,
        message: &str,
        input: &Type,
        subject: Option<&str>,
        kind: crate::syntax::arena::ContextScopeKind,
    ) {
        let mut diagnostic = Diagnostic::error(message)
            .with_code(DiagnosticCode::CheckContextScopeInput)
            .with_label(Label::primary(span, message));
        if let Type::Result(ok, _) = input
            && (ok.accepts_context_scope_input(kind)
                || (kind == crate::syntax::arena::ContextScopeKind::Env
                    && matches!(ok.unvalidated(), Type::ErasedRecord | Type::Record(_) | Type::Map(..))))
        {
            diagnostic = diagnostic.with_fix_hint(FixHint::new(Self::result_unwrap_help(subject, ok)));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn result_unwrap_help(subject: Option<&str>, ok: &Type) -> String {
        let fallback = match ok.unvalidated() {
            Type::Int => "0",
            Type::Float => "0.0",
            Type::Str => "\"\"",
            Type::Bool => "false",
            _ => "fallback",
        };
        let (propagate, recover) = match subject {
            Some(subject) => (format!("{subject}?"), format!("{subject} ?? {fallback}")),
            None => ("?".to_string(), format!("?? {fallback}")),
        };
        format!("unwrap it with `{propagate}` (propagate), `{recover}` (recover), or `match`")
    }

    pub(super) fn nested_result_tail_read(&self, arena: &ArenaProgram, read: ExprId) -> Option<NestedResultTail> {
        if !matches!(arena.arena.expr_kind(read), ArenaExprKind::Ident(_)) {
            return None;
        }
        let binding = self.resolved_bindings.expressions.get(&read)?;
        self.nested_result_tails.get(binding).cloned()
    }

    pub(super) fn record_nested_result_tail(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: crate::syntax::arena::BindingTargetId,
        initializer: ExprId,
        initializer_ty: &Type,
        annotated_or_mutable: bool,
    ) {
        let Some(binding) = self.resolved_bindings.target(target) else {
            return;
        };
        if let Some(tail) = NestedResultTail::of_initializer(arena, source, initializer) {
            self.nested_result_tails.insert(binding, tail);
        } else if !annotated_or_mutable
            && initializer_ty.is_result()
            && self.may_propagate_error()
            && let Some(origin) = ResultInitializer::of(arena, initializer)
        {
            self.result_initializers.insert(binding, origin);
        }
    }

    pub(super) fn result_initializer_read(&self, arena: &ArenaProgram, read: ExprId) -> Option<ResultInitializer> {
        if !matches!(arena.arena.expr_kind(read), ArenaExprKind::Ident(_)) {
            return None;
        }
        let binding = self.resolved_bindings.expressions.get(&read)?;
        self.result_initializers.get(binding).copied()
    }

    fn with_result_unwrap_help(
        diagnostic: Diagnostic,
        nested: Option<&NestedResultTail>,
        subject: Option<&str>,
        ok: &Type,
    ) -> Diagnostic {
        match nested {
            Some(nested) => nested.attach(diagnostic),
            None => diagnostic.with_fix_hint(FixHint::new(Self::result_unwrap_help(subject, ok))),
        }
    }

    pub(super) fn report_field_access_on_result(
        &mut self,
        receiver: &Type,
        subject: Option<&str>,
        nested: Option<&NestedResultTail>,
        initializer: Option<(&str, ResultInitializer)>,
        span: Span,
    ) {
        let Type::Result(ok, _) = receiver else {
            return;
        };
        let label = match subject {
            Some(subject) => format!("`{subject}` is a {receiver}, not a record"),
            None => format!("this value is a {receiver}, not a record"),
        };
        let diagnostic = Diagnostic::error("field access requires a record-like value")
            .with_code(DiagnosticCode::CheckFieldAccess)
            .with_label(Label::primary(span, label))
            .with_note("the rule: a field is read from a record; a Result holds a record or an error, so unwrap it first");
        let diagnostic = Self::with_result_unwrap_help(diagnostic, nested, subject, ok);
        let diagnostic = match initializer {
            Some((source, initializer)) => initializer.attach(source, diagnostic, subject),
            None => diagnostic,
        };
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn report_result_operand_misuse(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        left: (&Type, Span, ExprId),
        right: (&Type, Span, ExprId),
    ) -> bool {
        let ((result_ty, span, operand), other) = match (left.0, right.0) {
            (Type::Result(..), other) if !other.is_result() => ((left.0, left.1, left.2), other),
            (other, Type::Result(..)) if !other.is_result() => ((right.0, right.1, right.2), other),
            _ => return false,
        };
        let Type::Result(ok, _) = result_ty else {
            return false;
        };
        let against_null = *other == Type::Null;
        if result_ty.contains_inference()
            || other.contains_inference()
            || !(against_null || other.matches_expected(ok))
        {
            return false;
        }
        let text = Self::operand_subject(source, span);
        let subject = text.unwrap_or("this value");
        let (header, label) = if against_null {
            (
                format!("`{subject}` is a {result_ty}, not an optional"),
                "a Result is never null; it holds a value or an error",
            )
        } else {
            (
                format!("`{subject}` is a {result_ty}, not a plain {ok}"),
                "this is a Result, not its value",
            )
        };
        let nested = self.nested_result_tail_read(arena, operand);
        let diagnostic = Diagnostic::error(header)
            .with_code(DiagnosticCode::CheckTypeMismatch)
            .with_label(Label::primary(span, label));
        let mut diagnostic = Self::with_result_unwrap_help(diagnostic, nested.as_ref(), text, ok);
        if against_null && nested.is_none() && crate::sema::wrapper_operation::null_fallback_type(result_ty, &Type::Null).is_some() {
            diagnostic = diagnostic.with_fix_hint(FixHint::new(format!(
                "for a value that is null in place of the error, bind `{} ?? null`",
                text.unwrap_or("VALUE")
            )));
        }
        self.diagnostics.push(diagnostic);
        true
    }

    /// Reports `check.union-narrow` and returns true when `ty` is a union. A
    /// union value supports only what needs no knowledge of its member, so
    /// every operation that reads the value calls this with the receiver or
    /// operand type before it looks for a concrete one.
    pub(super) fn reject_unnarrowed_union(
        &mut self,
        ty: &Type,
        use_site: &str,
        span: Span,
    ) -> bool {
        let Type::Union(members) = ty else {
            return false;
        };
        let first = members[0]
            .annotation_source()
            .unwrap_or_else(|| "Member".to_string());
        self.diagnostics.push(
            Diagnostic::error(format!("{ty} must be narrowed to one member before {use_site}"))
                .with_code(DiagnosticCode::CheckUnionNarrow)
                .with_label(Label::primary(span, format!("this value is {ty}")))
                .with_note(format!(
                    "test it (`if value is {first} {{ ... }}`) or match it with one `name is Member` arm per member"
                )),
        );
        true
    }

    /// Rejects an `Any` value used by an operation that interprets it: an
    /// operand, a condition, a display, or a command word. `target` is the
    /// one type the operation accepts here, when the context names one.
    pub(super) fn reject_dynamic_use(&mut self, use_site: &str, target: Option<&Type>, span: Span) {
        let message = match target {
            Some(target) => format!(
                "unchecked Any used as {use_site} must be validated as {target}; validate with `.require({target})` or use a checked type pattern"
            ),
            None => format!(
                "unchecked Any used as {use_site} must be validated; validate with `.require(Type)` or use a checked type pattern"
            ),
        };
        self.report_dynamic_boundary(message, target, span);
    }

    /// Reports `check.dynamic-boundary`. When the `Any` expression at `span`
    /// was recorded and `target` has a source spelling, the fix appends
    /// `.require(T)?`; it is offered only where that `?` may propagate an
    /// `Error`, so applying it never introduces an effect or error mismatch.
    fn report_dynamic_boundary(&mut self, message: String, target: Option<&Type>, span: Span) {
        let mut diagnostic = Diagnostic::error(message.clone())
            .with_code(DiagnosticCode::CheckDynamicBoundary)
            .with_label(Label::primary(span, message));
        if let Some(target) = target
            && self.may_propagate_error()
            && let Some(receiver) = self.dynamic_require_receivers.get(&span)
            && let Some(spelled) = if receiver.inferred.as_ref() == Some(target) {
                Some(String::new())
            } else {
                require_target_spelling(target)
            }
        {
            let message = format!("validate the dynamic value as {target}");
            let grouped = receiver.grouped;
            if grouped {
                diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                    Span::at(span.source_id, span.start()),
                    message.clone(),
                    "(",
                ));
            }
            let suffix = format!("{}.require({spelled})?", if grouped { ")" } else { "" });
            diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                Span::at(span.source_id, span.end()),
                message,
                suffix,
            ));
        }
        self.diagnostics.push(diagnostic);
    }

    /// Whether `?` on a `Result[_, Error]` checks here without a new
    /// diagnostic; mirrors the context rules of `check_propagation`.
    fn may_propagate_error(&self) -> bool {
        if self.boundary.retry_attempt_depth > 0 {
            return true;
        }
        let effects = self.boundary.current_effects.as_ref();
        if effects.is_some_and(|effects| !effects.contains(&Effect::Error)) {
            return false;
        }
        let context = effects.is_some()
            || self.boundary.current_return.as_ref()
                .is_none_or(super::ReturnContext::accepts_failure)
            || (self.inferred_returns.is_some()
                && self.boundary.current_return == Some(super::ReturnContext::Function(Type::Unknown)));
        let error_fits = match &self.boundary.current_return {
            Some(super::ReturnContext::Function(Type::Result(_, error))) => {
                Type::Error.matches_expected(error)
            }
            _ => true,
        };
        context && error_fits
    }

    /// `Record` alone cannot explain a mismatch between two records, so
    /// records are spelled as their checked application (`Observation[Int]`)
    /// or, failing that, their structural fields.
    fn mismatch_labels(&self, expected: &Type, actual: &Type) -> (String, String) {
        let label = |ty: &Type| match ty {
            Type::Record(fields) => self
                .record_constructors
                .application_label(ty)
                .unwrap_or_else(|| {
                    let fields = fields
                        .iter()
                        .map(|(name, ty)| format!("{name}: {ty}"))
                        .collect::<Vec<_>>();
                    format!("{{{}}}", fields.join(", "))
                }),
            _ => ty.to_string(),
        };
        if let (Type::Module(expected), Type::Module(actual)) = (expected, actual) {
            let label = |module: &crate::sema::types::ModuleType| match &module.origin {
                crate::sema::types::ModuleOrigin::Contract(definition) => self.module_contract_names.get(definition)
                    .map_or_else(|| "module".to_string(), ToString::to_string),
                crate::sema::types::ModuleOrigin::Static(key) => format!("module `{}`", self.static_module_name(*key)),
                crate::sema::types::ModuleOrigin::Unknown | crate::sema::types::ModuleOrigin::JoinedStatic(_) => "module".to_string(),
            };
            (label(expected), label(actual))
        } else {
            let (short_expected, short_actual) = if matches!((expected, actual), (Type::Record(_), Type::Record(_))) {
                (label(expected), label(actual))
            } else {
                (expected.to_string(), actual.to_string())
            };
            if short_expected != short_actual {
                return (short_expected, short_actual);
            }
            // Keep existing labels unless both bounded expansions complete
            // and actually distinguish the types.
            if let (Some(expected), Some(actual)) = (
                expanded_record_mismatch_label(expected),
                expanded_record_mismatch_label(actual),
            ) {
                if expected != actual { return (expected, actual); }
            }
            (short_expected, short_actual)
        }
    }

    pub(super) fn type_from_ann(&mut self, type_ann: &TypeAnnRef) -> Type {
        self.type_from_arena(&type_ann.program, type_ann.id)
    }

    pub(super) fn type_from_arena(&mut self, program: &ArenaProgram, type_id: TypeExprId) -> Type {
        let ty = self.resolve_type_expression(program, type_id);
        if ty.exceeds_type_size_limit() {
            self.error(
                program.arena.type_expr_span(type_id),
                "type exceeds the supported size",
                DiagnosticCode::CheckTypeSize,
            );
            return Type::Invalid;
        }
        self.resolved_type_expressions.annotations.insert((self.current_namespace, type_id), ty.clone());
        ty
    }

    fn resolve_type_expression(&mut self, program: &ArenaProgram, type_id: TypeExprId) -> Type {
        let tag = program.arena.type_expr_tags[type_id.index()];
        let data = program.arena.type_expr_data[type_id.index()];
        let span = program.arena.type_expr_span(type_id);
        match tag {
            ArenaTypeExprTag::Applied => match self.record_constructors.resolve_type_checked(
                &program.arena,
                type_id,
                self.current_namespace,
            ) {
                Ok(ty) => ty,
                Err(error) => {
                    self.error(span, &error.message, error.code);
                    Type::Invalid
                }
            },
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                self.type_from_name(name, span)
            }
            ArenaTypeExprTag::Qualified => {
                let namespace = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                let qualified = Name::dotted(namespace, name);
                if self.error_families.contains_key(&qualified) {
                    return Type::ErrorFamily(self.canonical_error_family(qualified));
                }
                if self.error_facets.contains(&qualified) {
                    return Type::ErrorFacet(qualified);
                }
                match self.record_constructors.resolve_type_checked(
                    &program.arena,
                    type_id,
                    self.current_namespace,
                ) {
                    Ok(ty) => ty,
                    Err(error)
                        if matches!(
                            error.code,
                            DiagnosticCode::CheckTypeArity | DiagnosticCode::CheckRecursiveType
                        ) =>
                    {
                        self.error(span, &error.message, error.code);
                        Type::Invalid
                    }
                    Err(_) => self.type_from_qualified_name(namespace, name, span),
                }
            }
            ArenaTypeExprTag::List => Type::List(Box::new(
                self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize)),
            )),
            ArenaTypeExprTag::NonEmpty => Type::non_empty(
                self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize)),
            ),
            ArenaTypeExprTag::Set => {
                let element =
                    self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize));
                self.require_set_element_type(&element, span);
                Type::Set(Box::new(element))
            }
            ArenaTypeExprTag::Map => {
                let key = TypeExprId::from_optional_raw(data.rhs)
                    .map_or(Type::Str, |id| self.type_from_arena(program, id));
                if !key.is_map_key() && !key.is_recovery() {
                    self.error(
                        span,
                        "Map keys require Str, Int, UInt, Bool, Bytes, Path, or Duration",
                        DiagnosticCode::CheckMapKeyType,
                    );
                }
                Type::Map(
                    Box::new(key),
                    Box::new(
                        self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize)),
                    ),
                )
            }
            ArenaTypeExprTag::Stream => Type::Stream(Box::new(
                self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize)),
            )),
            ArenaTypeExprTag::Module => {
                let inner = TypeExprId::from_index(data.lhs as usize);
                match self.type_from_arena(program, inner) {
                    Type::Module(exports) => Type::Module(exports),
                    Type::Record(fields) => {
                        let exports = fields
                            .iter()
                            .map(|(name, ty)| {
                                (
                                    *name,
                                    ModuleExportType::Value {
                                        ty: ty.clone(),
                                        optional: false,
                                    },
                                )
                            })
                            .collect::<BTreeMap<_, _>>();
                        Type::Module(Composite::new(crate::sema::types::ModuleType::open(
                            exports,
                        )))
                    }
                    Type::Unknown | Type::Invalid => Type::Module(Composite::new(
                        crate::sema::types::ModuleType::open(BTreeMap::new()),
                    )),
                    other => {
                        self.error(
                            program.arena.type_expr_span(inner),
                            &format!("Module[...] expected a module contract, found `{other}`"),
                            DiagnosticCode::CheckTypeMismatch,
                        );
                        Type::Invalid
                    }
                }
            }
            ArenaTypeExprTag::Result => Type::Result(
                Box::new(self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize))),
                Box::new(
                    TypeExprId::from_optional_raw(data.rhs)
                        .map_or(Type::Error, |err| self.type_from_arena(program, err)),
                ),
            ),
            ArenaTypeExprTag::Optional => Type::Optional(Box::new(
                self.type_from_arena(program, TypeExprId::from_index(data.lhs as usize)),
            )),
            ArenaTypeExprTag::Union => {
                let members = program
                    .arena
                    .union_type_members(type_id)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|member| self.type_from_arena(program, member))
                    .collect::<Vec<_>>();
                if let Some(reason) = crate::sema::types::union_member_error(&members) {
                    self.error(span, &reason, DiagnosticCode::CheckUnionType);
                    return Type::Invalid;
                }
                Type::Union(members)
            }
            ArenaTypeExprTag::Callable => {
                let Ok(callable) = crate::sema::types::TypedCallable::from_type_expr(
                    &program.arena,
                    type_id,
                    |ty| Ok::<_, !>(self.type_from_arena(program, ty)),
                );
                if let Some(reason) =
                    crate::sema::types::TypedCallable::type_expr_error(&program.arena, type_id)
                {
                    self.error(span, &reason, DiagnosticCode::CheckCallableType);
                    return Type::Invalid;
                }
                Type::Callable(Composite::new(callable))
            }
        }
    }

    pub(super) fn type_from_name(&mut self, name: Name, span: Span) -> Type {
        if BuiltinTypeName::parse(&name.as_str()) == Some(BuiltinTypeName::Unknown) {
            self.error(
                span,
                "`Unknown` is not a source type; use `Any` for dynamic values",
                DiagnosticCode::CheckUnknownType,
            );
            return Type::Invalid;
        }
        if let Some(body) = self.type_defs.get(&name).cloned() {
            return self.type_from_body(name, body, span);
        }
        if let Some(builtin) = Type::builtin_from_name(&name.as_str()) {
            return builtin;
        }
        if let Some(record) = standard_record_type(&name.as_str()) {
            return record;
        }
        if self.error_families.contains_key(&name) {
            return Type::ErrorFamily(self.canonical_error_family(name));
        }
        if self.error_facets.contains(&name) {
            return Type::ErrorFacet(name);
        }
        self.report_unknown_type(name, span);
        Type::Invalid
    }

    /// Whether `name` before a dot is an imported or standard module, or a type
    /// that is built in or that this file declares.
    fn is_known_qualifier(&self, name: Name) -> bool {
        self.type_namespaces.contains_key(&name)
            || self.type_defs.contains_key(&name)
            || self.error_families.contains_key(&name)
            || super::decl::is_builtin_or_standard_record_type_name(name.as_str())
            || api_spec().is_standard_module(&name.as_str())
    }

    /// Reports a name qualified by `module` as `code`, or as an unknown
    /// namespace when nothing in this file has that name.
    pub(super) fn report_in_module(&mut self, module: &str, span: Span, message: &str, code: DiagnosticCode) {
        if self.is_known_qualifier(Name::from(module)) {
            self.error(span, message, code);
            return;
        }
        self.error_with_note(
            span,
            message,
            DiagnosticCode::CheckUnknownNamespace,
            format!(
                "no module is loaded as `{module}`; add `use {module}` at the top of the file, or write the name that its `use` gives it"
            ),
        );
    }

    fn report_unknown_type(&mut self, name: Name, span: Span) {
        let exporters = self
            .type_namespaces
            .iter()
            .filter(|(_, types)| types.contains_key(&name))
            .map(|(namespace, _)| format!("`{namespace}.{name}`"))
            .collect::<BTreeSet<_>>();
        if exporters.is_empty() {
            self.error(span, "unknown type", DiagnosticCode::CheckUnknownType);
            return;
        }
        let exporters = exporters.into_iter().collect::<Vec<_>>().join(" or ");
        self.error_with_note(
            span,
            "unknown type",
            DiagnosticCode::CheckUnknownType,
            format!("an imported type keeps its module name; write {exporters}"),
        );
    }

    pub(super) fn type_from_qualified_name(
        &mut self,
        namespace: Name,
        name: Name,
        span: Span,
    ) -> Type {
        let qualified = Name::dotted(namespace, name);
        if self.error_families.contains_key(&qualified) {
            return Type::ErrorFamily(self.canonical_error_family(qualified));
        }
        if xsh_registry::enums::builtin_enum(&qualified.as_str()).is_some() {
            return Type::Tag(qualified);
        }
        if self.error_facets.contains(&qualified) {
            return Type::ErrorFacet(qualified);
        }
        let Some(types) = self.type_namespaces.get(&namespace) else {
            self.report_in_module(&namespace.as_str(), span, "unknown type namespace", DiagnosticCode::CheckUnknownType);
            return Type::Invalid;
        };
        let Some(ty) = types.get(&name).cloned() else {
            self.error(
                span,
                "unknown exported type",
                DiagnosticCode::CheckUnknownType,
            );
            return Type::Invalid;
        };
        ty
    }

    pub(super) fn type_from_body(&mut self, key: Name, body: TypeDefBody, span: Span) -> Type {
        if self.resolving_types.contains(&key) {
            self.error(
                span,
                "recursive type aliases are not supported",
                DiagnosticCode::CheckRecursiveType,
            );
            return Type::Invalid;
        }
        self.resolving_types.push(key);
        let ty = match body {
            TypeDefBody::Declared(program, definition) => match self
                .record_constructors
                .resolve_definition_checked(&program.arena, definition)
            {
                Ok(ty) => ty,
                Err(error) => {
                    self.error(span, &error.message, error.code);
                    Type::Invalid
                }
            },
            TypeDefBody::Parameterized(arity) => {
                self.error(
                    span,
                    &format!("type `{key}` requires {arity} type arguments"),
                    DiagnosticCode::CheckTypeArity,
                );
                Type::Invalid
            }
            TypeDefBody::Resolved(ty) => ty,
            TypeDefBody::Alias(alias) => self.type_from_ann(&alias),
            TypeDefBody::RecordSchema(fields) => {
                let mut record = BTreeMap::new();
                for field in fields {
                    record.insert(field.name, self.type_from_ann(&field.ty));
                }
                Type::Record(record.into())
            }
            TypeDefBody::ModuleContract { definition, entries, exact } => {
                let mut exports = BTreeMap::new();
                for entry in entries {
                    let export_ty = match entry.kind {
                        ModuleContractEntryKind::Value(ty) => ModuleExportType::Value {
                            ty: self.type_from_ann(&ty),
                            optional: entry.optional,
                        },
                        ModuleContractEntryKind::Proc {
                            params,
                            effects,
                            return_ty,
                        } => ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
                            sig: self.callable_type_from_parts(params, effects, return_ty),
                            optional: entry.optional,
                        },
                        ModuleContractEntryKind::Pure { params, return_ty } => {
                            ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure,
                                sig: self.callable_type_from_parts(params, None, return_ty),
                                optional: entry.optional,
                            }
                        }
                    };
                    exports.insert(entry.name, export_ty);
                }
                self.module_contracts_declared = true;
                self.module_contract_names.insert(definition, key);
                Type::Module(Composite::new(crate::sema::types::ModuleType {
                    exports,
                    exact,
                    origin: crate::sema::types::ModuleOrigin::Contract(definition),
                }))
            }
            TypeDefBody::TagUnion(variants) => {
                Type::Tag(variants.first().map_or(key, |variant| variant.type_name))
            }
        };
        self.resolving_types.pop();
        ty
    }

    fn callable_type_from_parts(
        &mut self,
        params: Vec<ContractParam>,
        effects: Option<Vec<Effect>>,
        return_ty: TypeAnnRef,
    ) -> CallableType {
        CallableType {
            params: params
                .into_iter()
                .map(|param| CallableParamType {
                    name: param.name,
                    ty: if let Some(annotation) = &param.ty {
                        self.type_from_ann(annotation)
                    } else {
                        self.infer_checked_parameter(&param.program, "", &param.source)
                    },
                    defaulted: param.defaulted,
                    rest: param.rest,
                })
                .collect(),
            return_ty: Box::new(self.type_from_ann(&return_ty)),
            effects: crate::sema::types::CallableEffects::from_clause(effects),
        }
    }
}

fn null_branch_payload<'a>(left: &'a Type, right: &'a Type) -> Option<&'a Type> {
    match (left, right) {
        (Type::Null, payload) | (payload, Type::Null) => Some(payload),
        _ => None,
    }
}

fn null_branch_candidate(left: &Type, right: &Type) -> bool {
    null_branch_payload(left, right).is_some_and(|payload| !matches!(payload, Type::Any | Type::Unknown | Type::Invalid))
}

pub(super) fn join_null_branches(left: &Type, right: &Type) -> Option<Type> {
    let payload = null_branch_payload(left, right)?;
    match payload {
        Type::Null | Type::Optional(_) => Some(payload.clone()),
        _ => Some(Type::Optional(Box::new(payload.clone()))),
    }
}

#[derive(Clone, Copy)]
pub(super) enum TypeExpectation<'a> {
    Required(&'a Type),
    BranchCandidate(&'a Type),
}

impl<'a> TypeExpectation<'a> {
    pub(super) fn context(self) -> &'a Type {
        match self {
            Self::Required(ty) | Self::BranchCandidate(ty) => ty,
        }
    }

    pub(super) fn with_context<'b>(self, context: &'b Type) -> TypeExpectation<'b> {
        match self {
            Self::Required(_) => TypeExpectation::Required(context),
            Self::BranchCandidate(_) => TypeExpectation::BranchCandidate(context),
        }
    }

    pub(super) fn accepts_optional_branch(self, actual: &Type) -> bool {
        matches!(self, Self::BranchCandidate(previous)
            if null_branch_candidate(previous, actual)
                || matches!(actual, Type::Optional(_)) && previous.matches_expected(actual))
    }
}

pub(super) fn next_branch_expectation<'a>(
    inherited: Option<TypeExpectation<'a>>,
    previous: Option<&'a Type>,
) -> Option<TypeExpectation<'a>> {
    match (inherited, previous) {
        (Some(TypeExpectation::Required(expected)), _) => {
            Some(TypeExpectation::Required(expected))
        }
        (
            Some(TypeExpectation::BranchCandidate(candidate)),
            Some(previous),
        ) if matches!(previous, Type::Optional(_)) && candidate.matches_expected(previous) => {
            Some(TypeExpectation::BranchCandidate(previous))
        }
        (Some(expectation @ TypeExpectation::BranchCandidate(_)), _) => Some(expectation),
        (None, Some(previous)) => Some(TypeExpectation::BranchCandidate(previous)),
        (None, None) => None,
    }
}

pub(super) fn merge_checked_branches(
    expectation: Option<TypeExpectation<'_>>,
    previous: &Type,
    actual: &Type,
) -> Option<Type> {
    let candidate = match expectation? {
        TypeExpectation::Required(expected) => {
            let expected = expected.result_ok().unwrap_or(expected);
            if let Some(joined) = join_null_branches(previous, actual)
                && joined.matches_expected(expected)
            {
                return Some(joined);
            }
            return if actual.matches_expected(expected) && previous.matches_expected(actual) {
                Some(actual.clone())
            } else if actual.matches_expected(expected) && previous.matches_expected(expected) {
                Some(expected.clone())
            } else {
                None
            };
        }
        TypeExpectation::BranchCandidate(candidate) => candidate,
    };
    if null_branch_candidate(previous, actual) {
        join_null_branches(previous, actual)
    } else if actual.matches_expected(previous) {
        Some(previous.clone())
    } else if matches!(actual, Type::Optional(_)) && previous.matches_expected(actual) {
        Some(actual.clone())
    } else if matches!(candidate, Type::Optional(_))
        && previous.matches_expected(candidate)
        && actual.matches_expected(candidate)
    {
        Some(candidate.clone())
    } else {
        None
    }
}

pub(super) fn result_types(ty: &Type) -> Option<(Type, Type)> {
    match ty {
        Type::Result(ok, err) => Some((ok.as_ref().clone(), err.as_ref().clone())),
        Type::Unknown => Some((Type::Unknown, Type::Unknown)),
        Type::Any => Some((Type::Any, Type::Any)),
        _ => None,
    }
}

pub(super) fn collection_item_ty(ty: &Type) -> Type {
    match ty {
        Type::List(item) => item.as_ref().clone(),
        Type::Unknown => Type::Unknown,
        Type::Any => Type::Any,
        _ => Type::Unknown,
    }
}

#[cfg(test)]
#[path = "nullable_join_tests.rs"]
mod nullable_join_tests;

#[cfg(test)]
mod identical_expectation_tests {
    use super::{BTreeMap, Checker, Composite, Name, Span, Type};
    use crate::sema::check::CheckOptions;

    #[test]
    fn nested_record_diagnostic_expansion_is_bounded() {
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), "let value = 1\n");
        parsed.arena.symbol_owner().with_current(|| {
            use super::expanded_record_mismatch_label as expand;
            let mut deep = Type::Int;
            for _ in 0..32 { deep = Type::List(Box::new(deep)); }
            assert!(expand(&deep).is_some());
            assert!(expand(&Type::List(Box::new(deep))).is_none());

            let record = |count: usize, name_width: usize| Type::Record(Composite::new(
                (0..count).map(|index| (Name::intern(&format!("f{index}_{}", "x".repeat(name_width))), Type::Int)).collect::<BTreeMap<_, _>>()
            ));
            assert!(expand(&record(32, 8)).is_some());
            assert!(expand(&record(256, 0)).is_none());
            assert!(expand(&record(40, 256)).is_none());

            // Both old short labels must survive when either expansion fails.
            let left = Type::Record(Composite::new(BTreeMap::from([(Name::intern("p"), record(1, 3))])));
            let right = Type::Record(Composite::new(BTreeMap::from([(Name::intern("p"), record(256, 0))])));
            let checker = Checker::new(CheckOptions::default());
            assert_eq!(checker.mismatch_labels(&left, &right), ("{p: Record}".to_owned(), "{p: Record}".to_owned()));
        });
    }

    #[test]
    fn identical_expectations_report_nothing_and_unchecked_values_still_report() {
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), "let value = 1\n");
        parsed.arena.symbol_owner().with_current(|| {
            let nested = Type::Record(Composite::new(BTreeMap::from([(Name::intern("inner"), Type::Any)])));
            let record = Type::Record(Composite::new(BTreeMap::from([
                (Name::intern("dynamic"), Type::Any),
                (Name::intern("items"), Type::List(Box::new(Type::Any))),
                (Name::intern("nested"), Type::Optional(Box::new(nested))),
            ])));
            let types = [
                Type::Any,
                Type::Unknown,
                Type::Invalid,
                Type::Int,
                Type::ErasedRecord,
                Type::DynamicModule,
                Type::List(Box::new(Type::Any)),
                Type::Stream(Box::new(Type::Any)),
                Type::Optional(Box::new(Type::Any)),
                Type::Map(Box::new(Type::Str), Box::new(Type::Any)),
                Type::Result(Box::new(Type::Any), Box::new(Type::Error)),
                Type::Union(vec![Type::Int, Type::Str]),
                record.clone(),
            ];
            let span = Span::at(crate::source::SourceId::new(0), 0);
            for ty in &types {
                let copy = ty.clone();
                assert!(!copy.any_flows_to_concrete(ty), "{ty}");
                assert!(copy.matches_expected(ty), "{ty}");
                let mut checker = Checker::new(CheckOptions::default());
                checker.expect_type(ty, &copy, span);
                assert!(checker.diagnostics.is_empty(), "{ty}: {:?}", checker.diagnostics);
            }
            let mut checker = Checker::new(CheckOptions::default());
            checker.expect_type(&Type::List(Box::new(Type::Int)), &Type::List(Box::new(Type::Any)), span);
            checker.expect_type(&Type::Int, &Type::Str, span);
            assert_eq!(checker.diagnostics.len(), 2, "{:?}", checker.diagnostics);
        });
    }
}

/// Where a function is declared: the text from its `pure` or `proc` to
/// the `{` of its body, `proc date_ns(date: Str) -> Int`, and its line. A
/// diagnostic quotes it to say where a type comes from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DeclarationHeader {
    pub(super) text: String,
    pub(super) span: Span,
    pub(super) line: usize,
}

impl DeclarationHeader {
    /// The header of the function `name` whose body starts at `body`.
    /// `None` unless the whole header is written on the line of the body's
    /// `{`.
    pub(super) fn of_function(source: &str, name: Name, body: Span) -> Option<Self> {
        let end = body.start();
        if source.get(end..end + 1) != Some("{") {
            return None;
        }
        let line_start = source[..end].rfind('\n').map_or(0, |newline| newline + 1);
        let line = &source[line_start..end];
        let called = format!("{name}(");
        let start = line
            .match_indices(&called)
            .filter_map(|(at, _)| {
                let before = line[..at].trim_end();
                ["pure", "proc"].into_iter().find_map(|keyword| {
                    let start = before.strip_suffix(keyword).map(str::len)?;
                    before[..start]
                        .chars()
                        .next_back()
                        .is_none_or(|previous| !previous.is_alphanumeric() && previous != '_')
                        .then_some(start)
                })
            })
            .last()?;
        let text = line[start..].trim_end();
        let header_start = line_start + start;
        Some(Self {
            text: text.to_owned(),
            span: Span::new(body.source_id, header_start, header_start + text.len()),
            line: source[..line_start].matches('\n').count() + 1,
        })
    }
}

impl Checker {
    /// Explains `?` written after `inner` when `?` cannot unwrap its value:
    /// it names where the value's type comes from and offers dropping the `?`.
    pub(super) fn explain_written_try(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        reported: usize,
        try_span: Span,
        inner: ExprId,
        inner_ty: &Type,
    ) {
        if !self.diagnostics[reported..].iter().any(|diagnostic| {
            diagnostic.code == Some(DiagnosticCode::CheckTryResult)
        }) {
            return;
        }
        let question = Span::new(try_span.source_id, try_span.end().saturating_sub(1), try_span.end());
        if source.get(question.range()) != Some("?") {
            return;
        }
        let inner_span = arena.arena.expr_span(inner);
        let callee = match arena.arena.expr_kind(inner) {
            ArenaExprKind::Call { callee, .. } => match arena.arena.expr_kind(callee) {
                ArenaExprKind::Ident(name) => Some((arena.arena.expr_span(callee), name)),
                _ => None,
            },
            _ => None,
        };
        let declaration = callee.and_then(|(callee_span, name)| {
            let target = self.selected_function_calls.get(&inner_span).or_else(|| self.selected_function_calls.get(&callee_span))?;
            let body = arena.arena.span(arena.arena.block(arena.arena.function_def(target.definition).body).span);
            (body.source_id == try_span.source_id)
                .then(|| DeclarationHeader::of_function(source, name, body))
                .flatten()
                .map(|header| (name, header, target.namespace.is_none() && self.procs.contains_key(&target.name)))
        });
        let parenthesized = source.get(try_span.start()..question.start()).is_some_and(|operand| operand.trim_start().starts_with('('));
        let ty = self.type_constraints.resolve(inner_ty).unwrap_or_else(|_| inner_ty.clone());
        for diagnostic in &mut self.diagnostics[reported..] {
            match diagnostic.code {
                Some(DiagnosticCode::CheckTryResult) => {
                    let mut enriched = diagnostic.clone();
                    if callee.is_some()
                        && let Some(label) = enriched.labels.first_mut()
                    {
                        label.message = Some(format!("this call has type {ty}, not Result"));
                    }
                    if let Some((name, header, proc)) = &declaration {
                        let why = if *proc {
                            format!("a proc's failures propagate to its caller on their own, so a call to it has type {ty}")
                        } else {
                            format!("it returns {ty}, not a Result, so there is no failure to unwrap")
                        };
                        enriched = enriched
                            .with_label(Label::secondary(header.span, format!("`{name}` returns {ty}")))
                            .with_note(format!("`{name}` is declared `{}` at line {}; {why}", header.text, header.line));
                    }
                    *diagnostic = if parenthesized {
                        // Without the `?` the parentheses may be redundant,
                        // which is an error of its own.
                        enriched.with_fix_hint(FixHint::new("drop the `?`"))
                    } else {
                        enriched.with_edit(source, FixHint::deletion(question, "drop the `?`"))
                    };
                }
                _ => {}
            }
        }
    }

    /// `check.result-fallback`: `??` after a value of type `ty`, which is
    /// never null and never an error, so the fallback can never be used.
    pub(super) fn reject_fallback_on_plain_value(&mut self, source: &str, ty: &Type, left: Span, right: Span) {
        let message = "`??` requires a Result or Optional value";
        if ty.contains_recovery() {
            self.error(left, message, DiagnosticCode::CheckResultFallback);
            return;
        }
        let subject = Self::operand_subject(source, left).map_or_else(|| "this value".to_owned(), |subject| format!("`{subject}`"));
        let mut diagnostic = Diagnostic::error(message)
            .with_code(DiagnosticCode::CheckResultFallback)
            .with_label(Label::primary(left, format!("{subject} has type {ty}, never null or an error")))
            .with_note(format!(
                "the rule: `??` supplies a value when a Result holds an error or an Optional holds null; a value of type {ty} always holds its value, so the fallback is never used"
            ));
        let (written_left, written_right) = (Self::written_operand(source, left), Self::written_operand(source, right));
        let fallback = Span::new(left.source_id, written_left.end(), written_right.end());
        let separable = Self::only_fallback_operator(source, written_left, written_right);
        let written = source.get(fallback.range()).map(str::trim).filter(|text| !text.contains('\n'));
        if separable && let Some(written) = written {
            diagnostic = diagnostic.with_edit(source, FixHint::deletion(fallback, format!("drop the `{written}`")));
        } else if let Some(right) = source.get(right.range()).filter(|text| !text.contains('\n')) {
            diagnostic = diagnostic.with_fix_hint(FixHint::new(format!("drop `??` and its fallback `{right}`")));
        }
        self.diagnostics.push(diagnostic);
    }

    /// `check.ambiguous-grouping`: `a < b ?? c` recovers the Bool of
    /// `a < b`, which never fails. Where `b` can be absent or failed and
    /// `b` holds no Bool, the fallback was meant for `b`. `reported` counts the
    /// diagnostics from before `left` was checked.
    pub(super) fn reject_ungrouped_compared_fallback(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        left: ExprId,
        right: ExprId,
        reported: usize,
    ) -> Option<Type> {
        let ArenaExprKind::Binary { op, right: fallible, .. } = arena.arena.expr_kind(left) else {
            return None;
        };
        let comparison = arena.arena.expr_span(left);
        let (fallible, right_span) = (arena.arena.expr_span(fallible), arena.arena.expr_span(right));
        let (written_fallible, written_right) = (Self::written_operand(source, fallible), Self::written_operand(source, right_span));
        // Parentheses around the comparison keep the `??` outside it on purpose.
        let ungrouped = Self::only_fallback_operator(source, comparison, written_right);
        let separate = matches!(
            arena.arena.expr_kind(right),
            ArenaExprKind::Null | ArenaExprKind::ValueBlock(_) | ArenaExprKind::Binary { op: BinaryOp::And | BinaryOp::Or, .. }
        );
        if !grouping::is_comparison(op) || !ungrouped || separate {
            return None;
        }
        let operand = self.expr_types.get(&fallible)?;
        let value = operand.result_ok().or_else(|| operand.optional_inner())?.clone();
        if value.contains_recovery() || matches!(value, Type::Inference(_)) || Type::Bool.matches_expected(&value) {
            return None;
        }
        // The grouping mistake explains what the comparison said about its
        // unrecovered operand. A comparison that said nothing is one two
        // Optionals allow, and its Bool may take a fallback.
        let (unrecovered, earlier): (Vec<_>, Vec<_>) = self
            .diagnostics
            .split_off(reported)
            .into_iter()
            .partition(|diagnostic| {
                diagnostic.labels.first().is_some_and(|label| label.span == comparison || label.span == fallible)
            });
        self.diagnostics.extend(earlier);
        if unrecovered.is_empty() {
            return None;
        }
        let found = self.check_expr_arena(arena, source, right, Some(&value));
        self.expect_type(&value, &found, right_span);
        self.report_ungrouped_fallback(source, &value, Span::new(fallible.source_id, written_fallible.start(), written_right.end()));
        Some(Type::Bool)
    }

    /// `operand` with the parentheses written directly around it. An operator
    /// stands on one side of `operand`, so each pair holds nothing else.
    fn written_operand(source: &str, operand: Span) -> Span {
        let (mut start, mut end) = (operand.start(), operand.end());
        while let (Some(before), Some(after)) = (source.get(..start), source.get(end..)) {
            let (outer, rest) = (before.trim_end(), after.trim_start());
            if !outer.ends_with('(') || !rest.starts_with(')') {
                break;
            }
            start = outer.len() - 1;
            end = source.len() - rest.len() + 1;
        }
        Span::new(operand.source_id, start, end)
    }

    fn only_fallback_operator(source: &str, left: Span, right: Span) -> bool {
        source.get(left.end()..right.start()).is_some_and(|between| between.trim() == "??")
    }

    fn report_ungrouped_fallback(&mut self, source: &str, value: &Type, grouped: Span) {
        let mut diagnostic = Diagnostic::error("group a `??` that a comparison applies to")
            .with_code(DiagnosticCode::CheckAmbiguousGrouping)
            .with_label(Label::primary(grouped, "add parentheses around this operand"))
            .with_note(format!(
                "the rule: `??` binds looser than a comparison, so without parentheses the fallback for this {value} is the comparison's Bool"
            ));
        if let Some(text) = source.get(grouped.range()) {
            diagnostic = diagnostic.with_edit(source, FixHint::replacement(grouped, "add parentheses", format!("({text})")).exact());
        }
        self.diagnostics.push(diagnostic);
    }

    /// `check.ambiguous-grouping`: `a ?? b != c` falls back to the Bool of
    /// `b != c`, because `??` binds loosest. Where `a` holds no Bool, the
    /// comparison was meant to apply to the whole `a ?? b`.
    pub(super) fn reject_ungrouped_fallback_comparison(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: &Type,
        left: Span,
        right: ExprId,
    ) -> Option<Type> {
        let ArenaExprKind::Binary { op, left: fallback, right: compared } = arena.arena.expr_kind(right) else {
            return None;
        };
        let right = arena.arena.expr_span(right);
        // A parenthesis after `??` groups the comparison on purpose.
        let left = Self::written_operand(source, left);
        let ungrouped = Self::only_fallback_operator(source, left, right);
        if !grouping::is_comparison(op) || !ungrouped || value.contains_recovery() || matches!(value, Type::Inference(_)) || Type::Bool.matches_expected(value) {
            return None;
        }
        let fallback_span = arena.arena.expr_span(fallback);
        let found = self.check_expr_arena(arena, source, fallback, Some(value));
        self.expect_type(value, &found, fallback_span);
        let compared_with = (!matches!(op, BinaryOp::In | BinaryOp::NotIn)).then_some(value);
        self.check_expr_arena(arena, source, compared, compared_with);
        let grouped = Span::new(left.source_id, left.start(), Self::written_operand(source, fallback_span).end());
        self.report_ungrouped_fallback(source, value, grouped);
        Some(Type::Bool)
    }

    /// `check.type-mismatch`: `x ?? null` where `x` is an Optional or a plain
    /// value, so the fallback adds nothing.
    pub(super) fn reject_null_fallback(&mut self, source: &str, left: Span, right: Span) {
        let fallback = Span::new(left.source_id, left.end(), right.end());
        let hint = "drop the `?? null`; the value is already null when it is missing";
        let diagnostic = Diagnostic::error("`??` cannot fall back to `null`")
            .with_code(DiagnosticCode::CheckTypeMismatch)
            .with_label(Label::primary(right, "the value on the left is not a Result"));
        self.diagnostics.push(
            if source.get(fallback.range()).is_some_and(|text| text.split_whitespace().eq(["??", "null"])) {
                diagnostic.with_edit(source, FixHint::deletion(fallback, hint))
            } else {
                diagnostic.with_fix_hint(FixHint::new(hint))
            },
        );
    }

    /// `check.null-safe-field`: `?.` after a value of type `ty`, which is
    /// never null, so the field is read with `.`.
    pub(super) fn reject_null_safe_field_on_plain_value(&mut self, source: &str, ty: &Type, base: Span, span: Span) {
        let message = "`?.` requires an Optional or Result value";
        if ty.contains_recovery() {
            self.error(span, message, DiagnosticCode::CheckNullSafeField);
            return;
        }
        let mut diagnostic = Diagnostic::error(message)
            .with_code(DiagnosticCode::CheckNullSafeField)
            .with_label(Label::primary(span, format!("the receiver has type {ty}, never null or an error")))
            .with_note(format!(
                "the rule: `?.` reads a field only when an Optional is not null or a Result is not an error; a value of type {ty} is always present, so read the field with `.`"
            ));
        // Only the receiver's closing parentheses may come before the `?.`.
        let operator = source.get(base.end()..span.end()).and_then(|between| {
            let offset = between.find("?.")?;
            between[..offset]
                .chars()
                .all(|c| c == ')' || c.is_whitespace())
                .then(|| Span::new(span.source_id, base.end() + offset, base.end() + offset + 2))
        });
        if let Some(operator) = operator {
            diagnostic = diagnostic.with_edit(source, FixHint::replacement(operator, "read the field with `.`", "."));
        }
        self.diagnostics.push(diagnostic);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScopeForm {
    Cd,
    Env,
    Within,
    TempDir,
    With,
    Try,
}

impl ScopeForm {
    fn of(kind: &ArenaExprKind) -> Option<(Self, BlockId)> {
        let form = match kind {
            ArenaExprKind::ContextScope { kind: ContextScopeKind::Cwd, block, .. } => (Self::Cd, *block),
            ArenaExprKind::ContextScope { kind: ContextScopeKind::Env, block, .. } => (Self::Env, *block),
            ArenaExprKind::ContextScope { kind: ContextScopeKind::Within, block, .. } => (Self::Within, *block),
            ArenaExprKind::TempDirScope { block, .. } => (Self::TempDir, *block),
            ArenaExprKind::ResourceScope { block, .. } => (Self::With, *block),
            ArenaExprKind::Capture(block) => (Self::Try, *block),
            _ => return None,
        };
        Some(form)
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Cd => "cd",
            Self::Env => "env",
            Self::Within => "within",
            Self::TempDir => "tempdir",
            Self::With => "with",
            Self::Try => "try",
        }
    }

    const fn noun(self) -> &'static str {
        match self {
            Self::Try => "block",
            _ => "scope",
        }
    }
}

/// The initializer of a binding that holds a Result unwrapped, when adding
/// `?` at its end makes the binding hold the value: an unannotated `let`
/// whose initializer is one call, name, field or index, in a context a
/// failure may leave.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ResultInitializer {
    span: Span,
}

impl ResultInitializer {
    const LONGEST_WRITTEN: usize = 60;

    fn of(arena: &ArenaProgram, initializer: ExprId) -> Option<Self> {
        matches!(
            arena.arena.expr_kind(initializer),
            ArenaExprKind::Call { .. } | ArenaExprKind::Ident(_) | ArenaExprKind::Field { .. } | ArenaExprKind::Index { .. }
        )
        .then(|| Self { span: arena.arena.expr_span(initializer) })
    }

    fn attach(self, source: &str, diagnostic: Diagnostic, subject: Option<&str>) -> Diagnostic {
        let Some(written) = source
            .get(self.span.range())
            .map(str::trim)
            .filter(|written| !written.is_empty() && !written.contains('\n') && written.len() <= Self::LONGEST_WRITTEN)
        else {
            return diagnostic;
        };
        let held = subject.map_or_else(|| "the binding".to_owned(), |subject| format!("`{subject}`"));
        diagnostic
            .with_label(Label::secondary(self.span, format!("the Result comes from `{written}`")))
            .with_edit(
                source,
                FixHint::replacement(
                    Span::at(self.span.source_id, self.span.end()),
                    format!("add `?` where the Result is produced, so {held} holds the value"),
                    "?",
                ),
            )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum NestedTailExpr {
    Scope(ScopeForm),
    Written(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct NestedResultTail {
    outer: ScopeForm,
    inner: NestedTailExpr,
    tail_end: Span,
}

impl NestedResultTail {
    const LONGEST_WRITTEN_TAIL: usize = 40;

    fn of_initializer(arena: &ArenaProgram, source: &str, initializer: ExprId) -> Option<Self> {
        let ArenaExprKind::Try(scope) = arena.arena.expr_kind(initializer) else {
            return None;
        };
        let (outer, body) = ScopeForm::of(&arena.arena.expr_kind(scope))?;
        let last = arena.arena.stmt_ids(arena.arena.block(body).statements).last()?;
        let ArenaStmtKind::Expr(tail) = arena.arena.stmt_kind(arena.arena.core_stmt_id(last)) else {
            return None;
        };
        let span = arena.arena.expr_span(tail);
        if span.is_empty() {
            return None;
        }
        let inner = match ScopeForm::of(&arena.arena.expr_kind(tail)) {
            Some((form, _)) => NestedTailExpr::Scope(form),
            None => {
                let written = source.get(span.range())?.trim();
                if written.is_empty() || written.contains('\n') || written.len() > Self::LONGEST_WRITTEN_TAIL {
                    return None;
                }
                NestedTailExpr::Written(written.to_owned())
            }
        };
        Some(Self { outer, inner, tail_end: Span::new(span.source_id, span.end() - 1, span.end()) })
    }

    fn help(&self) -> String {
        let outer = self.outer.word();
        match &self.inner {
            NestedTailExpr::Scope(inner) => format!(
                "the `{}` {} is the tail of the `{outer}` body, so its Result is the body's value; add `?` after its `}}`",
                inner.word(),
                inner.noun(),
            ),
            NestedTailExpr::Written(written) => format!(
                "`{written}` is the tail of the `{outer}` body, so its Result is the body's value; add `?` after it"
            ),
        }
    }

    pub(super) fn attach(&self, diagnostic: Diagnostic) -> Diagnostic {
        let insertion = Span::at(self.tail_end.source_id, self.tail_end.end());
        diagnostic
            .with_label(Label::secondary(self.tail_end, "add `?` here"))
            .with_fix_hint(FixHint::replacement(insertion, self.help(), "?"))
    }
}
