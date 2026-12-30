use super::{
    ArenaCallArg, ArenaCallArgKind, ArenaExprKind, BuildExprId, BuildExprRow, BuildPatternRow,
    CallArgument, CheckedCallParameters, CompactLowerConstructProbe, DurationValue, ExprId, FxHashMap,
    LoweredArgumentValues, LoweredCallArg, LoweredFunctionKey, LoweredRecordEntry, Name, QualifiedName,
    PathValue, RuntimeOp, SlotScope, Span, Type, api_spec,
    compact_checked_type_is_concrete, compact_error_family_info,
};

pub(super) struct ExpandedPositionalSourceArguments {
    pub(super) arguments: Vec<ArenaCallArg>,
    pub(super) expanded_lists: Vec<ExprId>,
}

impl<'p> CompactLowerConstructProbe<'p, '_> {
    pub(super) fn validate_generic_rest_splices<T>(
        &mut self,
        call: ExprId,
        args: &[CallArgument<T>],
        rest_slot: usize,
    ) -> Option<()> {
        if !args.iter().any(|argument| argument.splice) {
            return Some(());
        }
        let argument_slots = if args.iter().any(|argument| argument.name.is_some()) {
            let Some(argument_slots) = self.call_argument_slots(call) else {
                let span = args
                    .iter()
                    .find(|argument| argument.splice)
                    .map_or(self.program.arena.expr_span(call), |argument| argument.span);
                self.last_blocker_detail = Some((
                    span,
                    "generic rest call has no checked argument slots".to_string(),
                ));
                return None;
            };
            Some(argument_slots)
        } else {
            None
        };
        let invalid = if args.iter().any(|argument| argument.name.is_some()) {
            first_invalid_generic_rest_splice(args, rest_slot, argument_slots)
        } else {
            let mut slot = 0usize;
            args.iter().enumerate().find_map(|(index, argument)| {
                if !argument.splice {
                    slot = slot.saturating_add(1).min(rest_slot);
                    return None;
                }
                if slot >= rest_slot {
                    return None;
                }
                let crate::sema::arguments::ArgumentValueSource::PositionalSplice(expression) =
                    argument.source
                else {
                    return Some(index);
                };
                let Some(items) = self.static_positional_list_items(expression) else {
                    return Some(index);
                };
                slot = slot.saturating_add(items.len()).min(rest_slot);
                None
            })
        };
        if let Some(index) = invalid {
            self.last_blocker_detail = Some((
                args[index].span,
                "generic positional splice must target the final rest parameter".to_string(),
            ));
            return None;
        }
        Some(())
    }

    fn static_positional_list_items(&self, expression: ExprId) -> Option<Vec<ExprId>> {
        let ArenaExprKind::List(elements) = self.program.arena.expr_kind(expression) else {
            return None;
        };
        let elements = self.program.arena.list_elements(elements).collect::<Vec<_>>();
        elements
            .iter()
            .all(|element| element.splice_span.is_none())
            .then(|| elements.into_iter().map(|element| element.value).collect())
    }

    pub(super) fn expand_static_positional_source_arguments(&self, args: &[ArenaCallArg]) -> ExpandedPositionalSourceArguments {
        if args.iter().any(|argument| matches!(argument.kind, ArenaCallArgKind::Named { .. } | ArenaCallArgKind::NamedSpread { .. })) { return ExpandedPositionalSourceArguments { arguments: args.to_vec(), expanded_lists: Vec::new() }; }
        let mut expanded = Vec::new();
        let mut expanded_lists = Vec::new();
        for argument in args {
            if let ArenaCallArgKind::Splice { value, .. } = argument.kind
                && let Some(items) = self.static_positional_list_items(value)
            {
                expanded_lists.push(value);
                expanded.extend(items.into_iter().map(|value| ArenaCallArg { kind: ArenaCallArgKind::Positional(value) }));
            } else { expanded.push(argument.clone()); }
        }
        ExpandedPositionalSourceArguments { arguments: expanded, expanded_lists }
    }

    pub(super) fn expand_static_positional_splices<T: Clone>(
        &self,
        args: &[CallArgument<T>],
        fixed_slots: usize,
    ) -> Option<Vec<CallArgument<T>>> {
        if args.iter().any(|argument| argument.name.is_some()) {
            return Some(args.to_vec());
        }
        let empty_literal_splice = |argument: &CallArgument<T>| {
            argument.splice && matches!(argument.source, crate::sema::arguments::ArgumentValueSource::PositionalSplice(expression)
                if self.static_positional_list_items(expression).is_some_and(|items| items.is_empty()))
        };
        let mut slot = 0usize;
        let mut has_static_prefix_splice = false;
        for argument in args {
            if slot >= fixed_slots && !empty_literal_splice(argument) {
                break;
            }
            if argument.splice {
                let crate::sema::arguments::ArgumentValueSource::PositionalSplice(expression) =
                    argument.source
                else {
                    return Some(args.to_vec());
                };
                let Some(items) = self.static_positional_list_items(expression) else {
                    return Some(args.to_vec());
                };
                has_static_prefix_splice = true;
                slot = slot.saturating_add(items.len()).min(fixed_slots);
            } else {
                slot = slot.saturating_add(1).min(fixed_slots);
            }
        }
        if !has_static_prefix_splice {
            return Some(args.to_vec());
        }
        let mut expanded = Vec::with_capacity(args.len());
        let mut slot = 0usize;
        for argument in args {
            if argument.splice && (slot < fixed_slots || empty_literal_splice(argument)) {
                let crate::sema::arguments::ArgumentValueSource::PositionalSplice(expression) =
                    argument.source
                else {
                    return None;
                };
                let items = self.static_positional_list_items(expression)?;
                let lowered_items = if let Some(lowered) = argument.lowered {
                    let scratch = self.scratch.borrow();
                    match &scratch.expressions[lowered.index()] {
                        BuildExprRow::List(items) => Some(items.clone()),
                        _ => return None,
                    }
                } else {
                    None
                };
                if lowered_items
                    .as_ref()
                    .is_some_and(|lowered_items| lowered_items.len() != items.len())
                {
                    return None;
                }
                for (index, item) in items.into_iter().enumerate() {
                    expanded.push(CallArgument {
                        name: None,
                        splice: false,
                        source: crate::sema::arguments::ArgumentValueSource::Expression(item),
                        ty: argument.ty.clone(),
                        span: self.program.arena.expr_span(item),
                        lowered: lowered_items.as_ref().map(|items| items[index]),
                    });
                    slot = slot.saturating_add(1).min(fixed_slots);
                }
            } else {
                expanded.push(argument.clone());
                if !argument.splice {
                    slot = slot.saturating_add(1).min(fixed_slots);
                }
            }
        }
        Some(expanded)
    }

    pub(super) fn source_call_arguments(&self, args: &[ArenaCallArg]) -> Option<Vec<CallArgument>> {
        args.iter()
            .map(|arg| {
                let (name, source, splice, span) = match arg.kind {
                    ArenaCallArgKind::Positional(expr) => (
                        None,
                        crate::sema::arguments::ArgumentValueSource::Expression(expr),
                        false,
                        self.program.arena.expr_span(expr),
                    ),
                    ArenaCallArgKind::Named { name, value, .. } => (
                        Some(name),
                        crate::sema::arguments::ArgumentValueSource::Expression(value),
                        false,
                        self.program.arena.expr_span(value),
                    ),
                    ArenaCallArgKind::Splice { value, span } => (
                        None,
                        crate::sema::arguments::ArgumentValueSource::PositionalSplice(value),
                        true,
                        self.program.arena.span(span),
                    ),
                    ArenaCallArgKind::NamedSpread { .. } => return None,
                };
                Some(CallArgument {
                    name,
                    splice,
                    source,
                    ty: Type::Unknown,
                    span,
                    lowered: None,
                })
            })
            .collect()
    }

    pub(super) fn lower_call_argument<T>(
        &mut self,
        argument: &CallArgument<T>,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        if let Some(value) = argument.lowered {
            return Some(value);
        }
        match argument.source {
            crate::sema::arguments::ArgumentValueSource::Expression(expr)
            | crate::sema::arguments::ArgumentValueSource::PositionalSplice(expr) => {
                self.lower_expr(expr, slots, current_function, item_slot)
            }
            crate::sema::arguments::ArgumentValueSource::RecordField { .. }
            | crate::sema::arguments::ArgumentValueSource::CheckedType => None,
        }
    }

    pub(super) fn lower_producer_call_argument(
        &mut self,
        argument: &CallArgument,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        if let Some(value) = argument.lowered { return Some(value); }
        match argument.source {
            crate::sema::arguments::ArgumentValueSource::Expression(expr)
            | crate::sema::arguments::ArgumentValueSource::PositionalSplice(expr) => {
                self.lower_producer_input_expr(expr, slots, current_function, item_slot)
            }
            crate::sema::arguments::ArgumentValueSource::RecordField { .. }
            | crate::sema::arguments::ArgumentValueSource::CheckedType => None,
        }
    }

    pub(super) fn lower_optional_call_argument(
        &mut self,
        argument: Option<&CallArgument>,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<Option<BuildExprId>> {
        match argument {
            Some(argument) => self
                .lower_call_argument(argument, slots, current_function, item_slot)
                .map(Some),
            None => Some(None),
        }
    }

    pub(super) fn lower_checked_call_values(
        &mut self,
        args: &[ExprId],
        types: &[Type],
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<(Vec<BuildExprId>, Vec<(BuildExprId, usize)>)> {
        if !types.iter().any(Type::has_unsigned_constraint) {
            return Some((
                self.lower_expr_ids(args, slots, current_function, item_slot)?,
                Vec::new(),
            ));
        }
        let mut fields = Vec::with_capacity(args.len());
        let mut bindings = Vec::with_capacity(args.len());
        // Evaluate authored operands before this call's parameter validation.
        for (arg, ty) in args.iter().zip(types) {
            let value = self.lower_expr(*arg, slots, current_function, item_slot)?;
            let slot = slots.reserve("checked call argument");
            bindings.push((value, slot));
            let value = push_build_row!(self, expr, BuildExprRow::Param(slot));
            fields.push(self.checked_unsigned_value(value, ty, self.program.arena.expr_span(*arg)));
        }
        Some((fields, bindings))
    }

    pub(super) fn lower_checked_call_arguments(
        &mut self,
        args: &[(CallArgument, Type)],
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<(Vec<BuildExprId>, Vec<(BuildExprId, usize)>)> {
        if !args.iter().any(|(_, ty)| ty.has_unsigned_constraint()) {
            return Some((
                args.iter()
                    .map(|(arg, _)| {
                        self.lower_call_argument(arg, slots, current_function, item_slot)
                    })
                    .collect::<Option<Vec<_>>>()?,
                Vec::new(),
            ));
        }
        let mut fields = Vec::with_capacity(args.len());
        let mut bindings = Vec::new();
        for (arg, ty) in args {
            let value = self.lower_call_argument(arg, slots, current_function, item_slot)?;
            let slot = slots.reserve("checked call argument");
            bindings.push((value, slot));
            let mut value = push_build_row!(self, expr, BuildExprRow::Param(slot));
            if ty.has_unsigned_constraint() {
                value = self.checked_unsigned_value(value, ty, arg.span);
            }
            fields.push(value);
        }
        Some((fields, bindings))
    }

    pub(super) fn lower_expr_ids(
        &mut self,
        ids: &[ExprId],
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<Vec<BuildExprId>> {
        let mut lowered = Vec::with_capacity(ids.len());
        for id in ids {
            lowered.push(self.lower_expr(*id, slots, current_function, item_slot)?);
        }
        Some(lowered)
    }

    pub(super) fn lower_call_args<T>(
        &mut self,
        args: &[CallArgument<T>],
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<Vec<LoweredCallArg>> {
        let mut lowered = Vec::with_capacity(args.len());
        for arg in args {
            if arg.name.is_some() {
                return None;
            }
            let value = self.lower_call_argument(arg, slots, current_function, item_slot)?;
            lowered.push(if arg.splice {
                LoweredCallArg::Splice(value)
            } else {
                LoweredCallArg::Single(value)
            });
        }
        Some(lowered)
    }

    fn record_prepared_callable_type(
        &mut self,
        value: BuildExprId,
        ty: Type,
        slots: &mut SlotScope,
        slot: Option<usize>,
        span: Span,
    ) -> Option<()> {
        let ty = self.canonicalize_checked_type(ty);
        if !ty.contains_typed_callable() {
            return Some(());
        }
        if let Some(slot) = slot
            && !slots.record_checked_slot_type(slot, ty.clone())
        {
            self.last_blocker_detail = Some((
                span,
                "prepared argument conflicts with its checked callable slot type".to_string(),
            ));
            return None;
        }
        if !self
            .scratch
            .borrow_mut()
            .record_checked_expr_type(value, ty)
        {
            self.last_blocker_detail = Some((
                span,
                "prepared argument row conflicts with its checked callable type".to_string(),
            ));
            return None;
        }
        Some(())
    }

    /// Save each source entry once and project a spread's visible fields before
    /// beginning the next entry. Slots preserve this order when a callable's
    /// parameter order differs from its written argument order.
    pub(super) fn lower_expanded_argument_values(
        &mut self,
        expanded: &[crate::sema::arguments::ExpandedArgument],
        constructor: Option<ExprId>,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<LoweredArgumentValues> {
        use crate::sema::arguments::ArgumentValueSource;
        let mut bindings = Vec::new();
        let mut arguments = Vec::with_capacity(expanded.len());
        let mut record_entry = None;
        for (index, arg) in expanded.iter().enumerate() {
            let span = match arg.value {
                ArgumentValueSource::Expression(expr) => self.program.arena.expr_span(expr),
                _ => arg.span,
            };
            let value = match arg.value {
                ArgumentValueSource::Expression(expr)
                | ArgumentValueSource::PositionalSplice(expr) => {
                    record_entry = None;
                    let contextual = constructor.and_then(|constructor| {
                        self.bodies.resolved_type_expressions.instantiations.get(&constructor)?;
                        let Type::Record(fields) = self.bodies.expr_types.get(&constructor)? else { return None };
                        let field = arg.name.or_else(|| self.bodies.record_constructor_fields.get(&constructor)?.get(index).copied())?;
                        let literal = crate::sema::constants::LiteralConstant::analyze(&self.program.arena, expr, &FxHashMap::default())?;
                        let contextual = literal.clone().in_type(fields.get(&field)?);
                        (contextual != literal).then_some(contextual)
                    });
                    match contextual {
                        Some(literal) => self.lower_record_default(&literal)?,
                        None if matches!(self.program.arena.expr_kind(expr), ArenaExprKind::Ident(_)) => {
                            self.lower_producer_input_expr(expr, slots, current_function, item_slot)?
                        }
                        None => self.lower_expr(expr, slots, current_function, item_slot)?,
                    }
                }
                ArgumentValueSource::RecordField { record, field } => {
                    let base = match record_entry {
                        Some((entry, value)) if entry == arg.entry_index => value,
                        _ => {
                            let value =
                                self.lower_expr(record, slots, current_function, item_slot)?;
                            let record_ty = self
                                .bodies
                                .expr_types
                                .get(&record)
                                .filter(|ty| compact_checked_type_is_concrete(ty))
                                .cloned()
                                .or_else(|| self.checked_expr_type(record))?;
                            let slot = slots.reserve("named spread record");
                            bindings.push((value, slot));
                            let value = push_build_row!(self, expr, BuildExprRow::Param(slot));
                            self.record_prepared_callable_type(
                                value,
                                record_ty,
                                slots,
                                Some(slot),
                                self.program.arena.expr_span(record),
                            )?;
                            record_entry = Some((arg.entry_index, value));
                            value
                        }
                    };
                    // The record is bound where the spread is written, which
                    // fixes when it is evaluated. Reading a field of the
                    // bound record has no effect and cannot fail, so the
                    // field is read where it is passed: a binding of its own
                    // would nest one level per field, and every pass over
                    // the lowered program recurses through that nesting.
                    let value = push_build_row!(
                        self,
                        expr,
                        BuildExprRow::Field {
                            base,
                            name: field,
                            span: arg.span
                        }
                    );
                    self.record_prepared_callable_type(
                        value,
                        arg.ty.clone(),
                        slots,
                        None,
                        arg.span,
                    )?;
                    arguments.push(CallArgument {
                        name: arg.name,
                        splice: false,
                        source: arg.value,
                        ty: arg.ty.clone(),
                        span,
                        lowered: Some(value),
                    });
                    continue;
                }
                ArgumentValueSource::CheckedType => {
                    unreachable!("checked types are not lowered as source arguments")
                }
            };
            if let ArgumentValueSource::Expression(expression) = arg.value
                && matches!(self.program.arena.expr_kind(expression), ArenaExprKind::List(_))
                && matches!(arg.ty, Type::List(_))
                && compact_checked_type_is_concrete(&arg.ty)
                && constructor.is_some_and(|call| self.checked_invocation(&crate::sema::schemes::InstantiationSite::call(call)).is_some())
            {
                let ty = self.canonicalize_checked_type(arg.ty.clone());
                if !self.scratch.borrow_mut().record_producer_context(value, ty) { return None; }
            }
            if let ArgumentValueSource::Expression(expression) = arg.value {
                self.record_empty_set_context(expression, value, &arg.ty)?;
            }
            let slot = slots.reserve("call argument");
            bindings.push((value, slot));
            let value = push_build_row!(self, expr, BuildExprRow::Param(slot));
            self.record_prepared_callable_type(
                value,
                arg.ty.clone(),
                slots,
                Some(slot),
                arg.span,
            )?;
            arguments.push(CallArgument {
                name: arg.name,
                splice: matches!(arg.value, ArgumentValueSource::PositionalSplice(_)),
                source: arg.value,
                ty: arg.ty.clone(),
                span,
                lowered: Some(value),
            });
        }
        Some(LoweredArgumentValues { arguments, bindings })
    }

    pub(super) fn types_its_record_field(&self, value: ExprId, field: &Type) -> bool {
        match self.program.arena.expr_kind(value) {
            ArenaExprKind::List(_) | ArenaExprKind::Record(_) => true,
            ArenaExprKind::Null | ArenaExprKind::Bool(..) | ArenaExprKind::Int(..) | ArenaExprKind::Float(..)
            | ArenaExprKind::Duration(..) | ArenaExprKind::Str(..) | ArenaExprKind::PathStr(..) | ArenaExprKind::Bytes(..)
            | ArenaExprKind::FmtString(..) | ArenaExprKind::PathFmtString(..) | ArenaExprKind::Ident(..)
            | ArenaExprKind::Field { .. } | ArenaExprKind::Index { .. } | ArenaExprKind::Unary { .. }
            | ArenaExprKind::Binary { .. } | ArenaExprKind::Call { .. } | ArenaExprKind::Try(..) => {
                self.checked_expr_type(value).is_some_and(|ty| !ty.contains_any() || ty == *field)
                    || self.bodies.api_calls.get(&value).is_some_and(|call| call.sig.op == RuntimeOp::SetEmpty)
            }
            ArenaExprKind::Regex(..) | ArenaExprKind::Item | ArenaExprKind::NullSafeField { .. } | ArenaExprKind::Slice { .. } | ArenaExprKind::EnvString(..)
            | ArenaExprKind::EnvPathList | ArenaExprKind::GlobStr(..) | ArenaExprKind::ListComp { .. } | ArenaExprKind::MapComp { .. } | ArenaExprKind::If { .. }
            | ArenaExprKind::Match { .. } | ArenaExprKind::PatternTest { .. } | ArenaExprKind::PatternCondition { .. } | ArenaExprKind::ValuePipelineCall { .. } | ArenaExprKind::Pipeline { .. }
            | ArenaExprKind::StructuredPipeline { .. } | ArenaExprKind::Run(..) | ArenaExprKind::Spawn(..) | ArenaExprKind::Wait(..) | ArenaExprKind::Capture(..)
            | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(..) | ArenaExprKind::Require { .. } | ArenaExprKind::Convert { .. } | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. } | ArenaExprKind::Retry { .. } | ArenaExprKind::ValueBlock(..) | ArenaExprKind::ErrorContext { .. } | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. } | ArenaExprKind::ResourceScope { .. } => false,
        }
    }

    pub(super) fn record_empty_set_context(&self, expression: ExprId, value: BuildExprId, ty: &Type) -> Option<()> {
        if self.bodies.api_calls.get(&expression).is_none_or(|call| call.sig.op != RuntimeOp::SetEmpty)
            || !matches!(ty, Type::Set(_))
            || !compact_checked_type_is_concrete(ty)
        { return Some(()); }
        let ty = self.canonicalize_checked_type(ty.clone());
        let mut scratch = self.scratch.borrow_mut();
        (!matches!(scratch.expressions[value.index()], BuildExprRow::ModuleCall { op: RuntimeOp::SetEmpty, .. })
            || scratch.record_producer_context(value, ty)).then_some(())
    }

    /// Sequence slot initialization around an ordinary value expression.
    pub(super) fn wrap_argument_bindings(
        &mut self,
        mut value: BuildExprId,
        bindings: Vec<(BuildExprId, usize)>,
        span: Span,
    ) -> BuildExprId {
        for (subject, slot) in bindings.into_iter().rev() {
            let pattern = push_build_row!(self, pattern, BuildPatternRow::Bind { slot });
            value = push_build_row!(
                self,
                expr,
                BuildExprRow::MatchExpr {
                    value: subject,
                    arms: vec![(pattern, None, value)],
                    span,
                }
            );
        }
        value
    }

    /// Gives `call` the bound values themselves when its operands are exactly
    /// the bindings in their written order, each read once: the call then
    /// evaluates them in that order anyway, and no slot has to hold them. A
    /// path written in the call keeps its slot, where the verifier proves that
    /// a `RelPath` parameter gets a relative one.
    fn pass_bound_operands(&mut self, call: BuildExprId, bindings: &[(BuildExprId, usize)]) -> bool {
        let scratch = &mut *self.scratch.borrow_mut();
        if bindings.iter().any(|(value, _)| matches!(scratch.expressions[value.index()], BuildExprRow::Path(_) | BuildExprRow::PathFmtString { .. })) {
            return false;
        }
        let mut bound = bindings.iter();
        let mut reads_next = |operand: BuildExprId| {
            matches!((bound.next(), &scratch.expressions[operand.index()]), (Some((_, slot)), BuildExprRow::Param(read)) if slot == read)
        };
        let ordered = match &scratch.expressions[call.index()] {
            BuildExprRow::Call { args, .. } | BuildExprRow::DirectPureCall { args, .. } => args.iter().all(|argument| match argument {
                LoweredCallArg::Default(_) => true,
                LoweredCallArg::Single(value) => reads_next(*value),
                LoweredCallArg::Splice(_) => false,
            }),
            BuildExprRow::ModuleCall { args, .. } => args.iter().flatten().all(|&value| reads_next(value)),
            BuildExprRow::Method { receiver, args, .. } => reads_next(*receiver) && args.iter().all(|&value| reads_next(value)),
            _ => false,
        };
        if !ordered || bound.next().is_some() {
            return false;
        }
        let mut values = bindings.iter().map(|&(value, _)| value);
        let mut pass = |operand: &mut BuildExprId| *operand = values.next().expect("each operand reads one binding");
        match &mut scratch.expressions[call.index()] {
            BuildExprRow::Call { args, .. } | BuildExprRow::DirectPureCall { args, .. } => {
                for argument in args {
                    if let LoweredCallArg::Single(value) = argument { pass(value); }
                }
            }
            BuildExprRow::ModuleCall { args, .. } => args.iter_mut().flatten().for_each(pass),
            BuildExprRow::Method { receiver, args, .. } => {
                pass(receiver);
                args.iter_mut().for_each(pass);
            }
            _ => unreachable!("only a call has ordered operands"),
        }
        true
    }

    pub(super) fn lower_named_spread_call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: crate::syntax::arena::ArenaRange,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<BuildExprId> {
        use crate::sema::arguments::expand_named_arguments;
        let expanded =
            expand_named_arguments(self.program, self.program.arena.call_args(args), |expr| {
                self.bodies
                    .expr_types
                    .get(&expr)
                    .filter(|ty| compact_checked_type_is_concrete(ty))
                    .cloned()
                    .or_else(|| self.checked_expr_type(expr))
            })
            .ok()?;
        let mut bindings = Vec::new();
        let mut overrides = Vec::new();
        let receiver = match self.program.arena.expr_kind(callee) {
            ArenaExprKind::Field { base, name } => Some((base, name, false)),
            // An explicit Result hop must propagate the receiver failure before
            // preparing any named arguments. Optional hops are already guarded
            // by their enclosing match.
            ArenaExprKind::NullSafeField { base, name }
                if !slots.postfix_receivers.contains_key(&base)
                    // The value of a callable record field is bound below.
                    && matches!(self.checked_expr_type(base), Some(Type::Result(ok, _))
                        if !matches!(*ok, Type::Record(_)) || !self.bodies.typed_callable_calls.contains_key(&id)) =>
            {
                Some((base, name, true))
            }
            _ => None,
        };
        if let Some((base, name, guarded_result)) = receiver {
            let module_call = self.expression_binding(base)
                .and_then(|binding| self.bodies.resolved_bindings.declarations.get(&binding))
                .is_some_and(|declaration| declaration.global && matches!(declaration.kind, super::BindingKind::Module(_)))
                && self.bodies.selected_function_calls.get(&id).is_some_and(|target| target.namespace.is_some())
                && !self.bodies.typed_callable_calls.contains_key(&id)
                && !self.bodies.scheme_callable_calls.contains_key(&crate::sema::schemes::InstantiationSite::call(id))
                && !self.declarations.static_callable_aliases.contains_key(&self.program.arena.expr_span(callee));
            let namespace = !guarded_result && (self
                .resolved_compact_error_family_key(base)
                .and_then(|key| compact_error_family_info(self.declarations, key))
                .is_some()
                || matches!(self.checked_expr_type(base), Some(Type::ErrorFamily(_)))
                || module_call
                || matches!(self.program.arena.expr_kind(base), ArenaExprKind::Ident(_) if self.source_slot(base, slots).is_none() && matches!(self.checked_expr_type(base), Some(Type::Module(_))))
                || matches!(self.program.arena.expr_kind(base), ArenaExprKind::Ident(_) if self.source_slot(base, slots).is_none()
                    && self.bodies.selected_function_calls.get(&id).and_then(|target| Some(QualifiedName::new(target.namespace?, target.name)))
                        .is_some_and(|qualified| self.scope.link(qualified).is_some()))
                || matches!(self.program.arena.expr_kind(base), ArenaExprKind::Ident(module) if self.source_slot(base, slots).is_none() && (module == "Path" || api_spec().module(&module.as_str()).is_some() || self.declarations.error_families_by_name.contains_key(&module)))
                || self
                    .bodies
                    .resolved_type_expressions
                    .instantiations
                    .contains_key(&id));
            if !namespace {
                // Explicit Result hops and implicit calls to methods not
                // defined on Result use the Ok payload before arguments run.
                let unwrapped = match self.checked_expr_type(base) {
                    Some(Type::Result(ok, _))
                        if guarded_result || api_spec()
                            .method_overloads(crate::modules::MethodReceiver::Result, &name.as_str())
                            .is_none() =>
                    {
                        Some(*ok)
                    }
                    _ => None,
                };
                let receiver = if unwrapped.is_some() {
                    self.lower_postfix_receiver(base, slots, current_function, item_slot)?
                } else {
                    self.lower_expr(base, slots, current_function, item_slot)?
                };
                let slot = slots.reserve("call receiver");
                let alias_receiver = self.declarations.static_callable_aliases
                    .get(&self.program.arena.expr_span(callee))
                    .filter(|alias| alias.method_call)
                    .cloned()
                    .map(|alias| self.canonical_alias_signature(alias.signature, alias.kind));
                let receiver_type = match unwrapped {
                    Some(ok) => Some(ok).filter(compact_checked_type_is_concrete),
                    None => self.concrete_checked_type(base),
                };
                if let Some(ty) = alias_receiver.or(receiver_type)
                    && !slots.record_checked_slot_type(slot, ty)
                {
                    return None;
                }
                bindings.push((receiver, slot));
                let bound = push_build_row!(self, expr, BuildExprRow::Param(slot));
                overrides.push((base, slots.postfix_receivers.insert(base, bound)));
            }
        }
        // A typed call's callee may be any expression; it is evaluated before
        // the argument entries, like a method's receiver.
        if self.bodies.typed_callable_calls.contains_key(&id)
            && !matches!(
                self.program.arena.expr_kind(callee),
                ArenaExprKind::Ident(_) | ArenaExprKind::Field { .. }
            )
        {
            let Some(ty @ Type::Callable(_)) = self.bodies.expr_types.get(&callee).cloned() else {
                return None;
            };
            let value = self.lower_expr(callee, slots, current_function, item_slot)?;
            let slot = slots.reserve("typed callee");
            if !slots.record_checked_slot_type(slot, ty) {
                return None;
            }
            bindings.push((value, slot));
            let bound = push_build_row!(self, expr, BuildExprRow::Param(slot));
            overrides.push((callee, slots.postfix_receivers.insert(callee, bound)));
        }
        let lowered =
            self.lower_expanded_argument_values(&expanded, Some(id), slots, current_function, item_slot);
        let result = (|| {
            let lowered = lowered?;
            bindings.extend(lowered.bindings);
            let value = self.lower_call(
                id,
                callee,
                args,
                Some(&lowered.arguments),
                slots,
                current_function,
                item_slot,
            )?;
            if !expanded.iter().any(|argument| argument.ty.contains_typed_callable())
                && self.pass_bound_operands(value, &bindings)
            {
                return Some(value);
            }
            Some(self.wrap_argument_bindings(
                value,
                bindings,
                self.program.arena.expr_span(id),
            ))
        })();
        for (expr, previous) in overrides.into_iter().rev() {
            if let Some(previous) = previous {
                slots.postfix_receivers.insert(expr, previous);
            } else {
                slots.postfix_receivers.remove(&expr);
            }
        }
        result
    }

    /// The checker's binding of a user callable call's source entries to
    /// parameter slots.
    pub(super) fn call_argument_slots(&self, call: ExprId) -> Option<&'p [usize]> {
        self.bodies
            .argument_bindings
            .get(&self.program.arena.expr_span(call))
            .map(|binding| binding.argument_slots.as_slice())
    }

    /// Arrange named entries in their checked slots. Named calls evaluate their
    /// entries in source order before reaching here, so slot order is free.
    pub(super) fn lower_function_call_args<T>(
        &mut self,
        args: &[CallArgument<T>],
        params: Option<CheckedCallParameters<'_>>,
        argument_slots: Option<&[usize]>,
        definition: Option<(LoweredFunctionKey, usize)>,
        slots: &mut SlotScope,
        current_function: Option<Name>,
        item_slot: Option<usize>,
    ) -> Option<Vec<LoweredCallArg>> {
        if !args
            .iter()
            .any(|arg| arg.name.is_some())
        {
            return self.lower_call_args(args, slots, current_function, item_slot);
        }
        let argument_slots = argument_slots?;
        if argument_slots.len() != args.len()
            || params.is_some_and(|params| {
                argument_slots.iter().any(|&slot| slot >= params.len())
            })
        {
            return None;
        }
        let max_slot = argument_slots.iter().copied().max()?;
        if params.is_none() && max_slot >= args.len() {
            return None;
        }
        let slot_count = max_slot.checked_add(1)?;
        let mut by_slot = vec![Vec::new(); slot_count];
        for (arg, &slot) in args.iter().zip(argument_slots) { by_slot[slot].push(arg); }
        let mut values = Vec::new();
        for (slot, entries) in by_slot.into_iter().enumerate() {
            if entries.is_empty() {
                if params?.is_rest(slot)? {
                    continue;
                }
                values.push(LoweredCallArg::Default(slot + definition.map_or(0, |(_, skip)| skip)));
                continue;
            }
            for arg in entries {
                let value = self.lower_call_argument(arg, slots, current_function, item_slot)?;
                values.push(if arg.splice {
                    LoweredCallArg::Splice(value)
                } else {
                    LoweredCallArg::Single(value)
                });
            }
        }
        Some(values)
    }

    pub(super) fn lower_record_default(
        &mut self,
        value: &crate::sema::constants::LiteralConstant,
    ) -> Option<BuildExprId> {
        use crate::sema::constants::LiteralConstant as C;
        let row = match value {
            C::Regex(_) | C::Tag { .. } => {
                BuildExprRow::PreparedConstant(super::lower_prepared_literal(value, Some(&self.declarations.wire_enums))?)
            }
            C::Null => BuildExprRow::Null,
            C::Bool(value) => BuildExprRow::Bool(*value),
            C::Int(value) => BuildExprRow::Int(*value),
            C::Float(value) => BuildExprRow::Float(crate::runtime::value::FloatValue::new(
                f64::from_bits(*value),
            )),
            C::Duration(millis) => BuildExprRow::Duration(DurationValue { millis: *millis }),
            C::Str(value) => BuildExprRow::Str(value.clone()),
            C::Bytes(value) => BuildExprRow::Bytes(value.clone()),
            C::Path(value) => BuildExprRow::Path(PathValue::from_text(value).ok()?),
            C::EmptyMap => BuildExprRow::EmptyMap,
            C::Map(values) if values.is_empty() => BuildExprRow::EmptyMap,
            C::Map(_) | C::Set(_) => BuildExprRow::PreparedConstant(super::lower_prepared_literal(value, Some(&self.declarations.wire_enums))?),
            C::List(values) => BuildExprRow::List(
                values
                    .iter()
                    .map(|value| self.lower_record_default(value))
                    .collect::<Option<Vec<_>>>()?,
            ),
            C::Record(values) => BuildExprRow::Record(
                values
                    .iter()
                    .map(|(name, value)| {
                        Some(LoweredRecordEntry::Field(
                            *name,
                            self.lower_record_default(value)?,
                        ))
                    })
                    .collect::<Option<Vec<_>>>()?,
            ),
        };
        Some(push_build_row!(self, expr, row))
    }
}

fn first_invalid_generic_rest_splice<T>(
    args: &[CallArgument<T>],
    rest_slot: usize,
    argument_slots: Option<&[usize]>,
) -> Option<usize> {
    let has_named = args.iter().any(|argument| argument.name.is_some());
    if has_named && argument_slots.is_none_or(|slots| slots.len() != args.len()) {
        return args.iter().position(|argument| argument.splice);
    }
    args.iter().enumerate().find_map(|(index, argument)| {
        if !argument.splice {
            return None;
        }
        let targets_rest = if has_named {
            argument_slots.and_then(|slots| slots.get(index)) == Some(&rest_slot)
        } else {
            index >= rest_slot
        };
        (!targets_rest).then_some(index)
    })
}

#[cfg(test)]
mod named_spread_lowering_tests {
    use super::*;

    #[test]
    fn named_spread_lowering_reuses_inputs_and_checked_slots() {
        let mut source = String::new();
        for index in 0..2_048 {
            source.push_str(&format!("let unrelated_{index} = {index}\n"));
        }
        source.push_str(
            "type Options = {x: Int, y: Int, z: Int}\nlet result = Options(x: 1, ...{y: 2, z: 3})\n",
        );
        let entry_source = crate::loader::entry_source_from_text(
            "named-spread-build-rows.xsh",
            source.to_string(),
        );
        let source_id = entry_source.source_id;
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(
            "named-spread-build-rows.xsh",
            entry_source,
            Vec::new(),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let declarations = crate::sema::check::Checker::check_compact_declarations(
            &parsed.arena,
            &sources,
            source_id,
        );
        assert!(
            declarations.diagnostics.is_empty(),
            "{:?}",
            declarations.diagnostics
        );

        let (call, callee, args) = (0..parsed.arena.arena.expr_tags.len())
            .map(ExprId::from_index)
            .find_map(|id| match parsed.arena.arena.expr_kind(id) {
                ArenaExprKind::Call { callee, args }
                    if matches!(parsed.arena.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name == "Options")
                        && parsed
                        .arena
                        .arena
                        .call_args(args)
                        .iter()
                        .any(|arg| matches!(arg.kind, ArenaCallArgKind::NamedSpread { .. })) =>
                {
                    Some((id, callee, args))
                }
                _ => None,
            })
            .expect("the fixture contains a named-spread call");
        let source_args = parsed.arena.arena.call_args(args);
        let named_span = source_args
            .iter()
            .find_map(|arg| match arg.kind {
                ArenaCallArgKind::Named { value, span, .. } => {
                    Some((parsed.arena.arena.span(span), parsed.arena.arena.expr_span(value)))
                }
                _ => None,
            })
            .expect("the call contains a named value");
        assert_ne!(named_span.0, named_span.1);
        let (spread_span, spread_expr) = source_args
            .iter()
            .find_map(|arg| match arg.kind {
                ArenaCallArgKind::NamedSpread { value, span } => {
                    Some((parsed.arena.arena.span(span), value))
                }
                _ => None,
            })
            .expect("the call contains a spread");
        let expanded = crate::sema::arguments::expand_named_arguments(
            &parsed.arena,
            source_args,
            |expr| declarations.bodies.expr_types.get(&expr).cloned(),
        )
        .expect("the checker supplied a finite spread type");
        let expression_count = parsed.arena.arena.expr_tags.len();
        let arena_retained_bytes = parsed.arena.stats().retained_bytes;
        let expression_type_storage_bytes = declarations.bodies.expr_types.capacity()
            * std::mem::size_of::<(ExprId, Type)>();
        assert!(declarations.bodies.expr_types.len() >= 2_048);
        assert!(expression_type_storage_bytes > 0);
        let mut probe = CompactLowerConstructProbe {
            program: &parsed.arena,
            scope: std::rc::Rc::new(super::super::CompactRootScope::whole_program(
                &parsed.arena,
            )),
            declarations: &declarations,
            qualified_schemes: &declarations.function_schemes,
            bodies: &declarations.bodies,
            source: &source,
            sources: Some(&sources),
            current_namespace: None,
            functions: None,
            top_level_known: Default::default(),
            output: super::super::CompactLowerConstructProbeOutput::default(),
            last_blocker_detail: None,
            stdlib_linkage: super::super::StdlibLowerLinkage::Local,
            function_defs: std::rc::Rc::new(std::cell::RefCell::new(None)),
            scratch: std::rc::Rc::new(std::cell::RefCell::new(
                super::super::BuildScratch::default(),
            )),
            global_bindings: None,
            pass_memo: Default::default(),
        };
        crate::mem_track::enable_tracking();
        crate::mem_track::begin_stage();
        let lowered_call = probe.lower_named_spread_call(
            call,
            callee,
            args,
            &mut SlotScope::default(),
            None,
            None,
        );
        let traffic = crate::mem_track::end_stage();
        assert!(lowered_call.is_some(), "the spread constructor lowers");
        assert!(traffic.tracking_active, "the test allocator tracks requests");
        assert!(traffic.alloc_count > 0, "the test allocator observed requests");
        // A program clone copies these unrelated arena tables, and a body-facts
        // clone copies the expression-type map. This three-field call needs only
        // a few rows, so either clone exceeds the conservative bound.
        let allocation_limit = (arena_retained_bytes / 2).min(expression_type_storage_bytes / 4);
        assert!(
            traffic.alloc_bytes < allocation_limit,
            "named-spread lowering allocated {} bytes (limit {}, arena {}, expression types {})",
            traffic.alloc_bytes,
            allocation_limit,
            arena_retained_bytes,
            expression_type_storage_bytes,
        );
        let lowered = probe
            .lower_expanded_argument_values(&expanded, None, &mut SlotScope::default(), None, None)
            .expect("expanded entries lower");

        assert_eq!(parsed.arena.arena.expr_tags.len(), expression_count);
        assert_eq!(lowered.arguments.len(), 3);
        assert_eq!(lowered.bindings.len(), 2);
        assert_eq!(lowered.arguments[0].span, named_span.1);
        let reversed_slots = [2, 1, 0];
        let reordered = probe
            .lower_function_call_args(
                &lowered.arguments,
                None,
                Some(&reversed_slots),
                None,
                &mut SlotScope::default(),
                None,
                None,
            )
            .expect("fully supplied named arguments do not need a ground signature");
        for (actual, expected) in reordered.iter().zip(
            lowered
                .arguments
                .iter()
                .rev()
                .map(|argument| argument.lowered.expect("argument is pre-lowered")),
        ) {
            assert!(matches!(actual, LoweredCallArg::Single(value) if *value == expected));
        }
        assert!(probe
            .lower_function_call_args(
                &lowered.arguments,
                None,
                Some(&[0]),
                None,
                &mut SlotScope::default(),
                None,
                None,
            )
            .is_none());
        assert!(probe
            .lower_function_call_args(
                &lowered.arguments,
                None,
                Some(&[usize::MAX, 0, 1]),
                None,
                &mut SlotScope::default(),
                None,
                None,
            )
            .is_none());
        let spread_arguments = lowered.arguments.iter().skip(1).collect::<Vec<_>>();
        assert!(spread_arguments.iter().all(|argument| argument.span == spread_span));
        assert!(spread_arguments.iter().all(|argument| matches!(
            argument.source,
            crate::sema::arguments::ArgumentValueSource::RecordField { record, .. }
                if record == spread_expr
        )));
        let scratch = probe.scratch.borrow();
        let field_bases = spread_arguments
            .iter()
            .map(|argument| {
                let id = argument.lowered.expect("spread projection is pre-lowered");
                let BuildExprRow::Field { base, .. } = &scratch.expressions[id.index()] else {
                    panic!("spread projection is a lowered field row")
                };
                *base
            })
            .collect::<Vec<_>>();
        assert_eq!(field_bases[0], field_bases[1]);
        assert!(matches!(
            &scratch.expressions[field_bases[0].index()],
            BuildExprRow::Param { .. }
        ));
    }

    #[test]
    fn generic_rest_splice_validation_uses_checked_named_slots() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let argument = |name: Option<&str>, splice: bool| CallArgument {
                name: name.map(Name::intern),
                splice,
                source: if splice {
                    crate::sema::arguments::ArgumentValueSource::PositionalSplice(
                        ExprId::from_index(0),
                    )
                } else {
                    crate::sema::arguments::ArgumentValueSource::Expression(ExprId::from_index(0))
                },
                ty: Type::Int,
                span: Span::at(crate::source::SourceId::new(0), 0),
                lowered: None,
            };
            let prepended = [argument(None, true), argument(None, false)];
            assert_eq!(first_invalid_generic_rest_splice(&prepended, 1, None), Some(0));

            let positional_tail = [
                argument(None, false),
                argument(None, true),
                argument(None, true),
            ];
            assert_eq!(
                first_invalid_generic_rest_splice(&positional_tail, 1, None),
                None
            );

            let reordered = [
                argument(Some("marker"), false),
                argument(Some("prefix"), false),
                argument(None, true),
            ];
            assert_eq!(
                first_invalid_generic_rest_splice(&reordered, 2, Some(&[1, 0, 2])),
                None
            );
            assert_eq!(
                first_invalid_generic_rest_splice(&reordered, 2, Some(&[1, 0, 1])),
                Some(2)
            );
            assert_eq!(
                first_invalid_generic_rest_splice(&reordered, 2, Some(&[1, 0])),
                Some(2)
            );
        });
    }
}
