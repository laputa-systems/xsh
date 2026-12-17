use super::{
    Arc, AssignOp, BinaryOp, BuildBoolId, BuildBoolRow, BuildExprId, BuildExprRow, BuildIntId,
    BuildIntRow, BuildPatternRow, BuildStmtId, BuildStmtRow, CompactLowerConstructProbe, ExprId,
    LoweredStrPredicate, LoweredValue, ScanBytes, ScanCheck, ScanCondition, SlotScope, Span, Type,
};

#[derive(Clone, Copy)]
enum ScanConditionRow { Expr(BuildExprId), Bool(BuildBoolId) }

impl CompactLowerConstructProbe<'_, '_> {
    pub(super) fn bind_typed_return(
        &self,
        expression: ExprId,
        statement: BuildStmtId,
        slots: &mut SlotScope,
    ) -> Option<BuildStmtId> {
        let value = {
            let scratch = self.scratch.borrow();
            match scratch.statements[statement.index()] {
                BuildStmtRow::Return { value } if !scratch.resource_transfers[statement.index()] => value,
                _ => return None,
            }
        };
        if !self.exceeds_scalar_plan_steps(value) {
            return None;
        }
        let ty = self.checked_expr_type(expression)?;
        let (slot, binding) = match ty {
            Type::Int => {
                let typed = self.lower_int_expr_candidate(&value)?;
                if self.lowered_int_expr_needs_type_context(&typed) {
                    return None;
                }
                let slot = slots.reserve("typed return");
                (slot, BuildStmtRow::LetInt { slot, value: typed })
            }
            Type::Bool => {
                let typed = self.lower_bool_expr_candidate(&value)?;
                if self.lowered_bool_expr_needs_type_context(&typed) {
                    return None;
                }
                let slot = slots.reserve("typed return");
                (slot, BuildStmtRow::LetBool { slot, value: typed })
            }
            _ => return None,
        };
        let binding = push_build_row!(self, stmt, binding);
        let result = push_build_row!(self, expr, BuildExprRow::Param(slot));
        let mut scratch = self.scratch.borrow_mut();
        scratch.expression_spans[result.index()] = scratch.expression_spans[value.index()];
        scratch.statements[statement.index()] = BuildStmtRow::Return { value: result };
        scratch.statement_spans[binding.index()] = scratch.statement_spans[statement.index()].take();
        Some(binding)
    }

    fn exceeds_scalar_plan_steps(&self, value: BuildExprId) -> bool {
        let scratch = self.scratch.borrow();
        if !matches!(scratch.expressions[value.index()], BuildExprRow::Binary { .. }) {
            return false;
        }
        let mut pending = vec![value];
        let mut nodes = 0;
        while let Some(value) = pending.pop() {
            nodes += 1;
            if nodes > crate::runtime::eval::indexed::full::scalar_calls::MAX_STEPS {
                return true;
            }
            if let BuildExprRow::Binary { left, right, .. } = &scratch.expressions[value.index()] {
                pending.push(*left);
                pending.push(*right);
            }
        }
        false
    }

    pub(super) fn lower_int_expr_candidate(&self, expr: &BuildExprId) -> Option<BuildIntId> {
        if self
            .scratch
            .borrow()
            .non_int_binary_expressions
            .contains(&expr.index())
        {
            return None;
        }
        let row = {
            let scratch = self.scratch.borrow();
            scratch.expressions[expr.index()].clone()
        };
        match &row {
            BuildExprRow::Int(value)
            | BuildExprRow::UInt(value)
            | BuildExprRow::PreparedConstant(super::super::PreparedConstantValue(LoweredValue::Int(value), None)) => {
                Some(push_build_row!(self, int, BuildIntRow::Int(*value)))
            }
            BuildExprRow::Param(slot) => Some(push_build_row!(self, int, BuildIntRow::Slot(*slot))),
            BuildExprRow::Field { base, name, span }
                if self.scratch.borrow().int_record_slot_field_reads.contains(&expr.index()) =>
            {
                let BuildExprRow::Param(slot) = self.scratch.borrow().expressions[base.index()] else {
                    return None;
                };
                Some(push_build_row!(
                    self,
                    int,
                    BuildIntRow::FieldSlot { slot, field: *name, span: *span }
                ))
            }
            BuildExprRow::Index { base, index, span, .. }
                if self.scratch.borrow().int_list_slot_index_reads.contains(&expr.index()) =>
            {
                let super::super::IndexOperand::Ordinary(index) = index else {
                    return None;
                };
                let BuildExprRow::Param(slot) = self.scratch.borrow().expressions[base.index()] else {
                    return None;
                };
                Some(push_build_row!(
                    self,
                    int,
                    BuildIntRow::ListIndexSlot {
                        slot,
                        index: self.lower_int_expr_candidate(index)?,
                        span: *span,
                    }
                ))
            }
            BuildExprRow::Binary {
                op, left, right, span
            } if matches!(
                op,
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem
            ) =>
            {
                Some(push_build_row!(
                    self,
                    int,
                    BuildIntRow::Binary {
                        op: *op,
                        left: self.lower_int_expr_candidate(left)?,
                        right: self.lower_int_expr_candidate(right)?,
                        span: *span,
                    }
                ))
            }
            BuildExprRow::StrByteLen { receiver, span } => {
                let receiver_row = {
                    let scratch = self.scratch.borrow();
                    scratch.expressions[receiver.index()].clone()
                };
                match receiver_row {
                    BuildExprRow::Param(slot) => Some(push_build_row!(
                        self,
                        int,
                        BuildIntRow::StrByteLenSlot { slot, span: *span }
                    )),
                    _ => None,
                }
            }
            BuildExprRow::Method {
                receiver,
                name,
                args,
                span,
            } if name.as_str() == "count_lines" && args.is_empty() => {
                let receiver_row = {
                    let scratch = self.scratch.borrow();
                    scratch.expressions[receiver.index()].clone()
                };
                match receiver_row {
                    BuildExprRow::Param(slot) => Some(push_build_row!(
                        self,
                        int,
                        BuildIntRow::StrCountLinesSlot { slot, span: *span }
                    )),
                    _ => None,
                }
            }
            BuildExprRow::MatchExpr { value, arms, .. } => {
                // Optional fallback lowers to an exhaustive null/present match.
                // Fuse only a literal alternative; effects retain lazy evaluation.
                let [
                    (null_pattern, None, fallback),
                    (present_pattern, None, present),
                ] = arms.as_slice()
                else {
                    return None;
                };
                let scratch = self.scratch.borrow();
                if !matches!(
                    scratch.patterns[null_pattern.index()],
                    BuildPatternRow::Literal(LoweredValue::Null)
                ) {
                    return None;
                }
                let BuildPatternRow::Bind { slot: present_slot } =
                    scratch.patterns[present_pattern.index()]
                else {
                    return None;
                };
                if !matches!(scratch.expressions[present.index()], BuildExprRow::Param(slot) if slot == present_slot)
                {
                    return None;
                }
                let BuildExprRow::StrByteAt {
                    receiver,
                    index,
                    span,
                } = scratch.expressions[value.index()].clone()
                else {
                    return None;
                };
                let BuildExprRow::Param(slot) = scratch.expressions[receiver.index()] else {
                    return None;
                };
                drop(scratch);
                let default = self.lowered_inert_int_literal(*fallback)?;
                Some(push_build_row!(
                    self,
                    int,
                    BuildIntRow::StrByteAtSlot {
                        slot,
                        index: self.lower_int_expr_candidate(&index)?,
                        default: if default == -1 {
                            None
                        } else {
                            Some(push_build_row!(self, int, BuildIntRow::Int(default)))
                        },
                        span,
                    }
                ))
            }
            _ => None,
        }
    }

    pub(super) fn lower_bool_expr_candidate(&self, expr: &BuildExprId) -> Option<BuildBoolId> {
        let result = self.lower_bool_expr_candidate_inner(expr);
        if let Some(lowered) = result {
            let mut scratch = self.scratch.borrow_mut();
            scratch.bool_spans[lowered.index()] = scratch.expression_spans[expr.index()];
        }
        result
    }

    fn lower_bool_expr_candidate_inner(&self, expr: &BuildExprId) -> Option<BuildBoolId> {
        let row = {
            let scratch = self.scratch.borrow();
            scratch.expressions[expr.index()].clone()
        };
        match &row {
            BuildExprRow::Bool(value)
            | BuildExprRow::PreparedConstant(super::super::PreparedConstantValue(LoweredValue::Bool(value), None)) => {
                Some(push_build_row!(self, bool, BuildBoolRow::Bool(*value)))
            }
            BuildExprRow::Param(slot) => {
                Some(push_build_row!(self, bool, BuildBoolRow::Slot(*slot)))
            }
            BuildExprRow::Binary {
                op,
                left,
                right,
                span,
            } => match op {
                BinaryOp::In | BinaryOp::NotIn => {
                    let receiver_row = self.scratch.borrow().expressions[right.index()].clone();
                    if let BuildExprRow::List(items) = &receiver_row
                        && !items.is_empty()
                    {
                        let values = items.iter().map(|item| self.lowered_inert_int_literal(*item)).collect::<Option<Vec<_>>>();
                        let needle = self.lower_int_expr_candidate(left);
                        let byte_needle = needle.is_some_and(|id| matches!(self.scratch.borrow().ints[id.index()], BuildIntRow::StrByteAtSlot { .. }));
                        if let Some(mut values) = values
                            && let Some(needle) = needle
                            && byte_needle
                        {
                            values.sort_unstable();
                            values.dedup();
                            let mut ranges = Vec::new();
                            for value in values {
                                match ranges.last_mut() {
                                    Some((_, end)) if i64::checked_add(*end, 1) == Some(value) => *end = value,
                                    _ => ranges.push((value, value)),
                                }
                            }
                            let mut result = None;
                            for (start, end) in ranges {
                                let start_value = push_build_row!(self, int, BuildIntRow::Int(start));
                                let condition = if start == end {
                                    push_build_row!(self, bool, BuildBoolRow::IntCompare { op: BinaryOp::Eq, left: needle, right: start_value })
                                } else {
                                    let lower = push_build_row!(self, bool, BuildBoolRow::IntCompare { op: BinaryOp::Ge, left: needle, right: start_value });
                                    let end_value = push_build_row!(self, int, BuildIntRow::Int(end));
                                    let upper = push_build_row!(self, bool, BuildBoolRow::IntCompare { op: BinaryOp::Le, left: needle, right: end_value });
                                    push_build_row!(self, bool, BuildBoolRow::And(lower, upper))
                                };
                                result = Some(match result {
                                    Some(previous) => push_build_row!(self, bool, BuildBoolRow::Or(previous, condition)),
                                    None => condition,
                                });
                            }
                            let result = result?;
                            return Some(if *op == BinaryOp::NotIn { push_build_row!(self, bool, BuildBoolRow::Not(result)) } else { result });
                        }
                    }
                    let BuildExprRow::Param(slot) = receiver_row else {
                        return None;
                    };
                    let needle_row = self.scratch.borrow().expressions[left.index()].clone();
                    let candidate = if let BuildExprRow::Str(needle) = needle_row {
                        push_build_row!(
                            self,
                            bool,
                            BuildBoolRow::StrContainsSlot {
                                slot,
                                needle,
                                span: *span
                            }
                        )
                    } else {
                        let needle = self.lowered_literal_value(left)?;
                        push_build_row!(
                            self,
                            bool,
                            BuildBoolRow::ContainsSlot {
                                slot,
                                needle,
                                span: *span
                            }
                        )
                    };
                    Some(if *op == BinaryOp::NotIn {
                        push_build_row!(self, bool, BuildBoolRow::Not(candidate))
                    } else {
                        candidate
                    })
                }
                BinaryOp::And => Some(push_build_row!(
                    self,
                    bool,
                    BuildBoolRow::And(
                        self.lower_bool_expr_candidate(left)?,
                        self.lower_bool_expr_candidate(right)?,
                    )
                )),
                BinaryOp::Or => Some(push_build_row!(
                    self,
                    bool,
                    BuildBoolRow::Or(
                        self.lower_bool_expr_candidate(left)?,
                        self.lower_bool_expr_candidate(right)?,
                    )
                )),
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge => {
                    if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                        for (byte_expr, literal_expr) in [(left, right), (right, left)] {
                            let Some(literal) = self.lowered_inert_int_literal(*literal_expr) else {
                                continue;
                            };
                            if !(0..=255).contains(&literal) {
                                continue;
                            }
                            let byte_row = self.scratch.borrow().expressions[byte_expr.index()].clone();
                            let BuildExprRow::StrByteAt { receiver, index, span } = byte_row else {
                                continue;
                            };
                            let receiver_row = self.scratch.borrow().expressions[receiver.index()].clone();
                            let BuildExprRow::Param(slot) = receiver_row else {
                                continue;
                            };
                            let index = self.lower_int_expr_candidate(&index)?;
                            let byte = push_build_row!(self, int, BuildIntRow::StrByteAtSlot {
                                slot, index, default: None, span,
                            });
                            let value = push_build_row!(self, int, BuildIntRow::Int(literal));
                            return Some(push_build_row!(self, bool, BuildBoolRow::IntCompare {
                                op: *op, left: byte, right: value,
                            }));
                        }
                        if self.lowered_empty_string_literal(right)
                            && let Some((slot, span)) = self.lowered_trim_slot(left)
                        {
                            let candidate = push_build_row!(
                                self,
                                bool,
                                BuildBoolRow::TrimEmptySlot { slot, span }
                            );
                            return Some(if *op == BinaryOp::Eq {
                                candidate
                            } else {
                                push_build_row!(self, bool, BuildBoolRow::Not(candidate))
                            });
                        }
                        if self.lowered_empty_string_literal(left)
                            && let Some((slot, span)) = self.lowered_trim_slot(right)
                        {
                            let candidate = push_build_row!(
                                self,
                                bool,
                                BuildBoolRow::TrimEmptySlot { slot, span }
                            );
                            return Some(if *op == BinaryOp::Eq {
                                candidate
                            } else {
                                push_build_row!(self, bool, BuildBoolRow::Not(candidate))
                            });
                        }
                    }
                    if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                        let left_row = self.scratch.borrow().expressions[left.index()].clone();
                        if let BuildExprRow::Param(slot) = left_row
                            && let Some(value) = self.lowered_literal_value(right)
                        {
                            return Some(push_build_row!(
                                self,
                                bool,
                                BuildBoolRow::LiteralCompareSlot {
                                    op: *op,
                                    slot,
                                    value,
                                }
                            ));
                        }
                        let right_row = self.scratch.borrow().expressions[right.index()].clone();
                        if let BuildExprRow::Param(slot) = right_row
                            && let Some(value) = self.lowered_literal_value(left)
                        {
                            return Some(push_build_row!(
                                self,
                                bool,
                                BuildBoolRow::LiteralCompareSlot {
                                    op: *op,
                                    slot,
                                    value,
                                }
                            ));
                        }
                        // A storage slot can hold a dynamic non-Bool value. Preserve
                        // equality for slot/literal comparisons before folding a
                        // Boolean literal into a truth-conversion candidate.
                        if let Some(value) = self.lowered_bool_literal(right) {
                            let candidate = self.lower_bool_expr_candidate(left)?;
                            return Some(
                                if (*op == BinaryOp::Eq && value) || (*op == BinaryOp::Ne && !value)
                                {
                                    candidate
                                } else {
                                    push_build_row!(self, bool, BuildBoolRow::Not(candidate))
                                },
                            );
                        }
                        if let Some(value) = self.lowered_bool_literal(left) {
                            let candidate = self.lower_bool_expr_candidate(right)?;
                            return Some(
                                if (*op == BinaryOp::Eq && value) || (*op == BinaryOp::Ne && !value)
                                {
                                    candidate
                                } else {
                                    push_build_row!(self, bool, BuildBoolRow::Not(candidate))
                                },
                            );
                        }
                    }
                    let left = self.lower_int_expr_candidate(left)?;
                    let right = self.lower_int_expr_candidate(right)?;
                    if self.lowered_int_expr_needs_type_context(&left)
                        || self.lowered_int_expr_needs_type_context(&right)
                    {
                        return None;
                    }
                    Some(push_build_row!(
                        self,
                        bool,
                        BuildBoolRow::IntCompare {
                            op: *op,
                            left,
                            right,
                        }
                    ))
                }
                _ => None,
            },
            BuildExprRow::StrPredicate {
                receiver,
                predicate,
                needle,
                span,
            } => {
                let needle = self.lowered_needle_bytes(needle)?;
                let receiver_row = self.scratch.borrow().expressions[receiver.index()].clone();
                if let BuildExprRow::Param(slot) = receiver_row {
                    return Some(push_build_row!(
                        self,
                        bool,
                        BuildBoolRow::StrPredicateSlot {
                            slot,
                            predicate: *predicate,
                            needle,
                            span: *span,
                        }
                    ));
                }
                if let Some((slot, trim_span)) = self.lowered_trim_slot(receiver) {
                    return Some(push_build_row!(
                        self,
                        bool,
                        BuildBoolRow::TrimStrPredicateSlot {
                            slot,
                            predicate: *predicate,
                            needle,
                            span: trim_span,
                        }
                    ));
                }
                None
            }
            _ => None,
        }
    }

    fn lowered_inert_int_literal(&self, expr: BuildExprId) -> Option<i64> {
        match self.scratch.borrow().expressions[expr.index()].clone() {
            BuildExprRow::Int(value) | BuildExprRow::UInt(value) => Some(value),
            BuildExprRow::Binary {
                op: BinaryOp::Sub,
                left,
                right,
                ..
            } => {
                let scratch = self.scratch.borrow();
                match (
                    &scratch.expressions[left.index()],
                    &scratch.expressions[right.index()],
                ) {
                    (
                        BuildExprRow::Int(0) | BuildExprRow::UInt(0),
                        BuildExprRow::Int(value) | BuildExprRow::UInt(value),
                    ) => value.checked_neg(),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn lowered_literal_value(&self, expr: &BuildExprId) -> Option<LoweredValue> {
        let row = self.scratch.borrow().expressions[expr.index()].clone();
        match &row {
            BuildExprRow::Null => Some(LoweredValue::Null),
            BuildExprRow::Unit => Some(LoweredValue::Unit),
            BuildExprRow::Int(value) | BuildExprRow::UInt(value) => {
                Some(LoweredValue::Int(*value))
            }
            BuildExprRow::Float(value) => Some(LoweredValue::Float(*value)),
            BuildExprRow::Duration(value) => Some(LoweredValue::Duration(value.clone())),
            BuildExprRow::Bool(value) => Some(LoweredValue::Bool(*value)),
            BuildExprRow::Str(value) => Some(LoweredValue::Str(value.clone())),
            BuildExprRow::Bytes(value) => Some(LoweredValue::Bytes(value.clone())),
            _ => None,
        }
    }

    pub(super) fn lowered_int_expr_needs_type_context(&self, expr: &BuildIntId) -> bool {
        let row = self.scratch.borrow().ints[expr.index()].clone();
        match &row {
            BuildIntRow::Slot(_) => true,
            BuildIntRow::Int(_)
            | BuildIntRow::Binary { .. }
            | BuildIntRow::StrByteLenSlot { .. }
            | BuildIntRow::StrCountLinesSlot { .. }
            | BuildIntRow::StrByteAtSlot { .. }
            | BuildIntRow::FieldSlot { .. }
            | BuildIntRow::ListIndexSlot { .. } => false,
        }
    }

    fn lowered_empty_string_literal(&self, expr: &BuildExprId) -> bool {
        let row = self.scratch.borrow().expressions[expr.index()].clone();
        matches!(&row, BuildExprRow::Str(value) if value.is_empty())
            || matches!(&row, BuildExprRow::Bytes(value) if value.is_empty())
    }

    /// Extract a literal `Str` or `Bytes` needle as bytes, for the byte-level
    /// predicate fast paths. `Str` needles use their UTF-8 bytes, which makes
    /// byte `starts_with`/`ends_with`/`contains` equivalent to the `Str` ops.
    fn lowered_needle_bytes(&self, expr: &BuildExprId) -> Option<Arc<[u8]>> {
        let row = self.scratch.borrow().expressions[expr.index()].clone();
        match &row {
            BuildExprRow::Str(value) => Some(value.as_bytes().into()),
            BuildExprRow::Bytes(value) => Some(value.clone()),
            _ => None,
        }
    }

    fn lowered_trim_slot(&self, expr: &BuildExprId) -> Option<(usize, Span)> {
        let row = self.scratch.borrow().expressions[expr.index()].clone();
        let BuildExprRow::Method {
            receiver,
            name,
            args,
            span,
        } = &row
        else {
            return None;
        };
        if name.as_str() != "trim" || !args.is_empty() {
            return None;
        }
        let receiver = self.scratch.borrow().expressions[receiver.index()].clone();
        let BuildExprRow::Param(slot) = receiver else {
            return None;
        };
        Some((slot, *span))
    }

    fn lowered_bool_literal(&self, expr: &BuildExprId) -> Option<bool> {
        let row = self.scratch.borrow().expressions[expr.index()].clone();
        match &row {
            BuildExprRow::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub(super) fn lowered_bool_expr_needs_type_context(&self, expr: &BuildBoolId) -> bool {
        let row = self.scratch.borrow().bools[expr.index()].clone();
        match &row {
            BuildBoolRow::Slot(_) => true,
            BuildBoolRow::Not(inner) => self.lowered_bool_expr_needs_type_context(inner),
            _ => false,
        }
    }

    /// Returns whether a lowered statement list is *guaranteed* to hit an explicit
    /// `Return`/propagation on every control-flow path. This decides whether the
    /// compact lowerer must append an implicit `Return ok unit` for unit/Result[Unit]
    /// procs (and whether value-returning procs are well-formed). It must be
    /// CONSERVATIVE: the runtime never treats a bare tail `Expr` statement as a
    /// return (it yields `StmtFlow::None` for a non-error value), and an `if`
    /// Try to lower a ForStrLines body into a `ScanLines` node for faster
    /// execution. Returns `Some(ScanLines)` if the body matches the simple scanner
    /// pattern: an optional `let trimmed = line.trim()` followed by an `IfBool`
    /// where every branch is a counter increment.
    pub(super) fn try_lower_scan_lines(
        &self,
        text: &BuildExprId,
        line_slot: usize,
        body: &[BuildStmtId],
        span: Span,
    ) -> Option<BuildStmtId> {
        let text_row = self.scratch.borrow().expressions[text.index()].clone();
        let text_slot = match text_row {
            BuildExprRow::Param(slot) => slot,
            _ => return None,
        };
        let (if_stmt, trimmed_slot) = match body {
            [if_stmt] => (*if_stmt, None),
            [trim_stmt, if_stmt] => {
                let trimmed = self.scratch.borrow().statements[trim_stmt.index()].clone();
                let BuildStmtRow::Let {
                    slot,
                    value,
                    annotation: None,
                } = trimmed
                else {
                    return None;
                };
                let expression = self.scratch.borrow().expressions[value.index()].clone();
                let BuildExprRow::Method {
                    receiver,
                    name,
                    args,
                    ..
                } = expression
                else {
                    return None;
                };
                if name.as_str() != "trim" || !args.is_empty() {
                    return None;
                }
                if !matches!(
                    self.scratch.borrow().expressions[receiver.index()],
                    BuildExprRow::Param(param) if param == line_slot
                ) {
                    return None;
                }
                (*if_stmt, Some(slot))
            }
            _ => return None,
        };
        let mut checks = Vec::new();
        if !self.collect_scan_checks(if_stmt, trimmed_slot, &mut checks) {
            return None;
        }
        Some(push_build_row!(
            self,
            stmt,
            BuildStmtRow::ScanLines {
                text_slot,
                line_slot,
                checks,
                span,
            }
        ))
    }

    pub(super) fn try_lower_scan_bytes(
        &self,
        line_slot: usize,
        body: &[BuildStmtId],
        span: Span,
        slot_types: &[Option<super::Type>],
    ) -> Option<Vec<BuildStmtId>> {
        if let Some(lowered) = self.try_lower_scan_bytes_direct(line_slot, body, span, slot_types) {
            return Some(lowered);
        }
        let mut changed = false;
        let mut lowered = Vec::with_capacity(body.len());
        for stmt in body {
            let row = self.scratch.borrow().statements[stmt.index()].clone();
            let replacement = match row {
                BuildStmtRow::If {
                    branches,
                    else_body,
                } => {
                    let mut branch_changed = false;
                    let branches = branches
                        .into_iter()
                        .map(|(condition, branch)| {
                            if let Some(branch) =
                                self.try_lower_scan_bytes(line_slot, &branch, span, slot_types)
                            {
                                branch_changed = true;
                                (condition, branch)
                            } else {
                                (condition, branch)
                            }
                        })
                        .collect();
                    let else_body = else_body.and_then(|branch| {
                        self.try_lower_scan_bytes(line_slot, &branch, span, slot_types)
                            .inspect(|_| branch_changed = true)
                            .or(Some(branch))
                    });
                    branch_changed.then(|| {
                        push_build_row!(
                            self,
                            stmt,
                            BuildStmtRow::If {
                                branches,
                                else_body,
                            }
                        )
                    })
                }
                BuildStmtRow::IfBool {
                    branches,
                    else_body,
                } => {
                    let mut branch_changed = false;
                    let branches = branches
                        .into_iter()
                        .map(|(condition, branch)| {
                            if let Some(branch) =
                                self.try_lower_scan_bytes(line_slot, &branch, span, slot_types)
                            {
                                branch_changed = true;
                                (condition, branch)
                            } else {
                                (condition, branch)
                            }
                        })
                        .collect();
                    let else_body = else_body.and_then(|branch| {
                        self.try_lower_scan_bytes(line_slot, &branch, span, slot_types)
                            .inspect(|_| branch_changed = true)
                            .or(Some(branch))
                    });
                    branch_changed.then(|| {
                        push_build_row!(
                            self,
                            stmt,
                            BuildStmtRow::IfBool {
                                branches,
                                else_body,
                            }
                        )
                    })
                }
                _ => None,
            };
            if let Some(stmt) = replacement {
                changed = true;
                lowered.push(stmt);
            } else {
                lowered.push(*stmt);
            }
        }
        changed.then_some(lowered)
    }

    fn try_lower_scan_bytes_direct(
        &self,
        line_slot: usize,
        body: &[BuildStmtId],
        span: Span,
        slot_types: &[Option<super::Type>],
    ) -> Option<Vec<BuildStmtId>> {
        let (while_index, while_id) = body.iter().enumerate().find_map(|(index, stmt)| {
            matches!(
                self.scratch.borrow().statements[stmt.index()],
                BuildStmtRow::WhileBool { .. } | BuildStmtRow::While { .. }
            )
            .then_some((index, *stmt))
        })?;
        let (index_slot, line_len_slot, loop_body) =
            match self.scratch.borrow().statements[while_id.index()].clone() {
                BuildStmtRow::WhileBool { condition, body } => {
                    let BuildBoolRow::IntCompare {
                        op: BinaryOp::Lt,
                        left,
                        right,
                    } = self.scratch.borrow().bools[condition.index()].clone()
                    else {
                        return None;
                    };
                    (
                        self.scan_bytes_int_slot(left)?,
                        self.scan_bytes_int_slot(right)?,
                        body,
                    )
                }
                BuildStmtRow::While { condition, body } => {
                    let BuildExprRow::Binary {
                        op: BinaryOp::Lt,
                        left,
                        right,
                        ..
                    } = self.scratch.borrow().expressions[condition.index()].clone()
                    else {
                        return None;
                    };
                    (
                        self.scan_bytes_expr_slot(left)?,
                        self.scan_bytes_expr_slot(right)?,
                        body,
                    )
                }
                _ => return None,
            };
        if loop_body.len() != 3 {
            return None;
        }
        let byte_rows = {
            let scratch = self.scratch.borrow();
            (scratch.statements[loop_body[0].index()].clone(), scratch.statements[loop_body[1].index()].clone())
        };
        let (ch_slot, next_slot) = match byte_rows {
            (
                BuildStmtRow::LetInt {
                    slot: ch_slot,
                    value: byte_value,
                },
                BuildStmtRow::LetInt {
                    slot: next_slot,
                    value: next_value,
                },
            ) if self.scan_bytes_byte_at(byte_value, line_slot, index_slot, 0)
                && self.scan_bytes_byte_at(next_value, line_slot, index_slot, 1) =>
            {
                (ch_slot, next_slot)
            }
            (
                BuildStmtRow::Let {
                    slot: ch_slot,
                    value: byte_value,
                    annotation: None,
                },
                BuildStmtRow::Let {
                    slot: next_slot,
                    value: next_value,
                    annotation: None,
                },
            ) if self.lower_int_expr_candidate(&byte_value).is_some_and(|v| self.scan_bytes_byte_at(v, line_slot, index_slot, 0))
                && self.lower_int_expr_candidate(&next_value).is_some_and(|v| self.scan_bytes_byte_at(v, line_slot, index_slot, 1)) =>
            {
                (ch_slot, next_slot)
            }
            _ => return None,
        };
        let control = self.scratch.borrow().statements[loop_body[2].index()].clone();
        if let BuildStmtRow::If {
            branches,
            else_body: Some(_),
        } = control.clone()
        {
            if branches.len() != 5 {
                return None;
            }
            let block_depth_slot =
                self.scan_bytes_expr_compare_slot(branches[0].0, BinaryOp::Gt, Some(0), None)?;
            let in_string_slot = self.scan_bytes_expr_slot(branches[1].0)?;
            if !self.scan_bytes_expr_quote_condition(branches[2].0, ch_slot)
                || !self.scan_bytes_expr_pair_condition(branches[3].0, ch_slot, next_slot, 47, 47)
                || !self.scan_bytes_expr_pair_condition(branches[4].0, ch_slot, next_slot, 47, 42)
            {
                return None;
            }
            let comment_seen_slot = self.scan_bytes_expr_true_assignment(&branches[0].1)?;
            let code_seen_slot = self.scan_bytes_expr_true_assignment(&branches[1].1)?;
            let escaped_slot = self.scan_bytes_expr_nested_slot(&branches[1].1)?;
            let string_delim_slot =
                self.scan_bytes_expr_delimiter_assignment(&branches[2].1, ch_slot)?;
            let config = ScanBytes {
                line_slot,
                block_depth_slot,
                code_seen_slot,
                comment_seen_slot,
                in_string_slot,
                string_delim_slot,
                escaped_slot,
                span,
            };
            if slot_types.get(config.block_depth_slot) != Some(&Some(super::Type::Int)) || !self.scan_guard(body, while_index, index_slot, line_len_slot, ch_slot, next_slot, &config) { return None; }
            self.scan_exact_body(loop_body[2], &config, index_slot, line_len_slot, ch_slot, next_slot)?;
            let scan = push_build_row!(self, stmt, BuildStmtRow::ScanBytes { config });
            let mut scratch = self.scratch.borrow_mut();
            scratch.statement_spans[scan.index()] = scratch.statement_spans[while_id.index()];
            drop(scratch);
            let mut lowered = body.to_vec();
            lowered[while_index] = scan;
            return Some(lowered);
        }
        let BuildStmtRow::IfBool {
            branches,
            else_body,
        } = control
        else {
            return None;
        };
        if branches.len() != 5 || else_body.is_none() {
            return None;
        }
        let block_depth_slot =
            self.scan_bytes_compare_slot(branches[0].0, BinaryOp::Gt, Some(0), None)?;
        let in_string_slot = self.scan_bytes_bool_slot(branches[1].0)?;
        if !self.scan_bytes_quote_condition(branches[2].0, ch_slot)
            || !self.scan_bytes_pair_condition(branches[3].0, ch_slot, next_slot, 47, 47)
            || !self.scan_bytes_pair_condition(branches[4].0, ch_slot, next_slot, 47, 42)
        {
            return None;
        }
        let comment_seen_slot = self.scan_bytes_true_assignment(&branches[0].1)?;
        let code_seen_slot = self.scan_bytes_true_assignment(&branches[1].1)?;
        let escaped_slot = self.scan_bytes_nested_bool_slot(&branches[1].1)?;
        let string_delim_slot = self.scan_bytes_delimiter_assignment(&branches[2].1, ch_slot)?;
        if line_len_slot == index_slot
            || block_depth_slot == code_seen_slot
            || block_depth_slot == comment_seen_slot
            || in_string_slot == escaped_slot
        {
            return None;
        }
        let config = ScanBytes {
            line_slot,
            block_depth_slot,
            code_seen_slot,
            comment_seen_slot,
            in_string_slot,
            string_delim_slot,
            escaped_slot,
            span,
        };
        if slot_types.get(config.block_depth_slot) != Some(&Some(super::Type::Int)) || !self.scan_guard(body, while_index, index_slot, line_len_slot, ch_slot, next_slot, &config) { return None; }
        self.scan_exact_body(loop_body[2], &config, index_slot, line_len_slot, ch_slot, next_slot)?;
        let scan = push_build_row!(self, stmt, BuildStmtRow::ScanBytes { config });

        let mut scratch = self.scratch.borrow_mut();
        scratch.statement_spans[scan.index()] = scratch.statement_spans[while_id.index()];
        drop(scratch);
        let mut lowered = body.to_vec();
        lowered[while_index] = scan;
        Some(lowered)
    }

    fn scan_if(&self, stmt: BuildStmtId) -> Option<(Vec<(ScanConditionRow, Vec<BuildStmtId>)>, Option<Vec<BuildStmtId>>)> {
        match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::If { branches, else_body } => Some((branches.into_iter().map(|(c, b)| (ScanConditionRow::Expr(c), b)).collect(), else_body)),
            BuildStmtRow::IfBool { branches, else_body } => Some((branches.into_iter().map(|(c, b)| (ScanConditionRow::Bool(c), b)).collect(), else_body)),
            _ => None,
        }
    }

    fn scan_condition_slot(&self, condition: ScanConditionRow) -> Option<usize> {
        match condition {
            ScanConditionRow::Expr(id) => self.scan_bytes_expr_slot(id),
            ScanConditionRow::Bool(id) => self.scan_bytes_bool_slot(id),
        }
    }

    fn scan_condition_binary(&self, condition: ScanConditionRow, expected: BinaryOp) -> Option<(ScanConditionRow, ScanConditionRow)> {
        match condition {
            ScanConditionRow::Expr(id) => match self.scratch.borrow().expressions[id.index()].clone() {
                BuildExprRow::Binary { op, left, right, .. } if op == expected => Some((ScanConditionRow::Expr(left), ScanConditionRow::Expr(right))),
                _ => None,
            },
            ScanConditionRow::Bool(id) => match self.scratch.borrow().bools[id.index()].clone() {
                BuildBoolRow::And(left, right) if expected == BinaryOp::And => Some((ScanConditionRow::Bool(left), ScanConditionRow::Bool(right))),
                BuildBoolRow::Or(left, right) if expected == BinaryOp::Or => Some((ScanConditionRow::Bool(left), ScanConditionRow::Bool(right))),
                _ => None,
            },
        }
    }

    fn scan_condition_const(&self, condition: ScanConditionRow, op: BinaryOp, slot: usize, value: i64) -> bool {
        match condition {
            ScanConditionRow::Expr(id) => self.scan_bytes_expr_compare_slot(id, op, Some(value), Some(slot)).is_some(),
            ScanConditionRow::Bool(id) => {
                match self.scratch.borrow().bools[id.index()].clone() {
                    BuildBoolRow::LiteralCompareSlot { op: actual, slot: actual_slot, value: LoweredValue::Int(actual_value) } => actual == op && actual_slot == slot && actual_value == value,
                    _ => self.scan_bytes_compare_slot(id, op, Some(value), Some(slot)).is_some(),
                }
            }
        }
    }

    fn scan_condition_slots_equal(&self, condition: ScanConditionRow, left_slot: usize, right_slot: usize) -> bool {
        match condition {
            ScanConditionRow::Expr(id) => match self.scratch.borrow().expressions[id.index()].clone() {
                BuildExprRow::Binary { op: BinaryOp::Eq, left, right, .. } => self.scan_bytes_expr_slot(left) == Some(left_slot) && self.scan_bytes_expr_slot(right) == Some(right_slot),
                _ => false,
            },
            ScanConditionRow::Bool(id) => match self.scratch.borrow().bools[id.index()].clone() {
                BuildBoolRow::IntCompare { op: BinaryOp::Eq, left, right } => self.scan_bytes_int_slot(left) == Some(left_slot) && self.scan_bytes_int_slot(right) == Some(right_slot),
                _ => false,
            },
        }
    }

    fn scan_pair(&self, condition: ScanConditionRow, ch: usize, next: usize, a: i64, b: i64) -> bool {
        self.scan_condition_binary(condition, BinaryOp::And).is_some_and(|(left, right)|
            self.scan_condition_const(left, BinaryOp::Eq, ch, a) && self.scan_condition_const(right, BinaryOp::Eq, next, b))
    }

    fn scan_quotes(&self, condition: ScanConditionRow, ch: usize, found: &mut Vec<i64>) -> bool {
        if let Some((left, right)) = self.scan_condition_binary(condition, BinaryOp::Or) {
            return self.scan_quotes(left, ch, found) && self.scan_quotes(right, ch, found);
        }
        for value in [34, 39, 96] {
            if self.scan_condition_const(condition, BinaryOp::Eq, ch, value) {
                found.push(value);
                return true;
            }
        }
        false
    }

    fn scan_assign_bool(&self, stmt: BuildStmtId, slot: usize, expected: bool) -> bool {
        match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::AssignBool { slot: actual, value } => actual == slot && matches!(self.scratch.borrow().bools[value.index()], BuildBoolRow::Bool(value) if value == expected),
            BuildStmtRow::Assign { slot: actual, op: AssignOp::Set, value, check: None, .. } => actual == slot && matches!(self.scratch.borrow().expressions[value.index()], BuildExprRow::Bool(value) if value == expected),
            _ => false,
        }
    }

    fn scan_assign_int(&self, stmt: BuildStmtId, slot: usize, op: AssignOp, constant: Option<i64>, source: Option<usize>) -> bool {
        match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::AssignInt { slot: actual, op: actual_op, value, .. } if actual == slot && actual_op == op => {
                match self.scratch.borrow().ints[value.index()].clone() {
                    BuildIntRow::Int(value) => constant == Some(value),
                    BuildIntRow::Slot(value) => source == Some(value),
                    _ => false,
                }
            },
            BuildStmtRow::Assign { slot: actual, op: actual_op, value, check: None, .. } if actual == slot && actual_op == op => {
                (constant.is_some() && self.lowered_inert_int_literal(value) == constant) || (source.is_some() && self.scan_bytes_expr_slot(value) == source)
            },
            _ => false,
        }
    }

    fn scan_let_int(&self, stmt: BuildStmtId, slot: usize, expected: i64) -> bool {
        match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::LetInt { slot: actual, value } if actual == slot => match self.scratch.borrow().ints[value.index()].clone() {
                BuildIntRow::Int(value) => value == expected,
                BuildIntRow::Binary { op: BinaryOp::Sub, left, right, .. } if expected == -1 => matches!(self.scratch.borrow().ints[left.index()], BuildIntRow::Int(0)) && matches!(self.scratch.borrow().ints[right.index()], BuildIntRow::Int(1)),
                _ => false,
            },
            BuildStmtRow::Let { slot: actual, value, annotation: None } if actual == slot => self.lowered_inert_int_literal(value) == Some(expected),
            _ => false,
        }
    }

    fn scan_let_bool(&self, stmt: BuildStmtId, slot: usize, expected: bool) -> bool {
        match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::LetBool { slot: actual, value } => actual == slot && matches!(self.scratch.borrow().bools[value.index()], BuildBoolRow::Bool(value) if value == expected),
            BuildStmtRow::Let { slot: actual, value, annotation: None } => actual == slot && matches!(self.scratch.borrow().expressions[value.index()], BuildExprRow::Bool(value) if value == expected),
            _ => false,
        }
    }

    fn scan_let_len(&self, stmt: BuildStmtId, slot: usize, line: usize) -> bool {
        match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::LetInt { slot: actual, value } if actual == slot => {
                matches!(self.scratch.borrow().ints[value.index()], BuildIntRow::StrByteLenSlot { slot: receiver, .. } if receiver == line)
            }
            BuildStmtRow::Let { slot: actual, value, annotation: None } if actual == slot => {
                match self.scratch.borrow().expressions[value.index()].clone() {
                    BuildExprRow::Method { receiver, name, args, .. } => name.as_str() == "len" && args.is_empty() && self.scan_bytes_expr_slot(receiver) == Some(line),
                    BuildExprRow::StrByteLen { receiver, .. } => self.scan_bytes_expr_slot(receiver) == Some(line),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn scan_safe_expr(&self, id: BuildExprId, forbidden: &[usize]) -> bool {
        match self.scratch.borrow().expressions[id.index()].clone() {
            BuildExprRow::Int(_) | BuildExprRow::UInt(_) | BuildExprRow::Bool(_) => true,
            BuildExprRow::Param(slot) => !forbidden.contains(&slot),
            BuildExprRow::Binary { left, right, .. } => self.scan_safe_expr(left, forbidden) && self.scan_safe_expr(right, forbidden),
            _ => false,
        }
    }

    fn scan_safe_int(&self, id: BuildIntId, forbidden: &[usize]) -> bool {
        match self.scratch.borrow().ints[id.index()].clone() {
            BuildIntRow::Int(_) => true,
            BuildIntRow::Slot(slot) => !forbidden.contains(&slot),
            BuildIntRow::Binary { left, right, .. } => self.scan_safe_int(left, forbidden) && self.scan_safe_int(right, forbidden),
            _ => false,
        }
    }

    fn scan_safe_bool(&self, id: BuildBoolId, forbidden: &[usize]) -> bool {
        match self.scratch.borrow().bools[id.index()].clone() {
            BuildBoolRow::Bool(_) => true,
            BuildBoolRow::Slot(slot) => !forbidden.contains(&slot),
            BuildBoolRow::Not(value) => self.scan_safe_bool(value, forbidden),
            BuildBoolRow::And(left, right) | BuildBoolRow::Or(left, right) => self.scan_safe_bool(left, forbidden) && self.scan_safe_bool(right, forbidden),
            BuildBoolRow::IntCompare { left, right, .. } => self.scan_safe_int(left, forbidden) && self.scan_safe_int(right, forbidden),
            BuildBoolRow::LiteralCompareSlot { slot, .. } => !forbidden.contains(&slot),
            _ => false,
        }
    }

    fn scan_safe_tail(&self, statements: &[BuildStmtId], forbidden: &[usize]) -> bool {
        statements.iter().all(|stmt| match self.scratch.borrow().statements[stmt.index()].clone() {
            BuildStmtRow::Assign { slot, value, check: None, .. } => !forbidden.contains(&slot) && self.scan_safe_expr(value, forbidden),
            BuildStmtRow::AssignInt { slot, value, .. } => !forbidden.contains(&slot) && self.scan_safe_int(value, forbidden),
            BuildStmtRow::AssignBool { slot, value } => !forbidden.contains(&slot) && self.scan_safe_bool(value, forbidden),
            BuildStmtRow::If { branches, else_body } => branches.iter().all(|(condition, body)| self.scan_safe_expr(*condition, forbidden) && self.scan_safe_tail(body, forbidden)) && else_body.as_ref().is_none_or(|body| self.scan_safe_tail(body, forbidden)),
            BuildStmtRow::IfBool { branches, else_body } => branches.iter().all(|(condition, body)| self.scan_safe_bool(*condition, forbidden) && self.scan_safe_tail(body, forbidden)) && else_body.as_ref().is_none_or(|body| self.scan_safe_tail(body, forbidden)),
            _ => false,
        })
    }

    fn scan_exact_body(&self, control: BuildStmtId, config: &ScanBytes, index: usize, line_len: usize, ch: usize, next: usize) -> Option<()> {
        let (branches, else_body) = self.scan_if(control)?;
        if branches.len() != 5 { return None; }
        let mut quotes = Vec::new();
        if !self.scan_condition_const(branches[0].0, BinaryOp::Gt, config.block_depth_slot, 0)
            || self.scan_condition_slot(branches[1].0) != Some(config.in_string_slot)
            || !self.scan_quotes(branches[2].0, ch, &mut quotes)
            || { quotes.sort_unstable(); quotes != [34, 39, 96] }
            || !self.scan_pair(branches[3].0, ch, next, 47, 47)
            || !self.scan_pair(branches[4].0, ch, next, 47, 42) { return None; }
        let block = &branches[0].1;
        if block.len() != 2 || !self.scan_assign_bool(block[0], config.comment_seen_slot, true) { return None; }
        let (inner, fallback) = self.scan_if(block[1])?;
        let fallback = fallback?;
        if fallback.len() != 1 || !self.scan_assign_int(fallback[0], index, AssignOp::Add, Some(1), None) { return None; }
        if inner.len() != 1 { return None; }
        let close = &inner[0];
        if !self.scan_pair(close.0, ch, next, 42, 47) || close.1.len() != 2
            || !self.scan_assign_int(close.1[0], config.block_depth_slot, AssignOp::Sub, Some(1), None)
            || !self.scan_assign_int(close.1[1], index, AssignOp::Add, Some(2), None) { return None; }
        let string = &branches[1].1;
        if string.len() != 3 || !self.scan_assign_bool(string[0], config.code_seen_slot, true)
            || !self.scan_assign_int(string[2], index, AssignOp::Add, Some(1), None) { return None; }
        let (inner, fallback) = self.scan_if(string[1])?;
        if fallback.is_some() || inner.len() != 3 || self.scan_condition_slot(inner[0].0) != Some(config.escaped_slot)
            || !self.scan_condition_const(inner[1].0, BinaryOp::Eq, ch, 92)
            || !self.scan_condition_slots_equal(inner[2].0, ch, config.string_delim_slot)
            || inner.iter().any(|(_, body)| body.len() != 1)
            || !self.scan_assign_bool(inner[0].1[0], config.escaped_slot, false)
            || !self.scan_assign_bool(inner[1].1[0], config.escaped_slot, true)
            || !self.scan_assign_bool(inner[2].1[0], config.in_string_slot, false) { return None; }
        let quote = &branches[2].1;
        if quote.len() != 4 || !self.scan_assign_bool(quote[0], config.code_seen_slot, true)
            || !self.scan_assign_bool(quote[1], config.in_string_slot, true)
            || !self.scan_assign_int(quote[2], config.string_delim_slot, AssignOp::Set, None, Some(ch))
            || !self.scan_assign_int(quote[3], index, AssignOp::Add, Some(1), None) { return None; }
        let line_comment = &branches[3].1;
        if line_comment.len() != 2 || !self.scan_assign_bool(line_comment[0], config.comment_seen_slot, true)
            || !self.scan_assign_int(line_comment[1], index, AssignOp::Set, None, Some(line_len)) { return None; }
        let block_comment = &branches[4].1;
        if block_comment.len() != 3 || !self.scan_assign_bool(block_comment[0], config.comment_seen_slot, true)
            || !self.scan_assign_int(block_comment[1], config.block_depth_slot, AssignOp::Set, Some(1), None)
            || !self.scan_assign_int(block_comment[2], index, AssignOp::Add, Some(2), None) { return None; }
        let fallback = else_body?;
        if fallback.len() != 2 || !self.scan_assign_int(fallback[1], index, AssignOp::Add, Some(1), None) { return None; }
        let (inner, otherwise) = self.scan_if(fallback[0])?;
        if otherwise.is_some() || inner.len() != 1 || inner[0].1.len() != 1
            || !self.scan_assign_bool(inner[0].1[0], config.code_seen_slot, true) { return None; }
        let (left, right) = self.scan_condition_binary(inner[0].0, BinaryOp::And)?;
        if !self.scan_condition_const(left, BinaryOp::Ne, ch, 32) || !self.scan_condition_const(right, BinaryOp::Ne, ch, 9) { return None; }
        Some(())
    }

    fn scan_guard(&self, body: &[BuildStmtId], while_index: usize, index: usize, line_len: usize, ch: usize, next: usize, config: &ScanBytes) -> bool {
        let slots = [config.line_slot, line_len, index, ch, next, config.block_depth_slot, config.code_seen_slot, config.comment_seen_slot, config.in_string_slot, config.string_delim_slot, config.escaped_slot];
        for (i, slot) in slots.iter().enumerate() {
            if slots[..i].contains(slot) { return false; }
        }
        if while_index < 7 { return false; }
        let prefix = &body[while_index - 7..while_index];
        self.scan_let_len(prefix[0], line_len, config.line_slot)
            && self.scan_let_int(prefix[1], index, 0)
            && self.scan_let_bool(prefix[2], config.code_seen_slot, false)
            && self.scan_let_bool(prefix[3], config.comment_seen_slot, false)
            && self.scan_let_bool(prefix[4], config.in_string_slot, false)
            && self.scan_let_int(prefix[5], config.string_delim_slot, -1)
            && self.scan_let_bool(prefix[6], config.escaped_slot, false)
            && self.scan_safe_tail(&body[while_index + 1..], &[index, ch, next])
    }

    fn scan_bytes_int_slot(&self, value: BuildIntId) -> Option<usize> {
        match self.scratch.borrow().ints[value.index()] {
            BuildIntRow::Slot(slot) => Some(slot),
            _ => None,
        }
    }

    fn scan_bytes_expr_slot(&self, value: BuildExprId) -> Option<usize> {
        match self.scratch.borrow().expressions[value.index()] {
            BuildExprRow::Param(slot) => Some(slot),
            _ => None,
        }
    }

    fn scan_bytes_byte_at(
        &self,
        value: BuildIntId,
        line_slot: usize,
        index_slot: usize,
        offset: i64,
    ) -> bool {
        let BuildIntRow::StrByteAtSlot {
            slot,
            index,
            default,
            ..
        } = self.scratch.borrow().ints[value.index()].clone()
        else {
            return false;
        };
        if slot != line_slot || default.is_some() {
            return false;
        }
        match (self.scratch.borrow().ints[index.index()].clone(), offset) {
            (BuildIntRow::Slot(slot), 0) => slot == index_slot,
            (
                BuildIntRow::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                    ..
                },
                1,
            ) => {
                self.scan_bytes_int_slot(left) == Some(index_slot)
                    && matches!(
                        self.scratch.borrow().ints[right.index()],
                        BuildIntRow::Int(1)
                    )
            }
            _ => false,
        }
    }

    fn scan_bytes_expr_compare_slot(
        &self,
        value: BuildExprId,
        expected_op: BinaryOp,
        expected_right: Option<i64>,
        expected_left: Option<usize>,
    ) -> Option<usize> {
        let BuildExprRow::Binary {
            op, left, right, ..
        } = self.scratch.borrow().expressions[value.index()].clone()
        else {
            return None;
        };
        if op != expected_op {
            return None;
        }
        if let Some(expected_right) = expected_right
            && !matches!(self.scratch.borrow().expressions[right.index()], BuildExprRow::Int(value) | BuildExprRow::UInt(value) if value == expected_right)
        {
            return None;
        }
        let slot = self.scan_bytes_expr_slot(left)?;
        if expected_left.is_some_and(|expected| expected != slot) {
            return None;
        }
        Some(slot)
    }

    fn scan_bytes_expr_pair_condition(
        &self,
        value: BuildExprId,
        left_slot: usize,
        right_slot: usize,
        left_value: i64,
        right_value: i64,
    ) -> bool {
        let BuildExprRow::Binary {
            op: BinaryOp::And,
            left,
            right,
            ..
        } = self.scratch.borrow().expressions[value.index()].clone()
        else {
            return false;
        };
        self.scan_bytes_expr_compare_slot(left, BinaryOp::Eq, Some(left_value), Some(left_slot))
            .is_some_and(|_| {
                self.scan_bytes_expr_compare_slot(
                    right,
                    BinaryOp::Eq,
                    Some(right_value),
                    Some(right_slot),
                )
                .is_some()
            })
    }

    fn scan_bytes_expr_quote_condition(&self, value: BuildExprId, ch_slot: usize) -> bool {
        let mut values = Vec::new();
        self.scan_bytes_expr_quote_values(value, ch_slot, &mut values);
        values.sort_unstable();
        values == [34, 39, 96]
    }

    fn scan_bytes_expr_quote_values(
        &self,
        value: BuildExprId,
        ch_slot: usize,
        values: &mut Vec<i64>,
    ) {
        match self.scratch.borrow().expressions[value.index()].clone() {
            BuildExprRow::Binary {
                op: BinaryOp::Or,
                left,
                right,
                ..
            } => {
                self.scan_bytes_expr_quote_values(left, ch_slot, values);
                self.scan_bytes_expr_quote_values(right, ch_slot, values);
            }
            BuildExprRow::Binary {
                op: BinaryOp::Eq,
                left,
                right,
                ..
            } if self.scan_bytes_expr_slot(left) == Some(ch_slot) => {
                if let BuildExprRow::Int(value) | BuildExprRow::UInt(value) = self.scratch.borrow().expressions[right.index()] {
                    values.push(value);
                }
            }
            _ => {}
        }
    }

    fn scan_bytes_expr_true_assignment(&self, statements: &[BuildStmtId]) -> Option<usize> {
        statements.iter().find_map(|stmt| {
            match self.scratch.borrow().statements[stmt.index()].clone() {
                BuildStmtRow::Assign {
                    check: None,
                    slot,
                    op: AssignOp::Set,
                    value,
                    ..
                } => matches!(
                    self.scratch.borrow().expressions[value.index()],
                    BuildExprRow::Bool(true)
                )
                .then_some(slot),
                BuildStmtRow::AssignBool { slot, value } => matches!(
                    self.scratch.borrow().bools[value.index()],
                    BuildBoolRow::Bool(true)
                )
                .then_some(slot),
                _ => None,
            }
        })
    }

    fn scan_bytes_expr_nested_slot(&self, statements: &[BuildStmtId]) -> Option<usize> {
        statements.iter().find_map(|stmt| {
            let BuildStmtRow::If { branches, .. } =
                self.scratch.borrow().statements[stmt.index()].clone()
            else {
                return None;
            };
            branches
                .first()
                .and_then(|(condition, _)| self.scan_bytes_expr_slot(*condition))
        })
    }

    fn scan_bytes_expr_delimiter_assignment(
        &self,
        statements: &[BuildStmtId],
        ch_slot: usize,
    ) -> Option<usize> {
        statements.iter().find_map(|stmt| {
            let BuildStmtRow::Assign {
                check: None,
                slot,
                op: AssignOp::Set,
                value,
                ..
            } = self.scratch.borrow().statements[stmt.index()].clone()
            else {
                return None;
            };
            (self.scan_bytes_expr_slot(value) == Some(ch_slot)).then_some(slot)
        })
    }

    fn scan_bytes_bool_slot(&self, value: BuildBoolId) -> Option<usize> {
        match self.scratch.borrow().bools[value.index()] {
            BuildBoolRow::Slot(slot) => Some(slot),
            _ => None,
        }
    }

    fn scan_bytes_compare_slot(
        &self,
        value: BuildBoolId,
        expected_op: BinaryOp,
        expected_right: Option<i64>,
        expected_left: Option<usize>,
    ) -> Option<usize> {
        let BuildBoolRow::IntCompare { op, left, right } =
            self.scratch.borrow().bools[value.index()].clone()
        else {
            return None;
        };
        if op != expected_op {
            return None;
        }
        if let Some(expected_right) = expected_right
            && !matches!(self.scratch.borrow().ints[right.index()], BuildIntRow::Int(value) if value == expected_right)
        {
            return None;
        }
        let slot = self.scan_bytes_int_slot(left)?;
        if expected_left.is_some_and(|expected| expected != slot) {
            return None;
        }
        Some(slot)
    }

    fn scan_bytes_pair_condition(
        &self,
        value: BuildBoolId,
        left_slot: usize,
        right_slot: usize,
        left_value: i64,
        right_value: i64,
    ) -> bool {
        let BuildBoolRow::And(left, right) = self.scratch.borrow().bools[value.index()].clone()
        else {
            return false;
        };
        self.scan_bytes_compare_slot(left, BinaryOp::Eq, Some(left_value), Some(left_slot))
            .is_some_and(|_| {
                self.scan_bytes_compare_slot(
                    right,
                    BinaryOp::Eq,
                    Some(right_value),
                    Some(right_slot),
                )
                .is_some()
            })
    }

    fn scan_bytes_quote_condition(&self, value: BuildBoolId, ch_slot: usize) -> bool {
        let BuildBoolRow::Or(left, right) = self.scratch.borrow().bools[value.index()].clone()
        else {
            return false;
        };
        let mut values = Vec::new();
        self.scan_bytes_quote_values(left, ch_slot, &mut values);
        self.scan_bytes_quote_values(right, ch_slot, &mut values);
        values.sort_unstable();
        values == [34, 39, 96]
    }

    fn scan_bytes_quote_values(&self, value: BuildBoolId, ch_slot: usize, values: &mut Vec<i64>) {
        match self.scratch.borrow().bools[value.index()].clone() {
            BuildBoolRow::Or(left, right) => {
                self.scan_bytes_quote_values(left, ch_slot, values);
                self.scan_bytes_quote_values(right, ch_slot, values);
            }
            _ => {
                let BuildBoolRow::IntCompare {
                    op: BinaryOp::Eq,
                    left,
                    right,
                } = self.scratch.borrow().bools[value.index()].clone()
                else {
                    return;
                };
                if self.scan_bytes_int_slot(left) == Some(ch_slot)
                    && let BuildIntRow::Int(value) = self.scratch.borrow().ints[right.index()]
                {
                    values.push(value);
                }
            }
        }
    }

    fn scan_bytes_true_assignment(&self, statements: &[BuildStmtId]) -> Option<usize> {
        statements.iter().find_map(|stmt| {
            let BuildStmtRow::AssignBool { slot, value } =
                self.scratch.borrow().statements[stmt.index()].clone()
            else {
                return None;
            };
            matches!(
                self.scratch.borrow().bools[value.index()],
                BuildBoolRow::Bool(true)
            )
            .then_some(slot)
        })
    }

    fn scan_bytes_nested_bool_slot(&self, statements: &[BuildStmtId]) -> Option<usize> {
        statements.iter().find_map(|stmt| {
            let BuildStmtRow::IfBool { branches, .. } =
                self.scratch.borrow().statements[stmt.index()].clone()
            else {
                return None;
            };
            branches
                .first()
                .and_then(|(condition, _)| self.scan_bytes_bool_slot(*condition))
        })
    }

    fn scan_bytes_delimiter_assignment(
        &self,
        statements: &[BuildStmtId],
        ch_slot: usize,
    ) -> Option<usize> {
        statements.iter().find_map(|stmt| {
            let BuildStmtRow::AssignInt {
                slot,
                op: AssignOp::Set,
                value,
                ..
            } = self.scratch.borrow().statements[stmt.index()].clone()
            else {
                return None;
            };
            (self.scan_bytes_int_slot(value) == Some(ch_slot)).then_some(slot)
        })
    }

    fn collect_scan_checks(
        &self,
        stmt: BuildStmtId,
        trimmed_slot: Option<usize>,
        checks: &mut Vec<ScanCheck>,
    ) -> bool {
        let BuildStmtRow::IfBool {
            branches,
            else_body,
        } = self.scratch.borrow().statements[stmt.index()].clone()
        else {
            return false;
        };
        for (condition, branch_body) in &branches {
            if branch_body.len() != 1 {
                return false;
            }
            let assignment = self.scratch.borrow().statements[branch_body[0].index()].clone();
            let counter_slot = match assignment {
                BuildStmtRow::Assign {
                    check: None,
                    slot,
                    op: AssignOp::Add,
                    value,
                    ..
                } if matches!(
                    self.scratch.borrow().expressions[value.index()],
                    BuildExprRow::Int(1) | BuildExprRow::UInt(1)
                ) =>
                {
                    slot
                }
                BuildStmtRow::AssignInt {
                    slot,
                    op: AssignOp::Add,
                    value,
                    ..
                } if matches!(
                    self.scratch.borrow().ints[value.index()],
                    BuildIntRow::Int(1)
                ) =>
                {
                    slot
                }
                _ => return false,
            };
            let condition = self.scratch.borrow().bools[condition.index()].clone();
            let scan_condition = match condition {
                BuildBoolRow::TrimEmptySlot { .. } => ScanCondition::TrimEmpty,
                BuildBoolRow::LiteralCompareSlot {
                    op: BinaryOp::Eq,
                    slot,
                    value: LoweredValue::Bytes(value),
                } if trimmed_slot == Some(slot) && value.is_empty() => ScanCondition::TrimEmpty,
                BuildBoolRow::TrimStrPredicateSlot {
                    predicate: LoweredStrPredicate::StartsWith,
                    needle,
                    ..
                } => ScanCondition::TrimStartsWith(needle.to_vec()),
                BuildBoolRow::StrPredicateSlot {
                    predicate: LoweredStrPredicate::StartsWith,
                    slot,
                    needle,
                    ..
                } => {
                    if trimmed_slot == Some(slot) {
                        ScanCondition::TrimStartsWith(needle.to_vec())
                    } else {
                        ScanCondition::StartsWith(needle.to_vec())
                    }
                }
                _ => return false,
            };
            checks.push(ScanCheck {
                condition: scan_condition,
                counter_slot,
            });
        }
        let Some(else_body) = else_body else {
            return true;
        };
        if else_body.len() != 1 {
            return false;
        }
        self.collect_scan_checks(else_body[0], trimmed_slot, checks)
    }
}

#[cfg(test)]
mod tests {
    use crate::runtime::eval::route_witness::RouteWitnessSink;
    use crate::runtime::eval::{CallableKind, Evaluator, FullBuilder, LoweredFunctionKey};
    use crate::runtime::value::Value;
    use crate::sema::check::Checker;
    use crate::source::{SourceMap, Span};
    use crate::symbol::Name;
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    const WIDE: &str = "value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value";

    fn wide_program(source: &str) -> (Arc<crate::runtime::eval::FullProgram>, SourceMap, crate::source::SourceId, Name) {
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("typed-returns.xsh", source.to_string());
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        let program = FullBuilder::build_compact(&parsed.arena, &checked, source, Arc::new(sources.clone()), source_id)
            .unwrap_or_else(|error| panic!("{source}\n{error:?}"));
        let name = program.symbol_owner().with_current(|| Name::intern("wide"));
        (Arc::new(program), sources, source_id, name)
    }

    fn generic_binaries(sink: &RouteWitnessSink) -> Vec<&'static str> {
        sink.take_records()
            .into_iter()
            .map(|record| record.tag.name)
            .filter(|name| *name == "ExprBinary")
            .collect()
    }

    fn verify_wide_result(source: &str, kind: CallableKind) {
        let (program, sources, source_id, name) = wide_program(source);
        let start = source.find("value * scale").expect("the fixture multiplies once");
        let overflow = Span::new(source_id, start, start + "value * scale".len());
        for force_frames in [false, true] {
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone());
            evaluator.indexed_program = Some(Arc::clone(&program));
            evaluator.force_frames = force_frames;
            let sink = RouteWitnessSink::default();
            evaluator.install_route_witness_sink(sink.clone());
            let mut call = |scale| {
                evaluator
                    .call_indexed_direct(LoweredFunctionKey::Name(name), kind, &[Value::Int(2), Value::Int(scale)], Span::at(source_id, 0))
                    .expect("the wide function is lowered")
            };
            assert_eq!(call(5).unwrap(), Value::Int(42), "{source} frames={force_frames}");
            let error = call(i64::MAX).expect_err("the scaled operand overflows");
            assert_eq!(
                (error.kind.as_str(), error.message.as_str(), error.span),
                ("integer-overflow", "integer overflow", Some(overflow)),
                "{source} frames={force_frames}"
            );
            assert_eq!(generic_binaries(&sink), Vec::<&str>::new(), "{source} frames={force_frames}");
        }
    }

    #[test]
    fn wide_integer_tail_evaluates_typed_operations_and_keeps_its_overflow_span() {
        verify_wide_result(&format!("pure wide(value: Int, scale: Int) -> Int {{\n  {WIDE}\n}}\n"), CallableKind::Pure);
    }

    #[test]
    fn wide_integer_return_statements_evaluate_typed_operations_and_keep_their_overflow_span() {
        verify_wide_result(&format!("pure wide(value: Int, scale: Int) -> Int {{\n  return {WIDE}\n}}\n"), CallableKind::Pure);
        verify_wide_result(
            &format!("pure wide(value: Int, scale: Int) -> Int {{\n  if value % 2 == 0 {{\n    return {WIDE}\n  }}\n  0\n}}\n"),
            CallableKind::Pure,
        );
        verify_wide_result(&format!("proc wide(value: Int, scale: Int) -> Int {{\n  {WIDE}\n}}\n"), CallableKind::Proc);
    }

    #[test]
    fn wide_boolean_tail_evaluates_typed_operations_and_short_circuits() {
        let source = "pure wide(value: Int) -> Bool {\n  (value % 2 == 0 and value * 2 > 0 and value % 3 == 0 and value % 5 == 0 and value % 7 == 0) or value % 11 == 1\n}\n";
        let (program, sources, source_id, name) = wide_program(source);
        let start = source.find("value * 2").expect("the fixture doubles once");
        let overflow = Span::new(source_id, start, start + "value * 2".len());
        for force_frames in [false, true] {
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone());
            evaluator.indexed_program = Some(Arc::clone(&program));
            evaluator.force_frames = force_frames;
            let sink = RouteWitnessSink::default();
            evaluator.install_route_witness_sink(sink.clone());
            let mut call = |value| {
                evaluator
                    .call_indexed_direct(LoweredFunctionKey::Name(name), CallableKind::Pure, &[Value::Int(value)], Span::at(source_id, 0))
                    .expect("the wide function is lowered")
            };
            for (value, expected) in [(0, false), (420, true), (12, true), (i64::MAX, false)] {
                assert_eq!(call(value).unwrap(), Value::Bool(expected), "value={value} frames={force_frames}");
            }
            let error = call(1 << 62).expect_err("the doubled operand overflows");
            assert_eq!(
                (error.kind.as_str(), error.message.as_str(), error.span),
                ("integer-overflow", "integer overflow", Some(overflow)),
                "frames={force_frames}"
            );
            assert_eq!(generic_binaries(&sink), Vec::<&str>::new(), "frames={force_frames}");
        }
    }
}
