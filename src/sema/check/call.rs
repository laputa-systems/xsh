#![allow(clippy::single_call_fn)]

use super::expr::is_path_like_type;
use super::{
    ApiArgCheck, BTreeMap, Checker, Diagnostic, FxHashSet, Label,
    MethodReceiver, ModuleExportType, Name, QualifiedName, Span, Type, UnaryOp, api_spec,
    call_arg_expr_id_arena, call_arg_span_arena,
};
use crate::diagnostic::DiagnosticCode;
use crate::syntax::arena::{
    ArenaCallArg, ArenaCallArgKind, ArenaExprKind, ArenaProgram, ArenaRange, ExprId,
};
use std::sync::Arc;

/// A method call on a `Result` receiver reaches the held value unless `Result` itself defines the method.
pub(crate) fn result_method_unwraps(name: &str) -> bool {
    api_spec().method_overloads(MethodReceiver::Result, name).is_none()
}

pub(super) struct ReusedCallInstance {
    callable: Arc<crate::sema::schemes::CallableScheme>,
    instantiated: crate::sema::constraints::InstantiatedScheme,
    params: Vec<super::FunctionParamSig>,
}

enum CallInstance {
    Fresh(crate::sema::constraints::InstantiatedScheme, Vec<super::FunctionParamSig>),
    Reused(Arc<ReusedCallInstance>),
}

impl CallInstance {
    fn instantiated(&self) -> &crate::sema::constraints::InstantiatedScheme {
        match self {
            Self::Fresh(instantiated, _) => instantiated,
            Self::Reused(reused) => &reused.instantiated,
        }
    }

    fn into_parts(self) -> (Vec<super::FunctionParamSig>, Type) {
        match self {
            Self::Fresh(instantiated, params) => (params, instantiated.return_type),
            Self::Reused(reused) => (reused.params.clone(), reused.instantiated.return_type.clone()),
        }
    }
}

fn call_instance_is_reusable(callable: &crate::sema::schemes::CallableScheme) -> bool {
    let requirements = callable.requirements();
    !callable.is_quantified()
        && requirements.map_key_parameters.is_empty()
        && requirements.conversion_parameters.is_empty()
        && requirements.iteration_parameters.is_empty()
        && requirements.effect_predicates.is_empty()
        && requirements.applications.is_empty()
        && requirements.operations.is_empty()
        && requirements.methods.is_empty()
        && requirements.wrappers.is_empty()
        && requirements.guard_calls.is_empty()
}

fn schema_contains_inference(schema: &crate::sema::constants::SchemaExpectation) -> bool {
    let mut found = false;
    schema.clone().map_arguments(&mut |ty: &mut Type| found |= ty.contains_inference());
    found
}

enum FunctionSelectionRole {
    Invocation,
    ValueReference,
}

fn call_instantiation_error_message(
    error: crate::sema::constraints::SchemeOperationError,
) -> String {
    use crate::sema::constraints::SchemeOperationError;
    use crate::sema::schemes::SchemeBuildError;

    match error {
        SchemeOperationError::Application(error) => format!("callable application requirement failed: {error:?}"),
        SchemeOperationError::Effects(error) => format!("callable effect requirement failed: {error:?}"),
        SchemeOperationError::Operation(error) => format!("sealed operation requirement failed: {error}"),
        SchemeOperationError::Wrapper(error) => format!("wrapper requirement failed: {error}"),
        SchemeOperationError::Resolution(error) => {
            format!("generic call inference resolution failed: {error:?}")
        }
        SchemeOperationError::Build(error) => {
            let reason = match error {
                SchemeBuildError::RecoveryType => "argument contains a recovery type",
                SchemeBuildError::UnresolvedType => "type argument remains unresolved",
                SchemeBuildError::UnresolvedRow => "row argument remains unresolved",
                #[cfg(test)]
                SchemeBuildError::RigidVariable => "argument contains an unbound rigid variable",
                SchemeBuildError::InvalidValidatedBase => "validated argument has an invalid base",
                SchemeBuildError::UnboundTypeParameter => "type parameter is unbound",
                SchemeBuildError::UnboundRowParameter => "row parameter is unbound",
                SchemeBuildError::UnboundEffectParameter => "effect parameter is unbound",
                SchemeBuildError::UnusedEffectParameter => "effect parameter is unused",
                SchemeBuildError::DuplicateEffectParameter => "effect parameter is duplicated",
                SchemeBuildError::UnusedTypeParameter => "type parameter is unused",
                SchemeBuildError::UnusedRowParameter => "row parameter is unused",
                SchemeBuildError::DuplicateTypeParameter => "type parameter is duplicated",
                SchemeBuildError::DuplicateRowParameter => "row parameter is duplicated",
                SchemeBuildError::RowLacksMismatch => "row evidence violates its lacks set",
                SchemeBuildError::UnresolvedEffects => "generic target requires a finite checked effect contract",
                SchemeBuildError::UnresolvedCallableApplication => "callable application remains unresolved",
                SchemeBuildError::UnresolvedSealedOperation => "sealed arithmetic operation remains unresolved",
                SchemeBuildError::UnresolvedMethodFamily => "generic method family remains unresolved",
                SchemeBuildError::UnsupportedMethodFamily => "generic method has no registered member for its input",
                SchemeBuildError::AmbiguousMethodFamily => "generic method inputs select multiple registered family members",
                SchemeBuildError::UnresolvedWrapper => "wrapper relationship has no complete call evidence",
                SchemeBuildError::UnresolvedGuardScope => "guarded requirement scope remains unresolved",
                SchemeBuildError::DynamicType => "argument contains a dynamic type",
                SchemeBuildError::BodyTypeNotBound => "target body has an unbound type",
                SchemeBuildError::ConflictingBodyFact => "body expression has conflicting completion and value facts",
                SchemeBuildError::MapKey => "type argument does not satisfy the MapKey requirement",
                SchemeBuildError::Conversion => "type argument does not satisfy its value conversion requirements",
                SchemeBuildError::UnresolvedSchema => "callable schema contract has no ground representation",
            };
            format!("generic call instantiation failed: {reason}")
        }
        SchemeOperationError::Constraint(conflict) => format!(
            "generic call constraints conflict: expected {:?}, found {:?}{}",
            conflict.expected,
            conflict.actual,
            conflict
                .resolution_error
                .map_or_else(String::new, |error| format!(" ({error:?})")),
        ),
    }
}


#[allow(dead_code)]
/// A positional error-constructor argument and the field it fills.
struct PositionalErrorArgument {
    span: Span,
    field: Name,
    /// The argument is the bare name of its field, so naming it is a pun.
    names_field: bool,
}

impl PositionalErrorArgument {
    /// Names the field this argument fills. The edit is built from the span
    /// and the field alone: the argument may sit in an imported module, whose
    /// text the checker of the importing program does not hold.
    fn named_fix(&self) -> super::FixHint {
        let message = format!("pass `{}` by name", self.field);
        if self.names_field {
            super::FixHint::replacement(self.span, message, format!("{}:", self.field))
        } else {
            super::FixHint::replacement(
                Span::new(self.span.source_id, self.span.start(), self.span.start()),
                message,
                format!("{}: ", self.field),
            )
        }
    }
}

impl Checker {
    pub(super) fn warn_flattened_error_handler_arena(
        &mut self,
        arena: &ArenaProgram,
        value: ExprId,
        pattern: crate::syntax::arena::PatternId,
        subject: &Type,
    ) {
        use crate::syntax::arena::ArenaPatternKind;
        let Type::Result(_, error) = subject else {
            return;
        };
        if !matches!(
            error.as_ref(),
            Type::Error | Type::ProcessError | Type::ErrorFamily(_) | Type::ErrorVariant { .. }
        ) {
            return;
        }
        let ArenaPatternKind::Constructor {
            name,
            arg: Some(arg),
        } = arena.arena.pattern(pattern).kind
        else {
            return;
        };
        if name != "Err" {
            return;
        }
        let ArenaPatternKind::Binding(failure) = arena.arena.pattern(arg).kind else {
            return;
        };
        self.warn_flattened_error_translation_arena(arena, value, failure);
    }

    pub(super) fn single_error_handler_value_arena(
        arena: &ArenaProgram,
        block: crate::syntax::arena::BlockId,
    ) -> Option<ExprId> {
        use crate::syntax::arena::{ArenaExprOrRun, ArenaStmtKind};
        let mut statements = arena.arena.stmt_ids(arena.arena.block(block).statements);
        let statement = statements.next()?;
        if statements.next().is_some() {
            return None;
        }
        match arena.arena.stmt_kind(arena.arena.core_stmt_id(statement)) {
            ArenaStmtKind::Expr(value)
            | ArenaStmtKind::Return(Some(ArenaExprOrRun::Expr(value))) => Some(value),
            _ => None,
        }
    }

    pub(super) fn warn_flattened_error_translation_arena(
        &mut self,
        arena: &ArenaProgram,
        value: ExprId,
        failure: Name,
    ) {
        let value = match arena.arena.expr_kind(value) {
            ArenaExprKind::ValueBlock(block) => {
                match Self::single_error_handler_value_arena(arena, block) {
                    Some(value) => value,
                    None => return,
                }
            }
            _ => value,
        };
        let ArenaExprKind::Call { callee, args } = arena.arena.expr_kind(value) else {
            return;
        };
        if !matches!(arena.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name == "Err") {
            return;
        }
        let [arg] = arena.arena.call_args(args) else {
            return;
        };
        let ArenaCallArgKind::Positional(outer) = arg.kind else {
            return;
        };
        let ArenaExprKind::Call { callee, args } = arena.arena.expr_kind(outer) else {
            return;
        };
        let ArenaExprKind::Field {
            base,
            name: variant,
        } = arena.arena.expr_kind(callee)
        else {
            return;
        };
        let ArenaExprKind::Ident(family) = arena.arena.expr_kind(base) else {
            return;
        };
        if !self
            .error_families
            .get(&family)
            .is_some_and(|family| family.variants.contains_key(&variant))
        {
            return;
        }
        let [arg] = arena.arena.call_args(args) else {
            return;
        };
        let message = match arg.kind {
            ArenaCallArgKind::Positional(value) => value,
            ArenaCallArgKind::Named { name, value, .. } if name == "message" => value,
            _ => return,
        };
        let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(message) else {
            return;
        };
        if name != "message"
            || !matches!(arena.arena.expr_kind(base), ArenaExprKind::Ident(name) if name == failure)
        {
            return;
        }
        self.warning(arena.arena.expr_span(value),
            &format!("error translation retains only `{failure}.message`; consider `cause: {failure}` to preserve its typed diagnostic chain (no automatic fix)"),
            DiagnosticCode::CheckErrorCause);
    }

    pub(super) fn expect_json_compatible(&mut self, ty: &Type, span: Span) {
        if !ty.is_json_compatible_with(&|name| self.wire_enums.mappings.contains_key(&name)) {
            self.error(
                span,
                "value is not JSON-compatible; convert Path, Bytes, Status, Result, and errors explicitly",
                DiagnosticCode::CheckJsonCompatible,
            );
        }
    }
}

/// Arena-native mirror of `check_call` and its callees — fully native, no
/// raise-fallback branches remain (the `Path` constructor and generic
/// method-dispatch cases now go through `method.rs`'s arena-native
/// `check_registered_method_arena`/`check_method_dispatch_arena`).
impl Checker {
    pub(super) fn check_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        call: ExprId,
        callee: ExprId,
        args_range: ArenaRange,
        span: Span,
        expected_context: Option<&Type>,
    ) -> Type {
        self.check_call_arena_with_arguments(
            arena, source, callee, arena.arena.call_args(args_range), Some(args_range), None, super::method::HostCallSource::Expression(call), span, expected_context,
        )
    }

    pub(super) fn check_call_with_checked_argument_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        callee: ExprId,
        argument: super::args::CheckedCallArgument<'_>,
        span: Span,
        expected_context: Option<&Type>,
    ) -> Type {
        self.check_call_arena_with_arguments(
            arena,
            source,
            callee,
            &[],
            None,
            Some(argument),
            super::method::HostCallSource::Callback { callee, argument: argument.ty.clone(), argument_span: argument.span },
            span,
            expected_context,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn check_call_arena_with_arguments(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        callee: ExprId,
        args: &[ArenaCallArg],
        args_range: Option<ArenaRange>,
        checked_argument: Option<super::args::CheckedCallArgument<'_>>,
        call_source: super::method::HostCallSource,
        span: Span,
        expected_context: Option<&Type>,
    ) -> Type {
        let callee_kind = arena.arena.expr_kind(callee);
        if let ArenaExprKind::Field { base, name } = callee_kind
            && matches!(arena.arena.expr_kind(base), ArenaExprKind::Item)
            && !self.item_shorthand_in_scope()
        {
            return self.check_inferred_variant_call(
                arena,
                source,
                name,
                args,
                span,
                expected_context,
            );
        }
        if self.check_removed_record_require_arena(arena, source, callee, args, span) {
            return Type::Invalid;
        }
        if let super::ValueBindingLookup::Found(binding) = self.lookup_value_binding_for_expr(arena, callee)
            && let Ok(Type::SchemeCallable(id)) = self.type_constraints.resolve(&binding.ty)
        {
            self.check_expr_arena(arena, source, callee, None);
            return self.check_scheme_callable_application(arena, source, callee, id, args, span, checked_argument, expected_context);
        }
        if matches!(&call_source, super::method::HostCallSource::Callback { .. })
            && let ArenaExprKind::Field { base, name } = callee_kind
            && let super::ValueBindingLookup::Found(binding) = self.lookup_value_binding_for_expr(arena, base)
            && binding.static_namespace
            && let Type::Module(module) = &binding.ty
            && let Some(export) = module.get(&name)
            && let Some(alias) = self.resolve_generic_module_callable_alias(arena, base, name, export)
        {
            self.check_expr_arena(arena, source, base, None);
            if let Some(Type::SchemeCallable(relationship)) = self.retain_named_scheme_callable(arena, &alias, callee) {
                return self.check_scheme_callable_application(arena, source, callee, relationship, args, span, checked_argument, expected_context);
            }
        }
        if let Some(callable) = self.typed_callable_local_callee(arena, source, callee)
            && !args.iter().any(|arg| matches!(arg.kind, ArenaCallArgKind::NamedSpread { .. }))
        {
            return self.check_typed_callable_call_with_checked_argument(
                arena,
                source,
                callee,
                args,
                &callable,
                span,
                checked_argument,
            );
        }
        if let Some(result) = self.check_inferred_local_callable_call(arena, source, callee, args, span, checked_argument) { return result; }
        if args
            .iter()
            .any(|arg| matches!(arg.kind, ArenaCallArgKind::NamedSpread { .. }))
        {
            // A spread supplies fields by name; positional arguments beside
            // it would bind against fields the spread may also supply.
            if let Some(arg) = args
                .iter()
                .find(|arg| matches!(arg.kind, ArenaCallArgKind::Positional(_)))
                && self
                    .record_constructors
                    .resolve_call(&arena.arena, callee, self.current_namespace)
                    .is_some()
            {
                self.error(
                    call_arg_span_arena(arena, &arg.kind),
                    "a record constructor with a field spread takes only named arguments",
                    DiagnosticCode::CheckRecordConstructor,
                );
                for arg in args {
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                }
                return Type::Invalid;
            }
            return self.check_spread_call_arena(
                arena,
                source,
                callee,
                call_source,
                args_range.expect("source call arguments retain their arena range"),
                span,
                expected_context,
            );
        }
        if let Some(alias) = self.resolve_callable_alias_call(arena, callee) {
            if let ArenaExprKind::Field { base, .. } = callee_kind
                && let super::ValueBindingLookup::Found(binding) = self.lookup_value_binding_for_expr(arena, base)
                && binding.static_namespace
                && matches!(binding.ty, Type::Module(_))
            {
                self.check_expr_arena(arena, source, base, None);
            }
            let mut contract = self.function_call_contract(&alias.signature, span);
            if matches!(&call_source, super::method::HostCallSource::Expression(_)) {
                self.record_function_call_target(span, contract.definition_target);
            }
            contract.definition_target = None;
            self.record_callable_alias(arena.arena.expr_span(callee), &alias);
            if let ArenaExprKind::Field { base, name } = callee_kind
                && name == "call"
                && self.resolve_callable_alias_call(arena, base).is_some()
                && contract.instantiation.is_none()
            {
                self.static_callable_aliases
                    .get_mut(&arena.arena.expr_span(callee))
                    .expect("a monomorphic alias retains its checked method contract")
                    .method_call = true;
            }
            let mut invocation = None;
            let mut rejected_in_pure = false;
            if !(alias.kind == crate::sema::types::CallableKind::Pure) {
                if self.boundary.in_pure {
                    self.error(
                        span,
                        "effectful proc is not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                    rejected_in_pure = true;
                } else {
                    invocation = self.check_function_invocation_effects(
                        &contract,
                        &alias.name.to_string(),
                        span,
                    );
                }
            }
            if !self.check_function_contract_arguments_arena(
                arena, source, args, &contract, span, checked_argument, expected_context,
            ) {
                self.reject_invocation_return(invocation, &contract.effects, span);
                return Type::Invalid;
            }
            if !(alias.kind == crate::sema::types::CallableKind::Pure) {
                self.invalidate_mutable_narrowings();
            }
            if rejected_in_pure {
            self.reject_invocation_return(None, &contract.effects, span);
            return Type::Invalid;
        }
        self.record_invocation_propagation(&contract.effects, &contract.return_ty, span, invocation);
            return contract.return_ty;
        }

        if let Some(definition) =
            self.record_constructors
                .resolve_call(&arena.arena, callee, self.current_namespace)
        {
            return self.check_inferred_record_constructor_arena(
                arena,
                source,
                callee,
                definition,
                args,
                expected_context,
                span,
            );
        }

        if let ArenaExprKind::Ident(name) = callee_kind {
            let local_binding_ty = match self.lookup_value_binding_for_expr(arena, callee) {
                super::ValueBindingLookup::Found(binding) => Some(binding.ty.clone()),
                super::ValueBindingLookup::Missing => {
                    self.report_missing_identifier(name, arena.arena.expr_span(callee));
                    for arg in args {
                        self.check_call_arg_arena(arena, source, &arg.kind, None);
                    }
                    return Type::Unknown;
                }
                super::ValueBindingLookup::NoSite => None,
            };
            if name == "reveal_type" {
                return self.check_reveal_type_call_arena(arena, source, args, span);
            }
            if (self.procs.contains_key(&name)
                || self.pures.contains_key(&name)
                || self.streams.contains_key(&name))
                && let Some(ty) = local_binding_ty
            {
                self.error(
                    span,
                    &format!("local `{name}` of type {ty} shadows the function `{name}` and cannot be called"),
                    DiagnosticCode::CheckCallTarget,
                );
                for arg in args {
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                }
                return Type::Unknown;
            }
            if let Some(declaration) = self.procs.get(&name).copied()
                && let Some(sig) = self.local_function_call_contract(declaration, span)
            {
                self.record_function_call_target(span, sig.definition_target);
                let mut invocation = None;
                let mut rejected_in_pure = false;
                if self.boundary.in_pure {
                    self.error(
                        span,
                        "effectful proc is not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                    rejected_in_pure = true;
                } else {
                    invocation = self.check_function_invocation_effects(
                        &sig,
                        &name.as_str(),
                        span,
                    );
                }
                if !self.check_function_contract_arguments_arena(
                    arena, source, args, &sig, span, checked_argument, expected_context,
                ) {
                    self.reject_invocation_return(invocation, &sig.effects, span);
                    return Type::Invalid;
                }
                self.invalidate_mutable_narrowings();
                if rejected_in_pure {
            self.reject_invocation_return(None, &sig.effects, span);
            return Type::Invalid;
        }
        self.record_invocation_propagation(&sig.effects, &sig.return_ty, span, invocation);
                return sig.return_ty;
            }
            if let Some(declaration) = self.pures.get(&name).copied()
                && let Some(sig) = self.local_function_call_contract(declaration, span)
            {
                self.record_function_call_target(span, sig.definition_target);
                if !self.check_function_contract_arguments_arena(
                    arena, source, args, &sig, span, checked_argument, expected_context,
                ) {
                    self.reject_invocation_return(None, &sig.effects, span);
                    return Type::Invalid;
                }
                self.record_invocation_propagation(&sig.effects, &sig.return_ty, span, None);
                return sig.return_ty;
            }
            if let Some(declaration) = self.streams.get(&name).copied()
                && let Some(sig) = self.local_function_call_contract(declaration, span)
            {
                self.record_function_call_target(span, sig.definition_target);
                let mut invocation = None;
                let mut rejected_in_pure = false;
                if self.boundary.in_pure {
                    self.error(
                        span,
                        "stream producer is not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                    rejected_in_pure = true;
                } else {
                    invocation = self.check_function_invocation_effects(
                        &sig,
                        &name.as_str(),
                        span,
                    );
                }
                if !self.check_function_contract_arguments_arena(
                    arena, source, args, &sig, span, checked_argument, expected_context,
                ) {
                    self.reject_invocation_return(invocation, &sig.effects, span);
                    return Type::Invalid;
                }
                if rejected_in_pure {
            self.reject_invocation_return(None, &sig.effects, span);
            return Type::Invalid;
        }
        self.record_invocation_propagation(&sig.effects, &sig.return_ty, span, invocation);
                return sig.return_ty;
            }
            if (self.procs.contains_key(&name) || self.pures.contains_key(&name) || self.streams.contains_key(&name))
                && self.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
            {
                for arg in args {
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                }
                return Type::Invalid;
            }
            return self.check_constructor_call_arena(
                arena,
                source,
                &name.as_str(),
                args,
                span,
                expected_context,
            );
        }

        if let ArenaExprKind::Field { base, name } = callee_kind {
            let base_kind = arena.arena.expr_kind(base);
            if let ArenaExprKind::Field {
                base: family_base,
                name: family,
            } = base_kind
                && let ArenaExprKind::Ident(namespace) = arena.arena.expr_kind(family_base)
            {
                let qualified_family = Name::dotted(namespace, family);
                if self.error_families.contains_key(&qualified_family) {
                    self.note_variant_qualifier(
                        span,
                        arena.arena.expr_span(callee),
                        name,
                        &super::InferredVariant::Error {
                            family: qualified_family,
                            variant: name,
                        },
                        expected_context,
                    );
                    return self.check_error_variant_constructor_arena(
                        arena,
                        source,
                        qualified_family,
                        name,
                        args,
                        span,
                    );
                }
            }
            if let ArenaExprKind::Ident(module) = base_kind {
                if module.as_str() == "error" && name.as_str() == "fail" {
                    let reported = self.diagnostics.len();
                    let params = [super::FunctionParamSig {
                        name: Name::intern("message"),
                        ty: Type::Str,
                        schema_expectation: None,
                        defaulted: false,
                        rest: false,
                    }];
                    self.check_function_call_arguments_arena(
                        arena, source, args, &params, span, checked_argument,
                    );
                    if !self.diagnostics[reported..]
                        .iter()
                        .any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
                    {
                        self.builtin_calls
                            .insert(span, super::CheckedBuiltinCall::ErrorFail);
                    }
                    return Type::Result(Box::new(Type::Unit), Box::new(Type::Error));
                }
                // `error.failure(message)` is the error value `error.fail`
                // wraps. Like it, the call names the module function even
                // where `error` is bound, as it is in an `Err(error)` arm.
                if module.as_str() == "error" && name.as_str() == "failure" {
                    self.builtin_calls.remove(&span);
                    let reported = self.diagnostics.len();
                    let params = [super::FunctionParamSig {
                        name: Name::intern("message"),
                        ty: Type::Str,
                        schema_expectation: None,
                        defaulted: false,
                        rest: false,
                    }];
                    self.check_function_call_arguments_arena(
                        arena, source, args, &params, span, checked_argument,
                    );
                    if !self.diagnostics[reported..]
                        .iter()
                        .any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
                    {
                        self.builtin_calls
                            .insert(span, super::CheckedBuiltinCall::ErrorFailure);
                    }
                    return Type::Error;
                }
                if self.error_families.contains_key(&module) {
                    self.note_variant_qualifier(
                        span,
                        arena.arena.expr_span(callee),
                        name,
                        &super::InferredVariant::Error {
                            family: module,
                            variant: name,
                        },
                        expected_context,
                    );
                    return self.check_error_variant_constructor_arena(
                        arena, source, module, name, args, span,
                    );
                }
                let qualified_tag = Name::dotted(module, name);
                if let Some(info) = self.tag_variants.get(&qualified_tag) {
                    let selected = super::InferredVariant::Tag {
                        type_name: info.type_name,
                        variant: name,
                        field_types: Vec::new(),
                    };
                    self.note_variant_qualifier(
                        span,
                        arena.arena.expr_span(callee),
                        name,
                        &selected,
                        expected_context,
                    );
                    return self.check_constructor_call_arena(
                        arena,
                        source,
                        &qualified_tag.as_str(),
                        args,
                        span,
                        expected_context,
                    );
                }
                let (static_namespace, unbound_namespace) =
                    match self.lookup_value_binding_for_expr(arena, base) {
                        super::ValueBindingLookup::Found(binding) => {
                            (binding.static_namespace, false)
                        }
                        super::ValueBindingLookup::Missing => (false, false),
                        super::ValueBindingLookup::NoSite => (true, true),
                    };
                let qualified = QualifiedName::new(module, name);
                if static_namespace
                    && let Some(sig) = self.qualified_pures.get(&qualified).cloned()
                {
                    let contract = self.function_call_contract(&sig, span);
                    self.record_function_call_target(span, contract.definition_target);
                    if !self.check_function_contract_arguments_arena(
                        arena, source, args, &contract, span, checked_argument, expected_context,
                    ) {
                        self.reject_invocation_return(None, &contract.effects, span);
                        return Type::Invalid;
                    }
                    self.record_invocation_propagation(&contract.effects, &contract.return_ty, span, None);
                    return contract.return_ty;
                }
                if static_namespace
                    && let Some(sig) = self.qualified_procs.get(&qualified).cloned()
                {
                    let contract = self.function_call_contract(&sig, span);
                    self.record_function_call_target(span, contract.definition_target);
                    let mut invocation = None;
                    let mut rejected_in_pure = false;
                    if self.boundary.in_pure {
                        self.error(
                            span,
                            "effectful proc is not allowed in pure functions",
                            DiagnosticCode::CheckPureEffect,
                        );
                        rejected_in_pure = true;
                    } else {
                        invocation = self.check_function_invocation_effects(&contract, &qualified.to_string(), span);
                    }
                    if !self.check_function_contract_arguments_arena(
                        arena, source, args, &contract, span, checked_argument, expected_context,
                    ) {
                        self.reject_invocation_return(invocation, &contract.effects, span);
                        return Type::Invalid;
                    }
                    if rejected_in_pure {
            self.reject_invocation_return(None, &contract.effects, span);
            return Type::Invalid;
        }
        self.record_invocation_propagation(&contract.effects, &contract.return_ty, span, invocation);
                    return contract.return_ty;
                }
                if static_namespace
                    && let Some(sig) = self.qualified_streams.get(&qualified).cloned()
                {
                    let contract = self.function_call_contract(&sig, span);
                    self.record_function_call_target(span, contract.definition_target);
                    let mut invocation = None;
                    let mut rejected_in_pure = false;
                    if self.boundary.in_pure {
                        self.error(
                            span,
                            "stream producer is not allowed in pure functions",
                            DiagnosticCode::CheckPureEffect,
                        );
                        rejected_in_pure = true;
                    } else {
                        invocation = self.check_function_invocation_effects(&contract, &qualified.to_string(), span);
                    }
                    if !self.check_function_contract_arguments_arena(
                        arena, source, args, &contract, span, checked_argument, expected_context,
                    ) {
                        self.reject_invocation_return(invocation, &contract.effects, span);
                        return Type::Invalid;
                    }
                    if rejected_in_pure {
            self.reject_invocation_return(None, &contract.effects, span);
            return Type::Invalid;
        }
        self.record_invocation_propagation(&contract.effects, &contract.return_ty, span, invocation);
                    return contract.return_ty;
                }
                if module == "Path" {
                    self.builtin_calls.remove(&span);
                    let reported = self.diagnostics.len();
                    let result = self.check_registered_method_arena(
                        arena,
                        source,
                        call_source.clone(),
                        MethodReceiver::PathConstructor,
                        &name.as_str(),
                        args,
                        span,
                        &Type::Path,
                        DiagnosticCode::CheckUnknownModuleApi,
                        expected_context,
                        None,
                    );
                    if name == "parse_bytes" && !self.diagnostics[reported..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                        self.builtin_calls.insert(span, super::CheckedBuiltinCall::PathParseBytes);
                    }
                    return result;
                }
                if unbound_namespace && api_spec().module(&module.as_str()).is_some() {
                    let canonical_name = if module == "fs" && name == "ls" {
                        let callee_span = arena.arena.expr_span(callee);
                        self.removed_compatibility_name(
                            Span::new(
                                callee_span.source_id,
                                callee_span.end() - 2,
                                callee_span.end(),
                            ),
                            "ls",
                            "children",
                            true,
                        );
                        Name::intern("children")
                    } else {
                        name
                    };
                    if let Some(effects) = api_spec()
                        .uniform_module_effects(&module.as_str(), &canonical_name.as_str())
                    {
                        for required in effects {
                            self.require_effect(required.clone(), span, &format!("`{module}.{name}`"));
                        }
                    }
                    return self.check_module_call_arena(
                        arena,
                        source,
                        &module.as_str(),
                        &canonical_name.as_str(),
                        args,
                        span,
                        expected_context,
                        checked_argument,
                    );
                }
            }
            if let Some(qualifier) = self.enum_qualifier(arena, base)
                && let Some(ty) = self.reject_enum_qualifier(source, qualifier, name, span)
            {
                if matches!(ty, Type::Tag(_)) {
                    return self.check_constructor_call_arena(arena, source, &name.as_str(), args, span, expected_context);
                }
                for argument in args {
                    let value = match argument.kind {
                        ArenaCallArgKind::Positional(value)
                        | ArenaCallArgKind::NamedSpread { value, .. }
                        | ArenaCallArgKind::Splice { value, .. }
                        | ArenaCallArgKind::Named { value, .. } => value,
                    };
                    self.check_expr_arena(arena, source, value, None);
                }
                return ty;
            }
            let base_ty = self.check_expr_arena(arena, source, base, None);
            // A method call on a `Result` propagates its failure as `?.` does.
            let base_ty = if base_ty.is_result() && !base_ty.contains_inference() && result_method_unwraps(&name.as_str()) {
                let held = self.check_propagation(&base_ty, span);
                if matches!(held, Type::Optional(_)) {
                    self.error(
                        span,
                        "Result propagation leaves an Optional receiver; guard the next hop explicitly",
                        DiagnosticCode::CheckOptionalMethod,
                    );
                    return Type::Unknown;
                }
                held
            } else { base_ty };
            let guarded_base = match arena.arena.expr_kind(base) {
                ArenaExprKind::NullSafeField { .. }
                | ArenaExprKind::Index { guarded: true, .. }
                | ArenaExprKind::Slice { guarded: true, .. } => true,
                ArenaExprKind::Call { callee, .. } => matches!(
                    arena.arena.expr_kind(callee),
                    ArenaExprKind::NullSafeField { .. }
                ),
                _ => false,
            };
            if guarded_base && matches!(base_ty, Type::Optional(_)) {
                self.error(
                    span,
                    "a nullable postfix result needs its own `?.` method hop",
                    DiagnosticCode::CheckOptionalMethod,
                );
                return Type::Unknown;
            }

            return self.check_receiver_method_call_arena(
                arena,
                source,
                call_source,
                callee,
                base,
                base_ty,
                name,
                args,
                span,
                expected_context,
                checked_argument,
            );
        }

        if let ArenaExprKind::NullSafeField { base, name } = callee_kind {
            let base_ty = self.check_expr_arena(arena, source, base, None);
            let (inner_ty, wrap_optional) = match base_ty {
                Type::Optional(inner) => (*inner, true),
                Type::Result(_, _) => (self.check_propagation(&base_ty, span), false),
                Type::Any => {
                    self.reject_dynamic_use("a method receiver", None, arena.arena.expr_span(base));
                    return Type::Unknown;
                }
                _ => {
                    self.error(
                        span,
                        "`?.` requires an Optional or Result value",
                        DiagnosticCode::CheckNullSafeField,
                    );
                    return Type::Unknown;
                }
            };
            if matches!(inner_ty, Type::Optional(_)) {
                self.error(
                    span,
                    "Result propagation leaves an Optional receiver; guard the next hop explicitly",
                    DiagnosticCode::CheckOptionalMethod,
                );
                return Type::Unknown;
            }
            let method_expected = if wrap_optional {
                expected_context.and_then(|ty| {
                    if let Type::Optional(inner) = ty {
                        Some(inner.as_ref())
                    } else {
                        None
                    }
                })
            } else {
                expected_context
            };
            let return_ty = self.check_receiver_method_call_arena(
                arena,
                source,
                call_source,
                callee,
                base,
                inner_ty,
                name,
                args,
                span,
                method_expected,
                checked_argument,
            );
            return if wrap_optional && !matches!(return_ty, Type::Optional(_)) {
                Type::Optional(Box::new(return_ty))
            } else {
                return_ty
            };
        }

        let diagnostics_before = self.diagnostics.len();
        let callee_type = self.check_expr_arena(arena, source, callee, None);
        if let Type::SchemeCallable(id) = callee_type {
            return self.check_scheme_callable_application(arena, source, callee, id, args, span, checked_argument, expected_context);
        }
        if let Type::Callable(callable) = &callee_type {
            return self.check_typed_callable_call(arena, source, callee, args, callable, span);
        }
        if let Some(result) = self.check_inferred_callable_application(arena, source, &callee_type, args, span, checked_argument) { return result; }
        self.diagnostics.truncate(diagnostics_before);
        self.record_effect_contract(&None, "unresolved call target");
        self.error(
            span,
            "unsupported call target",
            DiagnosticCode::CheckCallTarget,
        );
        Type::Unknown
    }

    /// Checks `receiver.name(args)` once the receiver's type is known: a call
    /// to a module contract's callable export, or a registered method. `.` and
    /// `?.` calls both end here, so a receiver reached through propagation
    /// resolves exactly as one bound to a name first.
    #[allow(clippy::too_many_arguments)]
    fn check_receiver_method_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        call_source: super::method::HostCallSource,
        callee: ExprId,
        base: ExprId,
        base_ty: Type,
        name: Name,
        args: &[ArenaCallArg],
        span: Span,
        expected: Option<&Type>,
        checked_argument: Option<super::args::CheckedCallArgument<'_>>,
    ) -> Type {
        if let Type::Record(fields) = &base_ty
            && let Some(Type::SchemeCallable(id)) = fields.get(&name)
        {
            return self.check_scheme_callable_application(arena, source, callee, *id, args, span, checked_argument, expected);
        }
        // A record field of a callable type is called like a method. The
        // field wins over a record method of the same name, because the
        // schema names it.
        if let Type::Record(fields) = &base_ty
            && let Some(Type::Callable(callable)) = fields.get(&name)
        {
            let callable = callable.clone();
            self.expr_types.insert(
                arena.arena.expr_span(callee),
                Type::Callable(callable.clone()),
            );
            return self.check_typed_callable_call_with_checked_argument(
                arena, source, callee, args, &callable, span, checked_argument,
            );
        }
        if let Type::Callable(_) = &base_ty {
            self.error(
                span,
                &format!(
                    "a value of type `{base_ty}` is called directly, as `name(...)`; it has no `.{name}` method"
                ),
                DiagnosticCode::CheckUnknownMethod,
            );
            for arg in args {
                self.check_call_arg_arena(arena, source, &arg.kind, None);
            }
            return Type::Unknown;
        }
        if let Type::Module(exports) = &base_ty
            && let Some(export) = exports.get(&name)
        {
            match export {
                ModuleExportType::Callable { kind, sig, .. } => {
                    if sig.effects.concrete().is_err() {
                        self.error(span, "module callable effect contract is unresolved", DiagnosticCode::CheckCallableMismatch);
                        return Type::Invalid;
                    }
                    let callable = crate::sema::types::Composite::new(crate::sema::types::TypedCallable { kind: *kind, sig: sig.clone() });
                    let direct = if *kind == crate::sema::types::CallableKind::Pure
                        && self.stream_origin_owner.is_none()
                        && checked_argument.is_none()
                        && matches!(&call_source, super::method::HostCallSource::Expression(_))
                        && !sig.params.iter().any(|parameter| parameter.defaulted || parameter.rest)
                        && let crate::sema::types::ModuleOrigin::Contract(definition) = exports.origin
                        && let Some(key) = self.lookup_value_binding_for_expr(arena, base)
                            .binding().and_then(|binding| binding.static_contract_source)
                    {
                        self.exact_static_contract_call(arena, definition, key, name, &callable)
                    } else { None };
                    let result = self.check_callable_contract_call_with_checked_argument(
                        arena, source, callee, args, &callable, span, checked_argument,
                    );
                    if result != Type::Invalid && let Some((target, instantiation)) = direct {
                        self.record_function_call_target(span, Some(target));
                        let site = crate::sema::schemes::InstantiationSite::call(span);
                        let instance = crate::sema::value_materialization::InstantiationEvidence::Invocation(instantiation);
                        if let Some(previous) = self.call_instantiations.insert(site, instance.clone()) {
                            assert_eq!(previous, instance, "an exact static export keeps one checked substitution");
                        }
                    }
                    return result;
                }
                ModuleExportType::Value {
                    ty: Type::Callable(callable),
                    ..
                } => {
                    let callable = callable.clone();
                    self.expr_types.insert(
                        arena.arena.expr_span(callee),
                        Type::Callable(callable.clone()),
                    );
                    return self.check_typed_callable_call_with_checked_argument(
                        arena, source, callee, args, &callable, span, checked_argument,
                    );
                }
                ModuleExportType::Value { ty: Type::Invalid, .. } => {
                    for arg in args {
                        self.check_call_arg_arena(arena, source, &arg.kind, None);
                    }
                    return Type::Invalid;
                }
                ModuleExportType::Value { .. } => {}
                ModuleExportType::GenericCallable { .. } => {
                    self.error(
                        span,
                        "generic callable module exports must be called through their static namespace",
                        DiagnosticCode::CheckModuleMember,
                    );
                    return Type::Unknown;
                }
            }
        }
        let canonical_name = if base_ty == Type::Str && name == "count_bytes" {
            let callee_span = arena.arena.expr_span(callee);
            self.removed_compatibility_name(
                Span::new(
                    callee_span.source_id,
                    callee_span.end() - "count_bytes".len(),
                    callee_span.end(),
                ),
                "count_bytes",
                "byte_len",
                true,
            );
            Name::intern("byte_len")
        } else {
            name
        };
        self.check_method_dispatch_arena(
            arena,
            source,
            call_source,
            base,
            base_ty,
            &canonical_name.as_str(),
            args,
            span,
            expected,
        )
    }

    fn check_reveal_type_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        args: &[ArenaCallArg],
        span: Span,
    ) -> Type {
        if args.len() != 1 {
            self.error(span, "incorrect function arity", DiagnosticCode::CheckArity);
        }
        for arg in args {
            if matches!(arg.kind, ArenaCallArgKind::Named { .. }) {
                self.error(
                    call_arg_span_arena(arena, &arg.kind),
                    "unexpected named parameter",
                    DiagnosticCode::CheckNamedArg,
                );
            }
        }
        let revealed = args
            .first()
            .map(|arg| self.check_call_arg_arena(arena, source, &arg.kind, None))
            .unwrap_or(Type::Unknown);
        for arg in args.iter().skip(1) {
            self.check_call_arg_arena(arena, source, &arg.kind, None);
        }
        if self.options.reveal_types
            && args.len() == 1
            && let Some(arg) = args.first()
            && matches!(arg.kind, ArenaCallArgKind::Positional(_))
        {
            self.reveal_type(&revealed, call_arg_span_arena(arena, &arg.kind));
        }
        Type::Unit
    }

    fn check_spread_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        callee: ExprId,
        call_source: super::method::HostCallSource,
        args_range: ArenaRange,
        span: Span,
        expected_context: Option<&Type>,
    ) -> Type {
        use crate::sema::arguments::{ArgumentValueSource, expand_named_arguments};
        use crate::syntax::arena::ArenaCallArgInput;
        let args = arena.arena.call_args(args_range);
        let mut probe = self.constraint_probe();
        let receiver_type = match arena.arena.expr_kind(callee) {
            ArenaExprKind::Field { base, .. } => {
                Some(probe.check_expr_arena(arena, source, base, None))
            }
            _ => None,
        };
        let signature = if let Some(alias) = self.resolve_callable_alias_call(arena, callee) {
            Some(self.function_call_contract(&alias.signature, span))
        } else {
            match arena.arena.expr_kind(callee) {
                ArenaExprKind::Ident(name)
                    if matches!(
                        self.lookup_value_binding_for_expr(arena, callee),
                        super::ValueBindingLookup::NoSite
                    ) =>
                {
                    let declaration = self.pures
                        .get(&name)
                        .or_else(|| self.procs.get(&name))
                        .or_else(|| self.streams.get(&name))
                        .copied();
                    declaration.and_then(|declaration| {
                        self.local_function_call_contract(declaration, span)
                    })
                }
                ArenaExprKind::Field { base, name } => {
                    let static_namespace = match arena.arena.expr_kind(base) {
                        ArenaExprKind::Ident(_) => match self
                            .lookup_value_binding_for_expr(arena, base)
                        {
                            super::ValueBindingLookup::Found(binding) => {
                                binding.static_namespace
                            }
                            super::ValueBindingLookup::Missing => false,
                            super::ValueBindingLookup::NoSite => true,
                        },
                        _ => false,
                    };
                    if let ArenaExprKind::Ident(module) = arena.arena.expr_kind(base)
                        && static_namespace
                    {
                        let qualified = QualifiedName::new(module, name);
                        let signature = self.qualified_pures
                            .get(&qualified)
                            .or_else(|| self.qualified_procs.get(&qualified))
                            .or_else(|| self.qualified_streams.get(&qualified))
                            .cloned();
                        signature.map(|signature| self.function_call_contract(&signature, span))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };
        if let Some(signature) = &signature {
            self.record_function_call_target(span, signature.definition_target);
        }
        let typed_callable = if signature.is_none() {
            self.typed_callable_local_callee(arena, source, callee)
        } else {
            None
        };
        let parameters = signature
            .as_ref()
            .map(|signature| signature.params.clone())
            .or_else(|| {
                typed_callable.as_ref().map(|callable| {
                    callable
                        .sig
                        .params
                        .iter()
                        .map(|parameter| super::FunctionParamSig {
                            name: parameter.name,
                            ty: parameter.ty.clone(),
                            schema_expectation: None,
                            defaulted: parameter.defaulted,
                            rest: parameter.rest,
                        })
                        .collect()
                })
            })
            .or_else(|| {
            let definition = self.record_constructors.constructor_definition(
                &arena.arena,
                callee,
                self.current_namespace,
            )?;
            let Type::Record(fields) = self.record_constructors.constructor_type(
                &arena.arena,
                callee,
                self.current_namespace,
            )?
            else {
                return None;
            };
            let schema = self
                .record_constructors
                .instance_expectation(&arena.arena, definition, &[])
                .ok()?;
            Some(
                fields
                    .iter()
                    .map(|(name, ty)| super::FunctionParamSig {
                        name: *name,
                        ty: ty.clone(),
                        schema_expectation: schema
                            .children
                            .get(&crate::sema::constants::SchemaComponent::Field(*name))
                            .cloned(),
                        defaulted: false,
                        rest: false,
                    })
                    .collect(),
            )
            });
        let mut parameters_by_name = super::FxHashMap::default();
        if let Some(parameters) = &parameters {
            for parameter in parameters.iter().filter(|parameter| !parameter.rest) {
                // Keep the first parameter if malformed signatures repeat a name.
                parameters_by_name.entry(parameter.name).or_insert(parameter);
            }
        }
        let mut checked = super::FxHashMap::default();
        for arg in args {
            let value = call_arg_expr_id_arena(&arg.kind);
            let ty = probe.check_expr_arena(arena, source, value, None);
            if matches!(arg.kind, ArenaCallArgKind::NamedSpread { .. })
                && let (Some(_), Type::Record(fields)) = (&parameters, &ty)
            {
                let mut context = crate::sema::constants::SchemaExpectation::default();
                let expected = fields
                    .iter()
                    .map(|(name, actual)| {
                        if let Some(parameter) = parameters_by_name.get(name) {
                            if let Some(schema) = &parameter.schema_expectation {
                                context.insert_child(
                                    crate::sema::constants::SchemaComponent::Field(*name),
                                    schema.clone(),
                                );
                            }
                            (*name, parameter.ty.clone())
                        } else {
                            (*name, actual.clone())
                        }
                    })
                    .collect::<BTreeMap<_, _>>();
                self.argument_projection_contexts
                    .insert(value, (Type::Record(expected.into()), context));
            }
            checked.insert(value, ty);
        }
        let expanded = match expand_named_arguments(arena, args, |id| checked.get(&id).cloned()) {
            Ok(expanded) => expanded,
            Err(error) => {
                self.error(error.span, &error.message, DiagnosticCode::CheckNamedSpread);
                return Type::Invalid;
            }
        };
        let statically_named = typed_callable.is_some()
            || self.resolve_callable_alias_call(arena, callee).is_some()
            || match arena.arena.expr_kind(callee) {
                ArenaExprKind::Ident(name) => {
                    name == "Err"
                        || matches!(
                            self.lookup_value_binding_for_expr(arena, callee),
                            super::ValueBindingLookup::NoSite
                        ) && (self.procs.contains_key(&name)
                            || self.pures.contains_key(&name)
                            || self.streams.contains_key(&name))
                        || self
                            .record_constructors
                            .resolve_call(&arena.arena, callee, self.current_namespace)
                            .is_some()
                }
                ArenaExprKind::Field { base, name } => {
                    let static_namespace = if let ArenaExprKind::Ident(namespace) =
                        arena.arena.expr_kind(base)
                    {
                        self.error_families.contains_key(&namespace)
                            || api_spec().module(&namespace.as_str()).is_some()
                                && matches!(
                                    self.lookup_value_binding_for_expr(arena, base),
                                    super::ValueBindingLookup::Found(binding)
                                        if binding.static_namespace
                                ) || api_spec().module(&namespace.as_str()).is_some()
                                && matches!(
                                    self.lookup_value_binding_for_expr(arena, base),
                                    super::ValueBindingLookup::NoSite
                                )
                    } else {
                        false
                    } || self
                        .record_constructors
                        .resolve_call(&arena.arena, callee, self.current_namespace)
                        .is_some();
                    let positional_tag = matches!(arena.arena.expr_kind(base), ArenaExprKind::Ident(namespace)
                    if self.tag_variants.contains_key(&Name::dotted(namespace, name)));
                    !positional_tag
                        && (static_namespace
                            || match receiver_type.clone().unwrap_or(Type::Unknown) {
                                Type::Module(exports) => exports.get(&name).is_some_and(|export| {
                                    matches!(
                                        export,
                                        ModuleExportType::Callable { .. }
                                    )
                                }),
                                Type::Any
                                | Type::Unknown
                                | Type::DynamicModule
                                | Type::Function(_)
                                | Type::Optional(_)
                                | Type::Result(_, _) => false,
                                _ => true,
                            })
                }
                _ => false,
            };
        if !statically_named {
            self.error(
                span,
                "named argument spreading requires a statically checked callable signature",
                DiagnosticCode::CheckNamedSpread,
            );
            return Type::Invalid;
        }
        let mut temporary = arena.clone();
        let mut inputs = Vec::new();
        let mut projections = Vec::new();
        let mut supplied = super::FxHashSet::default();
        let mut checked_entries = super::FxHashSet::default();
        for arg in expanded {
            if let Some(name) = arg.name
                && !supplied.insert(name)
            {
                self.error(
                    arg.span,
                    &format!("parameter `{name}` supplied more than once"),
                    DiagnosticCode::CheckNamedArg,
                );
            }
            let value = match arg.value {
                ArgumentValueSource::Expression(value)
                | ArgumentValueSource::PositionalSplice(value) => value,
                ArgumentValueSource::RecordField { record, field } => {
                    let id = temporary
                        .arena
                        .append_argument_projection(record, field, arg.span);
                    self.argument_projection_types.insert(id, arg.ty);
                    if checked_entries.insert(arg.entry_index) {
                        self.argument_projection_sources.insert(id, record);
                    }
                    projections.push(id);
                    id
                }
                ArgumentValueSource::CheckedType => {
                    unreachable!("checked call arguments do not enter named-spread projection")
                }
            };
            inputs.push(if let Some(name) = arg.name {
                ArenaCallArgInput::Named {
                    name,
                    value,
                    span: arg.span,
                }
            } else if matches!(arg.value, ArgumentValueSource::PositionalSplice(_)) {
                ArenaCallArgInput::Splice {
                    value,
                    span: arg.span,
                }
            } else {
                ArenaCallArgInput::Positional(value)
            });
        }
        let args = temporary.arena.append_call_arguments(&inputs);
        if let Some(signature) = signature {
            let previous = self
                .prepared_function_call_contracts
                .insert(span, signature);
            assert!(previous.is_none(), "a spread call prepares one signature");
        }
        let result =
            self.check_call_arena_with_arguments(&temporary, source, callee, temporary.arena.call_args(args), Some(args), None, call_source, span, expected_context);
        for id in projections {
            self.argument_projection_types.remove(&id);
            self.argument_projection_sources.remove(&id);
        }
        for arg in arena.arena.call_args(args_range) {
            self.argument_projection_contexts
                .remove(&call_arg_expr_id_arena(&arg.kind));
        }
        result
    }

    pub(super) fn record_selected_function_value(&mut self, span: Span, signature: &super::FunctionSig) {
        self.record_function_value_target(span, signature.definition_target());
    }

    pub(super) fn record_function_call_target(
        &mut self,
        span: Span,
        target: Option<super::CheckedFunctionTarget>,
    ) {
        self.record_function_target(span, target, FunctionSelectionRole::Invocation);
    }

    pub(super) fn record_function_value_target(
        &mut self,
        span: Span,
        target: Option<super::CheckedFunctionTarget>,
    ) {
        self.record_function_target(span, target, FunctionSelectionRole::ValueReference);
    }

    fn record_function_target(
        &mut self,
        span: Span,
        target: Option<super::CheckedFunctionTarget>,
        role: FunctionSelectionRole,
    ) {
        let Some(target) = target else {
            return;
        };
        if let Some(previous) = self.selected_function_calls.insert(span, target) {
            assert_eq!(previous, target, "an expression resolved to conflicting function definitions");
            assert_eq!(self.selected_function_value_references.contains(&span), matches!(role, FunctionSelectionRole::ValueReference),
                "an expression resolved to conflicting function selection roles");
        }
        if matches!(role, FunctionSelectionRole::ValueReference) {
            self.selected_function_value_references.insert(span);
        }
    }

    pub(super) fn resolve_pending_call_instantiations(&mut self) {
        for (site, evidence) in
            std::mem::take(&mut self.pending_call_instantiations)
        {
            if self.call_instantiations.contains_key(&site) {
                continue;
            }
            // A function used as a value takes its type from the context; a
            // call takes it from the arguments.
            let calls = self.selected_function_calls.contains_key(&site.source)
                && !self.selected_function_value_references.contains(&site.source);
            let resolved = match &evidence {
                crate::sema::value_materialization::InstantiationEvidence::Invocation((callable, _))
                    if calls && callable.has_undecidable_type_parameter() =>
                {
                    Err(crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedType))
                }
                evidence => self.type_constraints.resolve_instantiation_evidence(evidence),
            };
            match resolved {
                Ok(instantiation) => {
                    let previous = self.call_instantiations.insert(site, instantiation);
                    assert!(previous.is_none(), "a call instantiation is published once");
                }
                Err(error) => {
                    if self.covered_by_specific_error(site.source) { continue; }
                    if self.diagnostics.iter().any(|diagnostic| matches!(diagnostic.message.as_str(), "argument type needs an annotation" | "local type needs an annotation")
                        && diagnostic.labels.iter().any(|label| label.style == crate::diagnostic::LabelStyle::Primary
                            && label.span.source_id == site.source.source_id
                            && site.source.start() <= label.span.start() && label.span.end() <= site.source.end()))
                    { continue; }
                    let code = match &error {
                        crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnsupportedMethodFamily) => DiagnosticCode::CheckTypeMismatch,
                        crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::AmbiguousMethodFamily) => DiagnosticCode::CheckAmbiguousOverload,
                        _ => DiagnosticCode::CheckLocalInference,
                    };
                    let message = call_instantiation_error_message(error);
                    self.error(site.source, &message, code);
                }
            }
        }
    }

    pub(super) fn record_pending_call_instantiation(
        &mut self,
        span: Span,
        instantiation: super::PendingCallInstantiation,
    ) {
        let previous = self.pending_call_instantiations.insert(crate::sema::schemes::InstantiationSite::call(span), crate::sema::value_materialization::InstantiationEvidence::Invocation(instantiation));
        assert!(previous.is_none(), "a call instantiation is recorded once");
    }

    pub(super) fn record_pending_value_instantiation(
        &mut self,
        span: Span,
        instantiation: super::PendingCallInstantiation,
    ) {
        let previous = self.pending_call_instantiations.insert(crate::sema::schemes::InstantiationSite::value(span), crate::sema::value_materialization::InstantiationEvidence::Invocation(instantiation));
        assert!(previous.is_none(), "a value instantiation is recorded once");
    }

    pub(super) fn without_pending_call_instantiations<T>(
        &mut self,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let pending = std::mem::take(&mut self.pending_call_instantiations);
        let scheme_calls = std::mem::take(&mut self.scheme_callable_calls);
        let watermark = self.type_constraints.wrapper_watermark();
        let result = check(self);
        self.type_constraints.discard_guard_instances_from(watermark);
        self.pending_call_instantiations = pending;
        self.scheme_callable_calls = scheme_calls;
        result
    }

    pub(super) fn local_function_call_contract(
        &mut self,
        declaration: super::FunctionDeclarationId,
        span: Span,
    ) -> Option<super::FunctionCallContract> {
        if let Some(contract) = self.prepared_function_call_contracts.remove(&span) {
            return Some(contract);
        }
        if let Some(signature) = self.declaration_inference.checked(declaration).cloned() {
            return Some(self.function_call_contract(&signature, span));
        }
        let signature = self.declaration_inference.pending(declaration)?.clone();
        let (params, return_ty, instantiation) = if let Some(shape) = signature.provisional() {
            if let Some(owner) = self.stream_origin_owner {
                let previous = self.provisional_function_calls.insert(span, (owner, declaration));
                assert!(previous.is_none_or(|previous| previous == (owner, declaration)),
                    "a provisional call retains its caller and callee declarations");
            }
            (
                shape
                    .params()
                    .iter()
                    .map(|param| param.signature.clone())
                    .collect(),
                shape.return_ty().clone(),
                None,
            )
        } else {
            let callable = signature.generalized()?;
            let instance = self.instantiate_call(callable, signature.solver_level(), span, "a checked pending callable scheme instantiates");
            let instantiation = callable.is_quantified()
                .then(|| (Arc::clone(callable), instance.instantiated().clone()));
            let (params, return_ty) = instance.into_parts();
            (params, return_ty, instantiation)
        };
        let effects = self.instantiate_invocation_effects(signature.kind(), signature.effect_declaration(),
            || self.invocation_declaration_effects(signature.effect_declaration()), instantiation.as_ref().map(|(_, instance)| instance))
            .expect("a checked declaration retains its invocation effect scope");
        Some(super::FunctionCallContract {
            params,
            return_ty,
            effects,
            effect_declaration: signature.effect_declaration(),
            definition_target: signature.definition_target(),
            instantiation,
        })
    }

    fn instantiate_call(
        &mut self,
        callable: &Arc<crate::sema::schemes::CallableScheme>,
        level: u32,
        span: Span,
        instantiates: &'static str,
    ) -> CallInstance {
        let reusable = call_instance_is_reusable(callable);
        let key = Arc::as_ptr(callable) as usize;
        if reusable
            && let Some(reused) = self.reused_call_instances.get(&key).filter(|reused| Arc::ptr_eq(&reused.callable, callable))
        {
            let reused = Arc::clone(reused);
            self.type_constraints.note_scheme_instantiation();
            return CallInstance::Reused(reused);
        }
        let instantiated = self
            .type_constraints
            .instantiate_callable(callable, level, span, self.constraint_scope())
            .expect(instantiates);
        let params = callable
            .params()
            .iter()
            .zip(instantiated.params.iter().cloned())
            .map(|(parameter, ty)| super::FunctionParamSig {
                name: parameter.name,
                ty,
                schema_expectation: parameter.schema_expectation.as_ref().map(|schema| self.type_constraints.instantiate_schema(schema, &instantiated, span).expect("a checked schema retains its callable instance")),
                defaulted: parameter.defaulted,
                rest: parameter.rest,
            })
            .collect::<Vec<_>>();
        if reusable
            && !instantiated.return_type.contains_inference()
            && params.iter().all(|parameter| !parameter.ty.contains_inference()
                && parameter.schema_expectation.as_ref().is_none_or(|schema| !schema_contains_inference(schema)))
        {
            self.reused_call_instances.insert(key, Arc::new(ReusedCallInstance {
                callable: Arc::clone(callable),
                instantiated: instantiated.clone(),
                params: params.clone(),
            }));
        }
        CallInstance::Fresh(instantiated, params)
    }

    pub(super) fn function_call_contract(
        &mut self,
        signature: &super::FunctionSig,
        span: Span,
    ) -> super::FunctionCallContract {
        self.scheme_call_contract(signature.scheme(), signature.effect_declaration(), signature.definition_target(), span)
    }

    pub(super) fn scheme_call_contract(
        &mut self,
        scheme: &Arc<crate::sema::schemes::TypeScheme>,
        effect_declaration: Option<super::EffectDeclarationId>,
        definition_target: Option<super::CheckedFunctionTarget>,
        span: Span,
    ) -> super::FunctionCallContract {
        if let Some(contract) = self.prepared_function_call_contracts.remove(&span) {
            return contract;
        }
        self.fresh_scheme_call_contract(scheme, effect_declaration, definition_target, span)
    }

    pub(super) fn fresh_scheme_call_contract(
        &mut self,
        scheme: &Arc<crate::sema::schemes::TypeScheme>,
        effect_declaration: Option<super::EffectDeclarationId>,
        definition_target: Option<super::CheckedFunctionTarget>,
        span: Span,
    ) -> super::FunctionCallContract {
        let callable = Arc::clone(scheme.callable());
        let instance = self.instantiate_call(&callable, 1, span, "a checked function scheme instantiates");
        let call_instantiation = callable.is_quantified()
            .then(|| (callable, instance.instantiated().clone()));
        let effects = self.instantiate_invocation_effects(scheme.kind(), effect_declaration,
            || super::DeclarationEffects::Checked(scheme.effects().clone()), Some(instance.instantiated()))
            .expect("a checked function scheme retains its invocation effect scope");
        let (params, return_ty) = instance.into_parts();
        super::FunctionCallContract {
            params,
            return_ty,
            effects,
            effect_declaration,
            definition_target,
            instantiation: call_instantiation,
        }
    }

    fn check_inferred_record_constructor_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        callee: ExprId,
        record_definition: crate::syntax::arena::TypeDefId,
        args: &[ArenaCallArg],
        expected_context: Option<&Type>,
        span: Span,
    ) -> Type {
        let inference = match self.record_constructors.begin_constructor_inference(
            &arena.arena,
            callee,
            self.current_namespace,
            span,
            self.callable_solver_level(),
            expected_context,
            self.boundary.expected_schema.as_ref(),
            &mut self.type_constraints,
        ) {
            Ok(inference) => inference,
            Err(error) => {
                self.error(span, &error.message, error.code);
                return Type::Invalid;
            }
        };
        self.constructor_group_depth += 1;
        let actual = self.check_record_constructor_arena(
            arena,
            source,
            record_definition,
            args,
            inference.ty,
            Some(&inference.expectation),
            span,
        );
        self.pending_record_constructors
            .push((span, inference.instance, actual.clone()));
        self.constructor_group_depth -= 1;
        if self.constructor_group_depth != 0 {
            return actual;
        }

        // Nested occurrences can share variables with their surrounding field
        // expectations. Publish only after every supplied field contributed.
        let pending = std::mem::take(&mut self.pending_record_constructors);
        for (call_span, instance, actual) in pending {
            match self.record_constructors.finish_constructor_inference(
                &arena.arena,
                &instance,
                &self.type_constraints,
            ) {
                Ok(fact) => {
                    self.record_expr_type(call_span, fact.ty.clone());
                    self.record_constructor_instances.insert(call_span, fact);
                }
                Err(error) => {
                    let owner = self.stream_origin_owner.and_then(|owner| {
                        let declaration = super::FunctionDeclarationId::new(owner);
                        let pending = self.declaration_inference.pending(declaration)?;
                        let formals = pending.provisional()?.params().iter().map(|parameter| parameter.signature.ty.clone()).collect::<Vec<_>>();
                        self.type_constraints.unresolved_local_holes_are_input_bound(owner, &std::collections::BTreeSet::from([owner]), &instance.arguments, &formals)
                            .ok().filter(|bound| *bound).map(|_| declaration)
                    });
                    if let Some(owner) = owner {
                        self.record_expr_type(call_span, actual.clone());
                        self.declaration_inference.pending_mut(owner).expect("a deferred constructor retains its callable owner")
                            .constructor_instances.insert(call_span, crate::sema::constants::CheckedRecordConstructor { instance, ty: actual });
                    } else {
                        self.error(call_span, &error.message, error.code);
                    }
                }
            }
        }
        self.record_constructor_instances
            .get(&span)
            .or_else(|| self.stream_origin_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner)))
                .and_then(|pending| pending.constructor_instances.get(&span)))
            .map_or(Type::Invalid, |fact| fact.ty.clone())
    }

    fn check_record_constructor_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        definition: crate::syntax::arena::TypeDefId,
        args: &[ArenaCallArg],
        expected: Type,
        schema: Option<&crate::sema::constants::SchemaExpectation>,
        span: Span,
    ) -> Type {
        let Type::Record(fields) = expected.unvalidated() else {
            return Type::Invalid;
        };
        let defaults = self
            .record_constructors
            .defaults(definition)
            .cloned()
            .unwrap_or_default();
        let mut supplied = super::FxHashSet::default();
        let declared = self
            .record_constructors
            .declared_fields(&arena.arena, definition);
        let mut positional = 0usize;
        let mut named_seen = false;
        let mut arg_fields = Vec::with_capacity(args.len());
        for arg in args {
            let name = match arg.kind {
                ArenaCallArgKind::Named { name, .. } => {
                    named_seen = true;
                    name
                }
                ArenaCallArgKind::Positional(_) if !named_seen => {
                    let Some((name, _)) = declared.get(positional) else {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            &format!(
                                "too many positional constructor arguments: the schema declares {} field(s)",
                                declared.len()
                            ),
                            DiagnosticCode::CheckRecordConstructor,
                        );
                        self.check_call_arg_arena(arena, source, &arg.kind, None);
                        continue;
                    };
                    positional += 1;
                    *name
                }
                ArenaCallArgKind::Positional(_) => {
                    self.error(
                        call_arg_span_arena(arena, &arg.kind),
                        "positional constructor arguments must come before named ones",
                        DiagnosticCode::CheckRecordConstructor,
                    );
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                    continue;
                }
                ArenaCallArgKind::Splice { .. } | ArenaCallArgKind::NamedSpread { .. } => {
                    self.error(
                        call_arg_span_arena(arena, &arg.kind),
                        "record constructors take positional or named fields, not list splices",
                        DiagnosticCode::CheckRecordConstructor,
                    );
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                    continue;
                }
            };
            arg_fields.push(name);
            if !supplied.insert(name) {
                self.error(
                    call_arg_span_arena(arena, &arg.kind),
                    "duplicate constructor field",
                    DiagnosticCode::CheckRecordConstructor,
                );
            }
            let field_type = fields.get(&name);
            if field_type.is_none() {
                self.error(
                    call_arg_span_arena(arena, &arg.kind),
                    "unknown constructor field",
                    DiagnosticCode::CheckRecordConstructor,
                );
            }
            let context = schema
                .and_then(|schema| {
                    schema
                        .children
                        .get(&crate::sema::constants::SchemaComponent::Field(name))
                })
                .cloned();
            let previous = std::mem::replace(&mut self.boundary.expected_schema, context);
            let actual = self.check_call_arg_arena(arena, source, &arg.kind, field_type);
            self.boundary.expected_schema = previous;
            if let Some(field_type) = field_type {
                self.expect_type(field_type, &actual, call_arg_span_arena(arena, &arg.kind));
            }
        }
        for name in fields.keys() {
            if !supplied.contains(name) && !defaults.contains_key(name) {
                self.error(
                    span,
                    &format!("missing required constructor field `{name}`"),
                    DiagnosticCode::CheckRecordConstructor,
                );
            }
        }
        if let Some((left, right)) =
            self.record_constructors
                .positional_conflict(&arena.arena, definition, positional)
        {
            self.diagnostics.push(
                Diagnostic::error(format!(
                    "fields `{left}` and `{right}` can hold the same value, so they must be passed by name"
                ))
                .with_code(DiagnosticCode::CheckRecordConstructor)
                .with_label(Label::primary(span, "positional arguments could be swapped unnoticed"))
                .with_note(format!(
                    "write `{left}: ...` and `{right}: ...`; positional constructor fields must have types no single value fits both of"
                )),
            );
        }
        if arg_fields.len() == args.len() {
            self.record_constructor_fields.insert(span, arg_fields);
        } else {
            self.record_constructor_fields.remove(&span);
        }
        expected
    }

    fn constructor_error_default(&mut self, error: Type, span: Span) -> Type {
        let owner = self.constraint_scope();
        match self.type_constraints.record_constructor_error_default(owner, &error, span) {
            Ok(()) => error,
            Err(error) => {
                self.error(span, &format!("constructor error context cannot be retained: {error:?}"), DiagnosticCode::CheckLocalInference);
                Type::Invalid
            }
        }
    }

    pub(super) fn check_constructor_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
        expected_context: Option<&Type>,
    ) -> Type {
        if let Some(info) = self.tag_variants.get(&Name::intern(name)).cloned() {
            return self.check_tag_constructor_args_arena(
                arena,
                source,
                name,
                info.type_name,
                &info.field_types,
                args,
                span,
            );
        }
        // `Ok(...)` and `Err(...)` build the `Result` of an optional
        // `Result` too: the constructor is never `null`, so the payload and
        // error types come from the type under the `?`.
        let expected_context = match expected_context {
            Some(Type::Optional(present)) => Some(present.as_ref()),
            other => other,
        };
        match name {
            "Ok" => {
                self.result_constructors.insert(span, super::CheckedResultConstructor::Ok);
                let expected = expected_context.and_then(Type::result_ok);
                let schema = self
                    .boundary.expected_schema
                    .as_ref()
                    .and_then(|schema| {
                        schema
                            .children
                            .get(&crate::sema::constants::SchemaComponent::Success)
                    })
                    .cloned();
                let previous = std::mem::replace(&mut self.boundary.expected_schema, schema);
                let ty = args.first().map_or(Type::Unit, |arg| {
                    self.check_call_arg_arena(arena, source, &arg.kind, expected)
                });
                self.boundary.expected_schema = previous;
                let error = match expected_context {
                    Some(Type::Result(_, error)) => self.constructor_error_default(error.as_ref().clone(), span),
                    Some(expected) => match self.type_constraints.wrapper_constructor_context_is_deferred(expected) {
                        Ok(true) => self.fresh_wrapper_type(span),
                        Ok(false) if matches!(expected, Type::Inference(_)) => {
                            let error = self.fresh_wrapper_type(span);
                            self.constructor_error_default(error, span)
                        }
                        Ok(false) => Type::Error,
                        Err(error) => {
                            self.error(span, &format!("wrapper constructor context is not scoped: {error:?}"), DiagnosticCode::CheckLocalInference);
                            Type::Invalid
                        }
                    },
                    None => Type::Error,
                };
                Type::Result(Box::new(ty), Box::new(error))
            }
            "Err" => {
                self.result_constructors.insert(span, super::CheckedResultConstructor::Err);
                use crate::sema::arguments::{bind_err_arguments, expand_named_arguments};
                let expected = match expected_context {
                    Some(Type::Result(_, error)) => Some(error.as_ref()),
                    _ => None,
                };
                let previous = self.boundary.expected_schema.take();
                let types = args.iter().map(|arg| {
                    let outer = !matches!(arg.kind, ArenaCallArgKind::Named { name, .. } if name == "cause");
                    self.check_call_arg_arena(arena, source, &arg.kind, if outer { expected } else { None })
                }).collect::<Vec<_>>();
                self.boundary.expected_schema = previous;
                let expanded = expand_named_arguments(arena, args, |expr| {
                    args.iter().zip(&types).find_map(|(arg, ty)| {
                        let value = match arg.kind {
                            ArenaCallArgKind::Positional(value)
                            | ArenaCallArgKind::Named { value, .. } => value,
                            _ => return None,
                        };
                        (value == expr).then(|| ty.clone())
                    })
                })
                .expect("named spreads are expanded before constructor checking");
                let binding = match bind_err_arguments(&expanded).inspect(|binding| {
                    self.argument_bindings.insert(
                        span,
                        super::CheckedArguments {
                            callable_entry: None,
                            argument_slots: binding.argument_slots.clone(),
                        },
                    );
                }) {
                    Ok(binding) => binding,
                    Err(error) => {
                        self.error(
                            error.span,
                            &error.message,
                            DiagnosticCode::CheckErrArguments,
                        );
                        return Type::Invalid;
                    }
                };
                let mut outer = Type::Error;
                let has_cause = binding.argument_slots.contains(&1);
                for (arg, slot) in expanded.iter().zip(binding.argument_slots) {
                    if slot == 0 {
                        outer = arg.ty.clone();
                    }
                    if slot == 1 || has_cause {
                        self.expect_type(&Type::Error, &arg.ty, arg.span);
                    }
                }
                let success = match expected_context {
                    Some(Type::Result(success, _)) => (**success).clone(),
                    Some(Type::Inference(_)) => {
                        let level = self.boundary.proc_completion.as_ref()
                            .and_then(|completion| self.declaration_inference.pending(super::FunctionDeclarationId::new(completion.owner)))
                            .map_or(1, super::PendingFunctionSig::solver_level);
                        self.type_constraints.fresh_at_level(span, level)
                    }
                    _ => Type::Unknown,
                };
                let owner = self.constraint_scope();
                if let Err(error) = self.type_constraints.record_constructor_success_hole(owner, &success, span) {
                    self.error(span, &format!("constructor success context cannot be retained: {error:?}"), DiagnosticCode::CheckLocalInference);
                    return Type::Invalid;
                }
                Type::Result(Box::new(success), Box::new(outer))
            }
            "Error" => {
                self.error(
                    span,
                    "`Error(kind: ...)` was removed; construct a declared error variant such as `FsError.NotFound(...)`",
                    DiagnosticCode::CheckErrorRemoved,
                );
                for arg in args {
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                }
                Type::Error
            }
            "ProcessError" => {
                self.warning(
                    span,
                    "`ProcessError(...)` is produced by process APIs and is not a source constructor",
                    DiagnosticCode::CheckMigrationError,
                );
                for arg in args {
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                }
                Type::ProcessError
            }
            "env" => {
                self.builtin_calls.remove(&span);
                let reported = self.diagnostics.len();
                let result = self.check_env_string(span);
                self.check_expr_arg_list_arena(arena, source, args, &[Type::Str], span);
                if !self.diagnostics[reported..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) { self.builtin_calls.insert(span, super::CheckedBuiltinCall::Environment); }
                result
            }
            "Path" => {
                self.builtin_calls.remove(&span);
                let reported = self.diagnostics.len();
                self.check_expr_arg_list_arena(arena, source, args, &[Type::Str], span);
                if !self.diagnostics[reported..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) { self.builtin_calls.insert(span, super::CheckedBuiltinCall::Path); }
                Type::Path
            }
            "range" => {
                self.builtin_calls.remove(&span);
                let reported = self.diagnostics.len();
                if args.len() != 1 && args.len() != 2 {
                    self.error(
                        span,
                        "range expects one or two integer bounds",
                        DiagnosticCode::CheckArity,
                    );
                }
                for arg in args {
                    if matches!(arg.kind, ArenaCallArgKind::Named { .. }) {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            "range bounds must be positional arguments",
                            DiagnosticCode::CheckNamedArg,
                        );
                    }
                    let actual =
                        self.check_call_arg_arena(arena, source, &arg.kind, Some(&Type::Int));
                    self.expect_type(&Type::Int, &actual, call_arg_span_arena(arena, &arg.kind));
                }
                if !self.diagnostics[reported..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                    self.builtin_calls.insert(span, super::CheckedBuiltinCall::Range);
                    self.record_captured_failure(span);
                }
                Type::Stream(Box::new(Type::Int))
            }
            _ => {
                self.record_effect_contract(&None, name);
                self.report_unresolved_call(arena, source, name, args, span);
                Type::Unknown
            }
        }
    }

    /// Python habits: `print(x)` and `len(xs)`. `print` is a command, and
    /// sizes are methods, so both get the XSH spelling.
    fn report_unresolved_call(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
    ) {
        // Read before the arguments are checked: a block among them has
        // statements of its own.
        let is_statement = self.statement_root == Some(span);
        let mut diagnostic = Diagnostic::error(format!("unresolved pure function call `{name}`"))
            .with_code(DiagnosticCode::CheckUnresolvedCall)
            .with_label(Label::primary(span, "unresolved pure function call"));
        let argument = match args {
            [arg] if !matches!(arg.kind, ArenaCallArgKind::Named { .. }) => {
                let arg_span = call_arg_span_arena(arena, &arg.kind);
                let ty = self.check_call_arg_arena(arena, source, &arg.kind, None);
                source
                    .get(arg_span.range())
                    .map(|text| (text.to_string(), ty))
            }
            _ => None,
        };
        match (name, argument) {
            ("abort", argument) => {
                diagnostic = Diagnostic::error("`abort` was removed")
                    .with_code(DiagnosticCode::CheckRemovedAbort)
                    .with_label(Label::primary(span, "`abort` is no longer a function"))
                    .with_note(
                        "`abort` was removed; a deliberate exit is the statement `exit STATUS`",
                    );
                match argument {
                    // `exit` is a statement, so the call is rewritten only
                    // where it is one; as an operand it has no spelling that
                    // an edit of the call alone could produce.
                    Some((text, _)) if is_statement => {
                        diagnostic = diagnostic.with_fix_hint(super::FixHint::replacement(
                            span,
                            "use the `exit` statement",
                            format!("exit {text}"),
                        ).exact());
                    }
                    Some(_) => {
                        diagnostic = diagnostic.with_note(
                            "`exit` is a statement: move the exit out of this expression, for example into a `guard ... else { exit STATUS }`",
                        );
                    }
                    None if args.iter().any(|arg| {
                        matches!(arg.kind, ArenaCallArgKind::Named { name, .. } if name == "force")
                    }) =>
                    {
                        diagnostic = diagnostic.with_note(
                            "`force` has no replacement: `exit STATUS` always runs deferred cleanup",
                        );
                    }
                    None => {}
                }
            }
            ("print" | "eprint", Some((text, _))) => {
                diagnostic = diagnostic
                    .with_note(format!(
                        "`{name}` is a command, not a function; its arguments are words"
                    ))
                    .with_fix_hint(super::FixHint::replacement(
                        span,
                        "pass the value as a typed command argument",
                        format!("{name} ({text})"),
                    ));
            }
            ("print" | "eprint", None) => {
                diagnostic = diagnostic.with_note(format!(
                    "`{name}` is a command, not a function: write `{name} WORD ...`"
                ));
            }
            ("len", Some((text, ty))) => {
                let method = if ty == Type::Str {
                    "count_chars"
                } else {
                    "len"
                };
                let receiver = if text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.'))
                {
                    text
                } else {
                    format!("({text})")
                };
                diagnostic = diagnostic
                    .with_note(format!("sizes are methods in XSH: `{receiver}.{method}()`"))
                    .with_fix_hint(super::FixHint::replacement(
                        span,
                        format!("call `.{method}()`"),
                        format!("{receiver}.{method}()"),
                    ));
            }
            _ => {
                if let Some(nearby) = self.nearby_visible_name(name) {
                    diagnostic = diagnostic.with_note(format!("did you mean `{nearby}`?"));
                }
            }
        }
        self.diagnostics.push(diagnostic);
    }

    /// A misspelled standard API names the nearest function of its module.
    pub(super) fn report_unknown_module_api(&mut self, module: &str, name: &str, span: Span) {
        let mut diagnostic = Diagnostic::error(format!("unknown module API `{module}.{name}`"))
            .with_code(DiagnosticCode::CheckUnknownModuleApi)
            .with_label(Label::primary(span, "unknown module API"));
        let nearby = api_spec().module(module).and_then(|signature| {
            super::method::nearest_name(
                name,
                signature.functions.iter().map(|function| function.name),
            )
        });
        if let Some(nearby) = nearby {
            diagnostic = diagnostic.with_note(format!("did you mean `{module}.{nearby}`?"));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn check_error_variant_constructor_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        family: Name,
        variant: Name,
        args: &[ArenaCallArg],
        span: Span,
    ) -> Type {
        let Some(info) = self
            .error_families
            .get(&family)
            .and_then(|family| family.variants.get(&variant))
            .cloned()
        else {
            self.error(
                span,
                "unknown error variant",
                DiagnosticCode::CheckErrorConstructor,
            );
            for arg in args {
                self.check_call_arg_arena(arena, source, &arg.kind, None);
            }
            return Type::Error;
        };

        let mut seen = FxHashSet::default();
        let field_names: Vec<_> = info.fields.keys().copied().collect();
        let mut positional_index = 0usize;
        // The binding lowering consumes; it is published only for a call in
        // which every argument fills one distinct field.
        let mut arg_fields = Vec::with_capacity(args.len());
        let mut well_formed = true;
        let mut named_seen = false;
        // Positional arguments before any named one, and those after.
        let mut leading = Vec::new();
        let mut trailing = Vec::new();
        for arg in args {
            well_formed &= matches!(
                arg.kind,
                ArenaCallArgKind::Named { .. } | ArenaCallArgKind::Positional(_)
            );
            let (name, expected) = match &arg.kind {
                // The message of a variant without a payload has one spelling,
                // so a declaration that later gains a payload cannot silently
                // rebind a `message:` argument.
                ArenaCallArgKind::Named { .. } if info.implicit_message => {
                    self.error(
                        call_arg_span_arena(arena, &arg.kind),
                        &format!(
                            "variant `{variant}` declares no payload; pass its message positionally: `{variant}(\"...\")`"
                        ),
                        DiagnosticCode::CheckErrorConstructor,
                    );
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                    well_formed = false;
                    continue;
                }
                ArenaCallArgKind::Named { name, .. } => {
                    named_seen = true;
                    let Some(expected) = info.fields.get(name) else {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            "unknown error payload field",
                            DiagnosticCode::CheckErrorConstructor,
                        );
                        self.check_call_arg_arena(arena, source, &arg.kind, None);
                        well_formed = false;
                        continue;
                    };
                    (*name, expected.clone())
                }
                ArenaCallArgKind::Positional(_) => {
                    let Some(name) = field_names.get(positional_index).copied() else {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            "too many error constructor arguments",
                            DiagnosticCode::CheckArity,
                        );
                        self.check_call_arg_arena(arena, source, &arg.kind, None);
                        well_formed = false;
                        continue;
                    };
                    positional_index += 1;
                    let span = call_arg_span_arena(arena, &arg.kind);
                    let argument = PositionalErrorArgument {
                        span,
                        field: name,
                        names_field: matches!(
                            &arg.kind,
                            ArenaCallArgKind::Positional(value)
                                if matches!(arena.arena.expr_kind(*value), ArenaExprKind::Ident(ident) if ident == name)
                                    && span.end() - span.start() == name.as_str().len()
                        ),
                    };
                    if named_seen {
                        trailing.push(argument);
                    } else {
                        leading.push(argument);
                    }
                    let expected = info.fields.get(&name).cloned().unwrap_or(Type::Unknown);
                    (name, expected)
                }
                ArenaCallArgKind::Splice { .. } | ArenaCallArgKind::NamedSpread { .. } => {
                    self.error(
                        call_arg_span_arena(arena, &arg.kind),
                        "error constructors do not accept argument splices",
                        DiagnosticCode::CheckSpliceTarget,
                    );
                    self.check_call_arg_arena(arena, source, &arg.kind, None);
                    continue;
                }
            };
            if !seen.insert(name) {
                self.error(
                    call_arg_span_arena(arena, &arg.kind),
                    "duplicate error payload field",
                    DiagnosticCode::CheckErrorConstructor,
                );
                well_formed = false;
            }
            arg_fields.push(name);
            let actual = self.check_call_arg_arena(arena, source, &arg.kind, Some(&expected));
            self.expect_type(&expected, &actual, call_arg_span_arena(arena, &arg.kind));
        }
        let default_message = info.implicit_message && seen.is_empty();
        well_formed &= default_message || field_names.iter().all(|name| seen.contains(name));
        if well_formed {
            self.error_constructors.insert(
                span,
                super::CheckedErrorConstructor {
                    fields: arg_fields,
                    default_message,
                },
            );
        } else {
            self.error_constructors.remove(&span);
        }
        // The rules record constructors follow: a swapped pair of positional
        // arguments must be a type error, and positional arguments lead.
        if let Some((left, right)) = info.fields.positional_conflict(leading.len()) {
            let mut diagnostic = Diagnostic::error(format!(
                "fields `{left}` and `{right}` can hold the same value, so they must be passed by name"
            ))
            .with_code(DiagnosticCode::CheckPositionalErrorArguments)
            .with_label(Label::primary(span, "positional arguments could be swapped unnoticed"))
            .with_note(format!(
                "write `{left}: ...` and `{right}: ...`; positional payload fields must have types no single value fits both of"
            ));
            for argument in &leading {
                diagnostic = diagnostic.with_fix_hint(argument.named_fix());
            }
            self.diagnostics.push(diagnostic);
        }
        for argument in &trailing {
            let diagnostic = Diagnostic::error(
                "positional error constructor arguments must come before named ones",
            )
            .with_code(DiagnosticCode::CheckPositionalErrorArguments)
            .with_label(Label::primary(
                argument.span,
                format!("this fills `{}`", argument.field),
            ))
            .with_fix_hint(argument.named_fix());
            self.diagnostics.push(diagnostic);
        }
        self.message_payload_constructors.remove(&span);
        let message = Name::intern("message");
        if !info.implicit_message
            && info.fields.len() == 1
            && info.fields.get(&message) == Some(&Type::Str)
            && let [arg] = args
            && !xsh_registry::errors::builtin_error_families()
                .iter()
                .any(|builtin| family == builtin.name)
        {
            let named_message = match &arg.kind {
                ArenaCallArgKind::Named { name, value, .. } if *name == message => Some((
                    call_arg_span_arena(arena, &arg.kind),
                    arena.arena.expr_span(*value),
                )),
                _ => None,
            };
            if named_message.is_some() || matches!(arg.kind, ArenaCallArgKind::Positional(_)) {
                self.message_payload_constructors.insert(
                    span,
                    super::MessagePayloadConstructor {
                        family,
                        variant,
                        named_message,
                    },
                );
            }
        }
        // An omitted implicit message defaults to the family and variant name.
        if !info.implicit_message {
            for name in info.fields.keys() {
                if !seen.contains(name) {
                    self.error(
                        span,
                        "missing error payload field",
                        DiagnosticCode::CheckErrorConstructor,
                    );
                }
            }
        }
        Type::ErrorVariant { family: self.canonical_error_family(family), variant }
    }

    pub(super) fn check_module_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        module: &str,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
        expected_context: Option<&Type>,
        checked_argument: Option<super::args::CheckedCallArgument<'_>>,
    ) -> Type {
        let Some(module_sig) = api_spec().module(module) else {
            self.error(span, "unknown module", DiagnosticCode::CheckUnknownModule);
            return Type::Unknown;
        };
        if module == "set" && matches!(name, "add" | "remove") {
            return self.check_removed_set_function_arena(arena, source, name, args, span);
        }
        if module == "set"
            && let Some(set) =
                self.check_set_constructor_arena(arena, source, name, args, span, expected_context)
        {
            if name == "empty" && args.is_empty() && matches!(set, Type::Set(_)) {
                let [signature] = module_sig.function_overloads(name).expect("the checked Set factory has its canonical registry entry") else {
                    panic!("the empty Set factory has one canonical signature")
                };
                assert_eq!(signature.op, xsh_registry::RuntimeOp::SetEmpty);
                let instance = crate::sema::builtin_templates::BuiltinInstantiation::from_result(signature, &set, &mut self.type_constraints, span);
                self.publish_api_call(arena, args, span, None, signature, &instance.signature);
            }
            if name == "from" && matches!(set, Type::Set(_)) {
                self.cardinality_preserving_collection_calls.insert(span);
            }
            return set;
        }
        if module == "env" && name == "get_path" {
            self.error(
                span,
                "`env.get_path` is not supported; use `env.Path.NAME`",
                DiagnosticCode::CheckUnsupportedApi,
            );
            return Type::Result(Box::new(Type::Path), Box::new(Type::Error));
        }
        if module == "path" && name == "display" {
            self.error(
                span,
                "`path.display` is not supported; use `path_value.display()`",
                DiagnosticCode::CheckUnsupportedApi,
            );
            return Type::Str;
        }
        if (module == "test" && matches!(name, "contains" | "not_contains"))
            || (module == "set" && name == "has")
        {
            self.membership_migration_spans.insert(span);
            self.standard_call_spans
                .insert(span, (module.to_string(), name.to_string()));
            self.error(
                span,
                "standard membership API was removed; use `in` or `not in`",
                DiagnosticCode::CheckRemovedMembership,
            );
            for arg in args {
                self.check_call_arg_arena(arena, source, &arg.kind, None);
            }
            return if module == "test" {
                Type::Result(
                    Box::new(Type::Unit),
                    Box::new(Type::ErrorFamily(Name::intern("AssertionError"))),
                )
            } else {
                Type::Bool
            };
        }
        self.standard_call_spans
            .insert(span, (module.to_string(), name.to_string()));
        let migration = if module == "fs" {
            xsh_registry::signature::legacy_fs_root_method(name).map(|method| {
                self.error(
                    span,
                    &format!("`fs.{name}` was removed; use an FsRoot receiver's `{method}` method"),
                    DiagnosticCode::CheckUnsupportedApi,
                );
                api_spec()
                    .method_overloads(MethodReceiver::FsRoot, method)
                    .expect("root receiver registry")
                    .iter()
                    .map(|method| {
                        let mut sig = method.sig.clone();
                        sig.params.insert(
                            0,
                            crate::modules::signature::ParamSig {
                                name: "root",
                                ty: Type::FsRoot,
                                defaulted: false,
                                label: crate::modules::signature::LabelRule::Free,
                            },
                        );
                        sig
                    })
                    .collect::<Vec<_>>()
            })
        } else {
            None
        };
        // `fs.executable(mode)` is the one removed name that is still a
        // function, so its argument decides which call this is; it is
        // checked here once, as the mode.
        let mut executable_mode_checked = false;
        if module == "fs" && super::removed_fs::is_removed_fs_function(name) {
            if name != "executable" {
                return self.check_removed_fs_function_arena(arena, source, name, args, span);
            }
            if let [arg] = args
                && matches!(arg.kind, ArenaCallArgKind::Positional(_))
            {
                if let Some(removed) = self.check_fs_executable_argument(arena, source, arg, span) {
                    return removed;
                }
                executable_mode_checked = true;
            } else if let Some(argument) = checked_argument {
                self.expect_type(&Type::Int, argument.ty, argument.span);
                executable_mode_checked = true;
            }
        }
        let Some(overloads) = module_sig.function_overloads(name).or(migration.as_deref()) else {
            self.report_unknown_module_api(module, name, span);
            return Type::Unknown;
        };
        if module == "process" && name == "command_argv" {
            return self.check_process_command_argv_call_arena(arena, source, args, span);
        }
        let (sig, args_checked, retained) = if overloads.len() == 1 {
            (&overloads[0], executable_mode_checked, false)
        } else if let Some(argument) = checked_argument {
            let Some(sig) = self.check_module_overload_with_checked_argument(
                argument, overloads, span,
            ) else {
                return Type::Unknown;
            };
            (sig, true, false)
        } else {
            let choice = self.check_module_overload_args_arena(
                arena, source, module, name, args, overloads, span,
            );
            (choice.sig(), true, matches!(choice, super::args::ModuleOverloadChoice::Retained(_)))
        };
        // Only a uniform overload family has already charged its effects.
        // A mixed family must charge the selected signature, not the first.
        if overloads[1..].iter().any(|overload| overload.effects != overloads[0].effects) {
            for required in sig.effects {
                self.require_effect(required.clone(), span, &format!("`{module}.{name}`"));
            }
        }
        if matches!(sig.binding, crate::modules::signature::ImplBinding::Schema(_) | crate::modules::signature::ImplBinding::TypeConstant) {
            self.error(span, "this intrinsic requires an explicit trailing schema operand", DiagnosticCode::CheckRequireTarget);
            return Type::Invalid;
        }
        if sig.discardable {
            self.discardable_values.insert(span);
        }
        let registered = module_sig.function_overloads(name).and_then(|registered| {
            registered
                .iter()
                .find(|candidate| std::ptr::eq(*candidate, sig))
        });
        let mut instance = if sig.op == xsh_registry::RuntimeOp::MapEmpty
            && args.is_empty()
            && let Some(expected @ Type::Map(_, _)) = expected_context
        {
            crate::sema::builtin_templates::BuiltinInstantiation::from_result(sig, expected, &mut self.type_constraints, span)
        } else {
            crate::sema::builtin_templates::BuiltinInstantiation::new(
                sig,
                None,
                None,
                &mut self.type_constraints,
                span,
            ).expect("a module signature has no receiver constraint")
        };
        let descriptor_result = matches!(
            sig.semantic_rule,
            crate::modules::signature::SemanticRule::CliDescriptor
                | crate::modules::signature::SemanticRule::CliCommands
        );
        // Descriptor field facts determine the result contract before a typed
        // destination can constrain it. Other builtins still ground templates
        // from their expected result before checking arguments.
        if !descriptor_result
            && let Some(expected) = expected_context
            && let Err(conflict) =
                instance.constrain_result(expected, &mut self.type_constraints, span)
        {
            self.expect_type(&conflict.expected, &conflict.actual, span);
        }
        let sig = &instance.signature;
        if self.boundary.in_pure && !sig.pure {
            self.error(
                span,
                "effectful module API is not allowed in pure functions",
                DiagnosticCode::CheckPureEffect,
            );
        }
        match sig.arg_check {
            ApiArgCheck::JsonCompatible => {
                if let Some(argument) = checked_argument {
                    self.check_json_api_checked_argument(name, argument, span);
                } else {
                    self.check_json_api_args_arena(arena, source, name, args, sig, span);
                }
            }
            ApiArgCheck::HashVerifyFile => {
                if let Some(argument) = checked_argument {
                    self.error(
                        span,
                        "verify_file requires path and checksum",
                        DiagnosticCode::CheckArity,
                    );
                    let _ = argument;
                } else {
                    self.check_hash_verify_file_args_arena(arena, source, args, span);
                }
            }
            ApiArgCheck::Standard => {
                if !args_checked {
                    self.check_module_sig_args_with_checked_argument_arena(
                        arena,
                        source,
                        args,
                        sig,
                        span,
                        &[],
                        checked_argument,
                    );
                }
            }
            ApiArgCheck::PathLikeSingle | ApiArgCheck::ResultContext => {
                if !args_checked {
                    self.check_module_sig_args_with_checked_argument_arena(
                        arena,
                        source,
                        args,
                        sig,
                        span,
                        &[],
                        checked_argument,
                    );
                }
            }
        }
        instance.resolve(&self.type_constraints);
        self.check_host_stream_arguments(arena, args, checked_argument.as_ref(), &instance.signature);
        self.check_host_callable_arguments(arena, args, checked_argument.as_ref(), &instance.signature, &format!("{module}.{name}"));
        if let Some(registered) = registered.filter(|_| !retained) {
            if let Some(argument) = checked_argument {
                self.publish_api_call_with_checked_argument(
                    span,
                    None,
                    registered,
                    &instance.signature,
                    argument,
                );
            } else {
                self.publish_api_call(arena, args, span, None, registered, &instance.signature);
            }
        }
        let sig = &instance.signature;
        let return_ty = if sig.semantic_rule == crate::modules::signature::SemanticRule::CliCommands
        {
            let parameters = crate::sema::builtin_templates::callable_parameters(sig);
            let plan = crate::sema::arguments::expand_named_arguments(arena, args, |expression| {
                self.expr_types
                    .get(&arena.arena.expr_span(expression))
                    .cloned()
            })
            .ok()
            .and_then(|expanded| {
                crate::sema::arguments::bind_static_arguments(&parameters, &expanded)
                    .ok()
                    .and_then(|binding| {
                        crate::modules::cli::command_descriptor_sources(
                            &expanded,
                            &binding.argument_slots,
                            &sig.params
                                .iter()
                                .map(|parameter| crate::symbol::Name::intern(parameter.name))
                                .collect::<Vec<_>>(),
                        )
                    })
            })
            .and_then(|(commands, fallback)| {
                self.prepared_constants
                    .cli_commands_plan(&arena.arena, commands, fallback)
            });
            match plan {
                Some(Ok(plan)) => plan.return_type(false),
                Some(Err(error)) => {
                    self.error(
                        error.span.unwrap_or(span),
                        &error.message,
                        DiagnosticCode::CheckCliDescriptor,
                    );
                    sig.return_ty.clone()
                }
                None => sig.return_ty.clone(),
            }
        } else if sig.semantic_rule == crate::modules::signature::SemanticRule::CliDescriptor {
            self.infer_cli_descriptor_return_arena(arena, args, sig.op)
                .unwrap_or_else(|| sig.return_ty.clone())
        } else {
            sig.return_ty.clone()
        };
        if descriptor_result && let Some(expected) = expected_context {
            instance.signature.return_ty = return_ty.clone();
            if let Err(conflict) =
                instance.constrain_result(expected, &mut self.type_constraints, span)
            {
                self.expect_type(&conflict.expected, &conflict.actual, span);
            }
        }
        return_ty
    }

    fn infer_cli_descriptor_return_arena(
        &mut self,
        arena: &ArenaProgram,
        args: &[ArenaCallArg],
        op: xsh_registry::RuntimeOp,
    ) -> Option<Type> {
        let schema = crate::modules::cli::descriptor_argument(args)?;
        self.check_cli_positional_order(arena, schema);
        let applet = op == xsh_registry::RuntimeOp::CliApplet;
        match self
            .prepared_constants
            .cli_descriptor_plan(&arena.arena, schema, applet)?
        {
            Ok(plan) => Some(plan.return_type(op == xsh_registry::RuntimeOp::CliParseFull)),
            Err(error) => {
                let span = error.span.unwrap_or(arena.arena.expr_span(schema));
                self.error(span, &error.message, DiagnosticCode::CheckCliDescriptor);
                None
            }
        }
    }

    fn check_cli_positional_order(
        &mut self,
        arena: &ArenaProgram,
        schema: crate::syntax::arena::ExprId,
    ) {
        let Some([(written_first, first_span), (bound_first, bound_span)]) = self
            .prepared_constants
            .cli_misordered_positionals(&arena.arena, schema)
        else {
            return;
        };
        let diagnostic =
            Diagnostic::error(format!(
                "positional field `{written_first}` is written before `{bound_first}`, but `{bound_first}` takes the earlier argument"
            ))
            .with_code(DiagnosticCode::CheckCliDescriptor)
            .with_label(Label::primary(bound_span, format!("`{bound_first}` binds first")))
            .with_label(Label::secondary(first_span, format!("`{written_first}` binds after it")))
            .with_note("a schema binds its positional fields in field-name order, not in written order")
            .with_note("to choose the order, declare the parameters of a `cli main(...)` entry; to keep this order, write the fields in name order");
        if !self.diagnostics.contains(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    pub(super) fn check_process_command_argv_call_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        args: &[ArenaCallArg],
        span: Span,
    ) -> Type {
        let names = [
            "target",
            "argv",
            "cwd",
            "env",
            "stdin",
            "stdout",
            "stderr",
            "stdout_append",
            "stderr_append",
            "timeout",
            "detach",
            "new_session",
            "ignore_hup",
            "cpu_max",
            "accept",
            "same_group",
            "env_clear",
        ];
        if !(2..=names.len()).contains(&args.len()) {
            self.error(
                span,
                "incorrect standard API arity",
                DiagnosticCode::CheckArity,
            );
        }
        let mut slots: [Option<&ArenaCallArgKind>; 17] = [None; 17];
        let mut next_positional = 0;
        for arg in args {
            match &arg.kind {
                ArenaCallArgKind::Named { name, .. } => {
                    let Some(index) = names.iter().position(|expected| *expected == name.as_str())
                    else {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            "unexpected named parameter",
                            DiagnosticCode::CheckNamedArg,
                        );
                        continue;
                    };
                    if slots[index].is_some() {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            "duplicate named parameter",
                            DiagnosticCode::CheckNamedArg,
                        );
                    }
                    slots[index] = Some(&arg.kind);
                }
                ArenaCallArgKind::Positional(_) => {
                    while next_positional < slots.len() && slots[next_positional].is_some() {
                        next_positional += 1;
                    }
                    if next_positional >= slots.len() {
                        self.error(
                            call_arg_span_arena(arena, &arg.kind),
                            "unexpected positional argument",
                            DiagnosticCode::CheckArity,
                        );
                    } else {
                        slots[next_positional] = Some(&arg.kind);
                        next_positional += 1;
                    }
                }
                ArenaCallArgKind::Splice { .. } | ArenaCallArgKind::NamedSpread { .. } => {
                    self.error(
                        call_arg_span_arena(arena, &arg.kind),
                        "invalid argument splice",
                        DiagnosticCode::CheckSpliceTarget,
                    );
                }
            }
        }

        if slots[0].is_none() || slots[1].is_none() {
            self.error(
                span,
                "incorrect standard API arity",
                DiagnosticCode::CheckArity,
            );
        }

        let target_ty = self.check_optional_api_arg_arena(arena, source, slots[0], None);
        if target_ty == Type::Any {
            self.reject_dynamic_use("a command target", None, slots[0].map(|arg| call_arg_span_arena(arena, arg)).unwrap_or(span));
        } else if !self.require_value_conversion(&target_ty, crate::sema::schemes::ValueConversion::ProcessWord, slots[0].map(|arg| call_arg_span_arena(arena, arg)).unwrap_or(span)) {
            self.error(
                slots[0]
                    .map(|k| call_arg_span_arena(arena, k))
                    .unwrap_or(span),
                "expected Str or Path",
                DiagnosticCode::CheckTypeMismatch,
            );
        }
        self.check_process_command_argv_argv_arena(arena, source, slots[1], span);
        let signature = api_spec().module("process")
            .and_then(|module| module.function_overloads("command_argv"))
            .and_then(|overloads| overloads.first())
            .expect("process.command_argv must have a canonical signature");
        let expected = [
            Type::Path,
            signature.params[3].ty.clone(),
            Type::Path,
            Type::Path,
            Type::Path,
            Type::Bool,
            Type::Bool,
            Type::Duration,
            Type::Bool,
            Type::Bool,
            Type::Bool,
            Type::Int,
            Type::List(Box::new(Type::Int)),
            Type::Bool,
            Type::Bool,
        ];
        for (offset, expected) in expected.iter().enumerate() {
            if offset + 2 == 4 {
                let actual = self.check_optional_api_arg_arena(arena, source, slots[4], None);
                if let Some(arg) = slots[4]
                    && !self.require_value_conversion(&actual, crate::sema::schemes::ValueConversion::ProcessInput, call_arg_span_arena(arena, arg))
                {
                    self.error(call_arg_span_arena(arena, arg), "expected Bytes or Path", DiagnosticCode::CheckTypeMismatch);
                }
            } else {
                self.check_optional_api_arg_arena(arena, source, slots[offset + 2], Some(expected));
            }
        }
        if let Some(arg) = slots[13] {
            let expr_id = call_arg_expr_id_arena(arg);
            self.check_static_positive_call_int_arena(arena, expr_id, "cpu_max must be positive");
        }
        if let Some(arg) = slots[14] {
            self.check_static_accepted_exit_codes(arena, call_arg_expr_id_arena(arg));
        }
        self.publish_api_call(arena, args, span, None, signature, signature);
        Type::Command
    }

    fn check_process_command_argv_argv_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        arg: Option<&ArenaCallArgKind>,
        span: Span,
    ) {
        let Some(arg) = arg else {
            self.error(
                span,
                "incorrect standard API arity",
                DiagnosticCode::CheckArity,
            );
            return;
        };

        let expr_id = call_arg_expr_id_arena(arg);
        let expr = arena.arena.expr(expr_id);

        if let ArenaExprKind::List(items) = expr.kind {
            if items.is_empty() {
                self.diagnostics.push(
                    Diagnostic::error(
                        "process.command_argv argv must include argv[0], the child program name",
                    )
                    .with_code(DiagnosticCode::CheckProcessArgvEmpty)
                    .with_label(Label::primary(expr.span, "argv is empty"))
                    .with_note("include the child program name as the first argv item"),
                );
                return;
            }
            let mut item_types = Vec::new();
            for item in arena.arena.list_elements(items) {
                let actual = self.check_expr_arena(arena, source, item.value, None);
                let item_ty = if let Some(splice_span) = item.splice_span {
                    match actual.into_unvalidated() {
                        Type::List(ty) => *ty,
                        _ => {
                            self.error(
                                arena.arena.span(splice_span),
                                "list literal splice requires List",
                                DiagnosticCode::CheckListSpliceType,
                            );
                            Type::Unknown
                        }
                    }
                } else {
                    actual
                };
                item_types.push(item_ty.clone());
                if item_ty == Type::Any {
                    self.reject_dynamic_use("an argv word", None, arena.arena.expr_span(item.value));
                } else if !self.require_value_conversion(&item_ty, crate::sema::schemes::ValueConversion::ProcessWord, arena.arena.expr_span(item.value)) {
                    self.error(
                        arena.arena.expr_span(item.value),
                        "process.command_argv argv items must be Str or Path",
                        DiagnosticCode::CheckTypeMismatch,
                    );
                }
            }
            if let Some(first) = item_types.first()
                && item_types.iter().all(|ty| ty == first)
            {
                self.record_expr_type(expr.span, Type::List(Box::new(first.clone())));
            }
            return;
        }

        let actual = self.check_call_arg_arena(arena, source, arg, None);
        let argument_span = call_arg_span_arena(arena, arg);
        let actual = match self.type_constraints.resolve(&actual) {
            Ok(Type::Inference(variable)) => {
                let level = self.type_constraints.type_level(variable).expect("a resolved process argv belongs to its inference problem");
                let item = self.type_constraints.fresh_at_level(argument_span, level);
                let list = Type::List(Box::new(item));
                self.expect_type(&list, &actual, argument_span);
                list
            }
            Ok(actual) => actual,
            Err(error) => {
                self.error(argument_span, &format!("process argv type resolution failed: {error:?}"), DiagnosticCode::CheckLocalInference);
                return;
            }
        };
        match actual.into_unvalidated() {
            Type::List(item) if self.require_value_conversion(&item, crate::sema::schemes::ValueConversion::ProcessWord, argument_span) => {}
            Type::Any => self.reject_dynamic_use("an argv list", None, call_arg_span_arena(arena, arg)),
            Type::List(item) if *item == Type::Any => self.reject_dynamic_use("an argv word", None, call_arg_span_arena(arena, arg)),
            Type::Unknown => {}
            Type::List(_) => self.error(
                call_arg_span_arena(arena, arg),
                "process.command_argv argv must contain Str or Path items",
                DiagnosticCode::CheckTypeMismatch,
            ),
            _ => self.error(
                call_arg_span_arena(arena, arg),
                "process.command_argv argv must be a List",
                DiagnosticCode::CheckTypeMismatch,
            ),
        }
    }

    fn check_static_positive_call_int_arena(
        &mut self,
        arena: &ArenaProgram,
        expr_id: ExprId,
        message: &str,
    ) {
        let expr = arena.arena.expr(expr_id);
        match &expr.kind {
            ArenaExprKind::Int(value_id)
                if arena
                    .arena
                    .int_literal(*value_id)
                    .value()
                    .is_some_and(|value| value <= 0) =>
            {
                self.error(expr.span, message, DiagnosticCode::CheckNamedArg);
            }
            ArenaExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } if matches!(arena.arena.expr_kind(*inner), ArenaExprKind::Int(_)) => {
                self.error(expr.span, message, DiagnosticCode::CheckNamedArg);
            }
            _ => {}
        }
    }

    pub(super) fn check_hash_verify_file_args_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        args: &[ArenaCallArg],
        span: Span,
    ) {
        if args.len() != 2 {
            self.error(
                span,
                "verify_file requires path and checksum",
                DiagnosticCode::CheckArity,
            );
            return;
        }
        // Without one path and one other argument, report against the written
        // order so the diagnostics below still name the misplaced argument.
        let [path_index, checksum_index] =
            crate::sema::arguments::bind_hash_verify_file_arguments(args).unwrap_or([0, 1]);
        let (path_arg, checksum_arg) = (&args[path_index], &args[checksum_index]);
        let path_ty = self.check_call_arg_arena(arena, source, &path_arg.kind, Some(&Type::Path));
        if !is_path_like_type(&path_ty) {
            self.expect_type(
                &Type::Path,
                &path_ty,
                call_arg_span_arena(arena, &path_arg.kind),
            );
        }
        let ArenaCallArgKind::Named { name, .. } = &checksum_arg.kind else {
            self.error(
                call_arg_span_arena(arena, &checksum_arg.kind),
                "checksum argument must be named",
                DiagnosticCode::CheckNamedArg,
            );
            self.check_call_arg_arena(arena, source, &checksum_arg.kind, Some(&Type::Str));
            return;
        };
        if !matches!(name.as_str().as_str(), "md5" | "sha1" | "sha256" | "sha512") {
            self.error(
                call_arg_span_arena(arena, &checksum_arg.kind),
                "unsupported checksum algorithm",
                DiagnosticCode::CheckNamedArg,
            );
        }
        let actual = self.check_call_arg_arena(arena, source, &checksum_arg.kind, Some(&Type::Str));
        self.expect_type(
            &Type::Str,
            &actual,
            call_arg_span_arena(arena, &checksum_arg.kind),
        );
    }

    pub(super) fn check_json_api_args_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: &str,
        args: &[ArenaCallArg],
        signature: &super::ModuleFnSig,
        span: Span,
    ) {
        // Keep the JSON compatibility check on the payload, but bind formatting
        // arguments with the same named/default machinery as other native APIs.
        let fixed = match name {
            "encode" => 1,
            "write" | "write_lines" => 2,
            _ => args.len(),
        };
        if args.len() > fixed {
            let mut options = signature.clone();
            options.params.drain(..fixed);
            self.check_module_sig_args_with_checked_argument_arena(
                arena, source, &args[fixed..], &options, span, &[], None,
            );
        }
        match name {
            "encode" => {
                if args.is_empty() {
                    self.error(
                        span,
                        "incorrect standard API arity",
                        DiagnosticCode::CheckArity,
                    );
                    return;
                }
                self.check_named_arg_arena(arena, &args[0].kind, "value");
                let actual = self.check_call_arg_arena(arena, source, &args[0].kind, None);
                self.expect_json_compatible(&actual, call_arg_span_arena(arena, &args[0].kind));
            }
            "encode_lines" => {
                if args.len() != 1 {
                    self.error(
                        span,
                        "incorrect standard API arity",
                        DiagnosticCode::CheckArity,
                    );
                    return;
                }
                self.check_named_arg_arena(arena, &args[0].kind, "values");
                let expected = Type::List(Box::new(Type::Any));
                let actual =
                    self.check_call_arg_arena(arena, source, &args[0].kind, Some(&expected));
                self.expect_type(
                    &expected,
                    &actual,
                    call_arg_span_arena(arena, &args[0].kind),
                );
                self.expect_json_compatible(&actual, call_arg_span_arena(arena, &args[0].kind));
            }
            "write" => {
                if args.len() < 2 {
                    self.error(
                        span,
                        "incorrect standard API arity",
                        DiagnosticCode::CheckArity,
                    );
                    return;
                }
                self.check_named_arg_arena(arena, &args[0].kind, "path");
                self.check_named_arg_arena(arena, &args[1].kind, "value");
                let path_ty =
                    self.check_call_arg_arena(arena, source, &args[0].kind, Some(&Type::Path));
                if !is_path_like_type(&path_ty) {
                    self.expect_type(
                        &Type::Path,
                        &path_ty,
                        call_arg_span_arena(arena, &args[0].kind),
                    );
                }
                let value_ty = self.check_call_arg_arena(arena, source, &args[1].kind, None);
                self.expect_json_compatible(&value_ty, call_arg_span_arena(arena, &args[1].kind));
            }
            "write_lines" => {
                if args.len() < 2 {
                    self.error(
                        span,
                        "incorrect standard API arity",
                        DiagnosticCode::CheckArity,
                    );
                    return;
                }
                self.check_named_arg_arena(arena, &args[0].kind, "path");
                self.check_named_arg_arena(arena, &args[1].kind, "values");
                let path_ty =
                    self.check_call_arg_arena(arena, source, &args[0].kind, Some(&Type::Path));
                if !is_path_like_type(&path_ty) {
                    self.expect_type(
                        &Type::Path,
                        &path_ty,
                        call_arg_span_arena(arena, &args[0].kind),
                    );
                }
                let expected = Type::List(Box::new(Type::Any));
                let value_ty =
                    self.check_call_arg_arena(arena, source, &args[1].kind, Some(&expected));
                // Serialization consumes a concrete list without changing its
                // element domain. Dynamic inputs must still establish a list.
                if !matches!(value_ty.unvalidated(), Type::List(_)) {
                    self.expect_type(
                        &expected,
                        &value_ty,
                        call_arg_span_arena(arena, &args[1].kind),
                    );
                }
                self.expect_json_compatible(&value_ty, call_arg_span_arena(arena, &args[1].kind));
            }
            "set" => {
                if args.len() != 3 {
                    self.error(
                        span,
                        "incorrect standard API arity",
                        DiagnosticCode::CheckArity,
                    );
                    return;
                }
                self.check_named_arg_arena(arena, &args[0].kind, "value");
                self.check_named_arg_arena(arena, &args[1].kind, "path");
                self.check_named_arg_arena(arena, &args[2].kind, "replacement");
                let value_ty = self.check_call_arg_arena(arena, source, &args[0].kind, None);
                self.expect_json_compatible(&value_ty, call_arg_span_arena(arena, &args[0].kind));
                let path_ty = self.check_call_arg_arena(
                    arena,
                    source,
                    &args[1].kind,
                    Some(&Type::List(Box::new(Type::Any))),
                );
                self.expect_type(
                    &Type::List(Box::new(Type::Any)),
                    &path_ty,
                    call_arg_span_arena(arena, &args[1].kind),
                );
                let replacement_ty = self.check_call_arg_arena(arena, source, &args[2].kind, None);
                self.expect_json_compatible(
                    &replacement_ty,
                    call_arg_span_arena(arena, &args[2].kind),
                );
            }
            _ => {}
        }
    }

    fn check_json_api_checked_argument(
        &mut self,
        name: &str,
        argument: super::args::CheckedCallArgument<'_>,
        span: Span,
    ) {
        match name {
            "encode" => self.expect_json_compatible(argument.ty, argument.span),
            "encode_lines" => {
                let expected = Type::List(Box::new(Type::Any));
                self.expect_type(&expected, argument.ty, argument.span);
                self.expect_json_compatible(argument.ty, argument.span);
            }
            _ => self.error(
                span,
                "incorrect standard API arity",
                DiagnosticCode::CheckArity,
            ),
        }
    }

    pub(super) fn check_named_arg_arena(
        &mut self,
        arena: &ArenaProgram,
        arg: &ArenaCallArgKind,
        expected: &str,
    ) {
        if let ArenaCallArgKind::Named { name, .. } = arg
            && name != expected
        {
            self.error(
                call_arg_span_arena(arena, arg),
                "unexpected named parameter",
                DiagnosticCode::CheckNamedArg,
            );
        }
    }
}

#[cfg(test)]
mod error_constructor_tests {
    use crate::sema::check::Checker;
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    /// The published binding of each error constructor call, in source order.
    fn bindings(source: &str) -> Vec<(Vec<String>, bool)> {
        let program = Parser::parse_source_arena_only(SourceId::new(0), source).arena;
        program.symbol_owner().with_current(|| {
            Checker::check_arena(&program, source)
                .error_constructors
                .values()
                .map(|constructor| {
                    (
                        constructor.fields.iter().map(ToString::to_string).collect(),
                        constructor.default_message,
                    )
                })
                .collect()
        })
    }

    #[test]
    fn checker_publishes_the_field_each_error_argument_fills() {
        let published = bindings(
            "error E = Triple(zulu: Int, mike: Str, alpha: Bool) | Usage\n\
             let a = E.Triple(1, alpha: true, mike: \"m\")\n\
             let b = E.Usage()\n\
             let c = E.Usage(\"x\")\n",
        );
        let names = |fields: &[&str]| fields.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            published,
            vec![
                (names(&["zulu", "alpha", "mike"]), false),
                (names(&[]), true),
                (names(&["message"]), false),
            ]
        );
    }

    #[test]
    fn malformed_error_constructors_publish_no_binding() {
        for call in [
            "E.Triple(1)",
            "E.Triple(1, \"m\", true, 4)",
            "E.Triple(1, zulu: 2, mike: \"m\", alpha: true)",
            "E.Triple(1, \"m\", other: true)",
            "E.Usage(message: \"x\")",
        ] {
            let source = format!(
                "error E = Triple(zulu: Int, mike: Str, alpha: Bool) | Usage\nlet a = {call}\n"
            );
            assert!(bindings(&source).is_empty(), "{call} published a binding");
        }
    }
}

#[cfg(test)]
mod reveal_type_tests {
    use crate::diagnostic::DiagnosticCode;
    use crate::sema::check::{CheckOptions, Checker};
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    fn checked(source: &str, options: CheckOptions) -> crate::sema::check::CheckOutput {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed
            .arena
            .symbol_owner()
            .with_current(|| Checker::check_arena_with_options(&parsed.arena, source, options))
    }

    fn option_combinations(source: &str) -> Vec<crate::sema::check::CheckOutput> {
        [false, true]
            .into_iter()
            .flat_map(|reveal_types| {
                [false, true].map(|embedded_bodies| {
                    checked(
                        source,
                        CheckOptions {
                            reveal_types,
                            embedded_bodies,
                            ..CheckOptions::default()
                        },
                    )
                })
            })
            .collect()
    }

    #[test]
    fn reveal_type_preserves_quantified_rows_and_stable_binders() {
        let mut messages = Vec::new();
        for prefix in ["", "pure unrelated(value) { [value] }\n"] {
            let source = format!("{prefix}pure projected(row) {{ row.payload }}\nreveal_type(projected)\n");
            let output = checked(&source, CheckOptions { reveal_types: true, ..CheckOptions::default() });
            assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
            assert_eq!(output.reveal_types.len(), 1);
            let diagnostic = &output.reveal_types[0];
            assert_eq!(diagnostic.code, Some(DiagnosticCode::CheckRevealType));
            let start = source.rfind("projected").unwrap();
            assert_eq!(diagnostic.labels[0].span, crate::source::Span::new(SourceId::new(0), start, start + "projected".len()));
            assert!(diagnostic.message.contains("forall T0, T1"), "{}", diagnostic.message);
            assert!(diagnostic.message.contains("pure(row: T0) -> T1"), "{}", diagnostic.message);
            assert!(diagnostic.message.contains("field(T0, payload) -> T1"), "{}", diagnostic.message);
            messages.push(diagnostic.message.clone());
        }
        assert_eq!(messages[0], messages[1]);
    }

    #[test]
    fn reveal_type_preserves_quantified_callback_effects() {
        let mut messages = Vec::new();
        for prefix in ["", "proc unrelated(action, value) [io] { action(value) }\n"] {
            let source = format!("{prefix}proc apply(action, value) [io] {{ action(value) }}\nreveal_type(apply)\n");
            let output = checked(&source, CheckOptions { reveal_types: true, ..CheckOptions::default() });
            assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
            assert_eq!(output.reveal_types.len(), 1);
            let message = &output.reveal_types[0].message;
            assert!(message.contains("forall"), "{message}");
            assert!(message.contains("action: T0"), "{message}");
            assert!(message.contains("invoke(T0, [T1]) ->"), "{message}");
            assert!(message.contains("kind=effectful effects=[E0&["), "{message}");
            let start = source.rfind("apply").unwrap();
            let contract = output.callable_value_contract_at(crate::source::Span::new(SourceId::new(0), start, start + "apply".len())).unwrap();
            for predicate in &contract.scheme().callable().requirements().effect_predicates {
                use crate::sema::effects::EffectPredicate;
                let clause = match predicate {
                    EffectPredicate::Equal(_, _) => "effects-equal(",
                    EffectPredicate::Included(_, _) => "effects-included(",
                    EffectPredicate::Covered(_, _) => "effects-covered(",
                    EffectPredicate::Excluded(_, _) => "effects-excluded(",
                };
                assert!(message.contains(clause), "{message}");
            }
            messages.push(message.clone());
        }
        assert_eq!(messages[0], messages[1]);
    }

    #[test]
    fn reveal_type_distinguishes_known_argument_relations() {
        let source = "pure optional(value: Int?) -> Bool { value == null }\npure observed(value) { let action = optional; [value] |> map(action) }\nreveal_type(observed)\n";
        let output = checked(source, CheckOptions { reveal_types: true, ..CheckOptions::default() });
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        assert_eq!(output.reveal_types.len(), 1);
        let message = &output.reveal_types[0].message;
        assert!(message.contains("known-arguments(params=[value: Int?], args=[T0])"), "{message}");
    }

    #[test]
    fn reveal_type_keeps_monomorphic_result_display() {
        let output = checked("let value: Result[Int] = Ok(7)\nreveal_type(value)\n", CheckOptions { reveal_types: true, ..CheckOptions::default() });
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        assert_eq!(output.reveal_types.len(), 1);
        assert_eq!(output.reveal_types[0].message, "revealed type: Result[Int, Error]");
    }

    #[test]
    fn reveal_type_option_only_publishes_revealed_types() {
        let outputs = option_combinations("proc unused() { reveal_type(1) }\n");
        let diagnostics = &outputs[0].diagnostics;
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        for output in &outputs[1..] {
            assert_eq!(&output.diagnostics, diagnostics);
        }
        assert!(outputs[0].reveal_types.is_empty());
        assert!(outputs[1].reveal_types.is_empty());
        assert_eq!(outputs[2].reveal_types.len(), 1);
        assert_eq!(outputs[3].reveal_types.len(), 1);
    }

    #[test]
    fn reveal_type_argument_diagnostics_are_independent_of_publication() {
        for (source, expected_code) in [
            ("reveal_type()\n", DiagnosticCode::CheckArity),
            ("reveal_type(1, 2)\n", DiagnosticCode::CheckArity),
            ("reveal_type(value: 1)\n", DiagnosticCode::CheckNamedArg),
            (
                "let values = [1]\nreveal_type(@values)\n",
                DiagnosticCode::CheckCallSplice,
            ),
        ] {
            let outputs = option_combinations(source);
            let diagnostics = &outputs[0].diagnostics;
            assert!(
                diagnostics.iter().any(|diagnostic| diagnostic.code == Some(expected_code)),
                "{source}: {diagnostics:?}"
            );
            for output in &outputs[1..] {
                assert_eq!(
                    &output.diagnostics,
                    diagnostics,
                    "diagnostics changed with checker options for {source}"
                );
            }
            assert!(outputs.iter().all(|output| output.reveal_types.is_empty()));
        }
    }
}

#[cfg(test)]
mod generic_alias_call_tests {
    use crate::diagnostic::DiagnosticCode;
    use crate::sema::check::{CheckOptions, CheckOutput, Checker};
    use crate::sema::schemes::SchemeType;
    use crate::sema::types::Type;
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    fn checked(source: &str) -> CheckOutput {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed
            .arena
            .symbol_owner()
            .with_current(|| {
                Checker::check_arena_with_options(
                    &parsed.arena,
                    source,
                    CheckOptions::for_execution(),
                )
            })
    }

    fn type_arguments(instantiations: impl Iterator<Item = crate::sema::value_materialization::CheckedInstantiation>) -> Vec<SchemeType> {
        instantiations
            .flat_map(|instantiation| {
                instantiation.instances()
                    .flat_map(|instance| instance.type_arguments().values().cloned())
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn pipeline_alias_descriptor_keeps_its_value_selection_and_call_evidence() {
        let source = "pure decorated(value: Str, suffix: Str = \"!\") -> Str { value + suffix }\npure mapped(payload) { let action = decorated; {payload, rows: [\"kept\"] |> map(action)} }\n";
        let checked = checked(source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let span = *checked.static_callable_aliases.keys().find(|span| &source[span.range()] == "action").unwrap();
        assert!(checked.selected_function_value_references.contains(&span));
        assert!(checked.selected_function_calls.contains_key(&span));
        assert!(!checked.call_instantiations.contains_key(&crate::sema::schemes::InstantiationSite::call(span)));
        assert!(checked.static_callable_aliases[&span].signature.params[1].defaulted);
    }

    #[test]
    fn immutable_generic_alias_instantiates_direct_calls_and_checked_callable_conversion() {
        let accepted = checked(
            "pure identity(value) { value }\n\
             let shared = identity\n\
             let integer: Int = shared(42)\n\
             let text: Str = shared(\"demo\")\n\
             let boolean: Bool = shared(false)\n\
             assert !boolean\n",
        );
        assert!(accepted.diagnostics.is_empty(), "{:?}", accepted.diagnostics);
        assert_eq!(accepted.call_instantiations.len(), 3);
        let arguments = type_arguments(accepted.call_instantiations.values().cloned());
        assert_eq!(arguments.len(), 3);
        for expected in [Type::Int, Type::Str, Type::Bool] {
            assert_eq!(
                arguments
                    .iter()
                    .filter(|ty| **ty == SchemeType::Ground(expected.clone()))
                    .count(),
                1
            );
        }

        let converted = checked(
            "type IntIdentity = pure(value: Int) -> Int\n\
             pure identity(value) { value }\n\
             let shared = identity\n\
             let converted: IntIdentity = shared\n\
             let integer: Int = converted(7)\n\
             let text: Str = shared(\"demo\")\n",
        );
        assert!(converted.diagnostics.is_empty(), "{:?}", converted.diagnostics);

        let incompatible = checked(
            "type WrongIdentity = pure(value: Int) -> Str\n\
             pure identity(value) { value }\n\
             let shared = identity\n\
             let converted: WrongIdentity = shared\n",
        );
        assert!(
            incompatible
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckTypeMismatch)),
            "{:?}",
            incompatible.diagnostics
        );
    }

    #[test]
    fn checked_dynamic_argument_keeps_passive_generic_identity() {
        let accepted = checked("pure relay(items) { items }\npure keep(value: Any) -> Any { relay(value) }\n");
        assert!(accepted.diagnostics.is_empty(), "{:?}", accepted.diagnostics);
        assert_eq!(type_arguments(accepted.call_instantiations.values().cloned()), vec![SchemeType::Ground(Type::Any)]);
    }

    #[test]
    fn checked_dynamic_arguments_preserve_passive_generic_instances() {
        let accepted = checked(
            "pure relay(items) { items }\n\
             pure forward(items) { relay(items) }\n\
             pure positional(value: Any) -> Any { relay(value) }\n\
             pure named(value: Any) -> Any { relay(items: value) }\n\
             pure spliced(value: Any) -> Any { relay(@[value]) }\n\
             pure forwarded(value: Any) -> Any { forward(value) }\n\
             pure aliased(value: Any) -> Any { let shared = relay; shared(value) }\n\
             pure container(value: List[Any]) -> List[Any] { relay(value) }\n\
             let integer: Int = relay(7)\n\
             let text: Str = relay(\"kept\")\n",
        );
        assert!(accepted.diagnostics.is_empty(), "{:?}", accepted.diagnostics);
        let arguments = type_arguments(accepted.call_instantiations.values().cloned());
        for expected in [Type::Any, Type::List(Box::new(Type::Any)), Type::Int, Type::Str] {
            assert!(arguments.contains(&SchemeType::Ground(expected.clone())), "{expected}: {arguments:?}");
        }
    }

    #[test]
    fn checked_dynamic_arguments_do_not_establish_generic_operation_domains() {
        for body in ["[item for item in value]", "{value, value}", "f\"{value}\"", "value()"] {
            let output = checked(&format!("pure consume(value) {{ {body} }}\nproc rejected(value: Any) [] -> Unit {{ let result = consume(value); let _ = result }}\n"));
            let errors = output.diagnostics.iter().filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).collect::<Vec<_>>();
            assert!(!errors.is_empty(), "{body}: {:?}", output.diagnostics);
            assert!(errors.iter().all(|diagnostic| diagnostic.code != Some(DiagnosticCode::CheckLocalInference)), "{body}: {errors:?}");
        }
    }

    #[test]
    fn unresolved_generic_call_reports_its_inference_failure() {
        let output = checked("pure identity(value) { value }\nlet result = identity([])\n");
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|diagnostic| {
                diagnostic.code == Some(DiagnosticCode::CheckLocalInference)
                    && diagnostic.message.starts_with("generic call instantiation failed:")
            })
            .expect("unresolved generic call reports a local inference diagnostic");
        assert_eq!(
            diagnostic.message,
            "generic call instantiation failed: type argument remains unresolved"
        );
    }

    #[test]
    fn a_call_context_does_not_decide_a_return_type_the_function_leaves_open() {
        for source in [
            "proc again(n: Int) [process, error] {\n run true\n again(n)\n}\nagain(1)\n",
            "proc again(n: Int) [process, error] {\n run true\n again(n)\n}\nif 1 != 2 { again(1) }\n",
            "proc again(n: Int) [process, error] {\n run true\n again(n)\n}\nlet result: Result[Int] = again(1)\n",
            "pure again(n: Int) { again(n) }\nlet result: Int = again(1)\n",
            "pure again(kept, n: Int) { again(kept, n) }\nlet result: Int = again(\"a\", 1)\n",
        ] {
            let output = checked(source);
            let errors = output.diagnostics.iter().filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).collect::<Vec<_>>();
            assert!(!errors.is_empty(), "{source}");
            assert!(errors.iter().all(|diagnostic| diagnostic.message == "generic call instantiation failed: type argument remains unresolved"), "{source}: {errors:?}");
        }
        let annotated = checked("proc again(n: Int) [process, error] -> Result[Unit] {\n run true\n again(n)\n}\nagain(1)\n");
        assert!(annotated.diagnostics.is_empty(), "{:?}", annotated.diagnostics);
        let selected = checked("type Counter = pure(n: Int) -> Int\npure again(n: Int) { again(n) }\nlet counter: Counter = again\n");
        assert!(selected.diagnostics.is_empty(), "{:?}", selected.diagnostics);
    }
}

#[cfg(test)]
mod process_argv_inference_tests {
    fn accepts(definition: &str) {
        let source = format!("type Spec = {{cwd: Path, environment: Record}}\n{definition}\nlet plan: Command = make({{cwd: p\".\", environment: {{}}}}, \"true\", [\"true\"])\n");
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = crate::sema::check::Checker::check_arena_with_options(&parsed.arena, &source, crate::sema::check::CheckOptions::for_execution());
        let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).collect::<Vec<_>>();
        assert!(errors.is_empty(), "{source}\n{errors:?}");
    }

    #[test]
    fn typed_process_arguments_preserve_the_required_record_fields() {
        accepts("pure make(spec: Spec, target: Str, argv: List[Str]) -> Command { process.command_argv(target, argv, cwd: spec.cwd, env: spec.environment) }");
    }

    #[test]
    fn inferred_process_arguments_preserve_the_required_record_fields() {
        accepts("pure make(spec, target, argv) { process.command_argv(target, argv, cwd: spec.cwd, env: spec.environment) }");
    }

    #[test]
    fn inferred_process_arguments_reject_nonwords_dynamic_lists_and_storage_widening() {
        for body in [
            "let plan = make(1, [\"word\"])", "let plan = make(true, [\"word\"])", "let plan = make(\"word\", [1])", "let plan = make(\"word\", [true])",
            "let erased: List[Any] = [\"word\"]; let plan = make(\"word\", erased)",
            "let erased: Any = \"word\"; let plan = make(erased, [\"word\"])",
        ] {
            let source = format!("pure make(target, argv) {{ process.command_argv(target, argv) }}\n{body}\n");
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = crate::sema::check::Checker::check_arena_with_options(&parsed.arena, &source, crate::sema::check::CheckOptions::for_execution());
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{source}\n{:?}", checked.diagnostics);
        }
        let source = "pure make(words) { process.command_argv(\"word\", words) }\npure keep(words: List[Str]) -> List[Union[Str, Path]] { let _ = make(words); words }\n";
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = crate::sema::check::Checker::check_arena_with_options(&parsed.arena, source, crate::sema::check::CheckOptions::for_execution());
        assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{:?}", checked.diagnostics);
    }
}

#[cfg(test)]
mod reused_call_instance_tests {
    use crate::sema::check::{CheckOptions, Checker};
    use crate::sema::types::Type;
    use crate::source::{SourceId, Span};
    use crate::syntax::parser::Parser;

    #[test]
    fn repeated_calls_keep_each_site_type_and_diagnostic() {
        let source = "type Opts = {width: Int, label: Str}\n\
            pure measure(opts: Opts, extra: Int) -> Int { opts.width + extra }\n\
            pure label(opts: Opts) { opts.label }\n\
            pure pick(value) { value }\n\
            let options: Opts = {width: 3, label: \"a\"}\n\
            let first = measure(options, 1)\n\
            let second = measure(options, \"x\")\n\
            let third = measure({width: 1, label: \"b\"}, 4)\n\
            let fourth = measure(options, \"y\")\n\
            let named = label(options)\n\
            let again = label({width: 2, label: \"c\"})\n\
            let whole = pick(1)\n\
            let text = pick(\"s\")\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let output = parsed.arena.symbol_owner().with_current(|| {
            Checker::check_arena_with_options(&parsed.arena, source, CheckOptions::default())
        });
        let span_of = |text: &str| {
            let start = source.find(text).unwrap();
            Span::new(SourceId::new(0), start, start + text.len())
        };
        for (call, ty) in [
            ("measure(options, 1)", Type::Int),
            ("measure({width: 1, label: \"b\"}, 4)", Type::Int),
            ("label(options)", Type::Str),
            ("label({width: 2, label: \"c\"})", Type::Str),
            ("pick(1)", Type::Int),
            ("pick(\"s\")", Type::Str),
        ] {
            assert_eq!(output.expr_types.get(&span_of(call)), Some(&ty), "{call}");
        }
        let errors = output.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(errors[0].message, errors[1].message);
        assert_eq!(errors[0].code, errors[1].code);
        for (error, argument) in errors.iter().zip(["\"x\"", "\"y\""]) {
            assert!(error.labels.iter().any(|label| label.span == span_of(argument)), "{error:?}");
        }
    }
}
