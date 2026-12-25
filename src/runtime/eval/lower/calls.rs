use crate::sema::types::Composite;
use super::{
    Arc, ArenaCallArgKind, ArenaExprKind, BuildExprId, BuildExprRow, CallArgument, CallableParamType, CheckedCallParameters,
    CompactLowerConstructProbe, ExprId, FxHashMap, FxHashSet, LoweredCallArg, LoweredFunctionKey,
    CheckedFunctionTarget, LoweredHashVerifyFileArgs, LoweredProcessCommandArgv, LoweredRecordEntry,
    LoweredStrPredicate,
    LoweredTypeCheck, LoweredValueCheck,
    ModuleExportType, Name, QualifiedName, RuntimeOp, SlotScope, Span, StdlibLowerLinkage, Type,
    api_spec, call_positional_arguments, is_env_module_expr,
    lower_fs_files_args, lower_fs_list_args, lower_hash_verify_file_args, lower_path_remove_args,
    lower_path_mkdir_args, lower_path_write_args, lower_process_command_argv_args, lowered_method_name,
    lowered_module_call_args, lowered_str_byte_op, script_argument_slots,
};

pub(super) struct CheckedRecordConstruction<T = Type> {
    pub(super) schema: T,
    pub(super) defaults: std::collections::BTreeMap<Name, crate::sema::constants::LiteralConstant>,
    pub(super) positional_fields: Vec<Name>,
    pub(super) name: Arc<str>,
}

impl<'p> CompactLowerConstructProbe<'p, '_> {
    fn lowered_method_at(&self, call: ExprId, name: Name) -> bool {
        lowered_method_name(&name.as_str())
            || self.bodies.api_calls.get(&call).is_some_and(|checked| {
                checked.receiver == Some(crate::modules::MethodReceiver::ProcessHandle)
                    && matches!(checked.sig.op,
                        RuntimeOp::ProcessHandleReadStdout | RuntimeOp::ProcessHandleReadStdoutLine
                            | RuntimeOp::ProcessHandleReadStderr
                            | RuntimeOp::ProcessHandleWriteStdin | RuntimeOp::ProcessHandleCloseStdin)
            })
    }

    pub(super) fn canonical_alias_signature(&self, mut signature: crate::sema::types::CallableType, kind: crate::sema::types::CallableKind) -> Type {
        signature.effects = crate::sema::types::CallableEffects::from_contract(signature.effects.contract().clone().for_invocation(kind));
        self.canonicalize_checked_type(Type::Callable(Composite::new(crate::sema::types::TypedCallable { kind, sig: signature })))
    }

    pub(super) fn lower_scheme_stage_value_call(
        &mut self, callee: ExprId, argument: CallArgument<super::SchemeType>, slots: &mut SlotScope,
        current_function: Name, facts: &super::SchemeBodyFacts, visited: &mut FxHashSet<ExprId>, lowered_types: &mut std::collections::BTreeMap<BuildExprId, super::SchemeType>,
    ) -> Option<BuildExprId> {
        let span = self.program.arena.expr_span(callee);
        let relationship = self.bodies.scheme_callable_calls.get(&crate::sema::schemes::InstantiationSite::call(callee)).copied();
        let alias = self.declarations.static_callable_aliases.get(&span).cloned();
        let alias_signature = alias.as_ref().map(|alias| {
            let mut sig = alias.signature.clone();
            sig.effects = crate::sema::types::CallableEffects::from_contract(sig.effects.contract().clone().for_invocation(alias.kind));
            Type::Callable(Composite::new(crate::sema::types::TypedCallable { kind: alias.kind, sig }))
        });
        let source = match self.program.arena.expr_kind(callee) {
            ArenaExprKind::Field { base, .. } if alias.as_ref().is_some_and(|alias| alias.method_call) => base,
            _ => callee,
        };
        let signature = alias_signature.or_else(|| {
            let ArenaExprKind::Field { base, name } = self.program.arena.expr_kind(source) else { return None; };
            let binding = self.expression_binding(base)?;
            let declaration = self.bodies.resolved_bindings.declarations.get(&binding)?;
            if !declaration.global || !matches!(declaration.kind, super::BindingKind::Module(_)) { return None; }
            let Some(Type::Module(module)) = slots.types.get(&binding)?.closed_ground_type() else { return None; };
            module.exact.then(|| module.get(&name)?.static_callable_value_type())?
        });
        let source_type = self.expression_binding(source).and_then(|binding| slots.types.get(&binding)).cloned()
            .or_else(|| relationship.map(|relationship| super::SchemeType::Ground(Type::SchemeCallable(relationship))))
            .or_else(|| signature.clone().map(super::SchemeType::Ground))?;
        let namespace = matches!(self.program.arena.expr_kind(source), ArenaExprKind::Field { base, .. }
            if self.expression_binding(base).and_then(|binding| self.bodies.resolved_bindings.declarations.get(&binding)).is_some_and(|declaration| matches!(declaration.kind, super::BindingKind::Module(_))));
        let value = if namespace {
            let value = self.lower_scheme_static_callable_projection(source, slots, facts, visited, lowered_types)?;
            if lowered_types.get(&value).and_then(super::SchemeType::closed_ground_type) != source_type.closed_ground_type() { return None; }
            value
        } else {
            let value = self.lower_expr_untyped(source, slots, Some(current_function), None)?;
            lowered_types.insert(value, source_type);
            value
        };
        let arguments = if let Some(relationship) = relationship {
            let contract = self.declarations.scheme_callables.relationship(relationship).ok()?;
            let parameters = contract.canonical().scheme().params();
            let arguments = self.lower_function_call_argument_elaborations(callee, vec![argument], parameters, slots, Some(current_function), None, super::SchemeType::closed_ground_type)?;
            self.lower_function_call_args(&arguments, Some(CheckedCallParameters::Scheme(parameters)), self.call_argument_slots(callee), None, slots, Some(current_function), None)?
        } else {
            let Type::Callable(callable) = signature.as_ref()? else { return None; };
            self.lower_function_call_args(&[argument], Some(CheckedCallParameters::Ground(&callable.sig.params)), self.call_argument_slots(callee), None, slots, Some(current_function), None)?
        };
        self.record_scheme_call_argument_checks(&arguments, lowered_types);
        let call = if let Some(relationship) = relationship {
            let call = push_build_row!(self, expr, BuildExprRow::DynamicCall { callee: value, args: arguments, span });
            let instantiation = self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(callee))?.clone();
            let mut scratch = self.scratch.borrow_mut();
            if !scratch.record_call_instantiation(call, instantiation) || scratch.scheme_callable_calls.insert(call.index(), relationship).is_some() { return None; }
            call
        } else {
            let signature = signature?;
            let Type::Callable(callable) = &signature else { return None; };
            let kind = callable.kind;
            let signature = self.canonicalize_checked_type(signature);
            push_build_row!(self, expr, BuildExprRow::TypedCall { callee: value, kind, signature, args: arguments, span })
        };
        Some(call)
    }

    pub(super) fn checked_record_construction(&self, id: ExprId) -> Option<CheckedRecordConstruction> {
        let instance = self.bodies.resolved_type_expressions.instantiations.get(&id)?;
        let definition = instance.instance.definition;
        let schema = self.declarations.record_constructors.instantiate_checked(
            &self.program.arena, definition, &instance.instance.arguments,
        ).ok()?;
        if self.bodies.expr_types.get(&id) != Some(&schema) || !matches!(schema.unvalidated(), Type::Record(_)) { return None; }
        self.record_construction_parts(id, definition, schema)
    }

    pub(super) fn checked_scheme_record_construction(&self, id: ExprId, facts: &crate::sema::schemes::SchemeBodyFacts) -> Option<CheckedRecordConstruction<crate::sema::schemes::SchemeType>> {
        let constructor = facts.constructor_instances().get(&id)?;
        if facts.expression_types().get(&id) != Some(&constructor.ty) { return None; }
        if self.program.arena.names(self.program.arena.type_def(constructor.instance.definition).type_parameters).count() != constructor.instance.arguments.len() { return None; }
        self.record_construction_parts(id, constructor.instance.definition, constructor.ty.clone())
    }

    fn record_construction_parts<T>(&self, id: ExprId, definition: crate::syntax::arena::TypeDefId, schema: T) -> Option<CheckedRecordConstruction<T>> {
        let ArenaExprKind::Call { callee, .. } = self.program.arena.expr_kind(id) else { return None; };
        if self.declarations.record_constructors.constructor_definition(&self.program.arena, callee, self.current_namespace) != Some(definition) { return None; }
        let schema_definition = match self.program.arena.type_def(definition).body {
            crate::syntax::arena::ArenaTypeDefBody::RecordSchema(_) => definition,
            crate::syntax::arena::ArenaTypeDefBody::Alias(ty) => self.declarations.record_constructors.resolve_annotation(
                &self.program.arena, ty, self.declarations.record_constructors.namespace(definition),
            )?,
            crate::syntax::arena::ArenaTypeDefBody::ModuleContract { .. }
            | crate::syntax::arena::ArenaTypeDefBody::TagUnion(_) => return None,
        };
        let name = match self.program.arena.expr_kind(callee) {
            ArenaExprKind::Ident(name) => name.to_string(),
            ArenaExprKind::Field { base, name } => match self.program.arena.expr_kind(base) {
                ArenaExprKind::Ident(namespace) => format!("{namespace}.{name}"),
                _ => return None,
            },
            _ => return None,
        }.into();
        Some(CheckedRecordConstruction {
            schema,
            defaults: self.declarations.record_constructors.defaults(schema_definition).cloned().unwrap_or_default(),
            positional_fields: self.bodies.record_constructor_fields.get(&id).cloned().unwrap_or_default(),
            name,
        })
    }

    pub(super) fn lower_range_values(&mut self, start: Option<BuildExprId>, end: BuildExprId, span: Span) -> (BuildExprId, Option<BuildExprId>) {
        let (start, implicit_start) = match start {
            Some(start) => (start, None),
            None => { let start = push_build_row!(self, expr, BuildExprRow::Int(0)); (start, Some(start)) }
        };
        (push_build_row!(self, expr, BuildExprRow::Range { start, end, span }), implicit_start)
    }

    fn lower_checked_function_call(
        &mut self,
        id: ExprId,
        args: &[CallArgument],
        target: CheckedFunctionTarget,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        if let Some(namespace) = target.namespace
            && let qualified = QualifiedName::new(namespace, target.name)
            && self.scope.link(qualified).is_some()
        {
            if self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(id)).is_some() {
                return None;
            }
            let span = self.program.arena.expr_span(id);
            let args = self.lower_checked_function_arguments(id, args, LoweredFunctionKey::Qualified(qualified), slots, current_function, item_slot, |ty| Some(ty.clone()))?;
            return Some(push_build_row!(self, expr, BuildExprRow::ExternalCall { function: qualified, args, span }));
        }
        let function = self.function_index().checked_target_key(target)?;
        let span = self.program.arena.expr_span(id);
        let lowered_args = self.lower_checked_function_arguments(id, args, function, slots, current_function, item_slot, |ty| Some(ty.clone()))?;
        let lowered = self.lower_checked_function_call_values(
            function,
            lowered_args,
            span,
            current_function,
        )?;
        if let Some(instantiation) = self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(id)) {
            let Some(ty) = self.bodies.scheme_callable_calls.get(&crate::sema::schemes::InstantiationSite::value(id)).copied().map(Type::SchemeCallable).or_else(|| self.bodies.expr_types.get(&id).cloned()).filter(|ty| {
                !ty.contains_inference() && !ty.contains_recovery()
            }) else {
                self.last_blocker_detail = Some((
                    span,
                    "generic call has no closed checked result type".to_string(),
                ));
                return None;
            };
            let ty = self.canonicalize_checked_type(ty);
            let mut scratch = self.scratch.borrow_mut();
            if !scratch.record_call_instantiation(lowered, instantiation.clone()) {
                self.last_blocker_detail = Some((
                    span,
                    "checked generic call substitution conflicts with its lowered call".to_string(),
                ));
                return None;
            }
            if !scratch.record_checked_call_result_type(lowered, ty) {
                self.last_blocker_detail = Some((
                    span,
                    "generic call result has conflicting checked types".to_string(),
                ));
                return None;
            }
        }
        Some(lowered)
    }

    pub(super) fn lower_checked_function_arguments<T: Clone>(
        &mut self, id: ExprId, args: &[CallArgument<T>], function: LoweredFunctionKey,
        slots: &mut SlotScope, current_function: Option<Name>, item_slot: Option<usize>,
        closed_argument_type: impl Fn(&T) -> Option<Type>,
    ) -> Option<Vec<LoweredCallArg>> {
        let params = self
            .compact_function_sig_for_key(function)
            .map(|signature| signature.params.clone());
        let scheme = self.checked_function_scheme(function);
        let rest_slot = scheme
            .as_deref()
            .and_then(Self::final_rest_slot)
            .or_else(|| {
                params
                    .as_ref()
                    .and_then(|params| params.iter().position(|param| param.rest))
            });
        if args.iter().any(|argument| argument.splice)
            && (scheme.as_ref().is_some_and(|scheme| !scheme.type_parameters().is_empty() || !scheme.row_parameters().is_empty()) || self.bodies.call_instantiations.contains_key(&crate::sema::schemes::InstantiationSite::call(id)))
        {
            let parameter_count = scheme.as_ref().map(|scheme| scheme.params().len()).or_else(|| params.as_ref().map(Vec::len));
            self.validate_generic_rest_splices(id, args, rest_slot.or(parameter_count)?)?;
        }
        let fixed_slots = rest_slot.or_else(|| scheme.as_ref().map(|scheme| scheme.params().len()))
            .or_else(|| params.as_ref().map(Vec::len));
        let mut expanded_args = match fixed_slots {
            Some(fixed_slots) if args.iter().any(|argument| argument.splice) => {
                self.expand_static_positional_splices(args, fixed_slots)?
            }
            _ => args.to_vec(),
        };
        if rest_slot.is_none() && scheme.as_ref().is_some_and(|scheme| scheme.callable().is_quantified())
            && let Some(argument) = expanded_args.iter().find(|argument| argument.splice)
        {
            self.last_blocker_detail = Some((
                argument.span,
                "generic positional splice must target the final rest parameter".to_string(),
            ));
            return None;
        }
        if let Some(scheme) = &scheme {
            expanded_args = self.lower_function_call_argument_elaborations(id, expanded_args, scheme.params(), slots, current_function, item_slot, closed_argument_type)?;
        }
        self.lower_function_call_args(
            &expanded_args,
            scheme.as_deref().map(|scheme| CheckedCallParameters::Scheme(scheme.params())).or_else(|| params.as_deref().map(CheckedCallParameters::Ground)),
            self.call_argument_slots(id),
            Some((function, 0)),
            slots,
            current_function,
            item_slot,
        )
    }

    pub(super) fn lower_function_call_argument_elaborations<T: Clone>(
        &mut self, id: ExprId, mut args: Vec<CallArgument<T>>, parameters: &[crate::sema::schemes::SchemeParameter],
        slots: &mut SlotScope, current_function: Option<Name>, item_slot: Option<usize>,
        closed_argument_type: impl Fn(&T) -> Option<Type>,
    ) -> Option<Vec<CallArgument<T>>> {
        if let Some(instance) = self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(id)).cloned() {
            let rest_slot = parameters.iter().position(|parameter| parameter.rest);
            let named = args.iter().any(|argument| argument.name.is_some());
            let argument_slots = self.call_argument_slots(id).map(<[usize]>::to_vec);
            for (index, argument) in args.iter_mut().enumerate() {
                if argument.splice { continue; }
                if let crate::sema::arguments::ArgumentValueSource::Expression(expression) = argument.source
                    && match self.program.arena.expr_kind(expression) {
                        ArenaExprKind::List(_) => true,
                        ArenaExprKind::Call { .. } => self.bodies.api_calls.get(&expression).is_some_and(|call| call.sig.op == RuntimeOp::MapEmpty),
                        _ => false,
                    }
                    && let Some(actual) = closed_argument_type(&argument.ty)
                        .filter(|ty| !ty.contains_inference() && !ty.contains_recovery())
                        .or_else(|| self.bodies.expr_types.get(&expression)
                            .filter(|ty| !ty.contains_inference() && !ty.contains_recovery()).cloned())
                    && matches!(actual, Type::List(_) | Type::Map(_, _))
                {
                    let value = self.lower_call_argument(argument, slots, current_function, item_slot)?;
                    let actual = self.canonicalize_checked_type(actual);
                    let mut scratch = self.scratch.borrow_mut();
                    if matches!(scratch.expressions[value.index()], BuildExprRow::List(_) | BuildExprRow::ListBuild(_)
                        | BuildExprRow::ModuleCall { op: RuntimeOp::MapEmpty, .. })
                        && !scratch.record_producer_context(value, actual)
                    { return None; }
                    argument.lowered = Some(value);
                }
                let slot = if named { *argument_slots.as_ref()?.get(index)? } else { index.min(rest_slot.unwrap_or(index)) };
                let Some(parameter) = parameters.get(slot) else { continue; };
                let parameter_type = match &parameter.ty {
                    crate::sema::schemes::SchemeType::List(item) if parameter.rest => item.as_ref(),
                    ty => ty,
                };
                let crate::sema::schemes::SchemeType::Parameter(parameter) = parameter_type else { continue; };
                let Some(expected) = instance.type_arguments().get(parameter).and_then(crate::sema::schemes::SchemeType::closed_ground_type) else { continue; };
                let module_contract = matches!(&expected, Type::Module(module)
                    if matches!(module.origin, crate::sema::types::ModuleOrigin::Contract(_)));
                if !module_contract && !matches!(expected, Type::Any | Type::Optional(_)) { continue; }
                let closed = |ty: &Type| !ty.contains_inference() && !ty.contains_recovery();
                let actual = closed_argument_type(&argument.ty).filter(closed).or_else(|| {
                    let crate::sema::arguments::ArgumentValueSource::Expression(expression) = argument.source else { return None; };
                    self.bodies.expr_types.get(&expression).filter(|ty| closed(ty)).cloned()
                });
                let Some(actual) = actual else { continue; };
                if actual == expected { continue; }
                if module_contract && (!matches!(actual, Type::Module(_)) || !actual.matches_expected(&expected)) { continue; }
                if let Type::Optional(payload) = &expected {
                    if actual.contains_any() || matches!(actual, Type::Optional(_) | Type::Result(_, _)) { continue; }
                    if actual != Type::Null && !actual.matches_stored(payload) { return None; }
                }
                let value = self.lower_call_argument(argument, slots, current_function, item_slot)?;
                let expected = self.canonicalize_checked_type(expected);
                let name = Arc::from(expected.to_string());
                let check = if module_contract {
                    // Keep the producer's own type and validate the call input
                    // with the same ground check as an explicit typed binding.
                    super::types::compact_type_check(super::LoweredType::Module, &expected, name)?
                } else {
                    LoweredTypeCheck { name, ty: expected, schema: None }
                };
                let checked = push_build_row!(self, expr, BuildExprRow::CheckedValue { value, check: LoweredValueCheck::Ground(check), span: argument.span });
                argument.lowered = Some(checked);
            }
        }
        Some(args)
    }

    pub(super) fn checked_function_scheme(
        &self,
        function: LoweredFunctionKey,
    ) -> Option<Arc<crate::sema::schemes::TypeScheme>> {
        match function {
            LoweredFunctionKey::Qualified(name) => self
                .qualified_schemes
                .get(&name)
                .cloned(),
            LoweredFunctionKey::Name(_) => None,
        }
        .or_else(|| {
            let definition = self.function_index().definition(function)?.id;
            let body = self.program.arena.function_def(definition).body;
            let body_span = self
                .program
                .arena
                .span(self.program.arena.block(body).span);
            self.declarations
                .scheme_bodies
                .get(&body_span)
                .map(|facts| Arc::clone(facts.scheme()))
        })
    }

    fn final_rest_slot(scheme: &crate::sema::schemes::TypeScheme) -> Option<usize> {
        let params = scheme.params();
        let mut rest_slot = None;
        for (slot, parameter) in params.iter().enumerate() {
            if parameter.rest && rest_slot.replace(slot).is_some() {
                return None;
            }
        }
        let rest_slot = rest_slot?;
        (params.len().checked_sub(1) == Some(rest_slot)).then_some(rest_slot)
    }

    pub(super) fn lower_checked_function_call_values(
        &mut self,
        function: LoweredFunctionKey,
        lowered_args: Vec<LoweredCallArg>,
        span: Span,
        current_function: Option<Name>,
    ) -> Option<BuildExprId> {
        let self_call = current_function.is_some_and(|name| match function {
            LoweredFunctionKey::Name(target) => self.current_namespace.is_none() && target == name,
            LoweredFunctionKey::Qualified(target) => {
                self.current_namespace == Some(target.namespace) && target.member == name
            }
        });
        if let Some(op) = self.compact_bridge_op(function) {
            let args = lowered_args
                .into_iter()
                .map(|arg| match arg {
                    LoweredCallArg::Single(expr) => Some(expr),
                    LoweredCallArg::Splice(_) | LoweredCallArg::Default(_) => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(push_build_row!(
                self,
                expr,
                BuildExprRow::ModuleCall {
                    call_plan: None,
                    op,
                    args: args.into_iter().map(Some).collect(),
                    span,
                }
            ));
        }
        let row = if self_call {
            BuildExprRow::SelfCall { args: lowered_args, span }
        } else if self.compact_direct_pure_call_candidate(function) {
            BuildExprRow::DirectPureCall { function, args: lowered_args, span }
        } else {
            BuildExprRow::Call { function, args: lowered_args, span }
        };
        let lowered = push_build_row!(self, expr, row);
        self.scratch
            .borrow_mut()
            .record_checked_call_target(lowered, function)
            .then_some(lowered)
    }

    pub(super) fn lower_stage_callable_call(
        &mut self, callee: ExprId, item: BuildExprId, slots: &mut SlotScope,
        current_function: Option<Name>,
    ) -> Option<BuildExprId> {
        let span = self.program.arena.expr_span(callee);
        let args = vec![LoweredCallArg::Single(item)];
        if let Some(alias) = self.declarations.static_callable_aliases.get(&span).cloned() {
            let callee = match self.program.arena.expr_kind(callee) {
                ArenaExprKind::Field { base, .. } if alias.method_call => base,
                _ => callee,
            };
            let callee = self.lower_expr_untyped(callee, slots, current_function, None)?;
            let signature = self.canonical_alias_signature(alias.signature, alias.kind);
            return Some(push_build_row!(
                self,
                expr,
                BuildExprRow::TypedCall { callee, kind: alias.kind, signature, args, span }
            ));
        }
        if let Some(target) = self.bodies.selected_function_calls.get(&callee).copied() {
            let function = self.function_index().checked_target_key(target)?;
            let value = self.lower_checked_function_call_values(function, args, span, current_function)?;
            if let Some(instantiation) = self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(callee)).cloned() {
                let actual = self.bodies.expr_types.get(&callee)?.clone();
                if actual.contains_inference() || actual.contains_recovery() { return None; }
                let actual = self.canonicalize_checked_type(actual);
                let mut scratch = self.scratch.borrow_mut();
                if !scratch.record_call_instantiation(value, instantiation)
                    || !scratch.record_checked_call_result_type(value, actual)
                { return None; }
            }
            return Some(value);
        }
        if let Some(plan) = self.module_call_plan(callee) {
            if let Some(script) = plan.sig.script_impl() {
                let namespace = self.internal_namespace(script.module)?;
                let function = QualifiedName::new(namespace, Name::intern(script.function));
                if !self.compact_qualified_function_available(function)
                    && self.stdlib_linkage != StdlibLowerLinkage::External { return None; }
                if self.stdlib_linkage == StdlibLowerLinkage::External {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ExternalCall { function, args, span }
                    ));
                } else {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::Call {
                            function: LoweredFunctionKey::Qualified(function),
                            args,
                            span,
                        }
                    ));
                }
            } else {
                let [slot] = plan.argument_slots.as_slice() else { return None };
                let mut values = vec![None; plan.params.len()];
                values[*slot] = Some(item);
                while values.last().is_some_and(Option::is_none) { values.pop(); }
                return Some(push_build_row!(
                    self,
                    expr,
                    BuildExprRow::ModuleCall {
                        call_plan: None,
                        op: plan.sig.op,
                        args: values,
                        span,
                    }
                ));
            }
        }
        None
    }

    /// `env.PATH` methods act on the runtime environment overlay, so a view
    /// held in a binding is evaluated only for its effects.
    fn lower_env_path_method_call(
        &mut self,
        call: ExprId,
        callee: ExprId,
        args_vec: &[CallArgument],
        span: Span,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        let ArenaExprKind::Field { base, .. } = self.program.arena.expr_kind(callee) else {
            return None;
        };
        let plan =
            self.bodies.api_calls.get(&call).filter(|plan| {
                plan.receiver == Some(crate::modules::MethodReceiver::EnvPathList)
            })?;
        let arguments = self
            .checked_api_arguments(call, args_vec)?
            .ordered()
            .into_iter()
            .collect::<Option<Vec<_>>>()?;
        let mut bindings = Vec::new();
        if !matches!(
            self.program.arena.expr_kind(base),
            ArenaExprKind::EnvPathList
        ) && !is_env_module_expr(&self.program.arena, base)
        {
            let receiver = self.lower_expr(base, slots, current_function, item_slot)?;
            bindings.push((receiver, slots.reserve("environment path receiver")));
        }
        let args = arguments
            .iter()
            .map(|argument| {
                self.lower_call_argument(argument, slots, current_function, item_slot)
                    .map(Some)
            })
            .collect::<Option<Vec<_>>>()?;
        let value = push_build_row!(
            self,
            expr,
            BuildExprRow::ModuleCall {
                call_plan: None,
                op: plan.sig.op,
                args,
                span
            }
        );
        Some(self.wrap_argument_bindings(value, bindings, span))
    }

    /// Route a script-backed method call to its prepared implementation.
    ///
    /// The receiver becomes the implementation function's first argument, so
    /// the embedded body sees exactly the parameters the method signature
    /// declares plus the receiver it was invoked on.
    fn lower_script_method_call(
        &mut self,
        call: ExprId,
        base: ExprId,
        name: Name,
        args: &[CallArgument],
        span: Span,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        let script = api_spec().script_method_impl(&name.as_str())?;
        let namespace = self.internal_namespace(script.module)?;
        let function = Name::intern(script.function);
        let qualified = QualifiedName::new(namespace, function);
        if !self.compact_qualified_function_available(qualified)
            && self.stdlib_linkage != StdlibLowerLinkage::External
        {
            return None;
        }
        // The method signature excludes the receiver; the implementation
        // function declares it first, so bind the declared parameters against
        // the arguments after the leading receiver slot.
        let params = self
            .compact_qualified_function_sig(namespace, function)
            .map(|sig| {
                sig.params
                    .iter()
                    .skip(1)
                    .cloned()
                    .collect::<Vec<CallableParamType>>()
            });
        let mut lowered = vec![LoweredCallArg::Single(self.lower_expr(
            base,
            slots,
            current_function,
            item_slot,
        )?)];
        lowered.extend(
            self.lower_function_call_args(
                args,
                params.as_deref().map(CheckedCallParameters::Ground),
                self.bodies
                    .api_calls
                    .get(&call)
                    .filter(|plan| plan.receiver.is_some())
                    .and_then(|plan| script_argument_slots(plan, params.as_deref()?)),
                Some((LoweredFunctionKey::Qualified(qualified), 1)),
                slots,
                current_function,
                item_slot,
            )?,
        );
        if self.stdlib_linkage == StdlibLowerLinkage::External {
            return Some(push_build_row!(
                self,
                expr,
                BuildExprRow::ExternalCall {
                    function: qualified,
                    args: lowered,
                    span,
                }
            ));
        }
        Some(push_build_row!(
            self,
            expr,
            BuildExprRow::Call {
                function: LoweredFunctionKey::Qualified(qualified),
                args: lowered,
                span,
            }
        ))
    }

    /// Lower a specialized `hash.verify_file` call to its embedded
    /// implementation.
    ///
    /// The public form carries its algorithm in the checksum argument's *name*,
    /// and a name is not a value, so the implementation function takes the
    /// algorithm as an explicit third argument rather than mirroring the public
    /// parameters. The file is hashed by the retained digest primitives the
    /// implementation selects by that name, and everything after the digest —
    /// length and hexadecimal validation, comparison, and the failure
    /// composition — is the embedded function's own work.
    fn lower_hash_verify_file_call(
        &mut self,
        options: &LoweredHashVerifyFileArgs,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
        span: Span,
    ) -> Option<BuildExprId> {
        let namespace = self.internal_namespace("hash")?;
        let function = QualifiedName::new(namespace, Name::intern("verify_file"));
        let path = self.lower_call_argument(&options.path, slots, current_function, item_slot)?;
        let expected = self.lower_call_argument(&options.expected, slots, current_function, item_slot)?;
        let algorithm = push_build_row!(self, expr, BuildExprRow::Str(options.algorithm.into()));
        let args = vec![
            LoweredCallArg::Single(path),
            LoweredCallArg::Single(expected),
            LoweredCallArg::Single(algorithm),
        ];
        if self.stdlib_linkage == StdlibLowerLinkage::External {
            return Some(push_build_row!(
                self,
                expr,
                BuildExprRow::ExternalCall {
                    function,
                    args,
                    span,
                }
            ));
        }
        Some(push_build_row!(
            self,
            expr,
            BuildExprRow::Call {
                function: LoweredFunctionKey::Qualified(function),
                args,
                span,
            }
        ))
    }

    /// Route a public entry whose implementation is embedded XSH to the
    /// prepared implementation function.
    ///
    /// Returns `None` for native entries, for a spelling the registry does not
    /// bind to a script, and when the implementation module was not prepared —
    /// the latter is a preparation defect that surfaces as a missing-target
    /// diagnostic rather than as a silent fallback to a deleted native body.
    pub(super) fn lower_script_module_call<T: Clone>(
        &mut self,
        call: ExprId,
        args: &[CallArgument<T>],
        span: Span,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        // The checker's selected overload routes each form of a public name to
        // its own implementation function.
        let script = self.module_call_plan(call)?.sig.script_impl()?;
        let namespace = self.internal_namespace(script.module)?;
        let function = Name::intern(script.function);
        let qualified = QualifiedName::new(namespace, function);
        if !self.compact_qualified_function_available(qualified)
            && self.stdlib_linkage != StdlibLowerLinkage::External
        {
            // No prepared implementation and no loading program to provide one:
            // this is a preparation defect, so do not quietly fall back.
            return None;
        }
        let params = self
            .compact_qualified_function_sig(namespace, function)
            .map(|sig| sig.params.clone());
        let args = self
            .lower_function_call_args(
                args,
                params.as_deref().map(CheckedCallParameters::Ground),
                self.module_call_plan(call)
                    .and_then(|plan| script_argument_slots(plan, params.as_deref()?)),
                Some((LoweredFunctionKey::Qualified(qualified), 0)),
                slots,
                current_function,
                item_slot,
            )?
            .into_iter()
            .collect();
        if self.stdlib_linkage == StdlibLowerLinkage::External {
            return Some(push_build_row!(
                self,
                expr,
                BuildExprRow::ExternalCall {
                    function: qualified,
                    args,
                    span,
                }
            ));
        }
        Some(push_build_row!(
            self,
            expr,
            BuildExprRow::Call {
                function: LoweredFunctionKey::Qualified(qualified),
                args,
                span,
            }
        ))
    }

    /// The private representation operation a declared bridge function lowers
    /// to, when this call is inside that function's own implementation module.
    ///
    /// The owner test is what keeps the bridge narrow: a call is rewritten
    /// only from the module that declares the bridge, so no other embedded
    /// module and no user source can reach the operation even if a spelling
    /// collides.
    fn compact_bridge_op(&self, key: LoweredFunctionKey) -> Option<RuntimeOp> {
        let LoweredFunctionKey::Qualified(qualified) = key else {
            return None;
        };
        if self.current_namespace != Some(qualified.namespace) {
            return None;
        }
        let module = crate::stdlib::find_by_namespace(&qualified.namespace.as_str())?;
        let function = qualified.member.as_str();
        crate::stdlib::bridge_op(module, function.as_str())
    }

    /// The interned namespace of an embedded implementation module, when this
    /// program can reach it.
    ///
    /// A program that prepared the module has its functions among the checked
    /// declarations. A program linked to a loading program's prepared modules
    /// has none of its own, so the namespace is accepted whenever the
    /// implementation catalog defines it.
    fn internal_namespace(&self, identity: &str) -> Option<Name> {
        crate::stdlib::find(identity)?;
        let text = crate::stdlib::namespace_text(identity);
        let namespace = Name::intern(text);
        if self.stdlib_linkage == StdlibLowerLinkage::External {
            return Some(namespace);
        }
        self.declarations
            .qualified_pures
            .keys()
            .chain(self.declarations.qualified_procs.keys())
            .chain(self.declarations.qualified_streams.keys())
            .any(|qualified| qualified.namespace == namespace)
            .then_some(namespace)
    }

    pub(super) fn lower_call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: crate::syntax::arena::ArenaRange,
        prepared_arguments: Option<&[CallArgument]>,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        let span = self.program.arena.expr_span(id);
        let source_args = self.program.arena.call_args(args);
        let direct_record_fields = source_args.iter().all(|arg| matches!(arg.kind, ArenaCallArgKind::Named { .. }))
            && self.checked_record_construction(id).is_some_and(|construction| {
                matches!(construction.schema, Type::Record(fields) if source_args.iter().all(|arg| {
                    matches!(arg.kind, ArenaCallArgKind::Named { name, value, .. }
                        if fields.get(&name).is_some_and(|field| self.types_its_record_field(value, field)))
                }))
            });
        if prepared_arguments.is_none()
            && !direct_record_fields
            && source_args.iter().any(|arg| {
                matches!(
                    arg.kind,
                    ArenaCallArgKind::NamedSpread { .. } | ArenaCallArgKind::Named { .. }
                )
            })
        {
            return self.lower_named_spread_call(
                id,
                callee,
                args,
                slots,
                current_function,
                item_slot,
            );
        }
        let args_vec = match prepared_arguments {
            Some(arguments) => std::borrow::Cow::Borrowed(arguments),
            None => std::borrow::Cow::Owned(self.source_call_arguments(source_args)?),
        };
        // A checked Result receiver can be evaluated as a typed local before
        // selecting its callable value export, like the equivalent source let.
        // At this point named argument preparation has already happened.
        if let ArenaExprKind::NullSafeField { base, name } = self.program.arena.expr_kind(callee)
            && !slots.postfix_receivers.contains_key(&base)
            && let Some(Type::Result(payload, _)) = self.checked_expr_type(base)
            && let Type::Module(signature) = payload.as_ref()
            && matches!(signature.get(&name), Some(
                ModuleExportType::Value { ty: Type::Callable(_), optional: false }
                | ModuleExportType::Callable { optional: false, .. }
            ))
            && !matches!(signature.get(&name), Some(ModuleExportType::Callable { sig, .. }) if sig.return_ty.contains_typed_callable())
        {
            let receiver = self.lower_postfix_receiver(base, slots, current_function, item_slot)?;
            let snapshot = slots.enter();
            let slot = slots.reserve("chained module receiver");
            let ty = self.canonicalize_checked_type((*payload).clone());
            if !slots.record_checked_slot_type(slot, ty.clone()) {
                slots.exit(snapshot);
                return None;
            }
            let declaration = push_build_row!(self, stmt, super::BuildStmtRow::Let {
                slot, value: receiver, annotation: Some(ty),
            });
            let receiver = push_build_row!(self, expr, BuildExprRow::Param(slot));
            slots.postfix_receivers.insert(base, receiver);
            let call = self.lower_call(id, callee, args, Some(args_vec.as_ref()), slots, current_function, item_slot);
            slots.postfix_receivers.remove(&base);
            slots.exit(snapshot);
            let value = push_build_row!(self, stmt, super::BuildStmtRow::Value { value: call? });
            return Some(push_build_row!(self, expr, BuildExprRow::ValueBlock {
                body: vec![declaration, value], span,
            }));
        }
        if let Some(&relationship) = self.bodies.scheme_callable_calls.get(&crate::sema::schemes::InstantiationSite::call(id)) {
            let contract = self.declarations.scheme_callables.relationship(relationship).ok()?;
            let adapted = self.lower_function_call_argument_elaborations(id, args_vec.to_vec(), contract.canonical().scheme().params(), slots, current_function, item_slot, |ty| Some(ty.clone()))?;
            let args = self.lower_function_call_args(&adapted,
                Some(CheckedCallParameters::Scheme(contract.canonical().scheme().params())),
                self.call_argument_slots(id), None, slots, current_function, item_slot)?;
            let callee = self.lower_expr(callee, slots, current_function, item_slot)?;
            let lowered = push_build_row!(self, expr, BuildExprRow::DynamicCall { callee, args, span });
            let instantiation = self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(id))?.clone();
            let mut scratch = self.scratch.borrow_mut();
            let result_type = self.bodies.scheme_callable_calls.get(&crate::sema::schemes::InstantiationSite::value(id)).copied().map(Type::SchemeCallable).or_else(|| self.bodies.expr_types.get(&id).cloned())?;
            if !scratch.record_call_instantiation(lowered, instantiation) || !scratch.record_checked_call_result_type(lowered, result_type) || scratch.scheme_callable_calls.insert(lowered.index(), relationship).is_some() { return None; }
            return Some(lowered);
        }
        if let Some(alias) = self
            .declarations
            .static_callable_aliases
            .get(&self.program.arena.expr_span(callee))
            .cloned()
        {
            let fixed_slots = alias.signature.params.iter().position(|parameter| parameter.rest).unwrap_or(alias.signature.params.len());
            let expanded = if args_vec.iter().any(|argument| argument.splice) {
                std::borrow::Cow::Owned(self.expand_static_positional_splices(&args_vec, fixed_slots)?)
            } else { std::borrow::Cow::Borrowed(args_vec.as_ref()) };
            let args = self.lower_function_call_args(
                &expanded,
                Some(CheckedCallParameters::Ground(&alias.signature.params)),
                self.call_argument_slots(id),
                None,
                slots,
                current_function,
                item_slot,
            )?;
            let callee = match self.program.arena.expr_kind(callee) {
                ArenaExprKind::Field { base, .. } if alias.method_call => base,
                _ => callee,
            };
            let callee = self.lower_expr(callee, slots, current_function, item_slot)?;
            let signature = self.canonical_alias_signature(alias.signature, alias.kind);
            return Some(push_build_row!(
                self,
                expr,
                BuildExprRow::TypedCall { callee, kind: alias.kind, signature, args, span }
            ));
        }
        if let Some(target) = self.bodies.selected_function_calls.get(&id).copied() {
            return self.lower_checked_function_call(
                id,
                &args_vec,
                target,
                slots,
                current_function,
                item_slot,
            );
        }
        // The checker decided this callee is a value of a callable type and
        // bound the arguments to that type's parameters. Named entries were
        // evaluated in source order above, as for a call by name, so slot
        // order is free here.
        if let Some(callable) = self.bodies.typed_callable_calls.get(&id).cloned() {
            let Some(Type::Callable(checked_callee_type)) =
                self.bodies.expr_types.get(&callee).cloned()
            else {
                return None;
            };
            if checked_callee_type.as_ref() != callable.as_ref() {
                return None;
            }
            let args = self.lower_function_call_args(
                &args_vec,
                Some(CheckedCallParameters::Ground(&callable.sig.params)),
                self.call_argument_slots(id),
                None,
                slots,
                current_function,
                item_slot,
            );
            let args = args?;
            let callee = self.lower_expr(callee, slots, current_function, item_slot)?;
            let typed_call = push_build_row!(
                self,
                expr,
                BuildExprRow::TypedCall {
                    callee,
                    kind: callable.kind,
                    signature: Type::Callable(callable),
                    args,
                    span,
                }
            );
            return Some(typed_call);
        }
        if let ArenaExprKind::Field { base, .. } | ArenaExprKind::NullSafeField { base, .. } = self.program.arena.expr_kind(callee)
            && self.checked_expr_type(base)
                .or_else(|| self.concrete_checked_type(base)).is_some_and(|ty| {
                matches!(ty, Type::FsRoot | Type::FsFile | Type::SqliteDb | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection)
                    || matches!(ty, Type::Result(ref inner, _) if matches!(**inner, Type::FsRoot | Type::FsFile | Type::SqliteDb | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection))
                    || matches!(ty, Type::Optional(ref inner) if matches!(**inner, Type::FsRoot | Type::FsFile | Type::SqliteDb | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection) && slots.postfix_receivers.contains_key(&base))
            })
        {
            let plan = self.bodies.api_calls.get(&id).filter(|plan| plan.receiver.is_some())?;
            let mut order = vec![None; plan.params.len()];
            for (index, &slot) in plan.argument_slots.iter().enumerate() { order[slot] = Some(index); }
            let receiver = if matches!(self.checked_expr_type(base), Some(Type::Result(_, _))) {
                self.lower_postfix_receiver(base, slots, current_function, item_slot)?
            } else { self.lower_expr(base, slots, current_function, item_slot)? };
            let receiver_slot = slots.reserve("filesystem root receiver");
            let mut bindings = vec![(receiver, receiver_slot)];
            let mut evaluated = Vec::with_capacity(args_vec.len());
            // Evaluate the receiver and argument entries in source order before
            // arranging host slots. Named arguments never reorder effects.
            for arg in args_vec.iter() {
                if let Some(bound) = arg.lowered {
                    evaluated.push(bound);
                    continue;
                }
                let value = self.lower_call_argument(arg, slots, current_function, item_slot)?;
                let slot = slots.reserve("filesystem root argument");
                bindings.push((value, slot));
                evaluated.push(push_build_row!(self, expr, BuildExprRow::Param(slot)));
            }
            let mut arguments = vec![Some(push_build_row!(self, expr, BuildExprRow::Param(receiver_slot)))];
            arguments.extend(order.into_iter().map(|argument| argument.map(|index| evaluated[index])));
            let call = push_build_row!(self, expr, BuildExprRow::ModuleCall { call_plan: None, op: plan.sig.op, args: arguments, span });
            return Some(self.wrap_argument_bindings(call, bindings, span));
        }
        if self.bodies.resolved_type_expressions.instantiations.contains_key(&id) {
            let construction = self.checked_record_construction(id)?;
            let schema = construction.schema;
            let mut supplied = FxHashSet::default();
            let mut fields = Vec::new();
            for (index, arg) in args_vec.iter().enumerate() {
                if arg.splice {
                    return None;
                }
                let name = arg.name.or_else(|| construction.positional_fields.get(index).copied())?;
                supplied.insert(name);
                let literal = match arg.source {
                    crate::sema::arguments::ArgumentValueSource::Expression(value) => {
                        crate::sema::constants::LiteralConstant::analyze(
                            &self.program.arena,
                            value,
                            &FxHashMap::default(),
                        )
                    }
                    crate::sema::arguments::ArgumentValueSource::RecordField { .. }
                    | crate::sema::arguments::ArgumentValueSource::PositionalSplice(_)
                    | crate::sema::arguments::ArgumentValueSource::CheckedType => None,
                };
                let mut lowered =
                    if let (Some(literal), Type::Record(schema_fields)) = (literal, &schema) {
                        let contextual = literal.clone().in_type(schema_fields.get(&name)?);
                        if contextual != literal && arg.lowered.is_none() {
                            self.lower_record_default(&contextual)?
                        } else {
                            self.lower_call_argument(arg, slots, current_function, item_slot)?
                        }
                    } else {
                        self.lower_call_argument(arg, slots, current_function, item_slot)?
                    };
                if let crate::sema::arguments::ArgumentValueSource::Expression(expression) = arg.source
                    && let Type::Record(schema_fields) = &schema
                {
                    let field = schema_fields.get(&name)?;
                    // A field still needs its concrete type when this image
                    // does not retain separate producer contexts. Lower it as
                    // the equivalent field-local typed let, not as an untyped call.
                    let typed_empty_set = current_function.is_some()
                        && arg.lowered.is_none()
                        && self.scratch.borrow().producer_demand == Some(super::super::ProducerDemand::Absent)
                        && matches!(field, Type::Set(_))
                        && super::compact_checked_type_is_concrete(field)
                        && self.bodies.api_calls.get(&expression).is_some_and(|call| call.sig.op == RuntimeOp::SetEmpty)
                        && matches!(&self.scratch.borrow().expressions[lowered.index()],
                            BuildExprRow::ModuleCall { op: RuntimeOp::SetEmpty, args, .. } if args.is_empty());
                    if typed_empty_set {
                        let snapshot = slots.enter();
                        let slot = slots.reserve("contextual empty set field");
                        let ty = self.canonicalize_checked_type(field.clone());
                        if !slots.record_checked_slot_type(slot, ty.clone()) {
                            slots.exit(snapshot);
                            return None;
                        }
                        let declaration = push_build_row!(self, stmt, super::BuildStmtRow::Let {
                            slot, value: lowered, annotation: Some(ty),
                        });
                        let read = push_build_row!(self, expr, BuildExprRow::Param(slot));
                        let value = push_build_row!(self, stmt, super::BuildStmtRow::Value { value: read });
                        slots.exit(snapshot);
                        let field_span = self.program.arena.expr_span(expression);
                        lowered = push_build_row!(self, expr, BuildExprRow::ValueBlock {
                            body: vec![declaration, value], span: field_span,
                        });
                    } else {
                        self.record_empty_set_context(expression, lowered, field)?;
                    }
                }
                fields.push(LoweredRecordEntry::Field(name, lowered));
            }
            for (name, value) in &construction.defaults {
                if !supplied.contains(name) {
                    fields.push(LoweredRecordEntry::Field(
                        *name,
                        self.lower_record_default(&match &schema {
                            Type::Record(fields) => value.clone().in_type(fields.get(name)?),
                            _ => return None,
                        })?,
                    ));
                }
            }
            let value = push_build_row!(self, expr, BuildExprRow::Record(fields));
            let check = LoweredTypeCheck {
                schema: None,
                ty: schema,
                name: construction.name,
            };
            return Some(push_build_row!(self, expr, BuildExprRow::CheckedValue { value, check: LoweredValueCheck::Ground(check), span }));
        }
        if let Some((error, bindings)) =
            self.lower_compact_error_expr(id, callee, &args_vec, slots, current_function, item_slot)
        {
            let value = self.push_checked_structured_error(id, error, span)?;
            return Some(self.wrap_argument_bindings(value, bindings, span));
        }
        // A method call on a `Result` propagates its failure as `?.` does.
        let callee_kind = match self.program.arena.expr_kind(callee) {
            ArenaExprKind::Field { base, name }
                if self.checked_expr_type(base).is_some_and(|ty| ty.unvalidated().is_result())
                    && crate::sema::check::result_method_unwraps(&name.as_str()) => {
                ArenaExprKind::NullSafeField { base, name }
            }
            kind => kind,
        };
        match callee_kind {
            ArenaExprKind::Field { base, name } => {
                if let Some(env_call) = self.lower_env_path_method_call(
                    id,
                    callee,
                    &args_vec,
                    span,
                    slots,
                    current_function,
                    item_slot,
                ) {
                    return Some(env_call);
                }
                let statically_resolved = self.bodies.statically_resolved_calls.contains(&id);
                let runtime_module = !statically_resolved
                    && !matches!(self.program.arena.expr_kind(base), ArenaExprKind::Ident(_) if self.source_slot(base, slots).is_none());
                if runtime_module
                    && let Some(Type::Module(exports)) = self.checked_receiver_type(base, slots)
                    && let Some(
                        ModuleExportType::Callable { sig, .. },
                    ) = exports.get(&name)
                {
                    let params = sig.params.clone();
                    let args = self.lower_function_call_args(
                        &args_vec,
                        Some(CheckedCallParameters::Ground(&params)),
                        self.call_argument_slots(id),
                        None,
                        slots,
                        current_function,
                        item_slot,
                    )?;
                    let callee = self.lower_expr(callee, slots, current_function, item_slot)?;
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::DynamicCall { callee, args, span }
                    ));
                }
                if name == "call" && !statically_resolved {
                    let args =
                        self.lower_call_args(&args_vec, slots, current_function, item_slot)?;
                    let call = push_build_row!(
                        self,
                        expr,
                        BuildExprRow::DynamicCall {
                            callee: self.lower_expr(base, slots, current_function, item_slot,)?,
                            args,
                            span,
                        }
                    );
                    // The checker typed `.call` on a dynamic proc handle as
                    // a Result without knowing what the proc returns.
                    if self.checked_expr_type(base) == Some(Type::Function(crate::sema::types::CallableKind::Proc)) {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ProcCallResult(call)
                        ));
                    }
                    return Some(call);
                }
                if let ArenaExprKind::Ident(module) = self.program.arena.expr_kind(base) {
                    if let Some(arity) = self.compact_qualified_tag_variant_arity(module, name) {
                        let positional = call_positional_arguments(&args_vec)?;
                        if positional.len() != arity {
                            return None;
                        }
                        let types = self.compact_tag_variant_field_types(Name::intern(format!(
                            "{module}.{name}"
                        )))?;
                        self.record_tag_pattern_schema(Name::intern(format!("{module}.{name}")))?;
                        let typed = positional.iter().zip(types).map(|(arg, ty)| (arg.clone(), ty.clone())).collect::<Vec<_>>();
                        let (fields, bindings) = self.lower_checked_call_arguments(
                            &typed,
                            slots,
                            current_function,
                            item_slot,
                        )?;
                        let value = push_build_row!(
                            self,
                            expr,
                            BuildExprRow::Tag {
                                type_name: self.compact_tag_type_name(Name::intern(format!(
                                    "{module}.{name}"
                                )))?,
                                wire: self
                                    .compact_tag_wire(Name::intern(format!("{module}.{name}"))),
                                name: Arc::<str>::from(name.as_str().as_str()),
                                fields,
                            }
                        );
                        return Some(self.wrap_argument_bindings(value, bindings, span));
                    }
                    if module.as_str() == "error" && name.as_str() == "fail" {
                        // The checker bound the sole `message` parameter.
                        let [argument] = args_vec.as_ref() else {
                            return None;
                        };
                        let message = self.lower_call_argument(argument, slots, current_function, item_slot)?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::Fail {
                                message,
                                span,
                            }
                        ));
                    }
                    if module.as_str() == "error" && name.as_str() == "failure" {
                        // The checker bound the sole `message` parameter.
                        let [argument] = args_vec.as_ref() else {
                            return None;
                        };
                        let message = self.lower_call_argument(argument, slots, current_function, item_slot)?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: None,
                                op: RuntimeOp::ErrorFailure,
                                args: vec![Some(message)],
                                span,
                            }
                        ));
                    }
                    if module == "Path"
                        && name == "parse_bytes"
                        && let [argument] = args_vec.as_ref()
                    {
                        let bytes = self.lower_call_argument(argument, slots, current_function, item_slot)?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: None,
                                op: RuntimeOp::PathParseBytes,
                                args: vec![Some(bytes)],
                                span,
                            }
                        ));
                    }
                    if module == "fs" && name == "children" {
                        let options =
                            lower_fs_list_args(&self.checked_api_arguments(id, &args_vec)?)?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::FsList {
                                op: RuntimeOp::FsChildren,
                                path: self.lower_call_argument(
                                    &options.path,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                stat: match options.stat {
                                    Some(stat) => Some(self.lower_call_argument(
                                        &stat,
                                        slots,
                                        current_function,
                                        item_slot,
                                    )?),
                                    None => None,
                                },
                                ordered: match options.ordered {
                                    Some(ordered) => Some(self.lower_call_argument(
                                        &ordered,
                                        slots,
                                        current_function,
                                        item_slot,
                                    )?),
                                    None => None,
                                },
                                span,
                            }
                        ));
                    }
                    if module == "fs" && name == "files" {
                        let options =
                            lower_fs_files_args(&self.checked_api_arguments(id, &args_vec)?)?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::FsFiles {
                                root: self.lower_call_argument(
                                    &options.root,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                gitignore: self.lower_optional_call_argument(
                                    options.gitignore.as_ref(),
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                stat: self.lower_optional_call_argument(
                                    options.stat.as_ref(),
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                hidden: self.lower_optional_call_argument(
                                    options.hidden.as_ref(),
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                exts: match options.exts {
                                    Some(exts) => Some(self.lower_call_argument(
                                        &exts,
                                        slots,
                                        current_function,
                                        item_slot,
                                    )?),
                                    None => None,
                                },
                                result_wrapped: true,
                                span,
                            }
                        ));
                    }
                    if module == "fs" && name == "walk" {
                        let options =
                            lower_fs_files_args(&self.checked_api_arguments(id, &args_vec)?)?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::FsWalk {
                                root: self.lower_call_argument(
                                    &options.root,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                gitignore: self.lower_optional_call_argument(
                                    options.gitignore.as_ref(),
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                stat: self.lower_optional_call_argument(
                                    options.stat.as_ref(),
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                hidden: self.lower_optional_call_argument(
                                    options.hidden.as_ref(),
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                exts: match options.exts {
                                    Some(exts) => Some(self.lower_call_argument(
                                        &exts,
                                        slots,
                                        current_function,
                                        item_slot,
                                    )?),
                                    None => None,
                                },
                                result_wrapped: true,
                                span,
                            }
                        ));
                    }
                    if module == "fs" && name == "tempdir" && args_vec.is_empty() {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::FsTempDir { span }
                        ));
                    }
                    if module == "process" && name == "command_argv" {
                        let options = lower_process_command_argv_args(
                            &self.checked_api_arguments(id, &args_vec)?,
                        )?;
                        let command = LoweredProcessCommandArgv {
                            target: self.lower_producer_call_argument(
                                &options.target,
                                slots,
                                current_function,
                                item_slot,
                            )?,
                            argv: self.lower_producer_call_argument(
                                &options.argv,
                                slots,
                                current_function,
                                item_slot,
                            )?,
                            cwd: match options.cwd {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            env: match options.env {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            stdin: match options.stdin {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            stdout: match options.stdout {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            stderr: match options.stderr {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            stdout_append: match options.stdout_append {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            stderr_append: match options.stderr_append {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            timeout: match options.timeout {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            detach: match options.detach {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            new_session: match options.new_session {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            ignore_hup: match options.ignore_hup {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            cpu_max: match options.cpu_max {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            accept: match options.accept {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            same_group: match options.same_group {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            env_clear: match options.env_clear {
                                Some(expr) => Some(self.lower_producer_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            span,
                        };
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ProcessCommandArgv(Box::new(command))
                        ));
                    }
                    if let Some(script_call) = self.lower_script_module_call(
                        id,
                        &args_vec,
                        span,
                        slots,
                        current_function,
                        item_slot,
                    ) {
                        return Some(script_call);
                    }
                    if let Some(module_call) =
                        lowered_module_call_args(module, name, &args_vec, self.module_call_plan(id))
                    {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: self.prepared_cli_plan(&module_call, &args_vec),
                                op: module_call.op,
                                args: self.lower_module_argument_values(
                                    &module_call.args,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                span,
                            }
                        ));
                    }
                }
                if name == "read_text"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathReadText {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "read_bytes"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathReadBytes {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "exists"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathExists {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "executable"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathExecutable {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "du"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathDu {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "metadata"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathMetadata {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "readlink"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathReadlink {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "resolve"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathResolve {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "chmod"
                    && let Some(operands) = self.path_chmod_operands(id, &args_vec)
                {
                    let mut args = vec![Some(self.lower_expr(
                        base,
                        slots,
                        current_function,
                        item_slot,
                    )?)];
                    for operand in operands {
                        args.push(match operand {
                            Some(operand) => Some(self.lower_call_argument(
                                &operand,
                                slots,
                                current_function,
                                item_slot,
                            )?),
                            None => None,
                        });
                    }
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::FsChmod,
                            args,
                            span,
                        }
                    ));
                }
                if name == "write_atomic"
                    && let Some((data, durability)) =
                        self.path_write_atomic_durability_args(id, &args_vec)
                {
                    let args = vec![
                        Some(self.lower_expr(base, slots, current_function, item_slot)?),
                        Some(self.lower_call_argument(&data, slots, current_function, item_slot)?),
                        Some(self.lower_call_argument(&durability, slots, current_function, item_slot)?),
                    ];
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::FsWriteAtomic,
                            args,
                            span,
                        }
                    ));
                }
                if name == "write"
                    && let Some((data, mode)) = self.path_write_mode_args(id, &args_vec)
                {
                    let args = vec![
                        Some(self.lower_expr(base, slots, current_function, item_slot)?),
                        Some(self.lower_call_argument(&data, slots, current_function, item_slot)?),
                        Some(self.lower_call_argument(&mode, slots, current_function, item_slot)?),
                    ];
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::FsWrite,
                            args,
                            span,
                        }
                    ));
                }
                if (name == "write" || name == "write_atomic")
                    && let Some(checked) = self.checked_path_method_arguments(id, &args_vec)
                {
                    let options = lower_path_write_args(&checked)?;
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathWrite {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            data: self.lower_call_argument(
                                &options.data,
                                slots,
                                current_function,
                                item_slot,
                            )?,
                            atomic: name == "write_atomic",
                            span,
                        }
                    ));
                }
                if name == "mkdir"
                    && let Some(checked) = self.checked_path_method_arguments(id, &args_vec)
                {
                    let options = lower_path_mkdir_args(&checked);
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathMkdir {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            parents: match options.parents {
                                Some(expr) => Some(self.lower_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            span,
                        }
                    ));
                }
                if name == "remove"
                    && let Some(options) = self
                        .checked_path_method_arguments(id, &args_vec)
                        .map(|args| lower_path_remove_args(&args))
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathRemove {
                            path: self.lower_expr(base, slots, current_function, item_slot,)?,
                            missing_ok: match options.missing_ok {
                                Some(expr) => Some(self.lower_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            span,
                        }
                    ));
                }
                if let ArenaExprKind::Ident(module) = self.program.arena.expr_kind(base)
                    && module == "hash"
                    && name == "verify_file"
                    && let Some(options) = lower_hash_verify_file_args(&args_vec)
                {
                    return self.lower_hash_verify_file_call(
                        &options,
                        slots,
                        current_function,
                        item_slot,
                        span,
                    );
                }
                if let ArenaExprKind::Ident(module) = self.program.arena.expr_kind(base)
                    && let Some(module_call) =
                        lowered_module_call_args(module, name, &args_vec, self.module_call_plan(id))
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: self.prepared_cli_plan(&module_call, &args_vec),
                            op: module_call.op,
                            args: self.lower_module_argument_values(
                                &module_call.args,
                                slots,
                                current_function,
                                item_slot,
                            )?,
                            span,
                        }
                    ));
                }
                let positional = call_positional_arguments(&args_vec);
                if let ArenaExprKind::Ident(module) = self.program.arena.expr_kind(base)
                    && let Some(positional) = positional.as_ref()
                {
                    if module == "Path" && name == "parse_bytes" && positional.len() == 1 {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: None,
                                op: RuntimeOp::PathParseBytes,
                                args: positional
                                    .iter()
                                    .map(|arg| {
                                        self.lower_call_argument(arg, slots, current_function, item_slot)
                                            .map(Some)
                                    })
                                    .collect::<Option<Vec<_>>>()?,
                                span,
                            }
                        ));
                    }
                    if module == "map" && name == "empty" && positional.is_empty() {
                        return Some(push_build_row!(self, expr, BuildExprRow::EmptyMap));
                    }
                    // `set.empty()` and `set.from(items)` build the set the
                    // checker typed them as.
                    if module == "set"
                        && matches!(self.bodies.expr_types.get(&id), Some(Type::Set(_)))
                    {
                        if name == "empty" && positional.is_empty() {
                            return Some(self.list_as_set(Vec::new(), span));
                        }
                        if name == "from" && positional.len() == 1 {
                            let argument = &positional[0];
                            let items = self.lower_call_argument(argument, slots, current_function, item_slot)?;
                            if let crate::sema::arguments::ArgumentValueSource::Expression(source) = argument.source
                                && matches!(self.program.arena.expr_kind(source), ArenaExprKind::Collect { .. })
                                && let Some(ty @ Type::List(_)) = self.checked_expr_type(source)
                            {
                                // Materialize the checked list as an ordinary typed
                                // binding before using it as the method receiver.
                                let snapshot = slots.enter();
                                let slot = slots.reserve("set.from collected list");
                                let ty = self.canonicalize_checked_type(ty);
                                if !slots.record_checked_slot_type(slot, ty.clone()) {
                                    slots.exit(snapshot);
                                    return None;
                                }
                                let declaration = push_build_row!(self, stmt, super::BuildStmtRow::Let {
                                    slot, value: items, annotation: Some(ty),
                                });
                                let receiver = push_build_row!(self, expr, BuildExprRow::Param(slot));
                                let set = self.set_of_list(receiver, span);
                                let value = push_build_row!(self, stmt, super::BuildStmtRow::Value { value: set });
                                slots.exit(snapshot);
                                return Some(push_build_row!(self, expr, BuildExprRow::ValueBlock { body: vec![declaration, value], span }));
                            }
                            return Some(self.set_of_list(items, span));
                        }
                    }
                    if module == "hash"
                        && name == "verify_file"
                        && let Some(options) = lower_hash_verify_file_args(&args_vec)
                    {
                        return self.lower_hash_verify_file_call(
                            &options,
                            slots,
                            current_function,
                            item_slot,
                            span,
                        );
                    }
                    if let Some(script_call) = self.lower_script_module_call(
                        id,
                        &args_vec,
                        span,
                        slots,
                        current_function,
                        item_slot,
                    ) {
                        return Some(script_call);
                    }
                    if let Some(module_call) =
                        lowered_module_call_args(module, name, &args_vec, self.module_call_plan(id))
                    {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: self.prepared_cli_plan(&module_call, &args_vec),
                                op: module_call.op,
                                args: self.lower_module_argument_values(
                                    &module_call.args,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?,
                                span,
                            }
                        ));
                    }
                }
                if statically_resolved
                    || self.source_slot(base, slots).is_none()
                        && matches!(self.checked_expr_type(base), Some(Type::Module(_)))
                {
                    return None;
                }
                if !self.lowered_method_at(id, name) {
                    if name == "read_text"
                        && args_vec.is_empty()
                        && self.checked_path_method_arguments(id, &args_vec).is_some()
                    {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::PathReadText {
                                path: self.lower_expr(base, slots, current_function, item_slot,)?,
                                span,
                            }
                        ));
                    }
                    if name == "read_bytes"
                        && args_vec.is_empty()
                        && self.checked_path_method_arguments(id, &args_vec).is_some()
                    {
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::PathReadBytes {
                                path: self.lower_expr(base, slots, current_function, item_slot,)?,
                                span,
                            }
                        ));
                    }
                    if let ArenaExprKind::Ident(module) = self.program.arena.expr_kind(base)
                        && let Some(call_args) = lowered_module_call_args(
                            module,
                            name,
                            &args_vec,
                            self.module_call_plan(id),
                        )
                    {
                        let mut lowered = Vec::with_capacity(call_args.args.len());
                        for arg in call_args.args {
                            lowered.push(match arg {
                                Some(arg) => Some(self.lower_call_argument(
                                    &arg,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            });
                        }
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: None,
                                op: call_args.op,
                                args: lowered,
                                span,
                            }
                        ));
                    }
                    if let Some((op, operands)) =
                        self.path_method_module_operands(id, name, &args_vec)
                    {
                        let mut args = vec![Some(self.lower_expr(
                            base,
                            slots,
                            current_function,
                            item_slot,
                        )?)];
                        for operand in operands {
                            args.push(match operand {
                                Some(operand) => Some(self.lower_call_argument(
                                    &operand,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            });
                        }
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: None,
                                op,
                                args,
                                span,
                            }
                        ));
                    }
                    // A checked `Path` method that reaches here has no route. A
                    // dynamic call would find no such method at run time, so
                    // the call is refused now.
                    if self.checked_path_method_arguments(id, &args_vec).is_some() {
                        return None;
                    }
                    let args =
                        self.lower_call_args(&args_vec, slots, current_function, item_slot)?;
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::DynamicCall {
                            callee: self.lower_expr(callee, slots, current_function, item_slot,)?,
                            args,
                            span,
                        }
                    ));
                }
                // Recognize `<text>.starts_with(n)` / `.ends_with(n)` and lower to the
                // direct StrPredicate node (the bool-condition path then specializes it
                // into StrPredicateSlot/TrimStrPredicateSlot for slot/trim receivers).
                // A Path receiver compares whole components, so it takes the method
                // call below instead of the byte predicate.
                let str_predicate = match name.as_str().as_str() {
                    _ if matches!(
                        self.checked_expr_type(base).as_ref().map(Type::unvalidated),
                        Some(Type::Path)
                    ) =>
                    {
                        None
                    }
                    "starts_with" if args_vec.len() == 1 => Some(LoweredStrPredicate::StartsWith),
                    "ends_with" if args_vec.len() == 1 => Some(LoweredStrPredicate::EndsWith),
                    _ => None,
                };
                if let Some(predicate) = str_predicate
                    && let Some(positional) = call_positional_arguments(&args_vec)
                    && positional.len() == 1
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::StrPredicate {
                            receiver: self.lower_expr(base, slots, current_function, item_slot,)?,
                            predicate,
                            needle: self.lower_call_argument(
                                &positional[0],
                                slots,
                                current_function,
                                item_slot,
                            )?,
                            span,
                        }
                    ));
                }
                if let Some(script_call) = self.lower_script_method_call(
                    id,
                    base,
                    name,
                    &args_vec,
                    span,
                    slots,
                    current_function,
                    item_slot,
                ) {
                    return Some(script_call);
                }
                let method_args = self.checked_method_call_args(id, &args_vec).or_else(|| {
                    call_positional_arguments(&args_vec)
                        .map(|args| {
                            args.into_iter()
                                .map(|arg| {
                                    let ty = if arg.ty == Type::Unknown {
                                        Type::Any
                                    } else {
                                        arg.ty.clone()
                                    };
                                    (arg, ty)
                                })
                                .collect()
                        })
                })?;
                if !self.lowered_method_supported_for_receiver(base, name, method_args.len(), slots)
                {
                    return None;
                }
                let receiver = self.lower_expr(base, slots, current_function, item_slot)?;
                let mut bindings = Vec::new();
                let uint_key = crate::sema::builtin_templates::registered_uint_map_key(self.checked_expr_type(base).as_ref());
                let checked = method_args.iter().enumerate().any(|(position, (_, ty))| {
                    ty.has_unsigned_constraint() && !(uint_key && position == 0)
                });
                let (receiver, mut lowered_args) = if checked {
                    let slot = slots.reserve("method receiver");
                    bindings.push((receiver, slot));
                    let receiver = push_build_row!(self, expr, BuildExprRow::Param(slot));
                    let args: Vec<_> = method_args
                        .iter()
                        .enumerate()
                        .map(|(position, (arg, ty))| {
                            (arg.clone(), if uint_key && position == 0 { Type::Int } else { ty.clone() })
                        })
                        .collect();
                    let (values, argument_bindings) = self.lower_checked_call_arguments(
                        &args,
                        slots,
                        current_function,
                        item_slot,
                    )?;
                    bindings.extend(argument_bindings);
                    (receiver, values)
                } else {
                    (
                        receiver,
                            method_args.iter()
                                .map(|(arg, _)| self.lower_call_argument(arg, slots, current_function, item_slot))
                                .collect::<Option<Vec<_>>>()?,
                    )
                };
                if uint_key && let Some(value) = lowered_args.first_mut() {
                    *value = self
                        .require_ground_uint_key(*value, self.key_validation_span(method_args[0].0.source, method_args[0].0.span), slots);
                }
                if name.as_str().as_str() == "len"
                    && lowered_args.is_empty()
                    && matches!(self.checked_expr_type(base).as_ref().map(Type::unvalidated), Some(Type::Bytes))
                {
                    return Some(push_build_row!(self, expr, BuildExprRow::StrByteLen { receiver, span }));
                }
                if lowered_str_byte_op(&name.as_str(), &lowered_args) {
                    return Some(match name.as_str().as_str() {
                        "byte_len" => {
                            push_build_row!(self, expr, BuildExprRow::StrByteLen { receiver, span })
                        }
                        "byte_at" => {
                            let mut args = lowered_args.into_iter();
                            push_build_row!(
                                self,
                                expr,
                                BuildExprRow::StrByteAt {
                                    receiver,
                                    index: args.next().unwrap(),
                                    span,
                                }
                            )
                        }
                        _ => unreachable!(),
                    });
                }
                let value = push_build_row!(
                    self,
                    expr,
                    BuildExprRow::Method {
                        receiver,
                        name: name.as_str(),
                        args: lowered_args,
                        span
                    }
                );
                Some(self.wrap_argument_bindings(value, bindings, span))
            }
            ArenaExprKind::NullSafeField { base, name } => {
                let erased_kind = match self.checked_expr_type(base).as_ref().map(Type::unvalidated) {
                    Some(Type::Optional(inner) | Type::Result(inner, _)) => match inner.unvalidated() {
                        Type::Function(kind) => Some(*kind),
                        _ => None,
                    },
                    _ => None,
                };
                if slots.postfix_receivers.contains_key(&base)
                    && let Some(Type::Optional(payload) | Type::Result(payload, _)) = self.checked_expr_type(base)
                    && let Type::Module(exports) = payload.as_ref()
                    && let Some(ModuleExportType::Callable { sig, .. }) = exports.get(&name)
                {
                    let args = self.lower_function_call_args(
                        &args_vec,
                        Some(CheckedCallParameters::Ground(&sig.params)),
                        self.call_argument_slots(id),
                        None,
                        slots,
                        current_function,
                        item_slot,
                    )?;
                    let callee = self.lower_expr(callee, slots, current_function, item_slot)?;
                    return Some(push_build_row!(self, expr, BuildExprRow::DynamicCall { callee, args, span }));
                }
                if name == "call"
                    && let Some(kind) = erased_kind
                    && !self.bodies.statically_resolved_calls.contains(&id)
                {
                    let args = self.lower_call_args(&args_vec, slots, current_function, item_slot)?;
                    let callee = self.lower_postfix_receiver(base, slots, current_function, item_slot)?;
                    let call = push_build_row!(self, expr, BuildExprRow::DynamicCall { callee, args, span });
                    return Some(if kind == crate::sema::types::CallableKind::Proc {
                        push_build_row!(self, expr, BuildExprRow::ProcCallResult(call))
                    } else { call });
                }
                if name == "read_text"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathReadText {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "read_bytes"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathReadBytes {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "exists"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathExists {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "executable"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathExecutable {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "du"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathDu {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "metadata"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathMetadata {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "readlink"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathReadlink {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "resolve"
                    && args_vec.is_empty()
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathResolve {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            span,
                        }
                    ));
                }
                if name == "chmod"
                    && let Some(operands) = self.path_chmod_operands(id, &args_vec)
                {
                    let mut args = vec![Some(self.lower_postfix_receiver(
                        base,
                        slots,
                        current_function,
                        item_slot,
                    )?)];
                    for operand in operands {
                        args.push(match operand {
                            Some(operand) => Some(self.lower_call_argument(
                                &operand,
                                slots,
                                current_function,
                                item_slot,
                            )?),
                            None => None,
                        });
                    }
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::FsChmod,
                            args,
                            span,
                        }
                    ));
                }
                if name == "write_atomic"
                    && let Some((data, durability)) =
                        self.path_write_atomic_durability_args(id, &args_vec)
                {
                    let args = vec![
                        Some(self.lower_postfix_receiver(
                            base,
                            slots,
                            current_function,
                            item_slot,
                        )?),
                        Some(self.lower_call_argument(&data, slots, current_function, item_slot)?),
                        Some(self.lower_call_argument(&durability, slots, current_function, item_slot)?),
                    ];
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::FsWriteAtomic,
                            args,
                            span,
                        }
                    ));
                }
                if name == "write"
                    && let Some((data, mode)) = self.path_write_mode_args(id, &args_vec)
                {
                    let args = vec![
                        Some(self.lower_postfix_receiver(
                            base,
                            slots,
                            current_function,
                            item_slot,
                        )?),
                        Some(self.lower_call_argument(&data, slots, current_function, item_slot)?),
                        Some(self.lower_call_argument(&mode, slots, current_function, item_slot)?),
                    ];
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::FsWrite,
                            args,
                            span,
                        }
                    ));
                }
                if (name == "write" || name == "write_atomic")
                    && let Some(checked) = self.checked_path_method_arguments(id, &args_vec)
                {
                    let options = lower_path_write_args(&checked)?;
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathWrite {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            data: self.lower_call_argument(
                                &options.data,
                                slots,
                                current_function,
                                item_slot,
                            )?,
                            atomic: name == "write_atomic",
                            span,
                        }
                    ));
                }
                if name == "mkdir"
                    && let Some(checked) = self.checked_path_method_arguments(id, &args_vec)
                {
                    let options = lower_path_mkdir_args(&checked);
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathMkdir {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            parents: match options.parents {
                                Some(expr) => Some(self.lower_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            span,
                        }
                    ));
                }
                if name == "remove"
                    && let Some(options) = self
                        .checked_path_method_arguments(id, &args_vec)
                        .map(|args| lower_path_remove_args(&args))
                {
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathRemove {
                            path: self.lower_postfix_receiver(
                                base,
                                slots,
                                current_function,
                                item_slot
                            )?,
                            missing_ok: match options.missing_ok {
                                Some(expr) => Some(self.lower_call_argument(
                                    &expr,
                                    slots,
                                    current_function,
                                    item_slot,
                                )?),
                                None => None,
                            },
                            span,
                        }
                    ));
                }
                if let Some((op, operands)) = self.path_method_module_operands(id, name, &args_vec)
                {
                    let mut args = vec![Some(self.lower_postfix_receiver(
                        base,
                        slots,
                        current_function,
                        item_slot,
                    )?)];
                    for operand in operands {
                        args.push(match operand {
                            Some(operand) => Some(self.lower_call_argument(
                                &operand,
                                slots,
                                current_function,
                                item_slot,
                            )?),
                            None => None,
                        });
                    }
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op,
                            args,
                            span,
                        }
                    ));
                }
                // A checked `Path` method without a route is refused here
                // too, instead of becoming a dynamic call that fails when run.
                if !self.lowered_method_at(id, name)
                    && self.checked_path_method_arguments(id, &args_vec).is_some()
                {
                    return None;
                }
                let method_args = self.checked_method_call_args(id, &args_vec).or_else(|| {
                    call_positional_arguments(&args_vec)
                        .map(|args| {
                            args.into_iter()
                                .map(|arg| {
                                    let ty = if arg.ty == Type::Unknown {
                                        Type::Any
                                    } else {
                                        arg.ty.clone()
                                    };
                                    (arg, ty)
                                })
                                .collect()
                        })
                })?;
                if !self.lowered_method_at(id, name) {
                    if let ArenaExprKind::Ident(module) = self.program.arena.expr_kind(base)
                        && let Some(call_args) = lowered_module_call_args(
                            module,
                            name,
                            &args_vec,
                            self.module_call_plan(id),
                        )
                    {
                            let mut lowered = Vec::with_capacity(call_args.args.len());
                        for arg in call_args.args {
                            lowered.push(match arg {
                                    Some(arg) => Some(self.lower_call_argument(
                                        &arg,
                                        slots,
                                        current_function,
                                        item_slot,
                                    )?),
                                None => None,
                            });
                        }
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::ModuleCall {
                                call_plan: None,
                                op: call_args.op,
                                args: lowered,
                                span,
                            }
                        ));
                    }
                    let args =
                        self.lower_call_args(&args_vec, slots, current_function, item_slot)?;
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::DynamicCall {
                            callee: self.lower_expr(callee, slots, current_function, item_slot,)?,
                            args,
                            span,
                        }
                    ));
                }
                if !self.lowered_method_supported_for_receiver(base, name, method_args.len(), slots)
                {
                    return None;
                }
                let receiver =
                    self.lower_postfix_receiver(base, slots, current_function, item_slot)?;
                let uint_key = crate::sema::builtin_templates::registered_uint_map_key(self.checked_expr_type(base).as_ref());
                let args: Vec<_> = method_args
                    .iter()
                    .enumerate()
                    .map(|(position, (arg, ty))| {
                        (arg.clone(), if uint_key && position == 0 { Type::Int } else { ty.clone() })
                    })
                    .collect();
                let checked = args.iter().any(|(_, ty)| ty.has_unsigned_constraint());
                let mut bindings = Vec::new();
                let receiver = if checked {
                    let slot = slots.reserve("method receiver");
                    bindings.push((receiver, slot));
                    push_build_row!(self, expr, BuildExprRow::Param(slot))
                } else {
                    receiver
                };
                let (mut lowered_args, argument_bindings) = self.lower_checked_call_arguments(
                    &args,
                    slots,
                    current_function,
                    item_slot,
                )?;
                bindings.extend(argument_bindings);
                if uint_key && let Some(value) = lowered_args.first_mut() {
                    *value = self
                        .require_ground_uint_key(*value, self.key_validation_span(method_args[0].0.source, method_args[0].0.span), slots);
                }
                let value = push_build_row!(
                    self,
                    expr,
                    BuildExprRow::Method {
                        receiver,
                        name: name.as_str(),
                        args: lowered_args,
                        span
                    }
                );
                Some(self.wrap_argument_bindings(value, bindings, span))
            }
            ArenaExprKind::Ident(name) => {
                let positional = call_positional_arguments(&args_vec);
                if let Some(arity) = self.compact_tag_variant_arity(name) {
                    let positional = positional.as_ref()?;
                    if positional.len() != arity {
                        return None;
                    }
                    let types = self.compact_tag_variant_field_types(name)?;
                    self.record_tag_pattern_schema(name)?;
                    let typed = positional.iter().zip(types).map(|(arg, ty)| (arg.clone(), ty.clone())).collect::<Vec<_>>();
                    let (fields, bindings) = self.lower_checked_call_arguments(
                        &typed,
                        slots,
                        current_function,
                        item_slot,
                    )?;
                    let value = push_build_row!(
                        self,
                        expr,
                        BuildExprRow::Tag {
                            type_name: self.compact_tag_type_name(name)?,
                            wire: self.compact_tag_wire(name),
                            name: Arc::<str>::from(name.as_str().as_str()),
                            fields,
                        }
                    );
                    return Some(self.wrap_argument_bindings(value, bindings, span));
                }
                if self.bodies.checked_control_flow.result_constructors.get(&span) == Some(&crate::sema::check::CheckedResultConstructor::Err) {
                    let argument_slots = self.call_argument_slots(id)?;
                    if args_vec.len() == 1 && args_vec[0].name.is_none() && !args_vec[0].splice {
                        let value = self.lower_call_argument(
                            &args_vec[0],
                            slots,
                            current_function,
                            item_slot,
                        )?;
                        return Some(push_build_row!(
                            self,
                            expr,
                            BuildExprRow::Err { value, cause: None }
                        ));
                    }
                    let mut value = None;
                    let mut cause = None;
                    for (argument, &slot) in args_vec.iter().zip(argument_slots) {
                        let argument = self.lower_call_argument(
                            argument,
                            slots,
                            current_function,
                            item_slot,
                        )?;
                        if slot == 0 {
                            value = Some(argument);
                        } else {
                            cause = Some(argument);
                        }
                    }
                    let result = push_build_row!(
                        self,
                        expr,
                        BuildExprRow::Err {
                            value: value?,
                            cause
                        }
                    );
                    return Some(result);
                }
                if self.bodies.checked_control_flow.result_constructors.get(&span) == Some(&crate::sema::check::CheckedResultConstructor::Ok)
                    && let Some(positional) = positional.as_ref()
                {
                    let value = match positional.as_slice() {
                        [] => push_build_row!(self, expr, BuildExprRow::Unit),
                        [argument] => {
                            let value = self.lower_call_argument(
                                argument, slots, current_function, item_slot,
                            )?;
                            // The checker gives an authored list its contextual
                            // element type; retain that fact on the physical
                            // payload rather than inferring it from a consumer.
                            if let crate::sema::arguments::ArgumentValueSource::Expression(expression) = argument.source
                                && matches!(self.program.arena.expr_kind(expression), ArenaExprKind::List(_))
                                && let Some(ty @ Type::List(item)) = self.bodies.expr_types.get(&expression)
                                && item.as_ref() == &Type::Any
                            {
                                let mut scratch = self.scratch.borrow_mut();
                                if matches!(scratch.expressions[value.index()], BuildExprRow::List(_))
                                    && !scratch.record_producer_context(value, ty.clone())
                                {
                                    return None;
                                }
                            }
                            value
                        }
                        _ => return None,
                    };
                    return Some(push_build_row!(self, expr, BuildExprRow::Ok(value)));
                }
                if name == "range"
                    && self
                        .bodies
                        .checked_control_flow
                        .builtin_calls
                        .get(&span) == Some(&crate::sema::check::CheckedBuiltinCall::Range)
                    && let Some(positional) = positional.as_ref()
                {
                    let (start, end) = match positional.as_slice() {
                        [end] => (None, end),
                        [start, end] => (Some(start), end),
                        _ => return None,
                    };
                    let start = match start {
                        Some(start) => Some(self.lower_call_argument(start, slots, current_function, item_slot)?),
                        None => None,
                    };
                    let end = self.lower_call_argument(end, slots, current_function, item_slot)?;
                    return Some(self.lower_range_values(start, end, span).0);
                }
                if name == "Path"
                    && self.bodies.checked_control_flow.builtin_calls.get(&span) == Some(&crate::sema::check::CheckedBuiltinCall::Path)
                    && let Some(positional) = positional.as_ref()
                {
                    let [value] = positional.as_slice() else {
                        return None;
                    };
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::PathFrom {
                            value: self.lower_call_argument(value, slots, current_function, item_slot,)?,
                            span,
                        }
                    ));
                }
                if name == "env"
                    && self.bodies.checked_control_flow.builtin_calls.get(&span) == Some(&crate::sema::check::CheckedBuiltinCall::Environment)
                    && let Some(positional) = positional.as_ref()
                {
                    let [value] = positional.as_slice() else {
                        return None;
                    };
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::ModuleCall {
                            call_plan: None,
                            op: RuntimeOp::EnvGet,
                            args: vec![Some(self.lower_call_argument(
                                value,
                                slots,
                                current_function,
                                item_slot
                            )?)],
                            span,
                        }
                    ));
                }
                if self.expression_binding(callee).is_some() {
                    if self.bodies.statically_resolved_calls.contains(&id) {
                        return None;
                    }
                    let args =
                        self.lower_call_args(&args_vec, slots, current_function, item_slot)?;
                    return Some(push_build_row!(
                        self,
                        expr,
                        BuildExprRow::DynamicCall {
                            callee: self.lower_bare_ident(callee, name, slots)?,
                            args,
                            span,
                        }
                    ));
                }
                None
            }
            _ => None,
        }
    }
}
