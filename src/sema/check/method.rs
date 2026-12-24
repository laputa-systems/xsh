#![allow(clippy::single_call_fn)]

use super::{
    Checker, Diagnostic, Label, MethodReceiver, Span, Type, api_spec, call_arg_span_arena,
    common_module_overload_expected_arena, module_overload_matches_arena,
    module_sig_accepts_arg_name_at_arena, module_sig_accepts_arity, module_sig_accepts_names_arena,
};
use crate::diagnostic::DiagnosticCode;
use crate::sema::check::{ApiArgCheck, MethodSig, ModuleFnSig};
use crate::syntax::arena::{ArenaCallArg, ArenaCallArgKind, ArenaProgram};
use crate::syntax::grouping;
use crate::syntax::node::BinaryOp;

mod host_obligations;
pub(super) use host_obligations::HostObligations;

#[derive(Clone)]
pub(super) enum HostCallSource {
    Expression(crate::syntax::arena::ExprId),
    Callback {
        callee: crate::syntax::arena::ExprId,
        argument: Type,
        argument_span: Span,
    },
}

pub(super) fn method_with_unique_layout<'a>(
    overloads: &'a [MethodSig],
    arguments: Option<&[crate::sema::arguments::ExpandedArgument]>,
) -> Option<&'a MethodSig> {
    if let [method] = overloads { return Some(method); }
    let arguments = arguments?;
    let mut eligible = overloads.iter().filter(|method| {
        let params = crate::sema::builtin_templates::callable_parameters(&method.sig);
        crate::sema::arguments::bind_static_arguments(&params, arguments).is_ok()
    });
    let first = eligible.next()?;
    eligible.next().is_none().then_some(first)
}

pub(super) fn method_argument_contexts(
    arena: &ArenaProgram,
    args: &[ArenaCallArg],
    overloads: &[MethodSig],
    receiver_schema: Option<&crate::sema::constants::SchemaExpectation>,
) -> Vec<super::args::CheckedArgumentContext> {
    let expanded = crate::sema::arguments::expand_named_arguments(arena, args, |_| None);
    args.iter().enumerate().map(|(index, _)| {
        let mut common = None;
        let mut differs = false;
        if let Ok(expanded) = &expanded {
            for method in overloads {
                let params = crate::sema::builtin_templates::callable_parameters(&method.sig);
                let Ok(binding) = crate::sema::arguments::bind_static_arguments(&params, expanded) else { continue; };
                let schemas = crate::sema::builtin_templates::parameter_schema_contexts(&method.sig, method.receiver_ty.as_ref(), receiver_schema);
                let Some(&slot) = binding.argument_slots.get(index) else { continue; };
                let schema = schemas.get(slot).cloned().flatten().unwrap_or_default();
                match &common {
                    Some(previous) if previous != &schema => differs = true,
                    Some(_) => {},
                    None => common = Some(schema),
                }
            }
        }
        super::args::CheckedArgumentContext {
            expected: common_method_overload_expected_arena(args, overloads, index),
            schema: if differs { Default::default() } else { common.unwrap_or_default() },
        }
    }).collect()
}

enum MethodSelection<'a> {
    BeforeArguments(&'a MethodSig),
    AfterArguments { method: &'a MethodSig, values: super::args::CheckedArgumentValues },
    Invalid,
}

impl Checker {
    pub(super) fn reject_host_inference_resolution(
        &mut self,
        error: crate::sema::constraints::ConstraintResolutionError,
        span: Span,
    ) -> Type {
        match error {
            crate::sema::constraints::ConstraintResolutionError::ForeignVariable => {
                panic!("host inference belongs to another checker")
            }
            crate::sema::constraints::ConstraintResolutionError::TypeDepth => {
                self.error(span, "host inference exceeds the type depth limit", DiagnosticCode::CheckLocalInference);
                Type::Invalid
            }
            crate::sema::constraints::ConstraintResolutionError::TypeSize => {
                self.error(span, "host inference exceeds the supported size", DiagnosticCode::CheckTypeSize);
                Type::Invalid
            }
        }
    }

    pub(super) fn check_method_dispatch_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        call_source: HostCallSource,
        base: crate::syntax::arena::ExprId,
        base_ty: Type,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
        expected: Option<&Type>,
    ) -> Type {
        let base_ty = match self.type_constraints.resolve(&base_ty) {
            Ok(receiver) => receiver,
            Err(error) => return self.reject_host_inference_resolution(error, span),
        };
        if matches!(base_ty, Type::Inference(_)) {
            return self.check_inferred_host_method(arena, source, call_source, base, base_ty, None, name, args, span, expected);
        }
        if (name == "contains" && matches!(base_ty, Type::Str | Type::Bytes | Type::List(_)))
            || (name == "has"
                && match &base_ty {
                    Type::Map(_, _) | Type::ErasedRecord => true,
                    Type::Record(fields) => {
                        !fields.contains_key(&crate::sema::check::Name::intern("has"))
                    }
                    Type::Module(exports) => {
                        !exports.contains_key(&crate::sema::check::Name::intern("has"))
                    }
                    _ => false,
                })
        {
            self.membership_migration_spans.insert(span);
            let message = "standard membership method was removed; use `in` or `not in`";
            let operand = |value, slot, follow| {
                let text = source
                    .get(arena.arena.expr_span(value).range())
                    .filter(|text| !text.contains('\n'))?;
                let context = grouping::Context { slot, ..grouping::Context::open(follow) };
                Some(if grouping::needs_parens(&arena.arena, source, value, context) {
                    format!("({text})")
                } else {
                    text.to_string()
                })
            };
            let item = args.first().and_then(|arg| match arg.kind {
                ArenaCallArgKind::Positional(value) => operand(
                    value,
                    grouping::Slot::Left(BinaryOp::In),
                    grouping::Follow::spaced(grouping::FollowToken::WordOperator),
                ),
                _ => None,
            });
            let container = operand(base, grouping::Slot::Right(BinaryOp::In), grouping::Follow::END);
            let note = match (item, container) {
                (Some(item), Some(container)) => {
                    format!("write `{item} in {container}`, or `{item} not in {container}` for the opposite test")
                }
                _ => "write `ITEM in CONTAINER`, or `ITEM not in CONTAINER` for the opposite test".to_string(),
            };
            if matches!(base_ty, Type::Module(_)) {
                self.error(span, message, DiagnosticCode::CheckRemovedMembership);
            } else {
                self.error_with_note(span, message, DiagnosticCode::CheckRemovedMembership, note);
            }
            let key_ty = match &base_ty {
                Type::Map(key, _) => Some(key.as_ref()),
                _ => None,
            };
            for index in 0..args.len() {
                self.check_api_arg_arena(
                    arena,
                    source,
                    args,
                    index,
                    if index == 0 { key_ty } else { None },
                );
            }
            return Type::Bool;
        }
        if let Type::Validated(validated) = &base_ty {
            // The validation's receiver lists what it guarantees and what
            // it survives. Any other method is the base type's and returns
            // what the base returns.
            if let Some(receiver) = validated.validation().method_receiver()
                && api_spec().method_overloads(receiver, name).is_some()
            {
                return self.check_registered_method_arena(
                    arena,
                    source,
                    call_source.clone(),
                    receiver,
                    name,
                    args,
                    span,
                    &base_ty,
                    DiagnosticCode::CheckUnknownMethod,
                    expected,
                    self.schema_expectation_for_expr(arena, base),
                );
            }
            let base_ty = validated.base().clone();
            return self.check_method_dispatch_arena(
                arena, source, call_source, base, base_ty, name, args, span, expected,
            );
        }
        if base_ty == Type::Any {
            self.reject_dynamic_use("a method receiver", None, arena.arena.expr_span(base));
            for arg in args {
                self.check_call_arg_arena(arena, source, &arg.kind, None);
            }
            return Type::Unknown;
        }
        if let Type::Result(_, _) = &base_ty {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Result,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::EnvPathList {
            // `append` and `prepend` take a registered `Path` parameter, so a
            // string literal there is a path like any other expected one.
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::EnvPathList,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Path {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Path,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if matches!(base_ty, Type::Int | Type::UInt) {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Int,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Float {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Float,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if matches!(base_ty, Type::Stream(_)) {
            if name == "collect" {
                self.check_stream_pull_arena(arena, base, &base_ty);
            }
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Stream,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        // The element type of the list becomes the element type of the set.
        if name == "to_set"
            && let Type::List(item) = &base_ty
        {
            self.require_set_element_type(item, span);
        }
        if let Type::List(item) = &base_ty {
            let result = self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::List,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
            if item.as_ref() == &Type::Unknown
                && let HostCallSource::Expression(call) = call_source
                && let crate::syntax::arena::ArenaExprKind::Call { callee, .. } = arena.arena.expr_kind(call)
                && matches!(arena.arena.expr_kind(callee), crate::syntax::arena::ArenaExprKind::Field { base: receiver, .. } if receiver == base)
                && self.api_calls.get(&span).is_some_and(|call| {
                    use xsh_registry::RuntimeOp;
                    match (name, call.sig.op, &result) {
                        ("len", RuntimeOp::ListLen, Type::Int)
                        | ("is_empty", RuntimeOp::ListIsEmpty, Type::Bool) => args.is_empty(),
                        ("join", RuntimeOp::TextJoin, Type::Str) => matches!(args,
                            [] | [ArenaCallArg { kind: ArenaCallArgKind::Positional(_) | ArenaCallArgKind::Named { .. }, .. }]),
                        ("push", RuntimeOp::ListPush, Type::List(_)) => {
                            // A directly constructed [].push(value) already
                            // establishes its own element contract.
                            !matches!(arena.arena.expr_kind(base), crate::syntax::arena::ArenaExprKind::List(_))
                                && matches!(args, [ArenaCallArg { kind: ArenaCallArgKind::Positional(_) | ArenaCallArgKind::Named { .. }, .. }])
                        }
                        ("extend", RuntimeOp::ListExtend, Type::List(_)) => matches!(args,
                            [ArenaCallArg { kind: ArenaCallArgKind::Positional(_) | ArenaCallArgKind::Named { .. }, .. }]),
                        _ => false,
                    }
                })
            {
                if matches!(name, "push" | "extend") {
                    self.note_nested_empty_list_update(arena, base, span);
                } else {
                    self.note_script_empty_list_method(arena, base, span, name == "join");
                }
            }
            return result;
        }
        if matches!(base_ty, Type::Set(_)) {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Set,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if matches!(base_ty, Type::Map(_, _)) {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Map,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if matches!(
            base_ty,
            Type::ErasedRecord | Type::Record(_) | Type::Module(_)
        ) {
            let generic_export = if name == "get" {
                crate::sema::projection::generic_callable_export_for_get(
                    &arena.arena,
                    &self.prepared_constants,
                    &base_ty,
                    args,
                )
            } else {
                None
            };
            let projection = api_spec()
                .method_overloads(MethodReceiver::Record, name)
                .filter(|methods| {
                    methods.iter().any(|method| {
                        method.sig.semantic_rule
                            == crate::modules::signature::SemanticRule::ConstantKeyProjection
                    })
                })
                .and_then(|_| {
                    crate::sema::projection::resolve_get_projection(
                        &arena.arena,
                        &self.prepared_constants,
                        base,
                        &base_ty,
                        args,
                    )
                });
            let result = self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Record,
                name,
                args,
                span,
                &if matches!(base_ty, Type::Module(_)) {
                    Type::ErasedRecord
                } else {
                    base_ty.clone()
                },
                DiagnosticCode::CheckUnknownMethod,
                if projection.is_some() { None } else { expected },
                self.schema_expectation_for_expr(arena, base),
            );
            if generic_export.is_some() {
                return self.reject_generic_callable_module_value(span);
            }
            if let Type::Result(_, error) = &result
                && let Some(projection) = projection
            {
                let refined = Type::Result(Box::new(projection.value_type.clone()), error.clone());
                self.projections.insert(span, projection);
                if let Some(expected) = expected {
                    self.expect_type(expected, &refined, span);
                }
                return refined;
            }
            return result;
        }
        if base_ty == Type::Str {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Str,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Bytes {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Bytes,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Status {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Status,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::ProcessHandle {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::ProcessHandle,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::NetJob {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::NetJob,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        let socket_receiver = match base_ty {
            Type::TcpListener => Some(MethodReceiver::TcpListener),
            Type::TcpConnection => Some(MethodReceiver::TcpConnection),
            Type::UdpSocket => Some(MethodReceiver::UdpSocket),
            Type::HttpStream => Some(MethodReceiver::HttpStream),
            Type::Http2Connection => Some(MethodReceiver::Http2Connection),
            _ => None,
        };
        if let Some(receiver) = socket_receiver {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                receiver,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::SqliteDb {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::SqliteDb,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::FsRoot {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::FsRoot,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::FsFile {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::FsFile,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Digest {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Digest,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::FsTree {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::FsTree,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Regex {
            return self.check_registered_method_arena(
                arena,
                source,
                call_source.clone(),
                MethodReceiver::Regex,
                name,
                args,
                span,
                &base_ty,
                DiagnosticCode::CheckUnknownMethod,
                expected,
                self.schema_expectation_for_expr(arena, base),
            );
        }
        if base_ty == Type::Function(crate::sema::types::CallableKind::Proc) {
            return self.check_proc_call_method_arena(arena, source, name, args, span);
        }
        if base_ty == Type::Function(crate::sema::types::CallableKind::Pure) {
            return self.check_pure_call_method_arena(arena, source, name, args, span);
        }
        if base_ty == Type::Unknown {
            self.record_unresolved_error_result_receiver(arena, &call_source, base, span, name);
        }
        if matches!(
            base_ty,
            Type::Unknown | Type::Invalid | Type::Inference(_) | Type::BuiltinParameter(_)
        ) {
            return Type::Unknown;
        }
        for arg in args {
            self.check_call_arg_arena(arena, source, &arg.kind, None);
        }
        if matches!(base_ty, Type::Union(_)) && self.reject_unnarrowed_union(&base_ty, &format!("calling `{name}`"), span) {
            return Type::Unknown;
        }
        let diagnostic = if let Type::Optional(inner) = &base_ty {
            Diagnostic::error(format!(
                "method `{name}` needs a present value, found {base_ty}"
            ))
            .with_code(DiagnosticCode::CheckOptionalMethod)
            .with_label(Label::primary(
                span,
                format!("use `?.{name}(...)` or test for null before calling a {inner} method"),
            ))
        } else if base_ty == Type::DynamicModule {
            // A loaded module exposes nothing until `.require(Contract)`
            // validates it; `.require` is its own expression, so any method
            // reaching dispatch here has no callable to lower.
            Diagnostic::error(format!("unknown method `{name}` on a loaded module"))
                .with_code(DiagnosticCode::CheckUnknownMethod)
                .with_label(Label::primary(
                    span,
                    "validate the module with `.require(Contract)` before calling its exports",
                ))
        } else {
            Diagnostic::error(format!("unknown method `{name}` on {base_ty}"))
                .with_code(DiagnosticCode::CheckUnknownMethod)
                .with_label(Label::primary(span, format!("{base_ty} has no methods")))
        };
        self.diagnostics.push(diagnostic);
        Type::Unknown
    }

    fn check_proc_call_method_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
    ) -> Type {
        if name != "call" {
            self.error(span, "unknown method", DiagnosticCode::CheckUnknownMethod);
            return Type::Unknown;
        }
        if self.boundary.in_pure {
            self.error(
                span,
                "effectful method is not allowed in pure functions",
                DiagnosticCode::CheckPureEffect,
            );
        }
        self.check_opaque_callable_effects("Proc.call", span);
        self.check_opaque_call_arguments(arena, source, args);
        Type::Result(Box::new(Type::Any), Box::new(Type::Error))
    }

    fn check_pure_call_method_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
    ) -> Type {
        if name != "call" {
            self.error(span, "unknown method", DiagnosticCode::CheckUnknownMethod);
            return Type::Unknown;
        }
        self.check_opaque_callable_effects("Pure.call", span);
        self.check_opaque_call_arguments(arena, source, args);
        Type::Any
    }

    fn check_opaque_call_arguments(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        args: &[ArenaCallArg],
    ) {
        for arg in args {
            if let ArenaCallArgKind::Named { span, .. } = arg.kind {
                self.error(
                    arena.arena.span(span),
                    "named arguments require a statically checked callable signature",
                    DiagnosticCode::CheckNamedArg,
                );
            }
            self.check_call_arg_arena(arena, source, &arg.kind, None);
        }
    }

    pub(super) fn check_registered_method_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        call_source: HostCallSource,
        receiver: MethodReceiver,
        name: &str,
        args: &[ArenaCallArg],
        span: Span,
        receiver_ty: &Type,
        unknown_code: DiagnosticCode,
        expected: Option<&Type>,
        receiver_schema: Option<crate::sema::constants::SchemaExpectation>,
    ) -> Type {
        let Some(overloads) = api_spec().method_overloads(receiver, name) else {
            let nested = match (receiver_ty, &call_source) {
                (Type::Result(..), HostCallSource::Expression(call)) => match arena.arena.expr_kind(*call) {
                    crate::syntax::arena::ArenaExprKind::Call { callee, .. } => match arena.arena.expr_kind(callee) {
                        crate::syntax::arena::ArenaExprKind::Field { base, .. } => self.nested_result_tail_read(arena, base),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            self.report_unknown_method(receiver, receiver_ty, name, span, unknown_code, nested.as_ref());
            return Type::Unknown;
        };
        let family = overloads.first().and_then(|method| api_spec().method_family_id(receiver, name, method));
        let retained_overloads = family.is_some_and(|family| overloads.iter().all(|method| api_spec().method_family_id(receiver, name, method) == Some(family)))
            || overloads.iter().all(|method| method.sig.arg_check == ApiArgCheck::Standard)
                && api_spec().named_method_id(name).is_some_and(|named| api_spec().method_requirement_result(crate::sema::schemes::MethodRequirementKind::Named(named)).is_some());
        if self.stream_origin_owner.is_some()
            && overloads.len() > 1
            && retained_overloads
            && let HostCallSource::Expression(call) = call_source.clone()
            && let crate::syntax::arena::ArenaExprKind::Call { callee, .. } = arena.arena.expr_kind(call)
            && let crate::syntax::arena::ArenaExprKind::Field { base, .. }
                | crate::syntax::arena::ArenaExprKind::NullSafeField { base, .. } = arena.arena.expr_kind(callee)
        {
            return self.check_inferred_host_method(arena, source, call_source, base, receiver_ty.clone(), Some(receiver), name, args, span, expected);
        }
        let selection = self.choose_method_sig_arena(arena, source, name, args, overloads, span);
        let (method, checked_values) = match selection {
            MethodSelection::BeforeArguments(method) => (method, None),
            MethodSelection::AfterArguments { method, values } => (method, Some(values)),
            MethodSelection::Invalid => return Type::Invalid,
        };
        let mut instance = match crate::sema::builtin_templates::BuiltinInstantiation::new(
            &method.sig,
            method.receiver_ty.as_ref(),
            Some(receiver_ty),
            &mut self.type_constraints,
            span,
        ) {
            Ok(instance) => instance,
            Err(conflict) => {
                self.error(
                    span,
                    &format!(
                        "method `{name}` requires {}; found {}",
                        conflict.expected, conflict.actual
                    ),
                    DiagnosticCode::CheckTypeMismatch,
                );
                if checked_values.is_none() {
                    for arg in args {
                        self.check_call_arg_arena(arena, source, &arg.kind, None);
                    }
                }
                return Type::Invalid;
            }
        };
        if let Some(expected) = expected
            && let Err(conflict) =
                instance.constrain_result(expected, &mut self.type_constraints, span)
            && (expected.is_result() || !method.sig.return_ty.is_result())
        {
            self.expect_type(&conflict.expected, &conflict.actual, span);
        }
        let context = self.host_method_context();
        let schemas = crate::sema::builtin_templates::parameter_schema_contexts(
            &method.sig,
            method.receiver_ty.as_ref(),
            receiver_schema.as_ref(),
        );
        if matches!(method.sig.arg_check, ApiArgCheck::Standard | ApiArgCheck::ResultContext) {
            let arguments = if let Some(mut values) = checked_values {
                self.retain_original_method_arguments(arena, &call_source, &mut values);
                let params = crate::sema::builtin_templates::callable_parameters(&instance.signature);
                match crate::sema::arguments::bind_static_arguments(&params, &values.arguments) {
                    Ok(binding) => super::args::SelectedMethodArguments::Values { values, binding, schemas },
                    Err(error) => {
                        let required = params.iter().filter(|parameter| !parameter.defaulted).count();
                        let code = if values.arguments.len() < required || values.arguments.len() > params.len() { DiagnosticCode::CheckArity } else { DiagnosticCode::CheckNamedArg };
                        self.error(error.span, &error.message, code);
                        super::args::SelectedMethodArguments::Invalid
                    }
                }
            } else {
                match self.check_retained_signature_arguments_arena(arena, source, args, &instance.signature, span, &schemas, None, Some(receiver_ty.unvalidated())) {
                    Some(mut bound) => {
                        self.retain_original_method_arguments(arena, &call_source, &mut bound.values);
                        super::args::SelectedMethodArguments::Bound(bound)
                    }
                    None => super::args::SelectedMethodArguments::Invalid,
                }
            };
            let bound = match &arguments {
                super::args::SelectedMethodArguments::Bound(bound) => Some((&bound.values, &bound.binding)),
                super::args::SelectedMethodArguments::Values { values, binding, .. } => Some((values, binding)),
                super::args::SelectedMethodArguments::Invalid => None,
            };
            if let Some((values, binding)) = bound {
                self.check_host_stream_arguments(arena, args, None, &instance.signature);
                self.check_host_callable_arguments(arena, args, None, &instance.signature, name);
                for (argument, &slot) in values.arguments.iter().zip(&binding.argument_slots) {
                    if instance.signature.params.get(slot).is_some_and(|parameter| matches!(crate::sema::builtin_templates::registered_argument_check(Some(receiver_ty.unvalidated()), slot, &parameter.ty), Some(crate::sema::schemes::RegisteredArgumentCheck::UIntMapKey))) {
                        self.record_map_key_validation(receiver_ty, &argument.ty, super::args::key_validation_span(arena, argument));
                    }
                }
            }
            return self.finalize_selected_host_method(arena, receiver, name, method, instance.signature, arguments, &context, span);
        }
        self.finalize_host_method_effects(&context, &method.sig, name, span);
        let mut concrete = method.clone();
        concrete.sig = instance.signature.clone();
        self.check_method_args_arena(arena, source, args, &concrete, span, &schemas);
        instance.resolve(&self.type_constraints);
        if let Some(key) = instance.invalid_map_key() {
            self.error(
                span,
                &format!("unsupported Map key type {key}"),
                DiagnosticCode::CheckMapKey,
            );
            return Type::Invalid;
        }
        if receiver != MethodReceiver::PathConstructor {
            self.publish_api_call(
                arena,
                args,
                span,
                Some(receiver),
                &method.sig,
                &instance.signature,
            );
            if matches!(name, "collect" | "to_list" | "to_set")
                && self.api_calls.contains_key(&span)
            {
                self.cardinality_preserving_collection_calls.insert(span);
            }
        }
        instance.signature.return_ty
    }

    pub(super) fn finalize_selected_host_method(
        &mut self,
        arena: &ArenaProgram,
        receiver: MethodReceiver,
        name: &str,
        method: &'static MethodSig,
        mut signature: ModuleFnSig,
        arguments: super::args::SelectedMethodArguments,
        context: &super::infer_effects::HostMethodContext,
        span: Span,
    ) -> Type {
        assert!(matches!(method.sig.arg_check, ApiArgCheck::Standard | ApiArgCheck::PathLikeSingle | ApiArgCheck::ResultContext));
        let diagnostics_before = self.diagnostics.len();
        let deferred_before = self.deferred_effect_checks.len();
        self.finalize_host_method_effects(context, &method.sig, name, span);
        let mut instance = crate::sema::builtin_templates::BuiltinInstantiation { signature };
        instance.resolve(&self.type_constraints);
        let binding = match arguments {
            super::args::SelectedMethodArguments::Invalid => {
                self.finish_host_method_diagnostics(context, diagnostics_before, deferred_before);
                return Type::Invalid;
            }
            super::args::SelectedMethodArguments::Bound(bound) => bound.binding,
            super::args::SelectedMethodArguments::Values { values, binding, schemas } => match method.sig.arg_check {
                ApiArgCheck::Standard | ApiArgCheck::ResultContext => {
                    match self.complete_checked_method_arguments(arena, span, values, binding, &instance.signature, &schemas) {
                        Ok(bound) => bound.binding,
                        Err(_) => {
                            self.error(span, "method argument schema was not established by its checked source", DiagnosticCode::CheckLocalInference);
                            self.finish_host_method_diagnostics(context, diagnostics_before, deferred_before);
                            return Type::Invalid;
                        }
                    }
                }
                ApiArgCheck::PathLikeSingle => {
                    let [argument] = values.arguments.as_slice() else { panic!("a selected Path-like method retains its single argument") };
                    let actual = self.type_constraints.resolve(&argument.ty).expect("a selected Path-like argument remains in its owning constraints");
                    self.check_checked_path_like_argument(&actual, argument.span);
                    binding
                }
                _ => unreachable!("a host continuation retains its specialized argument checker"),
            },
        };
        if let Some(key) = instance.invalid_map_key() {
            self.error(span, &format!("unsupported Map key type {key}"), DiagnosticCode::CheckMapKey);
            self.finish_host_method_diagnostics(context, diagnostics_before, deferred_before);
            return Type::Invalid;
        }
        instance.resolve(&self.type_constraints);
        signature = instance.signature;
        if receiver != MethodReceiver::PathConstructor {
            self.publish_bound_api_call(span, Some(receiver), &method.sig, &signature, binding);
        }
        if matches!(name, "collect" | "to_list" | "to_set") {
            self.cardinality_preserving_collection_calls.insert(span);
        }
        self.finish_host_method_diagnostics(context, diagnostics_before, deferred_before);
        signature.return_ty
    }

    pub(super) fn publish_bound_api_call(
        &mut self,
        span: Span,
        receiver: Option<MethodReceiver>,
        sig: &'static ModuleFnSig,
        concrete: &ModuleFnSig,
        binding: crate::sema::arguments::StaticArgumentBinding,
    ) {
        let params = crate::sema::builtin_templates::callable_parameters(concrete).into_iter().map(|parameter| parameter.ty).collect();
        self.api_calls.insert(span, super::CheckedApiCall { receiver, sig, params, argument_slots: binding.argument_slots });
    }

    pub(super) fn check_host_callable_arguments(
        &mut self,
        arena: &ArenaProgram,
        args: &[ArenaCallArg],
        checked_argument: Option<&super::args::CheckedCallArgument<'_>>,
        sig: &ModuleFnSig,
        api: &str,
    ) {
        let params = crate::sema::builtin_templates::callable_parameters(sig);
        if let Some(argument) = checked_argument {
            if let Some(parameter) = params.first()
                && let Some((name, quantifiers, rendered)) = self.uninstantiated_generic_callable_type(argument.ty)
            {
                let message = format!(
                    "`{api}` takes `{}` as {}, which gives no instance for type parameter {} of generic `{name}` ({rendered}); pass a function with concrete parameter types",
                    parameter.name, parameter.ty, quantifiers.join(", "),
                );
                self.error(argument.span, &message, DiagnosticCode::CheckCallableMismatch);
            }
            return;
        }
        let Ok(expanded) = crate::sema::arguments::expand_named_arguments(arena, args, |_| None) else {
            return;
        };
        let Ok(binding) = crate::sema::arguments::bind_static_arguments(&params, &expanded) else {
            return;
        };
        for (argument, slot) in expanded.iter().zip(binding.argument_slots) {
            let crate::sema::arguments::ArgumentValueSource::Expression(expression) = argument.value else { continue };
            let Some(parameter) = params.get(slot) else { continue };
            let Some((name, quantifiers, rendered)) = self.uninstantiated_generic_callable(arena, expression) else { continue };
            let message = format!(
                "`{api}` takes `{}` as {}, which gives no instance for type parameter {} of generic `{name}` ({rendered}); pass a function with concrete parameter types",
                parameter.name, parameter.ty, quantifiers.join(", "),
            );
            self.error(argument.span, &message, DiagnosticCode::CheckCallableMismatch);
        }
    }

    pub(super) fn uninstantiated_generic_callable(&self, arena: &ArenaProgram, expression: crate::syntax::arena::ExprId) -> Option<(String, Vec<String>, String)> {
        let callables = self.scheme_callables.lock().expect("checked scheme callable table is poisoned");
        if let Some(target) = self.resolve_callable_alias_target(arena, expression)
            && let Some((quantifiers, rendered)) = super::callable_contract::generic_scheme_parameters(target.signature.scheme(), &callables)
        {
            let name = target.signature.definition_target().map_or(target.name, |definition| definition.name);
            return Some((name.to_string(), quantifiers, rendered));
        }
        let checked = self.expr_types.get(&arena.arena.expr_span(expression))?;
        drop(callables);
        self.uninstantiated_generic_callable_type(checked)
    }

    fn uninstantiated_generic_callable_type(&self, checked: &Type) -> Option<(String, Vec<String>, String)> {
        let Type::SchemeCallable(id) = self.type_constraints.resolve(checked).ok()?.into_unvalidated() else { return None };
        let callables = self.scheme_callables.lock().expect("checked scheme callable table is poisoned");
        let relationship = callables.relationship(id).ok()?;
        let (quantifiers, rendered) = super::callable_contract::generic_scheme_parameters(relationship.canonical().scheme(), &callables)?;
        let names = relationship.targets().iter().map(|target| target.target().name.to_string()).collect::<Vec<_>>();
        Some((names.join("` or `"), quantifiers, rendered))
    }

    pub(super) fn check_host_stream_arguments(
        &mut self,
        arena: &ArenaProgram,
        args: &[ArenaCallArg],
        checked_argument: Option<&super::args::CheckedCallArgument<'_>>,
        sig: &ModuleFnSig,
    ) {
        fn admits_stream(ty: &Type) -> bool {
            match ty.unvalidated() {
                Type::Stream(_) => true,
                Type::Union(members) => members.iter().any(admits_stream),
                _ => false,
            }
        }
        if matches!(sig.return_ty.unvalidated(), Type::Result(_, error) if matches!(error.unvalidated(), Type::Error)) {
            return;
        }
        let params = crate::sema::builtin_templates::callable_parameters(sig);
        if !params.iter().any(|parameter| admits_stream(&parameter.ty)) {
            return;
        }
        if let Some(argument) = checked_argument {
            if params.first().is_some_and(|parameter| admits_stream(&parameter.ty))
                && matches!(argument.ty.unvalidated(), Type::Stream(_))
            {
                self.check_stream_pull_failure(argument.span);
            }
            return;
        }
        let Ok(expanded) = crate::sema::arguments::expand_named_arguments(arena, args, |expression| {
            self.expr_types.get_expr(arena, expression).cloned()
        }) else {
            return;
        };
        let Ok(binding) = crate::sema::arguments::bind_static_arguments(&params, &expanded) else {
            return;
        };
        for (argument, &slot) in expanded.iter().zip(&binding.argument_slots) {
            if !admits_stream(&params[slot].ty) {
                continue;
            }
            match argument.value {
                crate::sema::arguments::ArgumentValueSource::Expression(expression) => {
                    self.check_stream_pull_arena(arena, expression, &argument.ty);
                }
                _ if matches!(argument.ty.unvalidated(), Type::Stream(_)) => {
                    self.check_stream_pull_failure(argument.span);
                }
                _ => {}
            }
        }
    }

    pub(super) fn publish_api_call(
        &mut self,
        arena: &ArenaProgram,
        args: &[ArenaCallArg],
        span: Span,
        receiver: Option<MethodReceiver>,
        sig: &'static ModuleFnSig,
        concrete: &ModuleFnSig,
    ) {
        let Ok(expanded) = crate::sema::arguments::expand_named_arguments(arena, args, |_| None)
        else {
            return;
        };
        let params = crate::sema::builtin_templates::callable_parameters(concrete);
        let Ok(binding) = crate::sema::arguments::bind_static_arguments(&params, &expanded) else {
            return;
        };
        self.publish_bound_api_call(span, receiver, sig, concrete, binding);
    }

    pub(super) fn publish_api_call_with_checked_argument(
        &mut self,
        span: Span,
        receiver: Option<MethodReceiver>,
        sig: &'static ModuleFnSig,
        concrete: &ModuleFnSig,
        argument: super::args::CheckedCallArgument<'_>,
    ) {
        let expanded = [crate::sema::arguments::ExpandedArgument {
            entry_index: 0,
            name: None,
            value: crate::sema::arguments::ArgumentValueSource::CheckedType,
            ty: argument.ty.clone(),
            span: argument.span,
        }];
        let params = crate::sema::builtin_templates::callable_parameters(concrete);
        let Ok(binding) = crate::sema::arguments::bind_static_arguments(&params, &expanded) else {
            return;
        };
        let params = params.into_iter().map(|param| param.ty).collect();
        self.api_calls.insert(
            span,
            super::CheckedApiCall {
                receiver,
                sig,
                params,
                argument_slots: binding.argument_slots,
            },
        );
    }

    fn report_unknown_method(
        &mut self,
        receiver: MethodReceiver,
        receiver_ty: &Type,
        name: &str,
        span: Span,
        code: DiagnosticCode,
        nested: Option<&super::types::NestedResultTail>,
    ) {
        let mut diagnostic = Diagnostic::error(format!("unknown method `{name}` on {receiver_ty}"))
            .with_code(code)
            .with_label(Label::primary(
                span,
                format!("`{name}` is not defined for {receiver_ty}"),
            ));
        let mut candidates = api_spec()
            .method_names(receiver)
            .filter(|candidate| method_name_is_nearby(name, candidate))
            .collect::<Vec<_>>();
        if receiver == MethodReceiver::Str && matches!(name, "len" | "length") {
            candidates = vec!["byte_len", "count_chars"];
        }
        if receiver == MethodReceiver::List && matches!(name, "append" | "add") {
            diagnostic = diagnostic.with_note("lists are values: append to a `var` with `items += [value]`, or build a new list with `.push(value)`");
            candidates.clear();
        }
        if receiver == MethodReceiver::Str {
            let note = match name {
                "slice" | "substring" | "substr" | "char_at" => {
                    Some("`text[start..end]` slices by character")
                }
                "chars" => Some("`for character in text` visits each character"),
                "index_of" | "index" => Some(
                    "`text.find(needle)` returns the byte offset as `Int?`; cut at byte offsets with `text.byte_slice(offset, length)`",
                ),
                _ => None,
            };
            if let Some(note) = note {
                diagnostic = diagnostic.with_note(note);
                candidates.clear();
            }
        }
        // A method that only a validated form of the receiver has: say how
        // the value gets that type.
        for validation in crate::sema::validated::Validation::ALL {
            if let Some(validated_receiver) = validation.method_receiver()
                && api_spec()
                    .method_overloads(validated_receiver, name)
                    .is_some()
                && let Ok(validated) =
                    crate::sema::validated::ValidatedType::new(validation, receiver_ty.clone())
            {
                let validated = Type::Validated(Box::new(validated));
                diagnostic = diagnostic.with_note(format!(
                    "`{name}()` is a method of {validated}: {}",
                    validation.conversion_note(&validated)
                ));
                candidates.clear();
            }
        }
        if let Some(nested) = nested {
            diagnostic = nested.attach(diagnostic);
        }
        if !candidates.is_empty() {
            diagnostic = diagnostic.with_note(format!(
                "available methods include: {}",
                candidates
                    .into_iter()
                    .map(|candidate| format!("`{candidate}()`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        self.diagnostics.push(diagnostic);
    }

    fn choose_method_sig_arena<'a>(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        _name: &str,
        args: &[ArenaCallArg],
        overloads: &'a [MethodSig],
        span: Span,
    ) -> MethodSelection<'a> {
        let expanded = crate::sema::arguments::expand_named_arguments(arena, args, |_| None);
        if let Some(method) = method_with_unique_layout(overloads, expanded.as_deref().ok()) {
            return MethodSelection::BeforeArguments(method);
        }

        let contexts = method_argument_contexts(arena, args, overloads, None);
        let Some(values) = self.check_argument_values_arena(arena, source, args, contexts) else {
            return MethodSelection::Invalid;
        };
        let actuals = values.arguments.iter().map(|argument| argument.ty.clone()).collect::<Vec<_>>();
        let matches = overloads
            .iter()
            .filter(|method| module_overload_matches_arena(args, &actuals, &method.sig))
            .collect::<Vec<_>>();
        if let Some(method) = matches.first() {
            if matches.len() > 1 && actuals.iter().all(|ty| !matches!(ty, Type::Unknown)) {
                self.error(
                    span,
                    "ambiguous standard API overload",
                    DiagnosticCode::CheckAmbiguousOverload,
                );
            }
            return MethodSelection::AfterArguments { method, values };
        }

        let arity_matches = overloads
            .iter()
            .filter(|method| module_sig_accepts_arity(args.len(), &method.sig))
            .collect::<Vec<_>>();
        if arity_matches.is_empty() {
            self.error(
                span,
                "incorrect standard API arity",
                DiagnosticCode::CheckArity,
            );
            return MethodSelection::AfterArguments { method: &overloads[0], values };
        }
        if arity_matches
            .iter()
            .all(|method| !module_sig_accepts_names_arena(args, &method.sig))
        {
            if let Some((_, arg)) = args.iter().enumerate().find(|(index, arg)| {
                arity_matches.iter().all(|method| {
                    !module_sig_accepts_arg_name_at_arena(&arg.kind, *index, &method.sig)
                })
            }) {
                self.error(
                    call_arg_span_arena(arena, &arg.kind),
                    "unexpected named parameter",
                    DiagnosticCode::CheckNamedArg,
                );
            } else {
                self.error(
                    span,
                    "unexpected named parameter",
                    DiagnosticCode::CheckNamedArg,
                );
            }
            return MethodSelection::AfterArguments { method: arity_matches[0], values };
        }

        let mut dynamic_boundary = false;
        for (index, (arg, actual)) in args.iter().zip(&actuals).enumerate() {
            if let Some(expected) = common_method_overload_expected_arena(args, overloads, index)
                && actual.any_flows_to_concrete(&expected)
            {
                self.expect_type(&expected, actual, call_arg_span_arena(arena, &arg.kind));
                dynamic_boundary = true;
            }
        }
        if dynamic_boundary {
            return MethodSelection::AfterArguments { method: arity_matches[0], values };
        }

        self.error(
            span,
            "no standard API overload matches argument types",
            DiagnosticCode::CheckTypeMismatch,
        );
        MethodSelection::AfterArguments { method: arity_matches[0], values }
    }

    fn check_method_args_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        args: &[ArenaCallArg],
        method: &MethodSig,
        span: Span,
        schemas: &[Option<crate::sema::constants::SchemaExpectation>],
    ) {
        match method.sig.arg_check {
            ApiArgCheck::Standard | ApiArgCheck::JsonCompatible | ApiArgCheck::ResultContext | ApiArgCheck::HashVerifyFile => {
                self.check_module_sig_args_with_schema_arena(arena, source, args, &method.sig, span, schemas);
            }
            ApiArgCheck::PathLikeSingle => {
                if args.len() != 1 {
                    self.error(span, "incorrect function arity", DiagnosticCode::CheckArity);
                }
                if let Some(arg) = args.first() {
                    self.check_path_like_arg_arena(arena, source, Some(&arg.kind), span);
                }
            }

        }
    }

}

/// The candidate closest to a misspelled name, if any is near enough to be
/// a plausible typo; ties keep the alphabetically first spelling. Names
/// shorter than three characters are near almost everything, so they get no
/// suggestion.
pub(crate) fn nearest_name<S: AsRef<str>>(
    unknown: &str,
    candidates: impl Iterator<Item = S>,
) -> Option<String> {
    if unknown.chars().count() < 3 {
        return None;
    }
    candidates
        .map(|candidate| candidate.as_ref().to_string())
        .filter(|candidate| candidate != unknown && method_name_is_nearby(unknown, candidate))
        .min_by_key(|candidate| (edit_distance(unknown, candidate), candidate.clone()))
}

fn method_name_is_nearby(unknown: &str, candidate: &str) -> bool {
    let distance = edit_distance(unknown, candidate);
    distance <= unknown.chars().count().max(candidate.chars().count()) / 3 + 1
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right = right.chars().collect::<Vec<_>>();
    let mut previous = (0..=right.len()).collect::<Vec<_>>();
    for (left_index, left_char) in left.chars().enumerate() {
        let mut current = vec![left_index + 1];
        for (right_index, right_char) in right.iter().enumerate() {
            let cost = usize::from(left_char != *right_char);
            current.push(
                (current[right_index] + 1)
                    .min(previous[right_index + 1] + 1)
                    .min(previous[right_index] + cost),
            );
        }
        previous = current;
    }
    previous[right.len()]
}

fn common_method_overload_expected_arena(
    args: &[ArenaCallArg],
    overloads: &[MethodSig],
    index: usize,
) -> Option<Type> {
    args.get(index)?;
    let mut expected = None;
    for method in overloads {
        let Some(candidate) =
            common_module_overload_expected_arena(args, std::slice::from_ref(&method.sig), index)
        else {
            continue;
        };
        if candidate.contains_builtin_parameter() {
            return None;
        }
        match &expected {
            Some(current) if current != &candidate => return None,
            Some(_) => {}
            None => expected = Some(candidate),
        }
    }
    expected
}
