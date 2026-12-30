use super::super::super::lowered_ops::{is_string_keyed_record, published_map};
use super::{
    Arc, AssignOp, ExprView, FullExecution, FullTag, LoweredTypeCheck, LoweredValue, MapKey,
    Name, ResolvedAssignStep, RuntimeError, Span, indexed_error,
    indexed_value, lowered_assign_value, lowered_map_literal_key, lowered_record_field,
    lowered_freeze_large_slot_list, lowered_record_field_value, store_list_item, store_map_entry, ValueView, value_matches_static_type,
};

// A singleton RHS carries its item directly through assignment execution,
// avoiding a temporary list while retaining ordinary RHS-before-update order.
pub(super) fn indexed_assignment_operand(
    execution: &FullExecution<'_>,
    value: u32,
    op: AssignOp,
    span: Span,
) -> Result<(u32, bool), RuntimeError> {
    if op == AssignOp::Add {
        let (tag, payload) = indexed_value(execution.instruction_id(value), span)?;
        if tag == FullTag::ExprList {
            let ExprView::List(mut items) = ExprView::decode(execution, tag, payload)
                .map_err(|error| indexed_error(error, span))?
            else {
                unreachable!("list instruction tag has a list view")
            };
            if items.len() == 1 {
                let item = items.next().expect("singleton list has one operand")
                    .map_err(|error| indexed_error(error, span))?;
                return Ok((item.raw(), true));
            }
        }
    }
    Ok((value, false))
}

// Taking a container is safe only after both operands prove a list update.
// Other operations may fail, and defers must still see the original target.
pub(super) fn apply_indexed_assignment(
    current: &mut LoweredValue,
    op: AssignOp,
    value: LoweredValue,
    singleton: bool,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if indexed_assignment_takes_target(current, op, &value, singleton) {
        let owned = std::mem::replace(current, LoweredValue::Unit);
        return if singleton {
            super::super::lowered_method_value(owned, "push", smallvec::smallvec![value], span)
        } else {
            lowered_assign_value(op, owned, value, span)
        };
    }
    let value = if singleton {
        LoweredValue::List(vec![value])
    } else {
        value
    };
    lowered_assign_value(op, current.clone(), value, span)
}

#[inline]
pub(super) fn indexed_assignment_takes_target(
    current: &LoweredValue,
    op: AssignOp,
    value: &LoweredValue,
    singleton: bool,
) -> bool {
    op == AssignOp::Add
        && matches!(current, LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_))
        && (singleton
            || matches!(
                value,
                LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_)
            ))
}

pub(super) fn resolve_assign_index(
    value: LoweredValue,
    span: Span,
) -> Result<ResolvedAssignStep, RuntimeError> {
    Ok(match value {
        LoweredValue::Int(index) => ResolvedAssignStep::List(index),
        value => ResolvedAssignStep::Map(lowered_map_literal_key(&value, span)?),
    })
}

pub(super) fn validate_indexed_assignment(
    value: &LoweredValue,
    check: &LoweredTypeCheck,
    span: Span,
) -> Result<(), RuntimeError> {
    if !value_matches_static_type(ValueView::Lowered(value), &check.ty) {
        return Err(assignment_constraint_error(check, span));
    }
    Ok(())
}

fn assignment_constraint_error(check: &LoweredTypeCheck, span: Span) -> RuntimeError {
    RuntimeError::new(
        "type-error",
        format!("assignment violates UInt constraint in {}", check.name),
    )
    .with_span(span)
}

/// For an owned function slot, check both halves of a UInt list before
/// editing its record field. The checked-list receipt is for this backing
/// and this type only; a changed or unrecognized prefix is checked again.
/// Return the operand unchanged when this is not that exact operation.
pub(super) fn append_checked_local_record_list(
    root: &mut LoweredValue,
    path: &[ResolvedAssignStep],
    op: AssignOp,
    value: LoweredValue,
    singleton: bool,
    check: &LoweredTypeCheck,
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    use super::super::{
        ACCEPTED_CONTAINER_MIN_LEN, CheckedRecord, lowered_value_fits, remember_accepted,
    };
    let [ResolvedAssignStep::Field(field)] = path else {
        return Ok(Some(value));
    };
    let crate::sema::types::Type::List(item) = check.ty.as_ref() else {
        return Ok(Some(value));
    };
    if !matches!(item.as_ref(), crate::sema::types::Type::UInt)
        || !matches!(root, LoweredValue::Record(_) | LoweredValue::RecordVec(_))
    {
        return Ok(Some(value));
    }
    let Some(current) = lowered_record_field(root, *field) else {
        return Ok(Some(value));
    };
    if !indexed_assignment_takes_target(current, op, &value, singleton) {
        return Ok(Some(value));
    }
    let suffix_type = if singleton { item.as_ref() } else { check.ty.as_ref() };
    if !lowered_value_fits(current, &check.ty) || !lowered_value_fits(&value, suffix_type) {
        return Err(assignment_constraint_error(check, span));
    }

    let mut suffix = if singleton {
        vec![value]
    } else {
        value.into_list_items().expect("checked list append operand")
    };
    let target = super::super::super::lowered_ops::lowered_record_field_mut(root, *field, span)?;
    if matches!(target, LoweredValue::DenseList(_)) {
        let dense = std::mem::replace(target, LoweredValue::Unit);
        let LoweredValue::DenseList(dense) = dense else { unreachable!("dense append target") };
        *target = LoweredValue::List(dense.to_values());
    }
    if let LoweredValue::List(items) = target {
        let items = std::mem::take(items);
        *target = LoweredValue::SharedList(if items.is_empty() { crate::runtime::eval::empty_shared_list() } else { Arc::new(items) });
    }
    let LoweredValue::SharedList(items) = target else {
        unreachable!("checked append target was a list")
    };
    crate::runtime::eval::append_shared_list(items, &mut suffix);
    if items.len() >= ACCEPTED_CONTAINER_MIN_LEN {
        // Only membership in the same UInt type was checked on each side,
        // so concatenation yields this exact, checked backing's type.
        remember_accepted(CheckedRecord::List(Arc::downgrade(items)), &check.ty);
    }
    Ok(None)
}

pub(super) fn checked_indexed_assignment(
    current: &LoweredValue,
    op: AssignOp,
    value: LoweredValue,
    singleton: bool,
    check: &LoweredTypeCheck,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let rhs = if singleton {
        LoweredValue::List(vec![value])
    } else {
        value
    };
    let replacement = if op == AssignOp::Set {
        rhs
    } else {
        lowered_assign_value(op, current.clone(), rhs, span)?
    };
    validate_indexed_assignment(&replacement, check, span)?;
    Ok(replacement)
}

// Validate the complete path before copying or rebuilding an ancestor. The root
// is observed after the RHS so unrelated changes made by either operand survive.
pub(super) fn apply_indexed_path_assignment(
    root: &mut LoweredValue,
    path: &[ResolvedAssignStep],
    op: AssignOp,
    value: LoweredValue,
    singleton: bool,
    check: Option<&LoweredTypeCheck>,
    span: Span,
) -> Result<(), RuntimeError> {
    let mut shared_list_write = None;
    let result = apply_indexed_path_assignment_steps(
        root,
        path,
        op,
        value,
        singleton,
        check,
        span,
        &mut shared_list_write,
    );
    restore_shared_list_item_evidence(root, path, shared_list_write);
    result
}

/// The index of the shared list step a path write descends into, the index of
/// the item it changes, and the cache evidence the list had before the write.
type SharedListWrite = (usize, usize, crate::runtime::eval::SharedListEvidence);

fn restore_shared_list_item_evidence(
    root: &LoweredValue,
    path: &[ResolvedAssignStep],
    shared_list_write: Option<SharedListWrite>,
) {
    let Some((position, index, evidence)) = shared_list_write else { return };
    let mut node = root;
    for step in &path[..position] {
        let Some(next) = lower_indexed_path_step(node, step) else { return };
        node = next;
    }
    let LoweredValue::SharedList(list) = node else { return };
    crate::runtime::eval::restore_shared_list_item_evidence(list, evidence, index);
}

fn lower_indexed_path_step<'a>(
    node: &'a LoweredValue,
    step: &ResolvedAssignStep,
) -> Option<&'a LoweredValue> {
    match (step, node) {
        (ResolvedAssignStep::Field(name), record) => lowered_record_field(record, *name),
        (ResolvedAssignStep::Map(key), LoweredValue::Map(map)) => map.get(key),
        (ResolvedAssignStep::Map(crate::map_key::MapKey::Str(key)), record)
            if is_string_keyed_record(record) =>
        {
            lowered_record_field(record, Name::intern(key))
        }
        (ResolvedAssignStep::List(index), LoweredValue::Map(map)) => map.get(&MapKey::Int(*index)),
        (ResolvedAssignStep::List(index), LoweredValue::List(list)) => list.get(*index as usize),
        (ResolvedAssignStep::List(index), LoweredValue::SharedList(list)) => list.get(*index as usize),
        _ => None,
    }
}

fn apply_indexed_path_assignment_steps(
    root: &mut LoweredValue,
    path: &[ResolvedAssignStep],
    op: AssignOp,
    value: LoweredValue,
    singleton: bool,
    check: Option<&LoweredTypeCheck>,
    span: Span,
    shared_list_write: &mut Option<SharedListWrite>,
) -> Result<(), RuntimeError> {
    if op != AssignOp::Set {
        let mut node = &mut *root;
        for (position, step) in path.iter().enumerate() {
            node = match step {
                ResolvedAssignStep::Field(name) => match super::super::super::lowered_ops::lowered_record_field_mut(node, *name, span) {
                    Ok(value) => value,
                    Err(_) => break,
                },
                ResolvedAssignStep::Map(key) => match node {
                    LoweredValue::Map(map) => match Arc::make_mut(map).get_mut(key) {
                        Some(value) => value,
                        None => break,
                    },
                    _ => break,
                },
                ResolvedAssignStep::List(index) => match node {
                    LoweredValue::List(list) => match list.get_mut(*index as usize) {
                        Some(value) => value,
                        None => break,
                    },
                    LoweredValue::SharedList(list) => {
                        let (items, evidence) = crate::runtime::eval::make_mut_shared_list(list);
                        if shared_list_write.is_none() {
                            *shared_list_write = Some((position, *index as usize, evidence));
                        }
                        match items.get_mut(*index as usize) {
                            Some(value) => value,
                            None => break,
                        }
                    }
                    LoweredValue::DenseList(_) => {
                        let dense = std::mem::replace(node, LoweredValue::Unit);
                        let LoweredValue::DenseList(dense) = dense else { unreachable!("dense list node") };
                        *node = LoweredValue::List(dense.to_values());
                        let LoweredValue::List(list) = node else { unreachable!("converted list node") };
                        match list.get_mut(*index as usize) {
                            Some(value) => value,
                            None => break,
                        }
                    }
                    _ => break,
                },
            };
        }
    }
    let mut selected = &*root;
    let mut inline_field = None;
    for (position, step) in path.iter().enumerate() {
        if let ResolvedAssignStep::Field(name) = step
            && matches!(
                selected,
                LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)
            )
            && position + 1 == path.len()
        {
            inline_field = Some(
                lowered_record_field_value(selected, *name).ok_or_else(|| {
                    RuntimeError::new("missing-field", name.to_string()).with_span(span)
                })?,
            );
            break;
        }
        selected = match (step, selected) {
            (ResolvedAssignStep::Field(name), record) => {
                lowered_record_field(record, *name).ok_or_else(|| {
                    RuntimeError::new("missing-field", name.to_string()).with_span(span)
                })?
            }
            (ResolvedAssignStep::Map(key), LoweredValue::Map(map)) => {
                super::super::super::lowered_ops::require_lowered_map_key_domain(map, key.as_ref(), span)?;
                if position + 1 == path.len() && op == AssignOp::Set {
                    break;
                }
                map.get(key).ok_or_else(|| {
                    RuntimeError::new("map-missing", format!("map has no key {key:?}"))
                        .with_span(span)
                })?
            }
            (ResolvedAssignStep::Map(MapKey::Str(key)), record) if is_string_keyed_record(record) => {
                if position + 1 == path.len() && op == AssignOp::Set {
                    break;
                }
                lowered_record_field(record, Name::intern(key)).ok_or_else(|| {
                    RuntimeError::new("map-missing", format!("map has no key {:?}", MapKey::Str(key.clone())))
                        .with_span(span)
                })?
            }
            (ResolvedAssignStep::List(index), LoweredValue::Map(map)) => {
                super::super::super::lowered_ops::require_lowered_map_key_domain(
                    map,
                    crate::map_key::MapKeyRef::Int(*index),
                    span,
                )?;
                if position + 1 == path.len() && op == AssignOp::Set {
                    break;
                }
                let key = MapKey::Int(*index);
                map.get(&key).ok_or_else(|| {
                    RuntimeError::new("map-missing", format!("map has no key {key:?}"))
                        .with_span(span)
                })?
            }
            (ResolvedAssignStep::List(index), LoweredValue::List(list)) => {
                list.get(*index as usize).ok_or_else(|| {
                    RuntimeError::new("index-out-of-range", "list index").with_span(span)
                })?
            }
            (ResolvedAssignStep::List(index), LoweredValue::SharedList(list)) => {
                list.get(*index as usize).ok_or_else(|| {
                    RuntimeError::new("index-out-of-range", "list index").with_span(span)
                })?
            }
            (ResolvedAssignStep::List(index), LoweredValue::DenseList(list)) => {
                if list.get(*index as usize).is_none() {
                    return Err(RuntimeError::new("index-out-of-range", "list index").with_span(span));
                }
                if position + 1 == path.len() && op == AssignOp::Set {
                    break;
                }
                return Err(RuntimeError::new(
                    "type-error",
                    "compound assignment to a dense list element is not supported",
                )
                .with_span(span));
            }
            _ => {
                return Err(RuntimeError::new(
                    "type-error",
                    "assignment path requires a compatible collection",
                )
                .with_span(span));
            }
        };
    }
    let selected = inline_field.as_ref().unwrap_or(selected);
    // Fallible arithmetic finishes before mutable descent. List concatenation is
    // safe to consume in place once both operand types have been established.
    let consume_list = check.is_none()
        && op == AssignOp::Add
        && matches!(
            selected,
            LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_)
        )
        && (singleton
            || matches!(
                value,
                LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_)
            ));
    let mut operand = Some(value);
    let replacement = if consume_list {
        None
    } else {
        let value = operand.take().expect("assignment operand");
        let rhs = if singleton {
            LoweredValue::List(vec![value])
        } else {
            value
        };
        Some(if op == AssignOp::Set {
            rhs
        } else {
            lowered_assign_value(op, selected.clone(), rhs, span)?
        })
    };
    if let (Some(check), Some(replacement)) = (check, replacement.as_ref()) {
        validate_indexed_assignment(replacement, check, span)?;
    }
    let mut replacement = replacement;
    let mut selected = root;
    for (position, step) in path.iter().enumerate() {
        let last = position + 1 == path.len();
        selected = match step {
            ResolvedAssignStep::Field(name) => {
                super::super::super::lowered_ops::lowered_record_field_mut(selected, *name, span)?
            }
            ResolvedAssignStep::Map(key) => {
                if is_string_keyed_record(selected) {
                    *selected = published_map(std::mem::replace(selected, LoweredValue::Unit));
                }
                let LoweredValue::Map(map) = selected else {
                    unreachable!("validated map path")
                };
                if last && let Some(value) = replacement.take() {
                    store_map_entry(map, key.as_ref(), value);
                    return Ok(());
                }
                Arc::make_mut(map).get_mut(key).expect("validated map key")
            }
            ResolvedAssignStep::List(index) => match selected {
                LoweredValue::Map(map) => {
                    if last && let Some(value) = replacement.take() {
                        store_map_entry(map, crate::map_key::MapKeyRef::Int(*index), value);
                        return Ok(());
                    }
                    Arc::make_mut(map).get_mut(&MapKey::Int(*index)).expect("validated map key")
                }
                LoweredValue::List(list) => &mut list[*index as usize],
                LoweredValue::SharedList(list) => {
                    if last && let Some(value) = replacement.take() {
                        store_list_item(list, *index as usize, value);
                        return Ok(());
                    }
                    let (items, evidence) = crate::runtime::eval::make_mut_shared_list(list);
                    if shared_list_write.is_none() {
                        *shared_list_write = Some((position, *index as usize, evidence));
                    }
                    &mut items[*index as usize]
                }
                LoweredValue::DenseList(dense) => {
                    if last && let Some(value) = replacement.take() {
                        match dense.assign(*index as usize, &value) {
                            Ok(()) => return Ok(()),
                            Err(()) => replacement = Some(value),
                        }
                    } else if !last {
                        return Err(RuntimeError::new(
                            "type-error",
                            "nested assignment through a dense list element is not supported",
                        )
                        .with_span(span));
                    }
                    let dense = std::mem::replace(selected, LoweredValue::Unit);
                    let LoweredValue::DenseList(dense) = dense else { unreachable!("dense list path") };
                    *selected = LoweredValue::List(dense.to_values());
                    match selected {
                        LoweredValue::List(list) => &mut list[*index as usize],
                        _ => unreachable!("converted list path"),
                    }
                }
                _ => unreachable!("validated list path"),
            },
        };
    }
    *selected = match replacement {
        Some(value) => value,
        None => apply_indexed_assignment(
            selected,
            op,
            operand.expect("consuming list operand"),
            singleton,
            span,
        )?,
    };
    lowered_freeze_large_slot_list(selected);
    Ok(())
}

/// Whether two values are the same container through shared backing.
///
/// A consuming call only takes the value out of its slot when the slot still
/// holds the very container the receiver was read from: an argument may have
/// replaced it, and that replacement must be what the slot ends up with.
pub(in crate::runtime::eval::lowered_run) fn lowered_shares_backing(left: &LoweredValue, right: &LoweredValue) -> bool {
    match (left, right) {
        (LoweredValue::Record(left), LoweredValue::Record(right))
        | (LoweredValue::Module(left), LoweredValue::Module(right)) => Arc::ptr_eq(left, right),
        (LoweredValue::RecordVec(left), LoweredValue::RecordVec(right)) => Arc::ptr_eq(left, right),
        (LoweredValue::Map(left), LoweredValue::Map(right)) => Arc::ptr_eq(left, right),
        (LoweredValue::Set(left), LoweredValue::Set(right)) => Arc::ptr_eq(left, right),
        (LoweredValue::SharedList(left), LoweredValue::SharedList(right)) => {
            Arc::ptr_eq(left, right)
        }
        (LoweredValue::DenseList(left), LoweredValue::DenseList(right)) => left.shares_backing(right),
        _ => false,
    }
}

#[cfg(test)]
#[test]
fn checked_owned_record_append_reuses_unique_list_and_detaches_real_snapshot() {
    use crate::sema::types::Type;
    crate::symbol::SymbolOwner::new().with_current(|| {
        let field = Name::intern("items");
        let check = LoweredTypeCheck {
            ty: Arc::new(Type::List(Box::new(Type::UInt))),
            name: Arc::from("List[UInt]"),
            schema: None,
        };
        let mut initial = Vec::with_capacity(64);
        initial.resize(16, LoweredValue::Int(1));
        let initial_backing = initial.as_ptr();
        let mut record = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(field, LoweredValue::List(initial))]));
        let path = [ResolvedAssignStep::Field(field)];
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let append = |record: &mut LoweredValue, n| {
            append_checked_local_record_list(
                record, &path, AssignOp::Add, LoweredValue::Int(n), true, &check, span,
            )
        };
        let list = |record: &LoweredValue| {
            let Some(LoweredValue::SharedList(items)) = lowered_record_field(record, field) else {
                panic!("checked append retains a shared backing for its receipt");
            };
            (items.as_ptr(), items.len())
        };
        assert!(append(&mut record, 2).unwrap().is_none());
        assert!(append(&mut record, 3).unwrap().is_none());
        assert_eq!(list(&record), (initial_backing, 18));
        let before_failure = list(&record);
        assert_eq!(append(&mut record, -1).unwrap_err().kind, "type-error");
        assert_eq!(list(&record), before_failure);

        let snapshot = record.clone();
        assert!(append(&mut record, 4).unwrap().is_none());
        assert_eq!(list(&snapshot), (initial_backing, 18));
        assert_eq!(list(&record).1, 19);
        assert_ne!(list(&record).0, initial_backing);
    });
}
