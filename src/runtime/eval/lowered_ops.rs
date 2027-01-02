//! Lowered value operations and method dispatch.
//!
//! Pure functions over `LoweredValue`/`LoweredType` (no `Evaluator`/`self`),
//! split out of the monolithic `eval.rs`. The IR types live in the parent
//! module and are imported via `super::`.

use crate::runtime::value::NetEndpoint;
use super::lower::take_shared;
use super::{
    LoweredReturnKind, LoweredStatsValue, LoweredStrPredicate, LoweredTagValue, LoweredType,
    LoweredValue, MethodArgs, add_error_context, bytes_contains, bytes_find,
    lowered_bytes_view_value, lowered_inline_stats_field_value, lowered_record_vec_get,
    lowered_stats_field_value, lowered_str_view_value, lowered_values_semantically_equal,
    normalize_path_value, path_basename_bytes, path_extension_bytes, path_name_bytes,
    path_parent, path_posix_dirname, path_posix_extension, path_posix_extension_bytes,
    path_text_field, path_value_from_pathbuf, path_with_ext, path_with_ext_bytes,
    pathbuf_from_path_value,
};
use super::lowered_run::lowered_held_value;
use super::type_view::ValueView;
use crate::map_key::{MapKey, MapKeyRef};
use crate::runtime::process::{ProcessStatus, ProcessStatusKind, failed_segment};
use crate::runtime::value::{
    ErrorContext, PathValue, RecordMap, RecordShapeData, RegexValue, ResultValue, RuntimeError, Value,
    error_constructor,
};
use crate::source::Span;
use crate::symbol::Name;
use crate::syntax::node::{AssignOp, BinaryOp};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) fn append_lowered_list_element(
    output: &mut Vec<LoweredValue>,
    value: LoweredValue,
    splice: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    if splice {
        let items = match value.materialize_list() {
            LoweredValue::List(items) => items,
            LoweredValue::DenseList(items) => items.to_values(),
            LoweredValue::SharedList(items) => match Arc::try_unwrap(items) {
                Ok(items) => items,
                Err(items) => {
                    reserve_list_elements(output, items.len(), span)?;
                    output.extend(items.iter().cloned());
                    return Ok(());
                }
            },
            other => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!(
                        "list literal splice requires List, found {}",
                        other.type_name()
                    ),
                )
                .with_span(span));
            }
        };
        reserve_list_elements(output, items.len(), span)?;
        output.extend(items);
    } else {
        reserve_list_elements(output, 1, span)?;
        output.push(lowered_held_value(value));
    }
    Ok(())
}

fn reserve_list_elements(output: &mut Vec<LoweredValue>, additional: usize, span: Span) -> Result<(), RuntimeError> {
    output.try_reserve(additional).map_err(|_| {
        RuntimeError::new("list-capacity", "list literal exceeds available capacity").with_span(span)
    })
}

pub(super) fn lowered_map_key_ref(
    value: &LoweredValue,
    span: Span,
) -> Result<MapKeyRef<'_>, RuntimeError> {
    lowered_scalar_key_ref(value).ok_or_else(|| {
        RuntimeError::new("type-error", "Map keys require an ordered scalar value").with_span(span)
    })
}

pub(super) fn lowered_scalar_key_ref(value: &LoweredValue) -> Option<MapKeyRef<'_>> {
    Some(match value {
        LoweredValue::Int(value) => MapKeyRef::Int(*value),
        LoweredValue::Bool(value) => MapKeyRef::Bool(*value),
        LoweredValue::Duration(value) => MapKeyRef::Duration(value.millis),
        LoweredValue::Path(value) => MapKeyRef::Path(&value.bytes),
        LoweredValue::Str(value) => MapKeyRef::Str(value),
        LoweredValue::StrView(view) => MapKeyRef::Str(view.as_str()),
        LoweredValue::Bytes(value) => MapKeyRef::Bytes(value),
        LoweredValue::BytesView(view) => MapKeyRef::Bytes(view.as_slice()),
        _ => return None,
    })
}

pub(super) fn lowered_map_key_value(key: &MapKey) -> LoweredValue {
    match key {
        MapKey::Str(value) => LoweredValue::Str(value.clone()),
        MapKey::Int(value) => LoweredValue::Int(*value),
        MapKey::Bool(value) => LoweredValue::Bool(*value),
        MapKey::Bytes(value) => LoweredValue::Bytes(value.clone().into()),
        MapKey::Path(value) => LoweredValue::Path(PathValue {
            bytes: value.to_vec(),
        }),
        MapKey::Duration(value) => {
            LoweredValue::Duration(crate::runtime::value::DurationValue { millis: *value })
        }
    }
}

pub(super) fn lowered_map_literal_key(
    value: &LoweredValue,
    span: Span,
) -> Result<MapKey, RuntimeError> {
    match value {
        // Keep the shared backing of a stored key; `to_owned` copies the text.
        LoweredValue::Str(text) => Ok(MapKey::Str(Arc::clone(text))),
        LoweredValue::Bytes(bytes) => Ok(MapKey::Bytes(bytes.to_arc())),
        _ => Ok(lowered_map_key_ref(value, span)?.to_owned()),
    }
}

pub(super) fn require_lowered_map_key_domain(
    map: &BTreeMap<MapKey, LoweredValue>,
    key: MapKeyRef<'_>,
    span: Span,
) -> Result<(), RuntimeError> {
    if map
        .first_key_value()
        .is_some_and(|(existing, _)| !existing.as_ref().same_domain(key))
    {
        return Err(RuntimeError::new(
            "type-error",
            "Map keys require one scalar domain without conversion",
        )
        .with_span(span));
    }
    Ok(())
}

pub(super) fn append_lowered_map_literal(
    output: &mut BTreeMap<MapKey, LoweredValue>,
    key: Option<MapKey>,
    value: LoweredValue,
    span: Span,
) -> Result<(), RuntimeError> {
    if let Some(key) = key {
        require_lowered_map_key_domain(output, key.as_ref(), span)?;
        output.insert(key, lowered_held_value(value));
    } else {
        let LoweredValue::Map(values) = value else {
            return Err(
                RuntimeError::new("type-error", "map literal spreads require Map").with_span(span),
            );
        };
        if let Some((key, _)) = values.first_key_value() {
            require_lowered_map_key_domain(output, key.as_ref(), span)?;
        }
        output.extend(take_shared(values));
    }
    Ok(())
}

pub(super) fn lowered_binary_op(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge
            | BinaryOp::Or
            | BinaryOp::And
            | BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Rem
            | BinaryOp::In
            | BinaryOp::NotIn
            | BinaryOp::Union
            | BinaryOp::Intersect
    )
}

pub(super) fn arc_str_concat<'a>(parts: impl Iterator<Item = &'a str> + Clone) -> Arc<str> {
    let len = parts.clone().map(str::len).sum();
    let mut bytes = Arc::<[u8]>::new_uninit_slice(len);
    let target = Arc::get_mut(&mut bytes).expect("new Arc has no aliases");
    let mut offset = 0;
    for part in parts {
        // SAFETY: structure(none): reads no prepared IR; the parts sum to len, so each copy stays inside target and the ranges do not overlap the borrowed sources.
        unsafe {
            std::ptr::copy_nonoverlapping(
                part.as_ptr(),
                target.as_mut_ptr().cast::<u8>().add(offset),
                part.len(),
            );
        }
        offset += part.len();
    }
    debug_assert_eq!(offset, len);
    // SAFETY: structure(none): reads no prepared IR; every byte was initialized from str parts, so the result is valid UTF-8, and [u8] and str share one ArcInner layout.
    unsafe { Arc::from_raw(Arc::into_raw(bytes.assume_init()) as *const str) }
}

fn arc_str_ascii_case(text: &str, upper: bool) -> Arc<str> {
    debug_assert!(text.is_ascii());
    let mut bytes = Arc::<[u8]>::new_uninit_slice(text.len());
    let target = Arc::get_mut(&mut bytes).expect("new Arc has no aliases");
    for (slot, byte) in target.iter_mut().zip(text.bytes()) {
        slot.write(if upper { byte.to_ascii_uppercase() } else { byte.to_ascii_lowercase() });
    }
    // SAFETY: structure(none): reads no prepared IR; every byte was initialized from ASCII input and ASCII case mapping keeps it ASCII, and [u8] and str share one layout.
    unsafe { Arc::from_raw(Arc::into_raw(bytes.assume_init()) as *const str) }
}

pub(super) fn lowered_binary_value(
    op: BinaryOp,
    left: LoweredValue,
    right: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if matches!(op, BinaryOp::In | BinaryOp::NotIn) {
        let found = lowered_membership_value(&left, &right, span)?;
        return Ok(LoweredValue::Bool(if op == BinaryOp::In {
            found
        } else {
            !found
        }));
    }
    if op == BinaryOp::Eq {
        return Ok(LoweredValue::Bool(lowered_values_semantically_equal(
            &left, &right,
        )));
    }
    if op == BinaryOp::Ne {
        return Ok(LoweredValue::Bool(!lowered_values_semantically_equal(
            &left, &right,
        )));
    }
    if let LoweredValue::Set(elements) = left {
        return super::set::lowered_set_binary_value(op, elements, &right, span);
    }
    if op == BinaryOp::Add && matches!(left, LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_) | LoweredValue::EnvPathList(_)) {
        return lowered_method_value(left, "extend", smallvec::smallvec![right], span);
    }
    if let (Some(left_text), Some(right_text)) =
        (lowered_str_value(&left), lowered_str_value(&right))
    {
        if op == BinaryOp::Add {
            // The empty string is the concatenation identity and keeps a
            // shared view on the other operand instead of copying it.
            if left_text.is_empty() {
                return Ok(right.clone());
            }
            if right_text.is_empty() {
                return Ok(left.clone());
            }
        }
        return match op {
            BinaryOp::Add => Ok(LoweredValue::Str(arc_str_concat(
                [left_text, right_text].into_iter(),
            ))),
            BinaryOp::Lt => Ok(LoweredValue::Bool(left_text < right_text)),
            BinaryOp::Le => Ok(LoweredValue::Bool(left_text <= right_text)),
            BinaryOp::Gt => Ok(LoweredValue::Bool(left_text > right_text)),
            BinaryOp::Ge => Ok(LoweredValue::Bool(left_text >= right_text)),
            _ => Err(
                RuntimeError::new("type-error", "invalid lowered binary operation").with_span(span),
            ),
        };
    }
    if matches!(&left, LoweredValue::Duration(_)) || matches!(&right, LoweredValue::Duration(_)) {
        if let (LoweredValue::Duration(a), LoweredValue::Duration(b)) = (&left, &right) {
            let ordered = match op {
                BinaryOp::Lt => Some(a.millis < b.millis),
                BinaryOp::Le => Some(a.millis <= b.millis),
                BinaryOp::Gt => Some(a.millis > b.millis),
                BinaryOp::Ge => Some(a.millis >= b.millis),
                _ => None,
            };
            if let Some(value) = ordered {
                return Ok(LoweredValue::Bool(value));
            }
        }
        let operand = |value: &LoweredValue| match value {
            LoweredValue::Duration(value) => {
                Ok(crate::duration::DurationOperand::Millis(value.millis))
            }
            LoweredValue::Int(value) => Ok(crate::duration::DurationOperand::Count(*value)),
            _ => Err(
                RuntimeError::new("type-error", "invalid Duration arithmetic dimensions")
                    .with_span(span),
            ),
        };
        return checked_duration_binary(op, operand(&left)?, operand(&right)?, span).map(|value| match value {
            crate::duration::DurationResult::Millis(millis) => {
                LoweredValue::Duration(crate::runtime::value::DurationValue { millis })
            }
            crate::duration::DurationResult::Count(value) => LoweredValue::Int(value),
        });
    }
    match (op, left, right) {
        (BinaryOp::Add, LoweredValue::Float(left), LoweredValue::Float(right)) => Ok(
            LoweredValue::Float(crate::runtime::value::FloatValue::new(left.0 + right.0)),
        ),
        (BinaryOp::Sub, LoweredValue::Float(left), LoweredValue::Float(right)) => Ok(
            LoweredValue::Float(crate::runtime::value::FloatValue::new(left.0 - right.0)),
        ),
        (BinaryOp::Sub, LoweredValue::Int(0), LoweredValue::Float(right)) => Ok(
            LoweredValue::Float(crate::runtime::value::FloatValue::new(-right.0)),
        ),
        (BinaryOp::Mul, LoweredValue::Float(left), LoweredValue::Float(right)) => Ok(
            LoweredValue::Float(crate::runtime::value::FloatValue::new(left.0 * right.0)),
        ),
        (BinaryOp::Div, LoweredValue::Float(left), LoweredValue::Float(right)) => Ok(
            LoweredValue::Float(crate::runtime::value::FloatValue::new(left.0 / right.0)),
        ),
        (BinaryOp::Lt, LoweredValue::Float(left), LoweredValue::Float(right)) => {
            Ok(LoweredValue::Bool(left.0 < right.0))
        }
        (BinaryOp::Le, LoweredValue::Float(left), LoweredValue::Float(right)) => {
            Ok(LoweredValue::Bool(left.0 <= right.0))
        }
        (BinaryOp::Gt, LoweredValue::Float(left), LoweredValue::Float(right)) => {
            Ok(LoweredValue::Bool(left.0 > right.0))
        }
        (BinaryOp::Ge, LoweredValue::Float(left), LoweredValue::Float(right)) => {
            Ok(LoweredValue::Bool(left.0 >= right.0))
        }
        (BinaryOp::Lt, LoweredValue::Int(left), LoweredValue::Int(right)) => {
            Ok(LoweredValue::Bool(left < right))
        }
        (BinaryOp::Le, LoweredValue::Int(left), LoweredValue::Int(right)) => {
            Ok(LoweredValue::Bool(left <= right))
        }
        (BinaryOp::Gt, LoweredValue::Int(left), LoweredValue::Int(right)) => {
            Ok(LoweredValue::Bool(left > right))
        }
        (BinaryOp::Ge, LoweredValue::Int(left), LoweredValue::Int(right)) => {
            Ok(LoweredValue::Bool(left >= right))
        }
        (
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem,
            LoweredValue::Int(left),
            LoweredValue::Int(right),
        ) => Ok(LoweredValue::Int(checked_int_binary(
            op, left, right, span,
        )?)),
        _ => {
            Err(RuntimeError::new("type-error", "invalid lowered binary operation").with_span(span))
        }
    }
}

/// Membership borrows backing storage, including string and byte views, and
/// tests key presence independently of the value stored under that key.
pub(super) fn lowered_membership_value(
    needle: &LoweredValue,
    container: &LoweredValue,
    span: Span,
) -> Result<bool, RuntimeError> {
    if let (Some(needle), Some(container)) =
        (lowered_str_value(needle), lowered_str_value(container))
    {
        return Ok(bytes_contains(container.as_bytes(), needle.as_bytes()));
    }
    if let (Some(needle), Some(container)) =
        (lowered_bytes_value(needle), lowered_bytes_value(container))
    {
        return Ok(bytes_contains(container, needle));
    }
    match container {
        LoweredValue::EnvPathList(paths) => Ok(paths.entries().iter().any(|path| matches!(needle, LoweredValue::Path(needle) if path == needle))),
        LoweredValue::List(items) => Ok(items
            .iter()
            .any(|item| lowered_values_semantically_equal(item, needle))),
        LoweredValue::SharedList(items) => Ok(items
            .iter()
            .any(|item| lowered_values_semantically_equal(item, needle))),
        LoweredValue::DenseList(items) => Ok((0..items.len())
            .filter_map(|index| items.get(index))
            .any(|item| lowered_values_semantically_equal(&item, needle))),
        LoweredValue::Map(fields) => {
            let key = lowered_map_key_ref(needle, span)?;
            require_lowered_map_key_domain(fields, key, span)?;
            Ok(key.contains_key(fields))
        }
        LoweredValue::Set(elements) => super::set::lowered_set_contains(elements, needle, span),
        LoweredValue::Record(fields) => {
            Ok(fields.contains_key(lowered_str_arg(needle, "in", span)?))
        }
        LoweredValue::RecordVec(fields) => {
            let field = lowered_str_arg(needle, "in", span)?;
            Ok(Name::with_lookup(field, |name| lowered_record_vec_get(fields, name)).flatten().is_some())
        }
        LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_) => Ok(matches!(
            lowered_str_arg(needle, "in", span)?,
            "blanks" | "blobs" | "code" | "comments"
        )),
        LoweredValue::FsEntry(entry) => Ok(entry.has_field(lowered_str_arg(needle, "in", span)?)),
        LoweredValue::Path(path) => {
            let needle_path = match needle {
                LoweredValue::Path(path) => Some(path.display()),
                _ => None,
            };
            let needle = match needle_path.as_deref() {
                Some(text) => text,
                None => lowered_str_arg(needle, "in", span)?,
            };
            Ok(bytes_contains(path.display().as_bytes(), needle.as_bytes()))
        }
        _ => {
            Err(RuntimeError::new("type-error", "unsupported membership operands").with_span(span))
        }
    }
}

pub(super) fn lowered_assertion_comparison(
    op: BinaryOp,
    left: &LoweredValue,
    right: &LoweredValue,
    span: Span,
) -> Result<bool, RuntimeError> {
    match op {
        BinaryOp::Eq => return Ok(lowered_values_semantically_equal(left, right)),
        BinaryOp::Ne => return Ok(!lowered_values_semantically_equal(left, right)),
        BinaryOp::In | BinaryOp::NotIn => {
            let found = lowered_membership_value(left, right, span)?;
            return Ok(if op == BinaryOp::In { found } else { !found });
        }
        _ => {}
    }
    let order = if let (Some(left), Some(right)) =
        (lowered_str_value(left), lowered_str_value(right))
    {
        Some(left.cmp(right))
    } else {
        match (left, right) {
            (LoweredValue::Int(left), LoweredValue::Int(right)) => Some(left.cmp(right)),
            (LoweredValue::Float(left), LoweredValue::Float(right)) => left.0.partial_cmp(&right.0),
            (LoweredValue::Duration(left), LoweredValue::Duration(right)) => {
                Some(left.millis.cmp(&right.millis))
            }
            _ => {
                return Err(
                    RuntimeError::new("type-error", "unsupported comparison operands")
                        .with_span(span),
                );
            }
        }
    };
    Ok(match op {
        BinaryOp::Lt => order == Some(Ordering::Less),
        BinaryOp::Le => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        BinaryOp::Gt => order == Some(Ordering::Greater),
        BinaryOp::Ge => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
        _ => {
            return Err(
                RuntimeError::new("indexed-ir", "invalid assertion comparison").with_span(span),
            );
        }
    })
}

/// Failure details are bounded and built only after the predicate failed.
pub(super) fn lowered_assertion_value_detail(value: &LoweredValue) -> String {
    fn render(value: &LoweredValue, depth: usize) -> String {
        if depth == 3 {
            return value.type_name().to_string();
        }
        if let Some(text) = lowered_str_value(value) {
            let mut result = format!("{:?}", text.chars().take(256).collect::<String>());
            if text.chars().nth(256).is_some() {
                result.push('…');
            }
            return result;
        }
        if let Some(bytes) = lowered_bytes_value(value) {
            return format!(
                "{:?}{}",
                &bytes[..bytes.len().min(256)],
                if bytes.len() > 256 { "…" } else { "" }
            );
        }
        fn items(values: &[LoweredValue], depth: usize) -> String {
            let mut result = values
                .iter()
                .take(8)
                .map(|value| render(value, depth + 1))
                .collect::<Vec<_>>()
                .join(", ");
            if values.len() > 8 {
                result.push_str(", …");
            }
            format!("[{result}]")
        }
        fn render_map_key(key: &MapKey, depth: usize) -> String {
            match key {
                MapKey::Str(value) => format!("{:?}", value.chars().take(64).collect::<String>()),
                _ => render(&lowered_map_key_value(key), depth + 1),
            }
        }
        fn call(name: String, arguments: &[String], more: bool) -> String {
            if arguments.is_empty() {
                return name;
            }
            format!("{name}({}{})", arguments.join(", "), if more { ", …" } else { "" })
        }
        // An error reads as the constructor call that builds it.
        fn error(value: &Value, depth: usize) -> String {
            let Value::Error(error) = value else {
                return "Error".to_string();
            };
            let name = format!("{}.{}", error.family, error.variant);
            // An error built without a message carries its own name as one.
            let mut arguments = error
                .payload
                .iter()
                .filter(|(_, value)| !matches!(value, Value::Str(text) if **text == *name))
                .take(8)
                .filter_map(|(key, value)| {
                    let value = lowered_value_from_runtime_any(value)?;
                    Some(format!("{key}: {}", render(&value, depth + 1)))
                })
                .collect::<Vec<_>>();
            if arguments.is_empty() && !error.message.is_empty() && error.message != name {
                arguments.push(format!("message: {:?}", error.message.chars().take(256).collect::<String>()));
            }
            call(name, &arguments, error.payload.len() > 8)
        }
        match value {
            LoweredValue::ResultOk(value) => format!("Ok({})", render(value, depth + 1)),
            LoweredValue::ResultErr(value) => format!("Err({})", error(value, depth + 1)),
            LoweredValue::Error(value) => error(value, depth),
            LoweredValue::Tag(tag) => {
                let fields = tag.fields.iter().take(8).map(|value| render(value, depth + 1)).collect::<Vec<_>>();
                call(tag.name.to_string(), &fields, tag.fields.len() > 8)
            }
            LoweredValue::Int(value) => value.to_string(),
            LoweredValue::Float(value) => value.format(),
            LoweredValue::Bool(value) => value.to_string(),
            LoweredValue::Null => "null".to_string(),
            LoweredValue::Unit => "()".to_string(),
            LoweredValue::Path(path) => format!(
                "p{:?}",
                path.display().chars().take(256).collect::<String>()
            ),
            LoweredValue::List(values) => items(values, depth),
            LoweredValue::SharedList(values) => items(values, depth),
            LoweredValue::DenseList(values) => items(&values.to_values(), depth),
            LoweredValue::Map(fields) => format!(
                "{{{}}}",
                fields
                    .iter()
                    .take(8)
                    .map(|(key, value)| format!(
                        "{}: {}",
                        render_map_key(key, depth),
                        render(value, depth + 1)
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            LoweredValue::Record(fields) => format!(
                "{{{}}}",
                fields
                    .iter()
                    .take(8)
                    .map(|(key, value)| format!(
                        "{}: {}",
                        key.chars().take(64).collect::<String>(),
                        render(value, depth + 1)
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            LoweredValue::RecordVec(fields) => format!(
                "{{{}}}",
                fields
                    .iter()
                    .take(8)
                    .map(|(key, value)| format!(
                        "{}: {}",
                        key.as_str().as_str().chars().take(64).collect::<String>(),
                        render(value, depth + 1)
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            _ => value.type_name().to_string(),
        }
    }
    render(value, 0)
}

#[cfg(test)]
mod assertion_detail_tests {
    use super::{LoweredValue, lowered_assertion_value_detail};
    use crate::symbol::{Name, SymbolOwner};

    #[test]
    fn assertion_record_vec_details_bound_field_names() {
        SymbolOwner::new().with_current(|| {
            let field = Name::intern("large_field".repeat(1000));
            let value = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(field, LoweredValue::Null)]));
            let detail = lowered_assertion_value_detail(&value);
            assert!(
                detail.len() < 512,
                "field names must not dominate failure details"
            );
            assert!(detail.starts_with("{large_field"));
            assert!(detail.ends_with(": null}"));
        });
    }
}

pub(super) fn checked_int_binary(
    op: BinaryOp,
    left: i64,
    right: i64,
    span: Span,
) -> Result<i64, RuntimeError> {
    crate::arith::checked_int_binary(op, left, right)
        .expect("verified integer binary operation")
        .map_err(|error| {
            let (kind, message) = error.diagnostic();
            RuntimeError::new(kind, message).with_span(span)
        })
}

// Interpreter-only specializations of the canonical checked arithmetic above.
/// Bitmask `2^k - 1` when `divisor` is a positive signed 64-bit power of two
/// (`2^k` for `1 <= k <= 62`, so `2 <= divisor <= 2^62`).
///
/// Kernel-checked arithmetic equivalence (`RemPow2BitAnd.lean`, Lean v4.35.0):
/// for all `x: i64` (including `i64::MIN` and negative values) and `1 <= k <= 62`,
/// `(x % 2^k) == 0` iff `(x & (2^k - 1)) == 0`, and `x % 2^k` never fails.
#[inline]
pub(super) fn pow2_rem_zero_mask(divisor: i64) -> Option<i64> {
    if divisor >= 2 && (divisor as u64).is_power_of_two() {
        Some(divisor - 1)
    } else {
        None
    }
}

/// Returns `Some(false)` for `==` and `Some(true)` for `!=`.
#[inline]
pub(super) fn rem_pow2_zero_negate(op: BinaryOp) -> Option<bool> {
    match op {
        BinaryOp::Eq => Some(false),
        BinaryOp::Ne => Some(true),
        _ => None,
    }
}

/// Evaluates `((value % (mask + 1)) == 0) ^ negate` using a single bitmask test.
#[inline]
pub(super) fn eval_rem_pow2_zero(value: i64, mask: i64, negate: bool) -> bool {
    ((value & mask) == 0) ^ negate
}

#[cfg(test)]
mod rem_pow2_tests {
    use super::*;
    use crate::arith::checked_int_binary;

    #[test]
    fn pow2_rem_zero_matches_checked_rem_for_all_admitted_exponents() {
        let samples = [
            i64::MIN,
            i64::MIN + 1,
            -(1i64 << 62),
            -(1i64 << 62) + 1,
            -(1i64 << 62) - 1,
            -1025,
            -1024,
            -9,
            -8,
            -7,
            -4,
            -3,
            -2,
            -1,
            0,
            1,
            2,
            3,
            4,
            7,
            8,
            9,
            1024,
            1025,
            (1i64 << 62) - 1,
            1i64 << 62,
            (1i64 << 62) + 1,
            i64::MAX - 1,
            i64::MAX,
        ];
        for k in 1..=62u32 {
            let divisor = 1i64 << k;
            let mask = pow2_rem_zero_mask(divisor).expect("2^k for 1<=k<=62 is admitted");
            assert_eq!(mask, divisor - 1);
            for &x in &samples {
                let rem = checked_int_binary(BinaryOp::Rem, x, divisor)
                    .expect("rem is an int binary op")
                    .expect("rem by 2^k never overflows or divides by zero");
                assert_eq!(eval_rem_pow2_zero(x, mask, false), rem == 0, "x={x}, k={k}");
                assert_eq!(eval_rem_pow2_zero(x, mask, true), rem != 0, "x={x}, k={k}");
            }
        }
        // Negative controls: rejected divisors
        for bad in [i64::MIN, -(1i64 << 62), -4, -2, -1, 0, 1, 3, 5, 6, 7, 9, i64::MAX] {
            assert_eq!(pow2_rem_zero_mask(bad), None, "bad divisor {bad} must be rejected");
        }
        // Negative control: signed (-1 % 2) == 1 is false, whereas (-1 & 1) == 1 is true.
        assert_ne!(checked_int_binary(BinaryOp::Rem, -1, 2).unwrap().unwrap() == 1, (-1i64 & 1) == 1);
    }
}

pub(super) fn checked_duration_binary(
    op: BinaryOp,
    left: crate::duration::DurationOperand,
    right: crate::duration::DurationOperand,
    span: Span,
) -> Result<crate::duration::DurationResult, RuntimeError> {
    crate::duration::checked_duration_binary(op, left, right).map_err(|error| {
        let (code, message) = error.diagnostic();
        RuntimeError::new(code, message).with_span(span)
    })
}

pub(super) fn lowered_str_value(value: &LoweredValue) -> Option<&str> {
    match value {
        LoweredValue::Str(text) => Some(text),
        LoweredValue::StrView(view) => Some(view.as_str()),
        _ => None,
    }
}

pub(super) fn lowered_str_parts(value: &LoweredValue) -> Option<(Arc<str>, usize, usize)> {
    match value {
        LoweredValue::Str(text) => Some((text.clone(), 0, text.len())),
        LoweredValue::StrView(view) => Some((view.text.clone(), view.start(), view.end())),
        _ => None,
    }
}

pub(super) fn lowered_bytes_value(value: &LoweredValue) -> Option<&[u8]> {
    match value {
        LoweredValue::Bytes(bytes) => Some(bytes),
        LoweredValue::BytesView(view) => Some(view.as_slice()),
        _ => None,
    }
}

pub(super) fn lowered_bytes_parts(value: &LoweredValue) -> Option<(super::SharedBytes, usize, usize)> {
    match value {
        LoweredValue::Bytes(bytes) => Some((bytes.clone(), 0, bytes.len())),
        LoweredValue::BytesView(view) => Some((view.bytes.clone(), view.start(), view.end())),
        _ => None,
    }
}

pub(super) fn lowered_bytes_arg<'a>(
    value: &'a LoweredValue,
    method: &str,
    span: Span,
) -> Result<&'a [u8], RuntimeError> {
    lowered_bytes_value(value).ok_or_else(|| {
        RuntimeError::new(
            "type-error",
            format!("{method} expected Bytes, found {}", value.type_name()),
        )
        .with_span(span)
    })
}

pub(super) fn lowered_str_arg<'a>(
    value: &'a LoweredValue,
    method: &str,
    span: Span,
) -> Result<&'a str, RuntimeError> {
    lowered_str_value(value).ok_or_else(|| {
        RuntimeError::new("type-error", format!("{method} expected Str")).with_span(span)
    })
}

pub(super) fn lowered_trim_str_value(
    value: &LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let Some((text, start, end)) = lowered_str_parts(value) else {
        return Err(RuntimeError::new("type-error", "trim expected Str").with_span(span));
    };
    let slice = &text[start..end];
    let trimmed = slice.trim();
    let trim_start = trimmed.as_ptr() as usize - slice.as_ptr() as usize;
    let trim_len = trimmed.len();
    if trim_start == 0 && trim_len == slice.len() {
        return Ok(value.clone());
    }
    Ok(lowered_str_view_value(
        text,
        start + trim_start,
        start + trim_start + trim_len,
    ))
}

pub(super) fn lowered_trim_is_empty_value(
    value: &LoweredValue,
    span: Span,
) -> Result<bool, RuntimeError> {
    if let Some(bytes) = lowered_bytes_value(value) {
        return Ok(crate::runtime::text_bytes::trim_bytes(bytes).is_empty());
    }
    let Some(text) = lowered_str_value(value) else {
        return Err(RuntimeError::new("type-error", "trim expected Str").with_span(span));
    };
    if text.is_ascii() {
        return Ok(text.bytes().all(|byte| byte.is_ascii_whitespace()));
    }
    Ok(text.chars().all(char::is_whitespace))
}

pub(super) fn ascii_trim_start(text: &str) -> &str {
    let start = text
        .bytes()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(text.len());
    &text[start..]
}

pub(super) fn ascii_trim_end(text: &str) -> &str {
    let end = text
        .bytes()
        .rposition(|byte| !byte.is_ascii_whitespace())
        .map_or(0, |index| index + 1);
    &text[..end]
}

pub(super) fn lowered_str_byte_len_value(
    value: &LoweredValue,
    span: Span,
) -> Result<i64, RuntimeError> {
    if let Some(bytes) = lowered_bytes_value(value) {
        return Ok(bytes.len() as i64);
    }
    match lowered_str_value(value) {
        Some(text) => Ok(text.len() as i64),
        None => Err(RuntimeError::new(
            "type-error",
            format!("byte_len expected Str, found {}", value.type_name()),
        )
        .with_span(span)),
    }
}

pub(super) fn lowered_str_byte_at_value(
    value: &LoweredValue,
    index: i64,
    default: i64,
    span: Span,
) -> Result<i64, RuntimeError> {
    if let Some(bytes) = lowered_bytes_value(value) {
        return Ok(bytes
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .copied()
            .map(i64::from)
            .unwrap_or(default));
    }
    match lowered_str_value(value) {
        Some(text) => Ok(text
            .as_bytes()
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .copied()
            .map(i64::from)
            .unwrap_or(default)),
        None => Err(RuntimeError::new(
            "type-error",
            format!("byte_at expected Str, found {}", value.type_name()),
        )
        .with_span(span)),
    }
}

pub(super) fn lowered_str_count_lines_value(
    value: &LoweredValue,
    span: Span,
) -> Result<i64, RuntimeError> {
    if let Some(bytes) = lowered_bytes_value(value) {
        return Ok(crate::runtime::text_bytes::count_lines_bytes(bytes) as i64);
    }
    let text = lowered_str_arg(value, "count_lines", span)?;
    Ok(lowered_str_count_lines_text(text))
}

pub(super) fn lowered_str_count_lines_text(text: &str) -> i64 {
    crate::runtime::text_bytes::count_lines(text) as i64
}

pub(super) fn lowered_str_predicate_value(
    value: &LoweredValue,
    predicate: LoweredStrPredicate,
    needle: &LoweredValue,
    span: Span,
) -> Result<bool, RuntimeError> {
    // A receiver typed only at run time can hold a Path, whose predicates
    // compare components rather than bytes.
    if let LoweredValue::Path(path) = value {
        let name = predicate.method_name();
        return path_component_predicate(path, name, needle, span);
    }
    if let Some(bytes) = lowered_bytes_value(value) {
        let needle = lowered_bytes_arg(needle, "string predicate", span)?;
        return Ok(match predicate {
            LoweredStrPredicate::StartsWith => bytes.starts_with(needle),
            LoweredStrPredicate::EndsWith => bytes.ends_with(needle),
        });
    }
    let needle = lowered_str_arg(needle, "string predicate", span)?;
    lowered_str_predicate_text(value, predicate, needle.as_bytes(), span)
}

pub(super) fn lowered_str_predicate_text(
    value: &LoweredValue,
    predicate: LoweredStrPredicate,
    needle: &[u8],
    span: Span,
) -> Result<bool, RuntimeError> {
    // Byte-level comparison is equivalent to the `Str` operation: for a `Str`
    // receiver the needle holds the UTF-8 bytes of the original `Str` literal.
    let bytes = lowered_bytes_value(value)
        .or_else(|| lowered_str_value(value).map(str::as_bytes))
        .ok_or_else(|| {
            RuntimeError::new(
                "type-error",
                format!("string predicate expected Str, found {}", value.type_name()),
            )
            .with_span(span)
        })?;
    Ok(match predicate {
        LoweredStrPredicate::StartsWith => bytes.starts_with(needle),
        LoweredStrPredicate::EndsWith => bytes.ends_with(needle),
    })
}

pub(super) fn lowered_trim_str_predicate_value(
    value: &LoweredValue,
    predicate: LoweredStrPredicate,
    needle: &[u8],
    span: Span,
) -> Result<bool, RuntimeError> {
    if let Some(bytes) = lowered_bytes_value(value) {
        // `Bytes` uses full trim then a byte prefix/suffix check, which is the
        // exact `trim().starts_with(...)` / `.ends_with(...)` semantic.
        let trimmed = crate::runtime::text_bytes::trim_bytes(bytes);
        return Ok(match predicate {
            LoweredStrPredicate::StartsWith => trimmed.starts_with(needle),
            LoweredStrPredicate::EndsWith => trimmed.ends_with(needle),
        });
    }
    let text = lowered_str_value(value).ok_or_else(|| {
        RuntimeError::new(
            "type-error",
            format!("trim expected Str, found {}", value.type_name()),
        )
        .with_span(span)
    })?;
    // For `Str`, trimming only the relevant end is a valid shortcut for a
    // prefix/suffix check; compare on bytes so the needle type stays uniform.
    Ok(match predicate {
        LoweredStrPredicate::StartsWith if text.is_ascii() => {
            ascii_trim_start(text).as_bytes().starts_with(needle)
        }
        LoweredStrPredicate::StartsWith => text.trim_start().as_bytes().starts_with(needle),
        LoweredStrPredicate::EndsWith if text.is_ascii() => {
            ascii_trim_end(text).as_bytes().ends_with(needle)
        }
        LoweredStrPredicate::EndsWith => text.trim_end().as_bytes().ends_with(needle),
    })
}

pub(super) fn lowered_contains_value(
    receiver: &LoweredValue,
    needle: &LoweredValue,
    span: Span,
) -> Result<bool, RuntimeError> {
    lowered_membership_value(needle, receiver, span)
}

/// Projected keys must have the ordering promised by their checked scalar,
/// list, or record-field types. Reject unsupported values instead of silently
/// comparing them equal and leaving the stream unsorted.
pub(super) fn lowered_sort_key_orderable(value: &LoweredValue) -> bool {
    match value {
        LoweredValue::Int(_)
        | LoweredValue::Float(_)
        | LoweredValue::Bool(_)
        | LoweredValue::Str(_)
        | LoweredValue::StrView(_)
        | LoweredValue::Path(_) => true,
        LoweredValue::Record(fields) => fields.values().all(lowered_sort_key_orderable),
        LoweredValue::RecordVec(fields) => fields
            .iter()
            .all(|(_, value)| lowered_sort_key_orderable(value)),
        _ => false,
    }
}

pub(super) fn validate_lowered_extrema_item(value: &LoweredValue, span: Span) -> Result<(), RuntimeError> {
    match value {
        LoweredValue::Float(value) if value.0.is_nan() => Err(RuntimeError::new(
            "unordered-extrema", "min/max cannot order NaN",
        ).with_span(span)),
        LoweredValue::Float(_) | LoweredValue::Duration(_) | LoweredValue::Int(_)
        | LoweredValue::Bool(_) | LoweredValue::Str(_) | LoweredValue::StrView(_)
        | LoweredValue::Path(_) => Ok(()),
        LoweredValue::Record(fields) => fields.values().try_for_each(|field| validate_lowered_extrema_item(field, span)),
        LoweredValue::RecordVec(fields) => fields.iter().try_for_each(|(_, field)| validate_lowered_extrema_item(field, span)),
        other => Err(RuntimeError::new(
            "unordered-extrema", format!("min/max cannot order {}", other.type_name()),
        ).with_span(span)),
    }
}

fn validate_lowered_extrema_pair(left: &LoweredValue, right: &LoweredValue, span: Span) -> Result<(), RuntimeError> {
    match (left, right) {
        (LoweredValue::Int(_), LoweredValue::Int(_))
        | (LoweredValue::Float(_), LoweredValue::Float(_))
        | (LoweredValue::Duration(_), LoweredValue::Duration(_))
        | (LoweredValue::Bool(_), LoweredValue::Bool(_))
        | (LoweredValue::Path(_), LoweredValue::Path(_)) => Ok(()),
        (LoweredValue::Str(_) | LoweredValue::StrView(_), LoweredValue::Str(_) | LoweredValue::StrView(_)) => Ok(()),
        (LoweredValue::Record(_) | LoweredValue::RecordVec(_), LoweredValue::Record(_) | LoweredValue::RecordVec(_)) => {
            let mut left_fields = ordered_record_fields(left).peekable();
            let mut right_fields = ordered_record_fields(right).peekable();
            while let (Some(left_field), Some(right_field)) = (left_fields.peek(), right_fields.peek()) {
                match left_field.0.compare(&right_field.0) {
                    Ordering::Less => { left_fields.next(); }
                    Ordering::Greater => { right_fields.next(); }
                    Ordering::Equal => {
                        validate_lowered_extrema_pair(left_field.1, right_field.1, span)?;
                        left_fields.next();
                        right_fields.next();
                    }
                }
            }
            Ok(())
        }
        _ => Err(RuntimeError::new(
            "unordered-extrema", format!("min/max cannot compare {} and {}", left.type_name(), right.type_name()),
        ).with_span(span)),
    }
}

pub(super) fn select_lowered_extremum(
    previous: LoweredValue, item: LoweredValue, prefer: Ordering, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    validate_lowered_extrema_pair(&previous, &item, span)?;
    Ok(if compare_lowered_extrema(&item, &previous) == prefer { item } else { previous })
}

fn compare_lowered_extrema(left: &LoweredValue, right: &LoweredValue) -> Ordering {
    match (left, right) {
        (LoweredValue::Float(left), LoweredValue::Float(right)) => left.0.partial_cmp(&right.0).expect("validated extrema exclude NaN"),
        (LoweredValue::Duration(left), LoweredValue::Duration(right)) => left.millis.cmp(&right.millis),
        (
            LoweredValue::Record(_) | LoweredValue::RecordVec(_),
            LoweredValue::Record(_) | LoweredValue::RecordVec(_),
        ) => compare_lowered_record_keys(left, right, compare_lowered_extrema),
        _ => compare_lowered_sort_keys(left, right),
    }
}

pub(super) fn compare_lowered_sort_keys(left: &LoweredValue, right: &LoweredValue) -> Ordering {
    if let (Some(left), Some(right)) = (lowered_str_value(left), lowered_str_value(right)) {
        return left.cmp(right);
    }
    match (left, right) {
        (LoweredValue::Int(left), LoweredValue::Int(right)) => left.cmp(right),
        (LoweredValue::Float(left), LoweredValue::Float(right)) => left.0.total_cmp(&right.0),
        (LoweredValue::Bool(left), LoweredValue::Bool(right)) => left.cmp(right),
        (LoweredValue::Path(left), LoweredValue::Path(right)) => left.bytes.cmp(&right.bytes),
        (
            LoweredValue::Record(_) | LoweredValue::RecordVec(_),
            LoweredValue::Record(_) | LoweredValue::RecordVec(_),
        ) => compare_lowered_record_keys(left, right, compare_lowered_sort_keys),
        _ => left.type_name().cmp(right.type_name()),
    }
}

enum OrderedRecordFields<'a> {
    Map(std::collections::btree_map::Iter<'a, Arc<str>, LoweredValue>),
    Vec(std::slice::Iter<'a, (Name, LoweredValue)>),
    Sorted(std::vec::IntoIter<&'a (Name, LoweredValue)>),
}

enum OrderedRecordName<'a> {
    Text(&'a str),
    Name(Name),
}

impl OrderedRecordName<'_> {
    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Text(left), Self::Text(right)) => left.cmp(right),
            (Self::Name(left), Self::Name(right)) => left.cmp(right),
            (Self::Text(left), Self::Name(right)) => right.with_str(|text| left.cmp(&text)),
            (Self::Name(left), Self::Text(right)) => left.with_str(|text| text.cmp(right)),
        }
    }
}

impl<'a> Iterator for OrderedRecordFields<'a> {
    type Item = (OrderedRecordName<'a>, &'a LoweredValue);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Map(fields) => fields.next().map(|(name, value)| (OrderedRecordName::Text(name), value)),
            Self::Vec(fields) => fields.next().map(|(name, value)| (OrderedRecordName::Name(*name), value)),
            Self::Sorted(fields) => fields.next().map(|(name, value)| (OrderedRecordName::Name(*name), value)),
        }
    }
}

fn ordered_record_fields(value: &LoweredValue) -> OrderedRecordFields<'_> {
    match value {
        LoweredValue::Record(fields) => OrderedRecordFields::Map(fields.iter()),
        LoweredValue::RecordVec(fields) if fields.windows(2).all(|pair| pair[0].0 <= pair[1].0) => {
            OrderedRecordFields::Vec(fields.iter())
        }
        LoweredValue::RecordVec(fields) => {
            let mut ordered: Vec<_> = fields.iter().collect();
            ordered.sort_by_key(|(name, _)| *name);
            OrderedRecordFields::Sorted(ordered.into_iter())
        }
        _ => unreachable!("field ordering requires a record"),
    }
}

fn compare_lowered_record_keys(
    left: &LoweredValue, right: &LoweredValue, compare_fields: fn(&LoweredValue, &LoweredValue) -> Ordering,
) -> Ordering {
    let mut left = ordered_record_fields(left);
    let mut right = ordered_record_fields(right);
    loop {
        match (left.next(), right.next()) {
            (Some((left_name, left_value)), Some((right_name, right_value))) => {
                match left_name.compare(&right_name) {
                    Ordering::Equal => {}
                    ordering => return ordering,
                }
                match compare_fields(left_value, right_value) {
                    Ordering::Equal => {}
                    ordering => return ordering,
                }
            }
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

pub(super) fn lowered_find_text_bytes(text: &str, needle: &str, start: i64) -> i64 {
    lowered_find_bytes(text.as_bytes(), needle.as_bytes(), start)
}

pub(super) fn lowered_find_bytes(haystack: &[u8], needle: &[u8], start: i64) -> i64 {
    let Ok(start) = usize::try_from(start) else {
        return -1;
    };
    if start > haystack.len() {
        return -1;
    }
    if needle.is_empty() {
        return start as i64;
    }
    bytes_find(&haystack[start..], needle)
        .map(|offset| (start + offset) as i64)
        .unwrap_or(-1)
}

fn lowered_byte_slice_bounds(
    len: usize,
    offset: i64,
    length: Option<i64>,
    span: Span,
) -> Result<(usize, usize), RuntimeError> {
    if offset < 0 {
        return Err(
            RuntimeError::new("text-byte-slice", "offset cannot be negative").with_span(span),
        );
    }
    let offset = offset as usize;
    if offset > len {
        return Err(
            RuntimeError::new("text-byte-slice", "offset is past end of text").with_span(span),
        );
    }
    let end = match length {
        Some(length) if length < 0 => {
            return Err(
                RuntimeError::new("text-byte-slice", "length cannot be negative").with_span(span),
            );
        }
        Some(length) => offset.saturating_add(length as usize).min(len),
        None => len,
    };
    Ok((offset, end))
}

/// Native generated code slices a checked `&str` receiver into its own owned
/// value; script code uses the shared view instead.
#[cfg(feature = "native-lex")]
pub(super) fn lowered_byte_slice_text(
    text: &str,
    offset: i64,
    length: Option<i64>,
    span: Span,
) -> Result<Arc<str>, RuntimeError> {
    let (start, end) = lowered_byte_slice_bounds(text.len(), offset, length, span)?;
    if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return Err(
            RuntimeError::new("text-byte-slice", "slice must align to UTF-8 boundaries")
                .with_span(span),
        );
    }
    Ok(text[start..end].into())
}

pub(super) fn lowered_join_list(
    items: &[LoweredValue],
    args: &[LoweredValue],
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let separator = match args {
        [] => "",
        [separator] => lowered_str_arg(separator, "join", span)?,
        _ => {
            return Err(
                RuntimeError::new("arity", "join expected 0 or 1 arguments").with_span(span)
            );
        }
    };
    let mut parts = Vec::with_capacity(items.len());
    for item in items {
        if let Some(part) = lowered_str_value(item) {
            parts.push(part);
        } else {
            return Err(RuntimeError::new("type-error", "join expected List[Str]").with_span(span));
        }
    }
    Ok(LoweredValue::Str(arc_str_concat(parts.iter().enumerate().flat_map(
        |(position, part)| [if position == 0 { "" } else { separator }, *part],
    ))))
}

pub(super) fn lowered_assign_value(
    op: AssignOp,
    current: LoweredValue,
    value: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match op {
        AssignOp::Set => Ok(value),
        AssignOp::Add => lowered_binary_value(BinaryOp::Add, current, value, span),
        AssignOp::Sub => lowered_binary_value(BinaryOp::Sub, current, value, span),
        AssignOp::Mul => lowered_binary_value(BinaryOp::Mul, current, value, span),
        AssignOp::Div => lowered_binary_value(BinaryOp::Div, current, value, span),
        AssignOp::Rem => lowered_binary_value(BinaryOp::Rem, current, value, span),
    }
}

pub(super) fn is_string_keyed_record(value: &LoweredValue) -> bool {
    matches!(value, LoweredValue::Record(_) | LoweredValue::RecordVec(_))
}

pub(super) fn published_map(value: LoweredValue) -> LoweredValue {
    let entries = match value {
        LoweredValue::Record(fields) => fields.iter()
            .map(|(name, value)| (MapKey::Str(Arc::clone(name)), value.clone())).collect(),
        LoweredValue::RecordVec(fields) => fields.iter()
            .map(|(name, value)| (MapKey::Str(name.to_string().into()), value.clone())).collect(),
        value => return value,
    };
    LoweredValue::Map(Arc::new(entries))
}

pub(super) fn lowered_return_value(
    kind: LoweredReturnKind,
    value: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match (kind, value) {
        (LoweredReturnKind::Erased, value) => Ok(value),
        (LoweredReturnKind::OptionalResult, value) => Ok(value),
        (LoweredReturnKind::QuantifiedResult, value @ (LoweredValue::ResultOk(_) | LoweredValue::ResultErr(_))) => Ok(value),
        (LoweredReturnKind::Plain(kind), LoweredValue::ResultErr(error))
            if kind != LoweredType::Any =>
        {
            Err(lowered_propagated_runtime_error(*error, span))
        }
        (LoweredReturnKind::Plain(kind), value) if lowered_value_matches(kind, &value) => Ok(value),
        // The error arm comes first because a `Result[Any]` slot matches every
        // value: without this order a returned `Err` would be wrapped back into
        // `Ok` and the caller would never see the failure.
        (LoweredReturnKind::Result(_), LoweredValue::ResultErr(value)) => {
            Ok(LoweredValue::ResultErr(value))
        }
        (LoweredReturnKind::Result(kind), LoweredValue::ResultOk(value))
            if lowered_value_matches(kind, &value) =>
        {
            Ok(LoweredValue::ResultOk(value))
        }
        (LoweredReturnKind::Result(kind), value) if lowered_value_matches(kind, &value) => {
            Ok(LoweredValue::ResultOk(Box::new(value)))
        }
        (LoweredReturnKind::Plain(LoweredType::Map), value) if is_string_keyed_record(&value) => Ok(published_map(value)),
        (LoweredReturnKind::Result(LoweredType::Map), LoweredValue::ResultOk(value)) if is_string_keyed_record(&value) => {
            Ok(LoweredValue::ResultOk(Box::new(published_map(*value))))
        }
        (LoweredReturnKind::Result(LoweredType::Map), value) if is_string_keyed_record(&value) => {
            Ok(LoweredValue::ResultOk(Box::new(published_map(value))))
        }
        _ => Err(RuntimeError::new("type-error", "lowered return type mismatch").with_span(span)),
    }
}

pub(super) fn lowered_propagated_runtime_error(value: Value, span: Span) -> RuntimeError {
    let mut error = super::runtime_error_from_value(value, span);
    error.propagated = true;
    error
}

pub(super) fn lowered_value_matches(kind: LoweredType, value: &LoweredValue) -> bool {
    if let (LoweredType::Function(kind), LoweredValue::Callable(callable)) = (kind, value) {
        return kind == callable.kind();
    }
    if let LoweredValue::NetSocket(socket) = value {
        return kind == LoweredType::Any || kind == socket_lowered_type(&socket.endpoint);
    }
    matches!(
        (kind, value),
        (LoweredType::Any, _)
            | (LoweredType::SchemeCallable, LoweredValue::Callable(_))
            | (LoweredType::Unit, LoweredValue::Unit)
            | (LoweredType::Int, LoweredValue::Int(_))
            | (LoweredType::Float, LoweredValue::Float(_))
            | (LoweredType::Duration, LoweredValue::Duration(_))
            | (LoweredType::Bool, LoweredValue::Bool(_))
            | (LoweredType::Str, LoweredValue::Str(_))
            | (LoweredType::Str, LoweredValue::StrView(_))
            | (LoweredType::Bytes, LoweredValue::Bytes(_))
            | (LoweredType::Bytes, LoweredValue::BytesView(_))
            | (LoweredType::Digest, LoweredValue::Digest(_))
            | (LoweredType::FsTree, LoweredValue::FsTree(_))
            | (LoweredType::Regex, LoweredValue::Regex(_))
            | (LoweredType::Status, LoweredValue::Status(_))
            | (LoweredType::Path, LoweredValue::Path(_))
            | (LoweredType::Command, LoweredValue::Command(_))
            | (LoweredType::ProcessHandle, LoweredValue::ProcessHandle(_))
            | (LoweredType::NetJob, LoweredValue::NetJob(_))
            | (LoweredType::FsRoot, LoweredValue::FsRoot(_))
            | (LoweredType::FsFile, LoweredValue::FsFile(_))
            | (LoweredType::SharedMap, LoweredValue::SharedMap(_))
            | (LoweredType::FsLock, LoweredValue::FsLock(_))
            | (LoweredType::SshSession, LoweredValue::SshSession(_))
            | (LoweredType::SqliteDb, LoweredValue::SqliteDb(_))
            | (LoweredType::Stream, LoweredValue::Stream(_))
            | (LoweredType::Error, LoweredValue::Error(_))
            | (LoweredType::Record, LoweredValue::Record(_))
            | (LoweredType::Record, LoweredValue::RecordVec(_))
            | (LoweredType::Record, LoweredValue::Stats { .. })
            | (LoweredType::Record, LoweredValue::StatsBlob(_))
            | (LoweredType::Record, LoweredValue::FsEntry(_))
            | (LoweredType::Module, LoweredValue::Module(_))
            | (LoweredType::List, LoweredValue::EnvPathList(_))
            | (LoweredType::List, LoweredValue::List(_))
            | (LoweredType::List, LoweredValue::SharedList(_) | LoweredValue::DenseList(_))
            | (LoweredType::Map, LoweredValue::Map(_))
            | (LoweredType::Set, LoweredValue::Set(_))
            | (LoweredType::Tag, LoweredValue::Tag(_))
            | (LoweredType::Result, LoweredValue::ResultOk(_))
            | (LoweredType::Result, LoweredValue::ResultErr(_))
    )
}

impl NetEndpoint {
    /// The readable fields of a socket value.
    pub(super) fn field(&self, name: &str) -> Option<LoweredValue> {
        let (address, part) = match self {
            Self::TcpListener { local, .. } | Self::UdpSocket { local } => (local, name),
            Self::TcpConnection { local, peer } | Self::Http2Connection { local, peer } => match name.split_once('_')? {
                ("local", part) => (local, part),
                ("peer", part) => (peer, part),
                _ => return None,
            },
            Self::HttpStream { head } => return head.get(name).and_then(lowered_value_from_runtime_any),
        };
        match part {
            "host" => Some(LoweredValue::Str(address.ip().to_string().into())),
            "port" => Some(LoweredValue::Int(i64::from(address.port()))),
            _ => None,
        }
    }
}

fn socket_lowered_type(endpoint: &NetEndpoint) -> LoweredType {
    match endpoint {
        NetEndpoint::TcpListener { .. } => LoweredType::TcpListener,
        NetEndpoint::TcpConnection { .. } => LoweredType::TcpConnection,
        NetEndpoint::UdpSocket { .. } => LoweredType::UdpSocket,
        NetEndpoint::HttpStream { .. } => LoweredType::HttpStream,
        NetEndpoint::Http2Connection { .. } => LoweredType::Http2Connection,
    }
}

pub(super) fn lowered_type_name(kind: LoweredType) -> &'static str {
    match kind {
        LoweredType::Any => "Any",
        LoweredType::Unit => "Unit",
        LoweredType::Int => "Int",
        LoweredType::Float => "Float",
        LoweredType::Duration => "Duration",
        LoweredType::Bool => "Bool",
        LoweredType::Str => "Str",
        LoweredType::Bytes => "Bytes",
        LoweredType::Digest => "Digest",
        LoweredType::FsTree => "FsTree",
        LoweredType::Regex => "Regex",
        LoweredType::Status => "Status",
        LoweredType::Path => "Path",
        LoweredType::Command => "Command",
        LoweredType::ProcessHandle => "ProcessHandle",
        LoweredType::NetJob => "NetJob",
        LoweredType::FsRoot => "FsRoot",
        LoweredType::FsFile => "FsFile",
        LoweredType::SharedMap => "SharedMap",
        LoweredType::FsLock => "FsLock",
        LoweredType::SshSession => "SshSession",
        LoweredType::SqliteDb => "SqliteDb",
        LoweredType::TcpListener => "TcpListener",
        LoweredType::TcpConnection => "TcpConnection",
        LoweredType::UdpSocket => "UdpSocket",
        LoweredType::HttpStream => "HttpStream",
        LoweredType::Http2Connection => "Http2Connection",
        LoweredType::Stream => "Stream",
        LoweredType::Function(kind) => kind.value_type_name(),
        LoweredType::SchemeCallable => "callable",
        LoweredType::Error => "Error",
        LoweredType::Record => "Record",
        LoweredType::Module => "Module",
        LoweredType::List => "List",
        LoweredType::Map => "Map",
        LoweredType::Set => "Set",
        LoweredType::Tag => "Tag",
        LoweredType::Result => "Result",
    }
}

pub(super) fn lowered_value_from_runtime(value: &Value, kind: LoweredType) -> Option<LoweredValue> {
    match (kind, value) {
        (LoweredType::Any, _) => lowered_value_from_runtime_any(value),
        (_, Value::Result(ResultValue::Ok(value))) if kind != LoweredType::Result => {
            lowered_value_from_runtime(value, kind)
        }
        (_, Value::Null) => Some(LoweredValue::Null),
        (LoweredType::Unit, Value::Unit) => Some(LoweredValue::Unit),
        (LoweredType::Int, Value::Int(value)) => Some(LoweredValue::Int(*value)),
        (LoweredType::Float, Value::Float(value)) => Some(LoweredValue::Float(*value)),
        (LoweredType::Duration, Value::Duration(value)) => {
            Some(LoweredValue::Duration(value.clone()))
        }
        (LoweredType::Bool, Value::Bool(value)) => Some(LoweredValue::Bool(*value)),
        (LoweredType::Str, Value::Str(value)) => Some(LoweredValue::Str(value.clone())),
        (LoweredType::Bytes, Value::Bytes(value)) => {
            Some(LoweredValue::Bytes(value.as_slice().into()))
        }
        (LoweredType::Digest, Value::Digest(value)) => Some(LoweredValue::Digest(value.clone())),
        (LoweredType::FsTree, Value::FsTree(value)) => Some(LoweredValue::FsTree(value.clone())),
        (LoweredType::Regex, Value::Regex(value)) => {
            Some(LoweredValue::Regex(Box::new(value.clone())))
        }
        (LoweredType::Status, Value::Status(value)) => {
            Some(LoweredValue::Status(Box::new(value.clone())))
        }
        (LoweredType::Path, Value::Path(value)) => Some(LoweredValue::Path(value.clone())),
        (LoweredType::Command, Value::Command(value)) => {
            Some(LoweredValue::Command(Box::new((**value).clone())))
        }
        (LoweredType::ProcessHandle, Value::ProcessHandle(value)) => {
            Some(LoweredValue::ProcessHandle(value.clone()))
        }
        (LoweredType::NetJob, Value::NetJob(value)) => Some(LoweredValue::NetJob(value.clone())),
        (LoweredType::FsRoot, Value::FsRoot(value)) => Some(LoweredValue::FsRoot(value.clone())),
        (LoweredType::FsFile, Value::FsFile(value)) => Some(LoweredValue::FsFile(value.clone())),
        (LoweredType::SharedMap, Value::SharedMap(value)) => Some(LoweredValue::SharedMap(value.clone())),
        (LoweredType::FsLock, Value::FsLock(value)) => Some(LoweredValue::FsLock(value.clone())),
        (LoweredType::SshSession, Value::SshSession(value)) => Some(LoweredValue::SshSession(*value)),
        (LoweredType::SqliteDb, Value::SqliteDb(value)) => Some(LoweredValue::SqliteDb(value.clone())),
        (kind, Value::NetSocket(value)) if kind == socket_lowered_type(&value.endpoint) => Some(LoweredValue::NetSocket(value.clone())),
        (LoweredType::Stream, Value::Stream(value)) => Some(LoweredValue::Stream(value.clone())),
        (LoweredType::Function(kind), Value::Callable(value)) if kind == value.kind() => Some(LoweredValue::Callable(value.clone())),
        (LoweredType::SchemeCallable, Value::Callable(value)) if value.instance().is_some_and(|instance| matches!(instance.state, super::PreparedCallableState::SchemeValue(_))) => Some(LoweredValue::Callable(value.clone())),
        (LoweredType::Error, Value::Error(_)) => Some(LoweredValue::Error(Box::new(value.clone()))),
        (LoweredType::Record, Value::Record(value)) => lowered_record_from_runtime(value),
        (LoweredType::Record, Value::FsEntry(value)) => Some(LoweredValue::FsEntry(value.clone())),
        (LoweredType::Module, Value::Module(value)) => lowered_module_from_runtime(value),
        (LoweredType::List, Value::EnvPathList(value)) => Some(LoweredValue::EnvPathList(value.clone())),
        (LoweredType::List, Value::List(value)) => lowered_list_from_runtime(value),
        (LoweredType::Map, Value::Map(value)) => lowered_map_from_runtime(value),
        (LoweredType::Set, Value::Set(value)) => Some(LoweredValue::Set(Arc::new(value.clone()))),
        (
            LoweredType::Tag,
            Value::Tag {
                type_name,
                name,
                fields,
                wire,
            },
        ) => Some(LoweredValue::Tag(Arc::new(LoweredTagValue {
            type_name: *type_name,
            wire: wire.clone(),
            name: name.clone(),
            fields: fields
                .iter()
                .map(lowered_value_from_runtime_any)
                .collect::<Option<crate::runtime::eval::LoweredTagFields>>()?,
        }))),
        (LoweredType::Result, Value::Result(value)) => lowered_result_from_runtime(value),
        _ => None,
    }
}

pub(super) fn lowered_value_from_runtime_any(value: &Value) -> Option<LoweredValue> {
    match value {
        Value::Null => Some(LoweredValue::Null),
        Value::Unit => Some(LoweredValue::Unit),
        Value::Int(value) => Some(LoweredValue::Int(*value)),
        Value::Float(value) => Some(LoweredValue::Float(*value)),
        Value::Duration(value) => Some(LoweredValue::Duration(value.clone())),
        Value::Bool(value) => Some(LoweredValue::Bool(*value)),
        Value::Str(value) => Some(LoweredValue::Str(value.clone())),
        Value::Bytes(value) => Some(LoweredValue::Bytes(value.as_slice().into())),
        Value::Digest(value) => Some(LoweredValue::Digest(value.clone())),
        Value::FsTree(value) => Some(LoweredValue::FsTree(value.clone())),
        Value::Regex(value) => Some(LoweredValue::Regex(Box::new(value.clone()))),
        Value::Status(value) => Some(LoweredValue::Status(Box::new(value.clone()))),
        Value::Path(value) => Some(LoweredValue::Path(value.clone())),
        Value::FsEntry(value) => Some(LoweredValue::FsEntry(value.clone())),
        Value::Command(value) => Some(LoweredValue::Command(Box::new((**value).clone()))),
        Value::ProcessHandle(value) => Some(LoweredValue::ProcessHandle(value.clone())),
        Value::NetJob(value) => Some(LoweredValue::NetJob(value.clone())),
        Value::FsRoot(value) => Some(LoweredValue::FsRoot(value.clone())),
        Value::FsFile(value) => Some(LoweredValue::FsFile(value.clone())),
        Value::SharedMap(value) => Some(LoweredValue::SharedMap(value.clone())),
        Value::FsLock(value) => Some(LoweredValue::FsLock(value.clone())),
        Value::SshSession(value) => Some(LoweredValue::SshSession(*value)),
        Value::SqliteDb(value) => Some(LoweredValue::SqliteDb(value.clone())),
        Value::NetSocket(value) => Some(LoweredValue::NetSocket(value.clone())),
        Value::Stream(value) => Some(LoweredValue::Stream(value.clone())),
        Value::Callable(value) => Some(LoweredValue::Callable(value.clone())),
        Value::Error(_) | Value::RunError(_) => Some(LoweredValue::Error(Box::new(value.clone()))),
        Value::Record(value) => lowered_record_from_runtime(value),
        Value::Module(value) => lowered_module_from_runtime(value),
        Value::EnvPathList(value) => Some(LoweredValue::EnvPathList(value.clone())),
        Value::List(value) => lowered_list_from_runtime(value),
        Value::Map(value) => lowered_map_from_runtime(value),
        Value::Set(value) => Some(LoweredValue::Set(Arc::new(value.clone()))),
        Value::Tag {
            type_name,
            name,
            fields,
            wire,
        } => Some(LoweredValue::Tag(Arc::new(LoweredTagValue {
            type_name: *type_name,
            wire: wire.clone(),
            name: name.clone(),
            fields: fields
                .iter()
                .map(lowered_value_from_runtime_any)
                .collect::<Option<crate::runtime::eval::LoweredTagFields>>()?,
        }))),
        Value::Result(value) => lowered_result_from_runtime(value),
    }
}

fn detach_published_view(backing: usize, selected: usize) -> bool {
    const MIN_BACKING: usize = 64 * 1024;
    const MIN_RATIO: usize = 8;
    backing >= MIN_BACKING && selected <= backing / MIN_RATIO
}

type BindingMap = BTreeMap<MapKey, LoweredValue>;
const NORMALIZED_MAP_SLOTS: usize = 128;

thread_local! {
    static NORMALIZED_MAPS: RefCell<[std::sync::Weak<BindingMap>; NORMALIZED_MAP_SLOTS]> =
        const { RefCell::new([const { std::sync::Weak::new() }; NORMALIZED_MAP_SLOTS]) };
}

fn map_needs_binding_normalization(fields: &Arc<BindingMap>) -> bool {
    if fields.len() < 8 || Arc::strong_count(fields) == 1 {
        return fields.values().any(needs_binding_normalization);
    }
    let address = Arc::as_ptr(fields);
    let slot = super::allocation_slot(address as usize, NORMALIZED_MAP_SLOTS);
    if NORMALIZED_MAPS.with_borrow(|cache| std::ptr::eq(cache[slot].as_ptr(), address)) {
        return false;
    }
    if fields.values().any(needs_binding_normalization) {
        return true;
    }
    // The weak reference pins the address and forces Arc::make_mut to change identity on write.
    NORMALIZED_MAPS.with_borrow_mut(|cache| cache[slot] = Arc::downgrade(fields));
    false
}

fn needs_binding_normalization(value: &LoweredValue) -> bool {
    match value {
        LoweredValue::StrView(view) => detach_published_view(view.text.len(), view.end() - view.start()),
        LoweredValue::BytesView(view) => detach_published_view(view.bytes.len(), view.end() - view.start()),
        LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_) => true,
        LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields.values().any(needs_binding_normalization),
        LoweredValue::RecordVec(fields) => fields.iter().any(|(_, value)| needs_binding_normalization(value)),
        LoweredValue::Map(fields) => map_needs_binding_normalization(fields),
        LoweredValue::List(items) => items.iter().any(|item| !item.is_inert_leaf() && needs_binding_normalization(item)),
        LoweredValue::SharedList(items) => !super::shared_list_is_inert(items)
            && items.iter().any(|item| !item.is_inert_leaf() && needs_binding_normalization(item)),
        LoweredValue::Tag(tag) => tag.fields.iter().any(needs_binding_normalization),
        LoweredValue::ResultOk(item) => needs_binding_normalization(item),
        _ => false,
    }
}

#[test]
fn binding_map_rechecks_replaced_children_and_detaches_views() {
    let mut entries = Arc::new((0..16).map(|i| (MapKey::Int(i), LoweredValue::Int(i))).collect::<BindingMap>());
    let snapshot = LoweredValue::Map(entries.clone());
    assert!(!needs_binding_normalization(&snapshot));
    assert_eq!(Arc::strong_count(&entries), 2);
    assert_eq!(Arc::weak_count(&entries), 1);
    assert!(!needs_binding_normalization(&snapshot));

    let text: Arc<str> = Arc::from("x".repeat(65536));
    let view = || lowered_str_view_value(text.clone(), 0, 1);
    Arc::make_mut(&mut entries).insert(MapKey::Int(3), view());
    let changed = LoweredValue::Map(entries.clone());
    assert!(needs_binding_normalization(&changed));
    let published = stored_binding_value(changed);
    assert!(!needs_binding_normalization(&published));
    assert!(matches!(entries[&MapKey::Int(3)], LoweredValue::StrView(_)));

    let LoweredValue::Map(mut original) = snapshot else { unreachable!() };
    Arc::make_mut(&mut original).insert(MapKey::Int(4), view());
    assert!(needs_binding_normalization(&LoweredValue::Map(original.clone())));
}

pub(super) fn normalize_binding_item(value: &mut LoweredValue) {
    match value {
        LoweredValue::StrView(view) if detach_published_view(view.text.len(), view.end() - view.start()) => {
            *value = LoweredValue::Str(Arc::from(view.as_str()));
        }
        LoweredValue::BytesView(view) if detach_published_view(view.bytes.len(), view.end() - view.start()) => {
            *value = LoweredValue::Bytes(view.as_slice().into());
        }
        LoweredValue::Stats { blanks, code, comments } => {
            *value = LoweredValue::RecordVec(super::record_fields_from_vec(
                super::lowered_inline_stats_to_record_vec(*blanks, *code, *comments),
            ));
        }
        LoweredValue::StatsBlob(stats) => {
            for item in stats.blobs.values_mut() { normalize_binding_item(item); }
            *value = LoweredValue::RecordVec(super::record_fields_from_vec(
                super::lowered_stats_to_record_vec(
                    stats.blanks, std::mem::take(&mut stats.blobs), stats.code, stats.comments,
                ),
            ));
        }
        value if needs_binding_normalization(value) => {
            value.visit_children_mut(&mut normalize_binding_item, &mut |_| {});
        }
        _ => {}
    }
}

pub(super) fn stored_binding_value(mut value: LoweredValue) -> LoweredValue {
    normalize_binding_item(&mut value);
    match value {
        LoweredValue::UnavailableBinding => unreachable!("unavailable root binding cannot be published"),
        LoweredValue::OmittedArgument => unreachable!("omitted argument escaped callee entry"),
        LoweredValue::List(values) if values.is_empty() => LoweredValue::SharedList(super::empty_shared_list()),
        LoweredValue::List(values) => LoweredValue::SharedList(Arc::new(values)),
        value => value,
    }
}

pub(super) fn lowered_is_empty_record(value: &LoweredValue) -> bool {
    match value {
        LoweredValue::Record(fields) => fields.is_empty(),
        LoweredValue::RecordVec(fields) => fields.is_empty(),
        _ => false,
    }
}

pub(super) fn lowered_binding_for_kind(value: &LoweredValue, kind: LoweredType) -> Option<LoweredValue> {
    match (kind, value) {
        (LoweredType::Any, _) => Some(value.clone()),
        (_, LoweredValue::ResultOk(value)) if kind != LoweredType::Result => lowered_binding_for_kind(value, kind),
        (_, LoweredValue::Error(error)) => lowered_value_from_runtime(error, kind),
        (_, LoweredValue::Null) => Some(LoweredValue::Null),
        (_, LoweredValue::NetSocket(socket)) if kind == socket_lowered_type(&socket.endpoint) => Some(value.clone()),
        (LoweredType::Unit, LoweredValue::Unit)
        | (LoweredType::Int, LoweredValue::Int(_))
        | (LoweredType::Float, LoweredValue::Float(_))
        | (LoweredType::Duration, LoweredValue::Duration(_))
        | (LoweredType::Bool, LoweredValue::Bool(_))
        | (LoweredType::Str, LoweredValue::Str(_) | LoweredValue::StrView(_))
        | (LoweredType::Bytes, LoweredValue::Bytes(_) | LoweredValue::BytesView(_))
        | (LoweredType::Digest, LoweredValue::Digest(_))
        | (LoweredType::FsTree, LoweredValue::FsTree(_))
        | (LoweredType::Regex, LoweredValue::Regex(_))
        | (LoweredType::Status, LoweredValue::Status(_))
        | (LoweredType::Path, LoweredValue::Path(_))
        | (LoweredType::Command, LoweredValue::Command(_))
        | (LoweredType::ProcessHandle, LoweredValue::ProcessHandle(_))
        | (LoweredType::NetJob, LoweredValue::NetJob(_))
        | (LoweredType::FsRoot, LoweredValue::FsRoot(_))
        | (LoweredType::FsFile, LoweredValue::FsFile(_))
        | (LoweredType::SharedMap, LoweredValue::SharedMap(_))
        | (LoweredType::FsLock, LoweredValue::FsLock(_))
        | (LoweredType::SshSession, LoweredValue::SshSession(_))
        | (LoweredType::SqliteDb, LoweredValue::SqliteDb(_))
        | (LoweredType::Stream, LoweredValue::Stream(_))
        | (
            LoweredType::Record,
            LoweredValue::Record(_)
            | LoweredValue::RecordVec(_)
            | LoweredValue::Stats { .. }
            | LoweredValue::StatsBlob(_)
            | LoweredValue::FsEntry(_),
        )
        | (LoweredType::Module, LoweredValue::Module(_))
        | (LoweredType::List, LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_) | LoweredValue::EnvPathList(_))
        | (LoweredType::Map, LoweredValue::Map(_))
        | (LoweredType::Set, LoweredValue::Set(_))
        | (LoweredType::Tag, LoweredValue::Tag(_))
        | (LoweredType::Result, LoweredValue::ResultOk(_) | LoweredValue::ResultErr(_)) => Some(value.clone()),
        (LoweredType::Function(kind), LoweredValue::Callable(callable)) if kind == callable.kind() => Some(value.clone()),
        (LoweredType::SchemeCallable, LoweredValue::Callable(callable))
            if callable.instance().is_some_and(|instance| matches!(instance.state, super::PreparedCallableState::SchemeValue(_))) =>
        {
            Some(value.clone())
        }
        _ => None,
    }
}

fn lowered_runtime_any(value: Value, span: Span) -> Result<LoweredValue, RuntimeError> {
    lowered_value_from_runtime_any(&value).ok_or_else(|| {
        RuntimeError::new(
            "type-error",
            format!("cannot lower runtime value {}", value.type_name()),
        )
        .with_span(span)
    })
}

fn lowered_runtime_list(values: Vec<Value>, span: Span) -> Result<LoweredValue, RuntimeError> {
    lowered_runtime_any(Value::List(values), span)
}

fn lowered_result_from_runtime(value: &ResultValue) -> Option<LoweredValue> {
    match value {
        ResultValue::Ok(value) => Some(LoweredValue::ResultOk(Box::new(
            lowered_value_from_runtime_any(value)?,
        ))),
        ResultValue::Err(value) => Some(LoweredValue::ResultErr(value.clone())),
    }
}

pub(super) const MAX_COMPACT_RECORD_FIELDS: usize = 16;

pub(super) fn lowered_record_from_runtime(value: &RecordMap) -> Option<LoweredValue> {
    if value.len() <= MAX_COMPACT_RECORD_FIELDS
        && value.owned_key_iter().all(|(key, _)| Name::lookup_owned(key.as_str()).is_some())
    {
        let mut record = Vec::with_capacity(value.len());
        for (key, value) in value.owned_key_iter() {
            let name = Name::lookup_owned(key.as_str()).expect("record key belongs to the active owner");
            record.push((name, lowered_value_from_runtime_any(value)?));
        }
        record.sort_by_key(|(key, _)| *key);
        record.dedup_by(|later, retained| {
            if later.0 != retained.0 { return false; }
            std::mem::swap(&mut later.1, &mut retained.1);
            true
        });
        return Some(LoweredValue::RecordVec(super::record_fields_from_vec(record)));
    }
    let mut record = BTreeMap::new();
    for (key, value) in value.owned_key_iter() {
        record.insert(key.into_arc(), lowered_value_from_runtime_any(value)?);
    }
    Some(LoweredValue::Record(Arc::new(record)))
}

const LOWERED_MODULE_CACHE_LIMIT: usize = 256;

struct LoweredModuleCacheEntry {
    _shape: Arc<RecordShapeData>,
    _values: Arc<[Value]>,
    lowered: LoweredValue,
}

thread_local! {
    static LOWERED_MODULES: RefCell<FxHashMap<(usize, usize), LoweredModuleCacheEntry>> =
        RefCell::new(FxHashMap::default());
}

fn build_lowered_module(value: &RecordMap) -> Option<LoweredValue> {
    let mut module = BTreeMap::new();
    for (key, value) in value.owned_key_iter() {
        module.insert(key.into_arc(), lowered_value_from_runtime_any(value)?);
    }
    Some(LoweredValue::Module(Arc::new(module)))
}

pub(super) fn lowered_module_from_runtime(value: &RecordMap) -> Option<LoweredValue> {
    let Some((shape, values)) = value.shared_identity() else {
        return build_lowered_module(value);
    };
    let key = (Arc::as_ptr(shape) as usize, Arc::as_ptr(values).cast::<Value>() as usize);
    if let Some(lowered) = LOWERED_MODULES
        .with(|cache| cache.borrow().get(&key).map(|entry| entry.lowered.clone()))
    {
        return Some(lowered);
    }
    let lowered = build_lowered_module(value)?;
    LOWERED_MODULES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= LOWERED_MODULE_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(
            key,
            LoweredModuleCacheEntry {
                _shape: Arc::clone(shape),
                _values: Arc::clone(values),
                lowered: lowered.clone(),
            },
        );
    });
    Some(lowered)
}

pub(super) fn lowered_list_from_runtime(value: &[Value]) -> Option<LoweredValue> {
    let mut items = Vec::with_capacity(value.len());
    for item in value {
        items.push(lowered_value_from_runtime_any(item)?);
    }
    Some(LoweredValue::List(items))
}

pub(super) fn lowered_map_from_runtime(value: &BTreeMap<MapKey, Value>) -> Option<LoweredValue> {
    let mut map = BTreeMap::new();
    for (key, value) in value {
        map.insert(key.clone(), lowered_value_from_runtime_any(value)?);
    }
    Some(LoweredValue::Map(Arc::new(map)))
}

pub(super) fn push_lowered_display(
    output: &mut String,
    value: &LoweredValue,
    span: Span,
) -> Result<(), RuntimeError> {
    ValueView::Lowered(value).push_display(output, span)
}

pub(super) fn lowered_registered_method_value(
    plan: &crate::sema::schemes::RegisteredCallPlan,
    receiver: LoweredValue,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_canonical_registered_method_value(plan.receiver.expect("verified registered method has a receiver"), &plan.name, receiver, args, span)
}

pub(super) fn lowered_registered_method_identity_value(
    method: xsh_registry::signature::RegisteredMethodId,
    receiver: LoweredValue,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let (domain, name, _) = crate::modules::api_spec().registered_method(method)
        .ok_or_else(|| RuntimeError::new("invalid-method", "verified method identity is not registered").with_span(span))?;
    lowered_canonical_registered_method_value(domain, name, receiver, args, span)
}

pub(crate) fn registered_method_receiver_executes(domain: crate::modules::MethodReceiver) -> bool {
    use crate::modules::MethodReceiver as Domain;
    matches!(
        domain,
        Domain::Str | Domain::Bytes | Domain::Int | Domain::Float | Domain::Path | Domain::RelPath | Domain::Digest | Domain::FsTree
            | Domain::Regex | Domain::Status | Domain::List | Domain::NonEmpty | Domain::Map | Domain::Set
            | Domain::Result | Domain::Record | Domain::Stream | Domain::FsRoot | Domain::FsFile | Domain::SharedMap | Domain::SqliteDb
            | Domain::TcpListener | Domain::TcpConnection | Domain::UdpSocket | Domain::HttpStream
            | Domain::Http2Connection | Domain::ProcessHandle
    )
}

fn lowered_canonical_registered_method_value(
    domain: crate::modules::MethodReceiver,
    name: &str,
    receiver: LoweredValue,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    use crate::modules::MethodReceiver as Domain;
    match domain {
        Domain::Str => lowered_str_method_value(&receiver, name, args, span),
        Domain::Bytes => lowered_bytes_method_value(&receiver, name, args, span),
        Domain::Int => {
            let LoweredValue::Int(value) = receiver else { unreachable!("verified integer method receiver") };
            lowered_int_method_value(value, name, args, span)
        }
        Domain::Float => {
            let LoweredValue::Float(value) = receiver else { unreachable!("verified float method receiver") };
            lowered_float_method_value(value, name, args, span)
        }
        Domain::Path | Domain::RelPath => {
            let LoweredValue::Path(value) = receiver else { unreachable!("verified path method receiver") };
            lowered_path_method_value(value, name, args, span)
        }
        Domain::Digest => {
            let LoweredValue::Digest(value) = receiver else { unreachable!("verified digest method receiver") };
            lowered_digest_method_value(value, name, args, span)
        }
        Domain::FsTree => {
            let LoweredValue::FsTree(value) = receiver else { unreachable!("verified tree method receiver") };
            lowered_fs_tree_method_value(&value, name, &args, span)
        }
        Domain::Status => {
            let LoweredValue::Status(value) = receiver else { unreachable!("verified status method receiver") };
            lowered_status_method_value(*value, name, args, span)
        }
        Domain::List | Domain::NonEmpty => match receiver.materialize_list() {
            LoweredValue::List(items) => lowered_list_method_value(items, name, args, span),
            LoweredValue::SharedList(items) => {
                if let Some(value) = lowered_list_method_ref(&items, name, &args, span)? { return Ok(value); }
                lowered_list_method_value(take_shared(items), name, args, span)
            }
            LoweredValue::DenseList(mut items) => {
                let mut args = args;
                if let Some(value) = lowered_dense_list_method_owned(&mut items, name, &mut args, span)? { return Ok(value); }
                lowered_list_method_value(items.to_values(), name, args, span)
            }
            _ => unreachable!("verified list method receiver"),
        },
        Domain::Map => {
            let LoweredValue::Map(map) = receiver else { unreachable!("verified map method receiver") };
            if let Some(value) = lowered_map_method_ref(&map, name, &args, span)? { return Ok(value); }
            lowered_map_method_value(take_shared(map), name, args, span)
        }
        Domain::Set => {
            let LoweredValue::Set(items) = receiver else { unreachable!("verified set method receiver") };
            super::set::lowered_set_method_value(items, name, args, span)
        }
        Domain::Result => lowered_result_method_value(receiver, name, args, span),
        Domain::Record => match receiver {
            LoweredValue::Record(record) | LoweredValue::Module(record) => lowered_record_method_value(&record, name, args, span),
            LoweredValue::RecordVec(record) => lowered_record_vec_method_value(&record, name, args, span),
            LoweredValue::Stats { blanks, code, comments } => lowered_inline_stats_method_value(blanks, code, comments, name, args, span),
            LoweredValue::StatsBlob(stats) => lowered_stats_method_value(&stats, name, args, span),
            _ => unreachable!("verified record method receiver"),
        },
        _ => unreachable!("verified registered method has executable pure receiver domain"),
    }
}

fn lowered_dense_list_method_owned(
    items: &mut super::DenseList,
    name: &str,
    args: &mut super::MethodArgs,
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    if name == "push" && args.len() == 1 {
        let value = lowered_held_value(args.pop().expect("push argument"));
        return Ok(Some(match items.push_scalar(value) {
            Ok(()) => LoweredValue::DenseList(items.clone()),
            Err(value) => {
                let mut list = items.to_values();
                list.push(value);
                LoweredValue::List(list)
            }
        }));
    }
    if name == "extend" && args.len() == 1 {
        let other = args.pop().expect("extend argument");
        let source = match other.materialize_list() {
            LoweredValue::List(other) => other,
            LoweredValue::SharedList(other) => (*other).clone(),
            LoweredValue::DenseList(other) => other.to_values(),
            other => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!("extend expected List, found {}", other.type_name()),
                )
                .with_span(span));
            }
        };
        let mut source = source.into_iter();
        let mut failed = None;
        for value in source.by_ref() {
            if let Err(value) = items.push_scalar(value) {
                failed = Some(value);
                break;
            }
        }
        return Ok(Some(match failed {
            None => LoweredValue::DenseList(items.clone()),
            Some(value) => {
                let mut list = items.to_values();
                list.push(value);
                list.extend(source);
                LoweredValue::List(list)
            }
        }));
    }
    lowered_dense_list_method_value(items, name, args, span)
}

fn lowered_dense_list_method_value(
    items: &super::DenseList,
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    let empty = || RuntimeError::new("empty-list", format!("`{name}()` needs a non-empty list, found an empty list")).with_span(span);
    Ok(match (name, args.len()) {
        ("len" | "length", 0) => Some(LoweredValue::Int(items.len() as i64)),
        ("is_empty", 0) => Some(LoweredValue::Bool(items.len() == 0)),
        ("first", 0) => Some(items.get(0).ok_or_else(empty)?),
        ("last", 0) => {
            if items.len() == 0 { return Err(empty()); }
            Some(items.get(items.len() - 1).expect("dense list index in range"))
        }
        ("get", 1) => {
            let index = match &args[0] {
                LoweredValue::Int(index) => *index,
                other => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("get expected Int index, found {}", other.type_name()),
                    )
                    .with_span(span));
                }
            };
            Some(match usize::try_from(index).ok().and_then(|index| items.get(index)) {
                Some(value) => LoweredValue::ResultOk(Box::new(value)),
                None => lowered_result_err(
                    "index-out-of-bounds",
                    format!("list index {index} is out of bounds"),
                ),
            })
        }
        _ => None,
    })
}

pub(super) fn lowered_method_value(
    receiver: LoweredValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let receiver = receiver.materialize_list();
    let receiver = if is_string_keyed_record(&receiver) && !matches!(name, "len" | "get" | "keys") {
        published_map(receiver)
    } else {
        receiver
    };
    let receiver_type = receiver.type_name();
    if matches!(receiver, LoweredValue::Str(_) | LoweredValue::StrView(_)) {
        return lowered_str_method_value(&receiver, name, args, span)
            .map_err(|error| improve_unsupported_method_error(error, receiver_type, name, span));
    }
    if matches!(
        receiver,
        LoweredValue::Bytes(_) | LoweredValue::BytesView(_)
    ) {
        return lowered_bytes_method_value(&receiver, name, args, span)
            .map_err(|error| improve_unsupported_method_error(error, receiver_type, name, span));
    }
    let result = match receiver {
        LoweredValue::Int(value) => lowered_int_method_value(value, name, args, span),
        LoweredValue::Float(value) => lowered_float_method_value(value, name, args, span),
        LoweredValue::Digest(digest) => lowered_digest_method_value(digest, name, args, span),
        LoweredValue::FsTree(tree) => lowered_fs_tree_method_value(&tree, name, &args, span),
        LoweredValue::Status(status) => lowered_status_method_value(*status, name, args, span),
        LoweredValue::Path(path) => lowered_path_method_value(path, name, args, span),
        LoweredValue::FsEntry(entry) => {
            let record = entry
                .to_record_map()
                .map_err(|error| error.with_span(span))?;
            lowered_record_method_value(
                &record
                    .into_iter()
                    .filter_map(|(key, value)| {
                        lowered_value_from_runtime_any(&value).map(|value| (key, value))
                    })
                    .collect(),
                name,
                args,
                span,
            )
        }
        LoweredValue::Record(record) | LoweredValue::Module(record) => {
            lowered_record_method_value(&record, name, args, span)
        }
        LoweredValue::RecordVec(record) => {
            lowered_record_vec_method_value(&record, name, args, span)
        }
        LoweredValue::Stats {
            blanks,
            code,
            comments,
        } => lowered_inline_stats_method_value(blanks, code, comments, name, args, span),
        LoweredValue::StatsBlob(stats) => lowered_stats_method_value(&stats, name, args, span),
        LoweredValue::List(items) => lowered_list_method_value(items, name, args, span),
        LoweredValue::DenseList(mut items) => {
            let mut args = args;
            if let Some(value) = lowered_dense_list_method_owned(&mut items, name, &mut args, span)? { return Ok(value); }
            lowered_list_method_value(items.to_values(), name, args, span)
        }
        LoweredValue::SharedList(mut items) => {
            if let Some(value) =
                lowered_list_method_ref(items.as_slice(), name, &args, span)?
            {
                Ok(value)
            } else if std::sync::Arc::weak_count(&items) != 0
                && let Some(mut suffix) = lowered_list_method_suffix(name, &args)
            {
                super::append_shared_list(&mut items, &mut suffix);
                Ok(LoweredValue::SharedList(items))
            } else {
                // The updating methods (`push`, `extend`) consume their
                // receiver, and the caller has already given this value up:
                // taking the vector out of its `Arc` keeps repeated
                // accumulation linear, where cloning it on every update copies
                // the whole list per element added.
                lowered_list_method_value(take_shared(items), name, args, span)
            }
        }
        LoweredValue::Map(map) => {
            if let Some(value) = lowered_map_method_ref(&map, name, &args, span)? {
                Ok(value)
            } else {
                lowered_map_method_value(take_shared(map), name, args, span)
            }
        }
        LoweredValue::Set(elements) => {
            super::set::lowered_set_method_value(elements, name, args, span)
        }
        LoweredValue::ResultOk(value) => {
            lowered_result_method_value(LoweredValue::ResultOk(value), name, args, span)
        }
        LoweredValue::ResultErr(value) => {
            lowered_result_method_value(LoweredValue::ResultErr(value), name, args, span)
        }
        _ => Err(RuntimeError::new("type-error", "unsupported lowered method").with_span(span)),
    };
    result.map_err(|error| improve_unsupported_method_error(error, receiver_type, name, span))
}

fn improve_unsupported_method_error(
    error: RuntimeError,
    receiver_type: &str,
    name: &str,
    span: Span,
) -> RuntimeError {
    if !error.message.contains("unsupported lowered") {
        return error;
    }
    let candidates = match receiver_type {
        "Str" => crate::modules::MethodReceiver::Str,
        "Bytes" => crate::modules::MethodReceiver::Bytes,
        "Int" => crate::modules::MethodReceiver::Int,
        "Float" => crate::modules::MethodReceiver::Float,
        "Path" => crate::modules::MethodReceiver::Path,
        "List" => crate::modules::MethodReceiver::List,
        "Map" => crate::modules::MethodReceiver::Map,
        "Set" => crate::modules::MethodReceiver::Set,
        "Record" => crate::modules::MethodReceiver::Record,
        "Result" => crate::modules::MethodReceiver::Result,
        _ => return error,
    };
    let mut names = crate::modules::api_spec()
        .method_names(candidates)
        .filter(|candidate| *candidate == name || method_name_is_nearby(name, candidate))
        .map(|candidate| format!("`{candidate}()`"))
        .collect::<Vec<_>>();
    if receiver_type == "Str" && matches!(name, "len" | "length") {
        names = ["byte_len", "count_chars"]
            .into_iter()
            .map(|candidate| format!("`{candidate}()`"))
            .collect();
    }
    let mut message = format!("unknown method `{name}` on {receiver_type}");
    if !names.is_empty() {
        message.push_str(&format!("; candidates: {}", names.join(", ")));
    }
    RuntimeError::new("unsupported-call", message).with_span(span)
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

#[derive(Clone, Copy, Debug)]
pub(super) enum BitOp {
    MaskAnd,
    MaskOr,
    Clear,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Sar,
}

impl BitOp {
    pub(super) fn method(name: &str) -> Option<(Self, &'static str)> {
        Some(match name {
            "bit_and" => (Self::MaskAnd, "bit_and"),
            "bit_or" => (Self::MaskOr, "bit_or"),
            "clear_bits" => (Self::Clear, "clear_bits"),
            "word_and" => (Self::And, "word_and"),
            "word_or" => (Self::Or, "word_or"),
            "word_xor" => (Self::Xor, "word_xor"),
            "word_shl" => (Self::Shl, "word_shl"),
            "word_shr" => (Self::Shr, "word_shr"),
            "word_sar" => (Self::Sar, "word_sar"),
            _ => return None,
        })
    }

    pub(super) fn apply(self, value: i64, other: i64, span: Span) -> Result<i64, RuntimeError> {
        match self {
            Self::MaskAnd | Self::MaskOr | Self::Clear if value < 0 || other < 0 => Err(
                RuntimeError::new("integer-bitset", "bitset methods require non-negative Int operands")
                    .with_span(span),
            ),
            Self::Shl | Self::Shr | Self::Sar if !(0..64).contains(&other) => Err(
                RuntimeError::new("integer-bitset", "word shift count must be between 0 and 63").with_span(span),
            ),
            Self::MaskAnd | Self::And => Ok(value & other),
            Self::MaskOr | Self::Or => Ok(value | other),
            Self::Clear => Ok(value & !other),
            Self::Xor => Ok(value ^ other),
            Self::Shl => Ok(value << other),
            Self::Shr => Ok(((value as u64) >> other) as i64),
            Self::Sar => Ok(value >> other),
        }
    }
}

fn lowered_int_method_value(
    value: i64,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "float" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value as f64),
        )),
        _ if args.len() == 1 => {
            let Some((op, _)) = BitOp::method(name) else {
                return Err(RuntimeError::new("unsupported-call", "unsupported lowered Int method").with_span(span));
            };
            let mask = match args.into_iter().next() {
                Some(LoweredValue::Int(mask)) => mask,
                Some(other) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("Int.{name} expected Int, found {}", other.type_name()),
                    )
                    .with_span(span));
                }
                None => unreachable!("one checked bitset argument"),
            };
            op.apply(value, mask, span).map(LoweredValue::Int)
        }
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Int method").with_span(span),
        ),
    }
}

fn lowered_float_to_int_result(value: f64, span: Span) -> LoweredValue {
    if !value.is_finite()
        || !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&value)
    {
        return LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
            RuntimeError::new(
                "float-conversion",
                "Float value cannot be represented as Int",
            )
            .with_span(span),
        ))));
    }
    LoweredValue::ResultOk(Box::new(LoweredValue::Int(value as i64)))
}

fn lowered_float_method_value(
    value: crate::runtime::value::FloatValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "floor" if args.is_empty() => Ok(lowered_float_to_int_result(value.0.floor(), span)),
        "ceil" if args.is_empty() => Ok(lowered_float_to_int_result(value.0.ceil(), span)),
        "round" if args.is_empty() => Ok(lowered_float_to_int_result(value.0.round(), span)),
        "atan2" if args.len() == 1 => {
            let LoweredValue::Float(other) = args[0] else {
                return Err(RuntimeError::new("type-error", "atan2 expected Float").with_span(span));
            };
            Ok(LoweredValue::Float(crate::runtime::value::FloatValue::new(value.0.atan2(other.0))))
        }
        "format_number" if (1..=2).contains(&args.len()) => {
            let Some(conversion) = args.first().and_then(lowered_str_value) else {
                return Err(RuntimeError::new("type-error", "format_number conversion expected Str").with_span(span));
            };
            let precision = match args.get(1) {
                None => 6,
                Some(LoweredValue::Int(precision)) => *precision,
                Some(_) => return Err(RuntimeError::new("type-error", "format_number precision expected Int").with_span(span)),
            };
            Ok(match crate::modules::text::format_number(value.0, conversion, precision, span) {
                Ok(output) => LoweredValue::ResultOk(Box::new(LoweredValue::Str(output.into()))),
                Err(error) => LoweredValue::ResultErr(Box::new(Value::Error(Box::new(error)))),
            })
        }
        "format" if args.is_empty() || args.len() == 1 => {
            let precision = match args.first() {
                Some(LoweredValue::Int(value)) => *value,
                Some(other) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("format precision expected Int, found {}", other.type_name()),
                    )
                    .with_span(span));
                }
                None => 6,
            };
            if !(0..=100).contains(&precision) {
                return Err(RuntimeError::new(
                    "float-format",
                    "precision must be between 0 and 100",
                )
                .with_span(span));
            }
            if !value.0.is_finite() {
                return Ok(LoweredValue::Str(value.format().into()));
            }
            Ok(LoweredValue::Str(
                format!("{:.*}", precision as usize, value.0).into(),
            ))
        }
        "sqrt" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.sqrt()),
        )),
        "pow" if args.len() == 1 => {
            let LoweredValue::Float(exp) = args[0] else {
                return Err(RuntimeError::new("type-error", "pow expected Float").with_span(span));
            };
            Ok(LoweredValue::Float(crate::runtime::value::FloatValue::new(
                value.0.powf(exp.0),
            )))
        }
        "exp" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.exp()),
        )),
        "ln" if args.is_empty() => Ok(LoweredValue::Float(crate::runtime::value::FloatValue::new(
            value.0.ln(),
        ))),
        "log" if args.len() == 1 => {
            let LoweredValue::Float(base) = args[0] else {
                return Err(RuntimeError::new("type-error", "log expected Float").with_span(span));
            };
            Ok(LoweredValue::Float(crate::runtime::value::FloatValue::new(
                value.0.log(base.0),
            )))
        }
        "sin" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.sin()),
        )),
        "cos" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.cos()),
        )),
        "tan" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.tan()),
        )),
        "asin" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.asin()),
        )),
        "acos" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.acos()),
        )),
        "atan" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.atan()),
        )),
        "abs" if args.is_empty() => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(value.0.abs()),
        )),
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Float method")
                .with_span(span),
        ),
    }
}

fn lowered_non_ascii_str(
    text: &LoweredValue,
    text_value: &str,
    transform: fn(&str) -> String,
) -> LoweredValue {
    if text_value.is_ascii() {
        text.clone()
    } else {
        LoweredValue::Str(transform(text_value).into())
    }
}

fn lowered_close_matches(
    word: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let type_error = |expected: &str| RuntimeError::new("type-error", expected).with_span(span);
    let mut args = args.into_iter();
    let candidates = args
        .next()
        .and_then(LoweredValue::into_list_items)
        .ok_or_else(|| type_error("close_matches expected List[Str]"))?;
    // A lone option is a limit or a cutoff, and its type says which.
    let (mut limit, mut cutoff) = (3, 0.6);
    for option in args {
        match option {
            LoweredValue::Int(value) => limit = value,
            LoweredValue::Float(value) => cutoff = value.0,
            _ => return Err(type_error("close_matches expected an Int limit and a Float cutoff")),
        }
    }
    let invalid = |message: &str| RuntimeError::new("text-close-matches", message).with_span(span);
    let limit = usize::try_from(limit)
        .ok()
        .filter(|&limit| limit > 0)
        .ok_or_else(|| invalid("limit must be positive"))?;
    if !(0.0..=1.0).contains(&cutoff) {
        return Err(invalid("cutoff must be between 0.0 and 1.0"));
    }
    let candidates = candidates
        .iter()
        .map(|candidate| lowered_str_arg(candidate, "close_matches", span))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LoweredValue::List(
        crate::modules::close_matches::close_matches(word, candidates, limit, cutoff)
            .into_iter()
            .map(|candidate| LoweredValue::Str(candidate.into()))
            .collect(),
    ))
}

fn lowered_repeat_value(
    bytes: &[u8],
    count: &LoweredValue,
    as_text: bool,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let LoweredValue::Int(count) = count else {
        return Err(RuntimeError::new("type-error", "repeat expected Int").with_span(span));
    };
    let Some(repeated) = crate::runtime::text_bytes::repeat_bytes(bytes, *count) else {
        let kind = if as_text { "str-repeat" } else { "bytes-repeat" };
        return Ok(lowered_result_err(kind, "repeated value exceeds available capacity"));
    };
    let value = if as_text {
        let text = String::from_utf8(repeated).expect("whole UTF-8 repetitions remain UTF-8");
        LoweredValue::Str(text.into())
    } else {
        LoweredValue::Bytes(repeated.into())
    };
    Ok(LoweredValue::ResultOk(Box::new(value)))
}

pub(super) fn lowered_str_method_value(
    text: &LoweredValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let text_value = lowered_str_arg(text, name, span)?;
    match name {
        "trim" if args.is_empty() => lowered_trim_str_value(text, span),
        "trim_end" if args.is_empty() => {
            let (backing, start, _) = lowered_str_parts(text).expect("checked Str receiver");
            Ok(lowered_str_view_value(backing, start, start + text_value.trim_end().len()))
        }
        "ord" if args.is_empty() => {
            let mut chars = text_value.chars();
            Ok(match (chars.next(), chars.next()) {
                (Some(scalar), None) => LoweredValue::Int(i64::from(u32::from(scalar))),
                _ => LoweredValue::Null,
            })
        }
        "repeat" if args.len() == 1 => lowered_repeat_value(text_value.as_bytes(), &args[0], true, span),
        "lower" if args.is_empty() => {
            if text_value.is_ascii() {
                if !text_value.bytes().any(|byte| byte.is_ascii_uppercase()) {
                    return Ok(text.clone());
                }
                Ok(LoweredValue::Str(arc_str_ascii_case(text_value, false)))
            } else {
                Ok(LoweredValue::Str(crate::modules::text::lower_text(text_value).into()))
            }
        }
        "upper" if args.is_empty() => Ok(LoweredValue::Str(if text_value.is_ascii() {
            arc_str_ascii_case(text_value, true)
        } else {
            crate::modules::text::upper_text(text_value).into()
        })),
        "nfc" if args.is_empty() => Ok(lowered_non_ascii_str(text, text_value, crate::modules::text::nfc_text)),
        "nfd" if args.is_empty() => Ok(lowered_non_ascii_str(text, text_value, crate::modules::text::nfd_text)),
        "nfkc" if args.is_empty() => Ok(lowered_non_ascii_str(text, text_value, crate::modules::text::nfkc_text)),
        "nfkd" if args.is_empty() => Ok(lowered_non_ascii_str(text, text_value, crate::modules::text::nfkd_text)),
        "remove_combining" if args.is_empty() => Ok(lowered_non_ascii_str(
            text,
            text_value,
            crate::modules::text::remove_combining_text,
        )),
        "close_matches" if (1..=3).contains(&args.len()) => {
            lowered_close_matches(text_value, args, span)
        }
        "reverse" if args.is_empty() => Ok(LoweredValue::Str(
            text_value.chars().rev().collect::<String>().into(),
        )),
        "lines" if args.is_empty() => Ok(LoweredValue::List(
            text_value
                .lines()
                .map(|line| LoweredValue::Str(line.into()))
                .collect(),
        )),
        "words" if args.is_empty() => Ok(LoweredValue::List(
            text_value
                .split_whitespace()
                .map(|word| LoweredValue::Str(word.into()))
                .collect(),
        )),
        "fields" if args.len() <= 1 => {
            let delimiter = match args.first() {
                Some(value) => lowered_str_arg(value, "fields", span)?,
                None => "",
            };
            let (shared, offset, _) = lowered_str_parts(text)
                .expect("a string receiver has string parts");
            let origin = text_value.as_ptr() as usize;
            Ok(LoweredValue::List(crate::modules::text::fields_text(
                text_value, delimiter, |field| {
                    let start = offset + (field.as_ptr() as usize - origin);
                    lowered_str_view_value(Arc::clone(&shared), start, start + field.len())
                },
            )))
        }
        "split" if args.len() == 1 || args.len() == 2 => {
            let separator = lowered_str_arg(&args[0], "split", span)?;
            let maxsplit = match args.get(1) {
                Some(LoweredValue::Int(value)) => Some(*value),
                Some(_) => {
                    return Err(
                        RuntimeError::new("type-error", "split maxsplit expected Int")
                            .with_span(span),
                    );
                }
                None => None,
            };
            Ok(LoweredValue::List(crate::modules::text::split_text(
                text_value, separator, maxsplit, |part| LoweredValue::Str(part.into()),
            )))
        }
        "wrap" if args.len() == 1 => {
            let LoweredValue::Int(width) = args[0] else {
                return Err(RuntimeError::new("type-error", "wrap expected Int").with_span(span));
            };
            lowered_runtime_list(
                crate::modules::text::wrap_text(text_value, width, span)?,
                span,
            )
        }
        "replace" if args.len() == 2 => {
            let from = lowered_str_arg(&args[0], "replace", span)?;
            let to = lowered_str_arg(&args[1], "replace", span)?;
            if (from == to || !crate::runtime::text_bytes::contains_bytes(text_value.as_bytes(), from.as_bytes()))
                && matches!(text, LoweredValue::Str(_) | LoweredValue::StrView(_))
            {
                return Ok(text.clone());
            }
            Ok(LoweredValue::Str(text_value.replace(from, to).into()))
        }
        "translate" if args.len() == 2 => {
            let from = lowered_str_arg(&args[0], "translate", span)?;
            let to = lowered_str_arg(&args[1], "translate", span)?;
            Ok(LoweredValue::Str(
                crate::modules::text::translate_text(text_value, from, to).into(),
            ))
        }
        "delete" if args.len() == 1 => {
            let chars = lowered_str_arg(&args[0], "delete", span)?;
            Ok(LoweredValue::Str(
                crate::modules::text::delete_text(text_value, chars).into(),
            ))
        }
        "squeeze" if args.is_empty() || args.len() == 1 => {
            let chars = match args.first() {
                Some(value) => lowered_str_arg(value, "squeeze", span)?,
                None => "",
            };
            Ok(LoweredValue::Str(
                crate::modules::text::squeeze_text(text_value, chars).into(),
            ))
        }
        "parse_int" if args.is_empty() => {
            match crate::modules::text::parse_int_text(text_value, span) {
                Ok(value) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(value)))),
                Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                    error,
                ))))),
            }
        }
        "parse_int_decimal" if args.is_empty() => {
            match crate::modules::text::parse_int_decimal_text(text_value, span) {
                Ok(value) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(value)))),
                Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                    error,
                ))))),
            }
        }
        "parse_uint" if args.is_empty() => {
            match crate::modules::text::parse_uint_text(text_value, span) {
                Ok(value) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(value)))),
                Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                    error,
                ))))),
            }
        }
        "parse_uint_positive" if args.is_empty() => {
            match crate::modules::text::parse_uint_positive_text(text_value, span) {
                Ok(value) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(value)))),
                Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                    error,
                ))))),
            }
        }
        "parse_float" if args.is_empty() => {
            match crate::modules::text::parse_float_text(text_value, span) {
                Ok(value) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Float(
                    crate::runtime::value::FloatValue::new(value),
                )))),
                Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                    error,
                ))))),
            }
        }
        "base64_decode" if args.is_empty() => {
            match crate::modules::bytes::base64_decode(text_value) {
                Ok(bytes) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Bytes(
                    bytes.into(),
                )))),
                Err(message) => Ok(lowered_result_err("invalid-base64", message)),
            }
        }
        "base32_decode" if args.is_empty() => {
            match crate::modules::bytes::base32_decode(text_value) {
                Ok(bytes) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Bytes(
                    bytes.into(),
                )))),
                Err(message) => Ok(lowered_result_err("invalid-base32", message)),
            }
        }
        "percent_encode" if args.len() <= 1 => {
            let keep = match args.first() {
                None => "",
                Some(value) => lowered_str_arg(value, "percent_encode", span)?,
            };
            Ok(LoweredValue::Str(crate::modules::text::percent_encode(text_value, keep).into()))
        }
        "percent_decode" if args.len() <= 1 => {
            let plus_as_space = match args.first() {
                None => false,
                Some(LoweredValue::Bool(value)) => *value,
                _ => return Err(RuntimeError::new("type-error", "percent_decode plus_as_space expected Bool").with_span(span)),
            };
            match crate::modules::text::percent_decode(text_value, plus_as_space) {
                Ok(decoded) => Ok(LoweredValue::ResultOk(Box::new(decoded.map_or_else(
                    || text.clone(),
                    |decoded| LoweredValue::Str(decoded.into()),
                )))),
                Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                    RuntimeError::new("invalid-utf8", format!(
                        "percent-decoded data is not valid UTF-8 at byte {}", error.utf8_error().valid_up_to(),
                    )).with_span(span),
                ))))),
            }
        }
        "is_empty" if args.is_empty() => Ok(LoweredValue::Bool(text_value.is_empty())),
        "count_lines" if args.is_empty() => {
            Ok(LoweredValue::Int(lowered_str_count_lines_text(text_value)))
        }
        "count_words" if args.is_empty() => Ok(LoweredValue::Int(
            text_value.split_whitespace().count() as i64,
        )),
        "count_chars" if args.is_empty() => {
            Ok(LoweredValue::Int(text_value.chars().count() as i64))
        }
        "byte_len" if args.is_empty() => Ok(LoweredValue::Int(text_value.len() as i64)),
        "byte_at" if args.len() == 1 => {
            let LoweredValue::Int(index) = &args[0] else {
                return Err(RuntimeError::new("type-error", "byte_at expected Int").with_span(span));
            };
            Ok(usize::try_from(*index)
                .ok()
                .and_then(|index| text_value.as_bytes().get(index))
                .map(|value| LoweredValue::Int(i64::from(*value)))
                .unwrap_or(LoweredValue::Null))
        }
        "byte_slice" if args.len() == 1 || args.len() == 2 => {
            let LoweredValue::Int(offset) = &args[0] else {
                return Err(
                    RuntimeError::new("type-error", "byte_slice expected Int").with_span(span)
                );
            };
            let length = match args.get(1) {
                Some(LoweredValue::Int(value)) => Some(*value),
                Some(_) => {
                    return Err(
                        RuntimeError::new("type-error", "byte_slice length expected Int")
                            .with_span(span),
                    );
                }
                None => None,
            };
            let (backing, view_start, view_end) =
                lowered_str_parts(text).expect("checked Str receiver");
            let bounds = lowered_byte_slice_bounds(
                view_end - view_start, *offset, length, span,
            )?;
            let slice = &backing[view_start..view_end];
            if !slice.is_char_boundary(bounds.0) || !slice.is_char_boundary(bounds.1) {
                return Err(RuntimeError::new(
                    "text-byte-slice",
                    "slice must align to UTF-8 boundaries",
                )
                .with_span(span));
            }
            Ok(lowered_str_view_value(
                backing,
                view_start + bounds.0,
                view_start + bounds.1,
            ))
        }
        "find" if args.len() == 1 || args.len() == 2 => {
            let needle = lowered_str_arg(&args[0], "find", span)?;
            let start = match args.get(1) {
                Some(LoweredValue::Int(value)) => *value,
                Some(_) => {
                    return Err(
                        RuntimeError::new("type-error", "find start expected Int").with_span(span)
                    );
                }
                None => 0,
            };
            let position = lowered_find_text_bytes(text_value, needle, start);
            Ok(if position < 0 {
                LoweredValue::Null
            } else {
                LoweredValue::Int(position)
            })
        }
        "starts_with" if args.len() == 1 => {
            let prefix = lowered_str_arg(&args[0], "starts_with", span)?;
            Ok(LoweredValue::Bool(text_value.starts_with(prefix)))
        }
        "ends_with" if args.len() == 1 => {
            let suffix = lowered_str_arg(&args[0], "ends_with", span)?;
            Ok(LoweredValue::Bool(text_value.ends_with(suffix)))
        }
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Str method").with_span(span),
        ),
    }
}

pub(super) fn lowered_trim_bytes_value(
    value: &LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let (bytes, start, end) = lowered_bytes_parts(value).ok_or_else(|| {
        RuntimeError::new(
            "type-error",
            format!("trim expected Bytes, found {}", value.type_name()),
        )
        .with_span(span)
    })?;
    let slice = &bytes[start..end];
    let trimmed = crate::runtime::text_bytes::trim_bytes(slice);
    // `trimmed` is a subslice of `slice`, so the pointer offset is in-bounds.
    let leading = trimmed.as_ptr() as usize - slice.as_ptr() as usize;
    let view_start = start + leading;
    let view_end = view_start + trimmed.len();
    Ok(lowered_bytes_view_value(bytes, view_start, view_end))
}

pub(super) fn lowered_bytes_lines(
    bytes: &super::SharedBytes,
    start: usize,
    end: usize,
) -> Vec<LoweredValue> {
    let mut lines = Vec::new();
    let mut cursor = start;
    while cursor < end {
        let newline = memchr::memchr(b'\n', &bytes[cursor..end]).map(|offset| cursor + offset);
        let line_end = newline.unwrap_or(end);
        let view_end = if line_end > cursor && bytes[line_end - 1] == b'\r' {
            line_end - 1
        } else {
            line_end
        };
        lines.push(lowered_bytes_view_value(bytes.clone(), cursor, view_end));
        let Some(newline) = newline else {
            break;
        };
        cursor = newline + 1;
    }
    lines
}

fn lowered_bytes_split(
    bytes: &super::SharedBytes,
    start: usize,
    end: usize,
    separator: &[u8],
) -> Vec<LoweredValue> {
    if separator.is_empty() {
        return (start..end)
            .map(|at| lowered_bytes_view_value(bytes.clone(), at, at + 1))
            .collect();
    }
    let mut pieces = Vec::new();
    let mut cursor = start;
    let mut push = |at: usize| {
        pieces.push(lowered_bytes_view_value(bytes.clone(), cursor, at));
        cursor = at + separator.len();
    };
    match separator {
        [byte] => memchr::memchr_iter(*byte, &bytes[start..end]).for_each(|found| push(start + found)),
        _ => memchr::memmem::find_iter(&bytes[start..end], separator).for_each(|found| push(start + found)),
    }
    pieces.push(lowered_bytes_view_value(bytes.clone(), cursor, end));
    pieces
}

pub(super) fn lowered_bytes_method_value(
    receiver: &LoweredValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let bytes = lowered_bytes_arg(receiver, name, span)?;
    match name {
        "trim" if args.is_empty() => lowered_trim_bytes_value(receiver, span),
        "lines" if args.is_empty() => {
            let (arc, start, end) =
                lowered_bytes_parts(receiver).expect("checked lowered bytes value");
            Ok(LoweredValue::List(lowered_bytes_lines(&arc, start, end)))
        }
        "count_lines" if args.is_empty() => Ok(LoweredValue::Int(
            crate::runtime::text_bytes::count_lines_bytes(bytes) as i64,
        )),
        "len" if args.is_empty() => Ok(LoweredValue::Int(crate::modules::bytes::len(bytes))),
        "is_empty" if args.is_empty() => Ok(LoweredValue::Bool(bytes.is_empty())),
        "dump" if args.is_empty() || args.len() == 1 => {
            let format = match args.first() {
                Some(value) => lowered_str_arg(value, "dump", span)?,
                None => "canonical",
            };
            Ok(LoweredValue::Str(
                crate::modules::bytes::dump(bytes, format, span)?.into(),
            ))
        }
        "strings" if args.is_empty() || args.len() == 1 => {
            let min_len = match args.first() {
                Some(LoweredValue::Int(value)) => *value,
                Some(_) => {
                    return Err(
                        RuntimeError::new("type-error", "strings min_len expected Int")
                            .with_span(span),
                    );
                }
                None => 4,
            };
            lowered_runtime_list(crate::modules::bytes::strings(bytes, min_len, span)?, span)
        }
        "chunks" if args.len() == 1 => {
            let LoweredValue::Int(size) = args[0] else {
                return Err(RuntimeError::new("type-error", "chunks expected Int").with_span(span));
            };
            lowered_runtime_list(
                crate::modules::bytes::chunks(bytes, size, span)?,
                span,
            )
        }
        "compare" if args.len() == 1 => {
            let right = lowered_bytes_arg(&args[0], "compare", span)?;
            lowered_runtime_any(crate::modules::bytes::compare_record(bytes, right), span)
        }
        "starts_with" if args.len() == 1 => {
            let prefix = lowered_bytes_arg(&args[0], "starts_with", span)?;
            Ok(LoweredValue::Bool(bytes.starts_with(prefix)))
        }
        "ends_with" if args.len() == 1 => {
            let suffix = lowered_bytes_arg(&args[0], "ends_with", span)?;
            Ok(LoweredValue::Bool(bytes.ends_with(suffix)))
        }
        "lower" if args.is_empty() => Ok(LoweredValue::Bytes(bytes.to_ascii_lowercase().into())),
        "base64" if args.is_empty() => Ok(LoweredValue::Str(
            crate::modules::bytes::base64_encode(bytes).into(),
        )),
        "base32" if args.is_empty() => Ok(LoweredValue::Str(
            crate::modules::bytes::base32_encode(bytes).into(),
        )),
        "md5" if args.is_empty() => Ok(LoweredValue::Digest(Box::new(
            crate::modules::hash::digest_bytes(crate::modules::hash::HashAlgorithm::Md5, bytes),
        ))),
        "sha1" if args.is_empty() => Ok(LoweredValue::Digest(Box::new(
            crate::modules::hash::digest_bytes(crate::modules::hash::HashAlgorithm::Sha1, bytes),
        ))),
        "sha256" if args.is_empty() => Ok(LoweredValue::Digest(Box::new(
            crate::modules::hash::digest_bytes(crate::modules::hash::HashAlgorithm::Sha256, bytes),
        ))),
        "sha512" if args.is_empty() => Ok(LoweredValue::Digest(Box::new(
            crate::modules::hash::digest_bytes(crate::modules::hash::HashAlgorithm::Sha512, bytes),
        ))),
        "byte_at" if args.len() == 1 => {
            let LoweredValue::Int(index) = &args[0] else {
                return Err(RuntimeError::new("type-error", "byte_at expected Int").with_span(span));
            };
            Ok(usize::try_from(*index)
                .ok()
                .and_then(|index| bytes.get(index))
                .map(|value| LoweredValue::Int(i64::from(*value)))
                .unwrap_or(LoweredValue::Null))
        }
        "find" if args.len() == 1 || args.len() == 2 => {
            let needle = lowered_bytes_arg(&args[0], "find", span)?;
            let start = match args.get(1) {
                Some(LoweredValue::Int(value)) => *value,
                Some(_) => {
                    return Err(
                        RuntimeError::new("type-error", "find start expected Int").with_span(span)
                    );
                }
                None => 0,
            };
            let position = lowered_find_bytes(bytes, needle, start);
            Ok(if position < 0 {
                LoweredValue::Null
            } else {
                LoweredValue::Int(position)
            })
        }
        "split" if args.len() == 1 => {
            let separator = lowered_bytes_arg(&args[0], "split", span)?;
            let (backing, start, end) = lowered_bytes_parts(receiver).expect("checked bytes receiver");
            Ok(LoweredValue::List(lowered_bytes_split(&backing, start, end, separator)))
        }
        "slice" if args.len() == 1 || args.len() == 2 => {
            let LoweredValue::Int(offset) = &args[0] else {
                return Err(RuntimeError::new("type-error", "slice expected Int").with_span(span));
            };
            let length = match args.get(1) {
                Some(LoweredValue::Int(length)) => Some(*length),
                Some(_) => {
                    return Err(RuntimeError::new("type-error", "slice length expected Int")
                        .with_span(span));
                }
                None => None,
            };
            let range = crate::modules::bytes::slice_range(bytes.len(), *offset, length, span)?;
            let (backing, start, _) = lowered_bytes_parts(receiver).expect("checked bytes receiver");
            Ok(lowered_bytes_view_value(backing, start + range.start, start + range.end))
        }
        "decode_lossy" if args.is_empty() => Ok(LoweredValue::Str(
            String::from_utf8_lossy(bytes).as_ref().into(),
        )),
        "hex" if args.is_empty() => Ok(LoweredValue::Str(crate::modules::bytes::hex_encode(bytes).into())),
        "repeat" if args.len() == 1 => lowered_repeat_value(bytes, &args[0], false, span),
        "utf8" if args.is_empty() => match std::str::from_utf8(bytes) {
            Ok(text) => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Str(
                text.into(),
            )))),
            Err(error) => Ok(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(
                RuntimeError::new(
                    "invalid-utf8",
                    format!(
                        "byte data is not valid UTF-8 at byte {}",
                        error.valid_up_to()
                    ),
                )
                .with_span(span),
            ))))),
        },
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Bytes method")
                .with_span(span),
        ),
    }
}

pub(super) fn lowered_digest_method_value(
    digest: Box<crate::runtime::value::DigestValue>,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "hex" if args.is_empty() => Ok(LoweredValue::Str(
            crate::modules::hash::digest_hex(digest.as_ref()).into(),
        )),
        "base64" if args.is_empty() => Ok(LoweredValue::Str(
            crate::modules::hash::digest_base64(digest.as_ref()).into(),
        )),
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Digest method")
                .with_span(span),
        ),
    }
}

fn lowered_fs_tree_method_value(
    tree: &crate::runtime::value::FsTreeValue,
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let value = match (name, args) {
        ("summary", []) => tree.summary(),
        ("nodes", [ids]) => tree.nodes(&super::lowered_run::lowered_int_list_arg(Some(ids.clone()), name, span)?, span)?,
        ("removal", [ids]) => tree.removal(&super::lowered_run::lowered_int_list_arg(Some(ids.clone()), name, span)?, span)?,
        ("ancestors", [LoweredValue::Int(id)]) => tree.ancestors(*id, span)?,
        ("children", [LoweredValue::Int(id), by, filter @ ..]) if filter.len() <= 1 => {
            let filter = filter.first().map(|filter| lowered_str_arg(filter, name, span)).transpose()?;
            tree.children(*id, lowered_str_arg(by, name, span)?, filter.unwrap_or(""), span)?
        }
        _ => {
            return Err(RuntimeError::new("unsupported-call", "unsupported lowered FsTree method").with_span(span));
        }
    };
    lowered_value_from_runtime_any(&value)
        .ok_or_else(|| RuntimeError::new("type-error", "FsTree produced an unsupported value").with_span(span))
}

const MAX_CACHED_REGEX_CAPTURE_GROUPS: usize = 64;

struct RegexCaptureScratch {
    regex: std::sync::Weak<regex_lite::Regex>,
    locations: regex_lite::CaptureLocations,
}

thread_local! {
    static REGEX_CAPTURE_SCRATCH: RefCell<Option<RegexCaptureScratch>> = const { RefCell::new(None) };
}

fn lowered_regex_captures(
    regex: &Arc<regex_lite::Regex>,
    text: &str,
    interrupt: &mut regex_lite::Interrupt<'_>,
) -> Result<Vec<LoweredValue>, regex_lite::SearchStopped> {
    if regex.captures_len() > MAX_CACHED_REGEX_CAPTURE_GROUPS {
        return Ok(regex.try_captures(text, interrupt)?.map_or_else(Vec::new, |captures| captures.iter().map(|capture|
            LoweredValue::Str(capture.map_or("", |matched| matched.as_str()).into())).collect()));
    }
    // A poll can run a signal hook, which may match a pattern of its own.
    let scratch = REGEX_CAPTURE_SCRATCH.take().filter(|entry| std::ptr::eq(entry.regex.as_ptr(), Arc::as_ptr(regex)));
    let mut entry = scratch.unwrap_or_else(|| RegexCaptureScratch {
        regex: Arc::downgrade(regex), locations: regex.capture_locations(),
    });
    let locations = &mut entry.locations;
    let captured = if regex.try_captures_read(locations, text, interrupt)?.is_some() {
        (0..locations.len()).map(|index| {
            let matched = locations.get(index).map_or("", |(start, end)| &text[start..end]);
            LoweredValue::Str(matched.into())
        }).collect()
    } else { Vec::new() };
    REGEX_CAPTURE_SCRATCH.set(Some(entry));
    Ok(captured)
}

impl super::Evaluator {
    /// Runs one search, asking between bounded amounts of work whether a
    /// deadline or a signal ends it.
    pub(super) fn interruptible_search<T>(
        &mut self,
        span: Span,
        search: impl FnOnce(&mut regex_lite::Interrupt<'_>) -> Result<T, regex_lite::SearchStopped>,
    ) -> Result<T, RuntimeError> {
        let mut failure = None;
        let mut stop = || {
            failure = self.stage_checkpoint(span).err();
            failure.is_some()
        };
        let found = search(&mut regex_lite::Interrupt::new(&mut stop));
        found.map_err(|stopped| failure.unwrap_or_else(|| RuntimeError::new("regex-match", stopped.to_string()).with_span(span)))
    }

    pub(super) fn eval_regex_method(
        &mut self,
        regex: &RegexValue,
        name: &str,
        args: &[LoweredValue],
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let regex = &regex.regex;
        match (name, args) {
            ("matches", [text]) => {
                let text = lowered_str_arg(text, "matches", span)?;
                self.interruptible_search(span, |interrupt| regex.try_is_match(text, interrupt)).map(LoweredValue::Bool)
            }
            ("find", [text]) => {
                let text = lowered_str_arg(text, "find", span)?;
                self.interruptible_search(span, |interrupt| {
                    let mut matches = regex.find_iter(text);
                    let mut found_matches = Vec::new();
                    while let Some(found) = matches.try_next(interrupt)? {
                        found_matches.push(LoweredValue::Record(Arc::new(BTreeMap::from([
                            (Arc::from("start"), LoweredValue::Int(found.start() as i64)),
                            (Arc::from("end"), LoweredValue::Int(found.end() as i64)),
                            (Arc::from("text"), LoweredValue::Str(found.as_str().into())),
                        ]))));
                    }
                    Ok(LoweredValue::List(found_matches))
                })
            }
            ("captures", [text]) => {
                let text = lowered_str_arg(text, "captures", span)?;
                self.interruptible_search(span, |interrupt| lowered_regex_captures(regex, text, interrupt)).map(LoweredValue::List)
            }
            ("replace", [text, replacement]) => {
                let text = lowered_str_arg(text, "replace", span)?;
                let replacement = lowered_str_arg(replacement, "replace", span)?;
                let replaced = self.interruptible_search(span, |interrupt| regex.try_replace_all(text, replacement, interrupt))?;
                Ok(LoweredValue::Str(replaced.into_owned().into()))
            }
            _ => Err(
                RuntimeError::new("unsupported-call", "unsupported lowered Regex method")
                    .with_span(span),
            ),
        }
    }
}

/// The failure of a `Status` method that needs an exit or a signal. A program
/// that never started has neither, so its start failure is the reason.
fn status_kind_err(status: &ProcessStatus, otherwise: &str) -> LoweredValue {
    let message = match status.kind {
        ProcessStatusKind::Exec => failed_segment(status)
            .and_then(|segment| segment.error_message.as_deref())
            .map_or_else(
                || "the program did not start".to_string(),
                |reason| format!("the program did not start: {reason}"),
            ),
        ProcessStatusKind::Exit | ProcessStatusKind::Signal => otherwise.to_string(),
    };
    lowered_result_err("status-kind", message)
}

pub(super) fn lowered_status_method_value(
    status: ProcessStatus,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "exited" if args.is_empty() => Ok(LoweredValue::Bool(matches!(
            status.kind,
            ProcessStatusKind::Exit
        ))),
        "signaled" if args.is_empty() => Ok(LoweredValue::Bool(matches!(
            status.kind,
            ProcessStatusKind::Signal
        ))),
        "exited_with" if args.len() == 1 => {
            let LoweredValue::Int(code) = args[0] else {
                return Err(
                    RuntimeError::new("type-error", "exited_with expected Int").with_span(span)
                );
            };
            Ok(LoweredValue::Bool(
                matches!(status.kind, ProcessStatusKind::Exit)
                    && status.code.is_some_and(|exit| i64::from(exit) == code),
            ))
        }
        "exit_code" if args.is_empty() => {
            if matches!(status.kind, ProcessStatusKind::Exit) {
                Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(
                    status.code.unwrap_or_default() as i64,
                ))))
            } else {
                Ok(status_kind_err(&status, "status was not an exit"))
            }
        }
        "signal_number" if args.is_empty() => {
            if matches!(status.kind, ProcessStatusKind::Signal) {
                Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(
                    status.code.unwrap_or_default() as i64,
                ))))
            } else {
                Ok(status_kind_err(&status, "status was not a signal"))
            }
        }
        "usage" if args.is_empty() => Ok(match status.usage() {
            Some(usage) => LoweredValue::ResultOk(Box::new(LoweredValue::Record(Arc::new(BTreeMap::from([
                (Arc::from("user_ns"), LoweredValue::Int(usage.user_ns)),
                (Arc::from("system_ns"), LoweredValue::Int(usage.system_ns)),
                (Arc::from("max_rss_bytes"), LoweredValue::Int(usage.max_rss_bytes)),
            ]))))),
            None => lowered_result_err("status-usage", "no process was reaped for this status"),
        }),
        "shell_code" if args.is_empty() => match status.kind {
            ProcessStatusKind::Exit => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(
                status.code.unwrap_or_default() as i64,
            )))),
            ProcessStatusKind::Signal => Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Int(
                128 + status.code.unwrap_or_default() as i64,
            )))),
            ProcessStatusKind::Exec => {
                Ok(status_kind_err(&status, "status was neither an exit nor a signal"))
            }
        },
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Status method")
                .with_span(span),
        ),
    }
}

/// `Path.starts_with` and `Path.ends_with`: the other path's components must
/// be a leading or trailing run of the receiver's. Components are split the
/// way `strip_prefix` splits them, so `starts_with` holds exactly when
/// `strip_prefix` succeeds.
fn path_component_predicate(
    path: &PathValue,
    name: &str,
    other: &LoweredValue,
    span: Span,
) -> Result<bool, RuntimeError> {
    let LoweredValue::Path(other) = other else {
        return Err(RuntimeError::new(
            "type-error",
            format!("{name} expected Path, found {}", other.type_name()),
        )
        .with_span(span));
    };
    let path = pathbuf_from_path_value(path);
    let other = pathbuf_from_path_value(other);
    Ok(if name == "starts_with" {
        path.starts_with(other)
    } else {
        path.ends_with(other)
    })
}

pub(super) fn lowered_path_method_value(
    path: PathValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "starts_with" | "ends_with" if args.len() == 1 => {
            path_component_predicate(&path, name, &args[0], span).map(LoweredValue::Bool)
        }
        "bytes" if args.is_empty() => Ok(LoweredValue::Bytes(path.bytes.into())),
        // The same split `path_component_predicate` compares, so a prefix
        // test and a prefix of this list cannot disagree.
        "components" if args.is_empty() => pathbuf_from_path_value(&path)
            .components()
            .map(|component| {
                let bytes = std::os::unix::ffi::OsStrExt::as_bytes(component.as_os_str());
                PathValue::new(bytes.to_vec()).map(LoweredValue::Path)
            })
            .collect::<Result<Vec<_>, _>>()
            .map(LoweredValue::List)
            .map_err(|error| error.with_span(span)),
        "display" if args.is_empty() => Ok(LoweredValue::Str(path.display().into())),
        "name" if args.is_empty() => path_text_field(&path, "name")
            .map(|value| LoweredValue::Str(value.into()))
            .map_err(|error| error.with_span(span)),
        "name_bytes" if args.is_empty() => {
            Ok(LoweredValue::Bytes(path_name_bytes(&path).into()))
        }
        "basename" if args.is_empty() => path_text_field(&path, "basename")
            .map(|value| LoweredValue::Str(value.into()))
            .map_err(|error| error.with_span(span)),
        "basename_bytes" if args.is_empty() => {
            Ok(LoweredValue::Bytes(path_basename_bytes(&path).into()))
        }
        "dirname" if args.is_empty() => path_posix_dirname(&path)
            .map(LoweredValue::Path)
            .map_err(|error| error.with_span(span)),
        "ext" if args.is_empty() => path_text_field(&path, "ext")
            .map(|value| LoweredValue::Str(value.into()))
            .map_err(|error| error.with_span(span)),
        "ext_bytes" if args.is_empty() => Ok(LoweredValue::Bytes(
            path_extension_bytes(&path).unwrap_or_default().into(),
        )),
        "ext_or" if args.len() == 1 => {
            let fallback = lowered_str_arg(&args[0], "ext_or", span)?;
            Ok(LoweredValue::Str(
                path_posix_extension(&path)
                    .unwrap_or_else(|| fallback.to_string())
                    .into(),
            ))
        }
        "ext_bytes_or" if args.len() == 1 => {
            let fallback = lowered_bytes_arg(&args[0], "ext_bytes_or", span)?;
            Ok(LoweredValue::Bytes(
                path_posix_extension_bytes(&path)
                    .unwrap_or_else(|| fallback.to_vec())
                    .into(),
            ))
        }
        "with_ext" if args.len() == 1 => {
            let ext = lowered_str_arg(&args[0], "with_ext", span)?;
            path_with_ext(&path, ext)
                .map(LoweredValue::Path)
                .map_err(|error| error.with_span(span))
        }
        "with_ext_bytes" if args.len() == 1 => {
            let ext = lowered_bytes_arg(&args[0], "with_ext_bytes", span)?;
            path_with_ext_bytes(&path, ext)
                .map(LoweredValue::Path)
                .map_err(|error| error.with_span(span))
        }
        "normalize" if args.is_empty() => normalize_path_value(&path)
            .map(LoweredValue::Path)
            .map_err(|error| error.with_span(span)),
        "parent" if args.is_empty() => path_parent(&path)
            .map(LoweredValue::Path)
            .map_err(|error| error.with_span(span)),
        "strip_prefix" if args.len() == 1 => {
            let LoweredValue::Path(prefix) = &args[0] else {
                return Err(
                    RuntimeError::new("type-error", "strip_prefix expected Path").with_span(span),
                );
            };
            // The result is typed `RelPath`, so every `Ok` must pass its
            // rule. An empty prefix is a prefix of every path and would
            // return an absolute path whole; a `..` after the prefix can
            // leave it.
            if prefix.bytes.is_empty() {
                return Ok(lowered_result_err("path-prefix", "prefix is empty"));
            }
            let pathbuf = pathbuf_from_path_value(&path);
            let prefix = pathbuf_from_path_value(prefix);
            let stripped = match pathbuf.strip_prefix(&prefix) {
                Ok(stripped) if stripped.as_os_str().is_empty() => PathValue::from_text("."),
                Ok(stripped) => path_value_from_pathbuf(stripped.to_path_buf()),
                Err(_) => {
                    return Ok(lowered_result_err(
                        "path-prefix",
                        "path does not start with prefix",
                    ));
                }
            }
            .map_err(|error| error.with_span(span))?;
            if !crate::sema::validated::is_rel_path(&stripped.bytes) {
                return Ok(lowered_result_err(
                    "path-prefix",
                    "remainder climbs above the prefix",
                ));
            }
            Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Path(
                stripped,
            ))))
        }
        "relative_to" if args.len() == 1 => {
            let LoweredValue::Path(base) = &args[0] else {
                return Err(
                    RuntimeError::new("type-error", "relative_to expected Path").with_span(span)
                );
            };
            let pathbuf = pathbuf_from_path_value(&path);
            let base_buf = pathbuf_from_path_value(base);
            let relative = match pathbuf.strip_prefix(&base_buf) {
                Ok(stripped) if stripped.as_os_str().is_empty() => PathValue::from_text("."),
                Ok(stripped) => path_value_from_pathbuf(stripped.to_path_buf()),
                Err(_) => Ok(path),
            };
            relative
                .map(LoweredValue::Path)
                .map_err(|error| error.with_span(span))
        }
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Path method")
                .with_span(span),
        ),
    }
}

/// Evaluate a read-only `Record` method against a borrowed receiver.
///
/// Every method a record supports here reads: `len`, `has`, `get`, and `keys`.
/// Taking the receiver by reference is what keeps a read from copying every
/// entry of the container it reads.
pub(super) fn lowered_record_method_value(
    record: &BTreeMap<Arc<str>, LoweredValue>,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "len" if args.is_empty() => Ok(LoweredValue::Int(record.len() as i64)),
        "get" if args.len() == 1 => {
            let field = lowered_str_arg(&args[0], "get", span)?;
            Ok(match record.get(field).cloned() {
                Some(value) => LoweredValue::ResultOk(Box::new(value)),
                None => lowered_result_err("missing-field", format!("missing field `{field}`")),
            })
        }
        "keys" if args.is_empty() => Ok(LoweredValue::List(
            record
                .keys()
                .map(|key| LoweredValue::Str(key.clone()))
                .collect(),
        )),
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Record method")
                .with_span(span),
        ),
    }
}

fn lowered_record_vec_method_value(
    record: &[(Name, LoweredValue)],
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_record_vec_method_ref(record, name, &args, span).and_then(|value| {
        value.ok_or_else(|| {
            RuntimeError::new("unsupported-call", "unsupported lowered Record method")
                .with_span(span)
        })
    })
}

fn lowered_stats_method_value(
    stats: &LoweredStatsValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_stats_method_ref(stats, name, &args, span).and_then(|value| {
        value.ok_or_else(|| {
            RuntimeError::new("unsupported-call", "unsupported lowered Record method")
                .with_span(span)
        })
    })
}

fn lowered_inline_stats_method_value(
    blanks: i64,
    code: i64,
    comments: i64,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_inline_stats_method_ref(blanks, code, comments, name, &args, span).and_then(|value| {
        value.ok_or_else(|| {
            RuntimeError::new("unsupported-call", "unsupported lowered Record method")
                .with_span(span)
        })
    })
}

// All replacements are evaluated and checked before this private snapshot is
// rebuilt. Grouping siblings makes each shared ancestor detach only once.
pub(super) fn lowered_record_update_batch(
    mut base: LoweredValue,
    updates: Vec<(Vec<Name>, LoweredValue, Span)>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    #[derive(Default)]
    struct UpdateBranch {
        replacement: Option<LoweredValue>,
        fields: BTreeMap<Name, UpdateBranch>,
    }
    fn apply(
        value: &mut LoweredValue,
        branch: UpdateBranch,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if let Some(replacement) = branch.replacement {
            *value = lowered_held_value(replacement);
        } else {
            for (field, child) in branch.fields {
                apply(lowered_record_field_mut(value, field, span)?, child, span)?;
            }
        }
        Ok(())
    }
    let mut root = UpdateBranch::default();
    for (path, replacement, field_span) in updates {
        let mut selected = &base;
        let mut branch = &mut root;
        for field in path {
            selected =
                super::lower::lowered_record_field(selected, field).ok_or_else(|| {
                    RuntimeError::new(
                        "missing-field",
                        format!("record update field `{field}` is absent"),
                    )
                    .with_span(field_span)
                })?;
            branch = branch.fields.entry(field).or_default();
        }
        branch.replacement = Some(replacement);
    }
    apply(&mut base, root, span)?;
    Ok(base)
}

/// Selects an existing record field while retaining value semantics.
/// Shared storage is copied only when another value still owns it.
pub(super) fn lowered_record_field_mut(
    value: &mut LoweredValue,
    field: Name,
    span: Span,
) -> Result<&mut LoweredValue, RuntimeError> {
    if matches!(
        value,
        LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)
    ) {
        let stats = std::mem::replace(value, LoweredValue::Unit);
        *value = LoweredValue::RecordVec(super::record_fields_from_vec(match stats {
            LoweredValue::Stats {
                blanks,
                code,
                comments,
            } => super::lowered_inline_stats_to_record_vec(blanks, code, comments),
            LoweredValue::StatsBlob(stats) => stats.to_record_vec(),
            _ => unreachable!("checked stats record"),
        }));
    }
    let selected = match value {
        LoweredValue::Record(fields) => Arc::make_mut(fields).get_mut(field.as_str().as_str()),
        LoweredValue::RecordVec(fields) => super::lowered_record_vec_get_mut(
            Arc::make_mut(fields),
            field,
        ),
        _ => {
            return Err(
                RuntimeError::new("type-error", "lowered expression expected Record")
                    .with_span(span),
            );
        }
    };
    selected.ok_or_else(|| RuntimeError::new("missing-field", field.to_string()).with_span(span))
}

/// The item `distance` from the end of a list: 1 is the last. A list with
/// fewer items fails as any index outside it does.
pub(super) fn lowered_index_from_end_value(
    base: LoweredValue,
    distance: usize,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let out_of_range = || RuntimeError::new("index-out-of-range", "list index").with_span(span);
    match base.materialize_list() {
        LoweredValue::List(values) => values
            .len()
            .checked_sub(distance)
            .and_then(|index| values.get(index))
            .cloned()
            .ok_or_else(out_of_range),
        LoweredValue::SharedList(values) => values
            .len()
            .checked_sub(distance)
            .and_then(|index| values.get(index))
            .cloned()
            .ok_or_else(out_of_range),
        LoweredValue::DenseList(values) => values
            .len()
            .checked_sub(distance)
            .and_then(|index| values.get(index))
            .ok_or_else(out_of_range),
        _ => Err(
            RuntimeError::new("type-error", "an index from the end requires a list")
                .with_span(span),
        ),
    }
}

pub(super) fn lowered_index_borrowed(
    base: &LoweredValue,
    index: &LoweredValue,
    span: Span,
) -> Option<Result<LoweredValue, RuntimeError>> {
    match (base, index) {
        (LoweredValue::Map(values), index) => Some(lowered_map_key_ref(index, span).and_then(|key| {
            key.get(values).cloned().ok_or_else(|| {
                RuntimeError::new("map-missing", format!("map has no key {key:?}")).with_span(span)
            })
        })),
        (LoweredValue::List(values), LoweredValue::Int(index)) => Some(
            values.get(*index as usize).cloned().ok_or_else(|| {
                RuntimeError::new("index-out-of-range", "list index").with_span(span)
            }),
        ),
        (LoweredValue::SharedList(values), LoweredValue::Int(index)) => Some(
            values.get(*index as usize).cloned().ok_or_else(|| {
                RuntimeError::new("index-out-of-range", "list index").with_span(span)
            }),
        ),
        (LoweredValue::DenseList(values), LoweredValue::Int(index)) => Some(
            values.get(*index as usize).ok_or_else(|| {
                RuntimeError::new("index-out-of-range", "list index").with_span(span)
            }),
        ),
        _ => None,
    }
}

pub(super) fn lowered_index_ref(
    base: &LoweredValue,
    index: &LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match lowered_index_borrowed(base, index, span) {
        Some(result) => result,
        None => lowered_index_value(base.clone(), index.clone(), span),
    }
}

pub(super) fn lowered_index_value(
    base: LoweredValue,
    index: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let base = base.materialize_list();
    if let Some(result) = lowered_index_borrowed(&base, &index, span) {
        return result;
    }
    match (base, index) {
        (LoweredValue::Record(fields) | LoweredValue::Module(fields), index)
            if lowered_str_value(&index).is_some() =>
        {
            let index = lowered_str_value(&index).expect("checked string index");
            fields.get(index).cloned().ok_or_else(|| {
                RuntimeError::new("missing-field", index.to_string()).with_span(span)
            })
        }
        (LoweredValue::RecordVec(fields), index) if lowered_str_value(&index).is_some() => {
            let index = lowered_str_value(&index).expect("checked string index");
            Name::with_lookup(index, |name| lowered_record_vec_get(&fields, name)).flatten()
                .cloned()
                .ok_or_else(|| {
                    RuntimeError::new("missing-field", index.to_string()).with_span(span)
                })
        }
        (
            LoweredValue::Stats {
                blanks,
                code,
                comments,
            },
            index,
        ) if lowered_str_value(&index).is_some() => {
            let index = lowered_str_value(&index).expect("checked string index");
            lowered_inline_stats_field_value(blanks, code, comments, index).ok_or_else(|| {
                RuntimeError::new("missing-field", index.to_string()).with_span(span)
            })
        }
        (LoweredValue::StatsBlob(stats), index) if lowered_str_value(&index).is_some() => {
            let index = lowered_str_value(&index).expect("checked string index");
            lowered_stats_field_value(&stats, index).ok_or_else(|| {
                RuntimeError::new("missing-field", index.to_string()).with_span(span)
            })
        }
        (base, index) => Err(RuntimeError::new(
            "type-error",
            format!(
                "cannot index {} with {}",
                base.type_name(),
                index.type_name()
            ),
        )
        .with_span(span)),
    }
}

pub(super) fn lowered_slice_value(
    base: LoweredValue,
    start: Option<LoweredValue>,
    end: Option<LoweredValue>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    fn index_argument(value: LoweredValue, span: Span) -> Result<i64, RuntimeError> {
        match value {
            LoweredValue::Int(index) => Ok(index),
            value => Err(RuntimeError::new(
                "type-error",
                format!("slice index expected Int, found {}", value.type_name()),
            )
            .with_span(span)),
        }
    }

    fn to_index(
        value: Option<LoweredValue>,
        len: usize,
        span: Span,
    ) -> Result<Option<usize>, RuntimeError> {
        let Some(value) = value else { return Ok(None); };
        let index = index_argument(value, span)?;
        let distance = usize::try_from(index.unsigned_abs()).unwrap_or(usize::MAX);
        Ok(Some(if index >= 0 { distance.min(len) } else { len.saturating_sub(distance) }))
    }

    fn reuse_whole_list_slice(start: usize, end: usize, len: usize, capacity: usize) -> bool {
        // Keep full snapshots cheap without retaining large spare capacity.
        start == 0 && end == len && len != 0 && capacity <= len.saturating_mul(2)
    }

    fn scalar_boundary(text: &str, index: i64) -> usize {
        if index == 0 { return 0; }
        let distance = index.unsigned_abs();
        if distance >= text.len() as u64 { return if index > 0 { text.len() } else { 0 }; }
        if index > 0 {
            let mut rest = text.chars();
            let _ = rest.nth(distance as usize - 1);
            text.len() - rest.as_str().len()
        } else {
            text.char_indices().nth_back(distance as usize - 1).map_or(0, |(byte, _)| byte)
        }
    }

    match base.materialize_list() {
        LoweredValue::List(values) => {
            let len = values.len();
            let start = to_index(start, len, span)?.unwrap_or(0);
            let end = to_index(end, len, span)?.unwrap_or(len).max(start);
            if reuse_whole_list_slice(start, end, len, values.capacity()) {
                return Ok(LoweredValue::List(values));
            }
            Ok(LoweredValue::List(values[start..end].to_vec()))
        }
        LoweredValue::SharedList(values) => {
            let len = values.len();
            let start = to_index(start, len, span)?.unwrap_or(0);
            let end = to_index(end, len, span)?.unwrap_or(len).max(start);
            if reuse_whole_list_slice(start, end, len, values.capacity()) {
                return Ok(LoweredValue::SharedList(values));
            }
            Ok(LoweredValue::List(values[start..end].to_vec()))
        }
        LoweredValue::DenseList(values) => {
            let len = values.len();
            let start = to_index(start, len, span)?.unwrap_or(0);
            let end = to_index(end, len, span)?.unwrap_or(len).max(start);
            Ok(LoweredValue::DenseList(values.slice(start, end)))
        }
        value @ (LoweredValue::Str(_) | LoweredValue::StrView(_)) => {
            let (text, view_start, view_end) =
                lowered_str_parts(&value).expect("text slice receiver");
            let slice = &text[view_start..view_end];
            let start = start.map(|value| index_argument(value, span)).transpose()?.unwrap_or(0);
            let end = end.map(|value| index_argument(value, span)).transpose()?;
            let byte_start = scalar_boundary(slice, start);
            let byte_end = match end {
                None => slice.len(),
                Some(end) if start >= 0 && end >= 0 => {
                    byte_start + scalar_boundary(&slice[byte_start..], (end - start).max(0))
                }
                Some(end) => scalar_boundary(slice, end).max(byte_start),
            };
            Ok(lowered_str_view_value(
                text,
                view_start + byte_start,
                view_start + byte_end,
            ))
        }
        value @ (LoweredValue::Bytes(_) | LoweredValue::BytesView(_)) => {
            let (bytes, view_start, view_end) =
                lowered_bytes_parts(&value).expect("byte slice receiver");
            let len = view_end - view_start;
            let start = to_index(start, len, span)?.unwrap_or(0);
            let end = to_index(end, len, span)?.unwrap_or(len).max(start);
            Ok(lowered_bytes_view_value(
                bytes,
                view_start + start,
                view_start + end,
            ))
        }
        value => Err(RuntimeError::new(
            "type-error",
            format!("cannot slice {}", value.type_name()),
        )
        .with_span(span)),
    }
}

pub(super) fn lowered_list_method_value(
    items: Vec<LoweredValue>,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "collect" if args.is_empty() => Ok(LoweredValue::List(items)),
        "to_set" if args.is_empty() => super::set::lowered_set_from_items(&items, span),
        "len" if args.is_empty() => Ok(LoweredValue::Int(items.len() as i64)),
        "is_empty" if args.is_empty() => Ok(LoweredValue::Bool(items.is_empty())),
        "first" | "last" if args.is_empty() => lowered_list_end(&items, name, span),
        "get" if args.len() == 1 => {
            let LoweredValue::Int(index) = &args[0] else {
                return Err(
                    RuntimeError::new("type-error", "get expected Int index").with_span(span)
                );
            };
            let result = match usize::try_from(*index)
                .ok()
                .and_then(|index| items.get(index))
            {
                Some(value) => LoweredValue::ResultOk(Box::new(value.clone())),
                None => lowered_result_err(
                    "index-out-of-bounds",
                    format!("list index {index} is out of bounds"),
                ),
            };
            Ok(result)
        }
        "push" if args.len() == 1 => {
            let mut items = items;
            items.extend(args.into_iter().map(lowered_held_value));
            Ok(LoweredValue::List(items))
        }
        "extend" if args.len() == 1 => {
            let mut items = items;
            match args.into_iter().next().unwrap().materialize_list() {
                LoweredValue::List(other) => items.extend(other),
                LoweredValue::SharedList(other) => items.extend(other.iter().cloned()),
                LoweredValue::DenseList(other) => items.extend(other.to_values()),
                other => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("extend expected List, found {}", other.type_name()),
                    )
                    .with_span(span));
                }
            }
            Ok(LoweredValue::List(items))
        }
        "join" if args.is_empty() || args.len() == 1 => lowered_join_list(&items, &args, span),
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered List method")
                .with_span(span),
        ),
    }
}

/// The items `push` or `extend` would append, when the call is well formed.
fn lowered_list_method_suffix(name: &str, args: &[LoweredValue]) -> Option<Vec<LoweredValue>> {
    match (name, args) {
        ("push", [item]) => Some(vec![item.clone()]),
        ("extend", [LoweredValue::List(items)]) => Some(items.clone()),
        ("extend", [LoweredValue::SharedList(items)]) => Some(items.to_vec()),
        ("extend", [LoweredValue::DenseList(items)]) => Some(items.to_values()),
        _ => None,
    }
}

/// `first()` and `last()`. The checker allows them only on a `NonEmpty[T]`,
/// so an empty list here is a dynamic receiver, or a value that reached a
/// `NonEmpty[T]` slot without being validated; both fail here.
fn lowered_list_end(
    items: &[LoweredValue],
    name: &str,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let item = if name == "first" {
        items.first()
    } else {
        items.last()
    };
    item.cloned().ok_or_else(|| {
        RuntimeError::new(
            "index-out-of-bounds",
            format!("`{name}()` needs a non-empty list, found an empty list"),
        )
        .with_span(span)
    })
}

pub(super) fn lowered_list_method_ref(
    items: &[LoweredValue],
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    match name {
        "len" if args.is_empty() => Ok(Some(LoweredValue::Int(items.len() as i64))),
        "to_set" if args.is_empty() => super::set::lowered_set_from_items(items, span).map(Some),
        "is_empty" if args.is_empty() => Ok(Some(LoweredValue::Bool(items.is_empty()))),
        "first" | "last" if args.is_empty() => lowered_list_end(items, name, span).map(Some),
        "get" if args.len() == 1 => {
            let LoweredValue::Int(index) = &args[0] else {
                return Err(
                    RuntimeError::new("type-error", "get expected Int index").with_span(span)
                );
            };
            let result = match usize::try_from(*index)
                .ok()
                .and_then(|index| items.get(index))
            {
                Some(value) => LoweredValue::ResultOk(Box::new(value.clone())),
                None => lowered_result_err(
                    "index-out-of-bounds",
                    format!("list index {index} is out of bounds"),
                ),
            };
            Ok(Some(result))
        }
        "join" if args.is_empty() || args.len() == 1 => {
            lowered_join_list(items, &args, span).map(Some)
        }
        _ => Ok(None),
    }
}

pub(super) fn lowered_nonnegative_count(
    value: LoweredValue,
    span: Span,
) -> Result<usize, RuntimeError> {
    let LoweredValue::Int(value) = value else {
        return Err(RuntimeError::new("type-error", "pipeline count expected Int").with_span(span));
    };
    if value <= 0 {
        Ok(0)
    } else {
        Ok(value as usize)
    }
}

pub(super) fn lowered_map_get<'a, 'k>(
    map: &'a BTreeMap<MapKey, LoweredValue>,
    key: &'k LoweredValue,
    span: Span,
) -> Result<(MapKeyRef<'k>, Option<&'a LoweredValue>), RuntimeError> {
    let key = lowered_map_key_ref(key, span)?;
    require_lowered_map_key_domain(map, key, span)?;
    Ok((key, key.get(map)))
}

/// Evaluate a read-only `Map` method against a borrowed receiver, or report that
/// the method needs an owned map.
///
/// `len` and `get` only read, so evaluating them against the receiver
/// the caller already holds avoids copying the whole map for one lookup. The
/// updating methods (`set`, `push`, `remove`) return a new map and take the
/// receiver by value instead.
fn lowered_map_method_ref(
    map: &BTreeMap<MapKey, LoweredValue>,
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    match name {
        "keys" if args.is_empty() => Ok(Some(LoweredValue::List(
            map.keys().map(lowered_map_key_value).collect(),
        ))),
        "values" if args.is_empty() => {
            Ok(Some(LoweredValue::List(map.values().cloned().collect())))
        }
        "len" if args.is_empty() => Ok(Some(LoweredValue::Int(map.len() as i64))),
        "is_empty" if args.is_empty() => Ok(Some(LoweredValue::Bool(map.is_empty()))),
        "get" if args.len() == 1 => {
            let (key, found) = lowered_map_get(map, &args[0], span)?;
            let result = match found {
                Some(value) => LoweredValue::ResultOk(Box::new(value.clone())),
                None => lowered_result_err("map-missing", format!("map has no key {key:?}")),
            };
            Ok(Some(result))
        }
        _ => Ok(None),
    }
}

pub(super) fn lowered_map_method_value(
    map: BTreeMap<MapKey, LoweredValue>,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "len" if args.is_empty() => Ok(LoweredValue::Int(map.len() as i64)),
        "is_empty" if args.is_empty() => Ok(LoweredValue::Bool(map.is_empty())),
        "get" if args.len() == 1 => {
            let (key, found) = lowered_map_get(&map, &args[0], span)?;
            let result = match found {
                Some(value) => LoweredValue::ResultOk(Box::new(value.clone())),
                None => lowered_result_err("map-missing", format!("map has no key {key:?}")),
            };
            Ok(result)
        }
        "set" if args.len() == 2 => {
            let key = lowered_map_key_ref(&args[0], span)?;
            require_lowered_map_key_domain(&map, key, span)?;
            let mut map = map;
            let key = key.to_owned();
            map.insert(key, lowered_held_value(args.into_iter().nth(1).expect("set has two arguments")));
            Ok(LoweredValue::Map(Arc::new(map)))
        }
        "remove" if args.len() == 1 => {
            let key = lowered_map_key_ref(&args[0], span)?;
            require_lowered_map_key_domain(&map, key, span)?;
            let mut map = map;
            key.remove(&mut map);
            Ok(LoweredValue::Map(Arc::new(map)))
        }
        "push" if args.len() == 2 => {
            let key = lowered_map_key_ref(&args[0], span)?;
            require_lowered_map_key_domain(&map, key, span)?;
            let mut map = map;
            match key.remove(&mut map) {
                Some(LoweredValue::List(mut items)) => {
                    items.push(args[1].clone());
                    map.insert(key.to_owned(), LoweredValue::List(items));
                }
                Some(LoweredValue::SharedList(items)) => {
                    let mut items = take_shared(items);
                    items.push(args[1].clone());
                    map.insert(key.to_owned(), LoweredValue::List(items));
                }
                Some(other) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("push expected List value, found {}", other.type_name()),
                    )
                    .with_span(span));
                }
                None => {
                    map.insert(key.to_owned(), LoweredValue::List(vec![args[1].clone()]));
                }
            }
            Ok(LoweredValue::Map(Arc::new(map)))
        }
        "keys" if args.is_empty() => Ok(LoweredValue::List(
            map.keys().map(lowered_map_key_value).collect(),
        )),
        "values" if args.is_empty() => Ok(LoweredValue::List(map.into_values().collect())),
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Map method").with_span(span),
        ),
    }
}

pub(super) fn lowered_result_method_value(
    result: LoweredValue,
    name: &str,
    args: MethodArgs,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match name {
        "context" if args.len() == 1 || args.len() == 2 => {
            let kind = lowered_str_arg(&args[0], "context kind", span)?;
            let message = if args.len() == 2 {
                Some(lowered_str_arg(&args[1], "context message", span)?.to_string())
            } else {
                None
            };
            let context = ErrorContext {
                kind: kind.to_string(),
                message,
                span: None,
            };
            Ok(match result {
                LoweredValue::ResultOk(value) => LoweredValue::ResultOk(value),
                LoweredValue::ResultErr(error) => {
                    LoweredValue::ResultErr(Box::new(add_error_context(*error, context)))
                }
                _ => unreachable!("lowered Result method expected Result"),
            })
        }
        _ => Err(
            RuntimeError::new("unsupported-call", "unsupported lowered Result method")
                .with_span(span),
        ),
    }
}

fn lowered_record_vec_method_ref(
    record: &[(Name, LoweredValue)],
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    match name {
        "len" if args.is_empty() => Ok(Some(LoweredValue::Int(record.len() as i64))),
        "get" if args.len() == 1 => {
            let field = lowered_str_arg(&args[0], "get", span)?;
            let selected = Name::with_lookup(field, |name| lowered_record_vec_get(record, name)).flatten();
            Ok(Some(match selected.cloned() {
                Some(value) => LoweredValue::ResultOk(Box::new(value)),
                None => lowered_result_err("missing-field", format!("missing field `{field}`")),
            }))
        }
        "keys" if args.is_empty() => Ok(Some(LoweredValue::List(
            record
                .iter()
                .map(|(key, _)| LoweredValue::Str(Arc::<str>::from(key.as_str().as_str())))
                .collect(),
        ))),
        _ => Ok(None),
    }
}

fn lowered_stats_method_ref(
    stats: &LoweredStatsValue,
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    match name {
        "get" if args.len() == 1 => {
            let field = lowered_str_arg(&args[0], "get", span)?;
            Ok(Some(match lowered_stats_field_value(stats, field) {
                Some(value) => LoweredValue::ResultOk(Box::new(value)),
                None => lowered_result_err("missing-field", format!("missing field `{field}`")),
            }))
        }
        "keys" if args.is_empty() => Ok(Some(LoweredValue::List(vec![
            LoweredValue::Str(Arc::from("blanks")),
            LoweredValue::Str(Arc::from("blobs")),
            LoweredValue::Str(Arc::from("code")),
            LoweredValue::Str(Arc::from("comments")),
        ]))),
        _ => Ok(None),
    }
}

fn lowered_inline_stats_method_ref(
    blanks: i64,
    code: i64,
    comments: i64,
    name: &str,
    args: &[LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    match name {
        "get" if args.len() == 1 => {
            let field = lowered_str_arg(&args[0], "get", span)?;
            Ok(Some(
                match lowered_inline_stats_field_value(blanks, code, comments, field) {
                    Some(value) => LoweredValue::ResultOk(Box::new(value)),
                    None => lowered_result_err("missing-field", format!("missing field `{field}`")),
                },
            ))
        }
        "keys" if args.is_empty() => Ok(Some(LoweredValue::List(vec![
            LoweredValue::Str(Arc::from("blanks")),
            LoweredValue::Str(Arc::from("blobs")),
            LoweredValue::Str(Arc::from("code")),
            LoweredValue::Str(Arc::from("comments")),
        ]))),
        _ => Ok(None),
    }
}

pub(super) fn lowered_result_err(
    kind: impl Into<String>,
    message: impl Into<String>,
) -> LoweredValue {
    LoweredValue::ResultErr(Box::new(error_constructor(kind, message)))
}

#[cfg(test)]
mod slice_tests {
    use std::sync::Arc;

    use super::{LoweredValue, lowered_bytes_parts, lowered_slice_value, lowered_str_parts};
    use crate::source::{SourceId, Span};

    #[test]
    fn zeroed_bytes_compare_by_content_and_copy_only_when_a_view_shares_them() {
        use crate::modules::bytes::{SharedBytes, with_bytes_arc, with_int_le_arc, zero_arc};

        let span = Span::new(SourceId::new(0), 0, 1);
        let bytes = zero_arc(4, span).unwrap();
        let literal = SharedBytes::from(b"\0\0\0\0".as_slice());
        assert_eq!(bytes, literal);
        let pointer = bytes.as_ptr();
        let bytes = with_int_le_arc(bytes, 0x04030201, 4, 0).unwrap();
        assert_eq!(bytes.as_ptr(), pointer);
        assert_ne!(bytes, literal);

        let view = lowered_slice_value(
            LoweredValue::Bytes(bytes.clone()),
            Some(LoweredValue::Int(1)),
            Some(LoweredValue::Int(3)),
            span,
        ).unwrap();
        let patched = with_bytes_arc(bytes, 1, b"xy").unwrap();
        assert_ne!(patched.as_ptr(), pointer);
        assert_eq!(&*patched, b"\x01xy\x04");
        let (backing, start, end) = lowered_bytes_parts(&view).unwrap();
        assert_eq!(backing.as_ptr(), pointer);
        assert_eq!(&backing[start..end], b"\x02\x03");
    }

    #[test]
    fn whole_list_slices_reuse_ordinary_storage_only() {
        let span = Span::new(SourceId::new(0), 0, 1);
        let owned = vec![LoweredValue::Bool(true), LoweredValue::Bool(false)];
        let storage = owned.as_ptr();
        let selected = lowered_slice_value(LoweredValue::List(owned), None, None, span).unwrap();
        assert!(matches!(selected, LoweredValue::List(values) if values.as_ptr() == storage));

        let shared = Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]);
        let selected = lowered_slice_value(
            LoweredValue::SharedList(shared.clone()),
            Some(LoweredValue::Int(i64::MIN)),
            Some(LoweredValue::Int(i64::MAX)),
            span,
        ).unwrap();
        assert!(matches!(selected, LoweredValue::SharedList(values) if Arc::ptr_eq(&values, &shared)));

        let partial = lowered_slice_value(
            LoweredValue::SharedList(shared),
            None,
            Some(LoweredValue::Int(1)),
            span,
        ).unwrap();
        assert!(matches!(partial, LoweredValue::List(values) if matches!(values.as_slice(), [LoweredValue::Int(1)])));

        let mut oversized = Vec::with_capacity(64);
        oversized.push(LoweredValue::Int(3));
        let oversized = LoweredValue::SharedList(Arc::new(oversized));
        let selected = lowered_slice_value(oversized, None, None, span).unwrap();
        assert!(matches!(selected, LoweredValue::List(values) if matches!(values.as_slice(), [LoweredValue::Int(3)])));
    }

    #[test]
    fn nested_text_and_byte_slices_retain_immutable_backing_storage() {
        let span = Span::new(SourceId::new(0), 0, 1);
        let text: Arc<str> = Arc::from("aé🦀z");
        let selected = lowered_slice_value(
            LoweredValue::Str(text.clone()),
            Some(LoweredValue::Int(1)),
            None,
            span,
        )
        .unwrap();
        let selected =
            lowered_slice_value(selected, None, Some(LoweredValue::Int(2)), span).unwrap();
        let (backing, start, end) = lowered_str_parts(&selected).unwrap();
        assert!(Arc::ptr_eq(&text, &backing));
        assert_eq!(&backing[start..end], "é🦀");

        let bytes: Arc<[u8]> = Arc::from(&b"a\0\xffbcd"[..]);
        let selected = lowered_slice_value(
            LoweredValue::Bytes(bytes.clone().into()),
            Some(LoweredValue::Int(1)),
            Some(LoweredValue::Int(5)),
            span,
        )
        .unwrap();
        let selected = lowered_slice_value(
            selected,
            Some(LoweredValue::Int(1)),
            Some(LoweredValue::Int(-1)),
            span,
        )
        .unwrap();
        let (backing, start, end) = lowered_bytes_parts(&selected).unwrap();
        assert_eq!(bytes.as_ptr(), backing.as_ptr());
        assert_eq!(&backing[start..end], b"\xffb");
    }
}

#[cfg(test)]
mod record_update_tests {
    use super::{LoweredValue, lowered_record_from_runtime, lowered_record_update_batch};
    use crate::runtime::value::{RecordMap, RecordShape, Value};
    use crate::source::{SourceId, Span};
    use crate::symbol::Name;
    use std::sync::Arc;

    #[test]
    fn runtime_record_projection_preserves_order_independent_equality() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let record = RecordMap::from([(Arc::from("alpha"), Value::Int(1)), (Arc::from("zeta"), Value::Int(2))]);
        let projected = lowered_record_from_runtime(&record).unwrap();
        let unordered = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(Name::intern("zeta"), LoweredValue::Int(2)), (Name::intern("alpha"), LoweredValue::Int(1))]));
        assert!(super::super::lowered_values_semantically_equal(&projected, &unordered));
        assert!(super::super::lowered_values_semantically_equal(&unordered, &projected));
        let different = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(Name::intern("zeta"), LoweredValue::Int(3)), (Name::intern("alpha"), LoweredValue::Int(1))]));
        assert!(!super::super::lowered_values_semantically_equal(&projected, &different));
        let [a, b, c] = ["a", "b", "c"].map(Name::intern);
        let mut left = LoweredValue::Int(1);
        let mut right = LoweredValue::Int(1);
        for _ in 0..32 {
            left = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, left), (b, LoweredValue::Int(2)), (c, LoweredValue::Int(3))]));
            right = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, right), (c, LoweredValue::Int(3)), (b, LoweredValue::Int(2))]));
        }
        assert!(super::super::lowered_values_semantically_equal(&left, &right));
    }

    #[test]
    fn record_order_handles_representations_duplicates_and_extrema() {
        use std::cmp::Ordering;
        use std::collections::BTreeMap;
        use crate::runtime::value::FloatValue;

        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let [a, b, z] = ["a", "b", "z"].map(Name::intern);
        let map = LoweredValue::Record(Arc::new(BTreeMap::from([
            (Arc::from("a"), LoweredValue::Int(1)),
            (Arc::from("z"), LoweredValue::Int(2)),
        ])));
        let sorted = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Int(1)), (z, LoweredValue::Int(2))]));
        let unsorted = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(z, LoweredValue::Int(2)), (a, LoweredValue::Int(1))]));
        let shorter = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Int(1))]));
        let other_field = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Int(1)), (b, LoweredValue::Int(2))]));
        let duplicate = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Int(1)), (a, LoweredValue::Int(3))]));
        let duplicate_reverse = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Int(3)), (a, LoweredValue::Int(1))]));
        for left in [&map, &sorted, &unsorted] {
            for right in [&map, &sorted, &unsorted] {
                assert_eq!(super::compare_lowered_sort_keys(left, right), Ordering::Equal);
            }
            assert_eq!(super::compare_lowered_sort_keys(&shorter, left), Ordering::Less);
            assert_eq!(super::compare_lowered_sort_keys(&other_field, left), Ordering::Less);
        }
        assert_eq!(super::compare_lowered_sort_keys(&duplicate, &duplicate_reverse), Ordering::Less);
        let dynamic_name = "temporary-ordered-record-λ";
        let dynamic_map = LoweredValue::Record(Arc::new(BTreeMap::from([
            (Arc::from(dynamic_name), LoweredValue::Int(1)),
        ])));
        let dynamic_vec = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(Name::intern(dynamic_name), LoweredValue::Int(1))]));
        assert_eq!(super::compare_lowered_sort_keys(&dynamic_map, &dynamic_vec), Ordering::Equal);
        assert_eq!(super::compare_lowered_sort_keys(&dynamic_vec, &dynamic_map), Ordering::Equal);
        let nested_a = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, unsorted.clone())]));
        let nested_b = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, sorted.clone())]));
        assert_eq!(super::compare_lowered_sort_keys(&nested_a, &nested_b), Ordering::Equal);
        let span = Span::new(SourceId::new(0), 0, 1);
        let nan = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Float(FloatValue::new(f64::NAN)))]));
        assert!(super::validate_lowered_extrema_item(&nan, span).is_err());
        let mismatch = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(a, LoweredValue::Bool(true))]));
        assert!(super::validate_lowered_extrema_pair(&sorted, &mismatch, span).is_err());
        assert!(super::validate_lowered_extrema_pair(&map, &unsorted, span).is_ok());
        assert_eq!(super::compare_lowered_extrema(&nested_a, &nested_b), Ordering::Equal);
    }

    #[test]
    fn runtime_record_projection_keeps_the_last_duplicate_field() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let shape = RecordShape::new(vec![Arc::from("duplicate"), Arc::from("duplicate")]);
        let record = RecordMap::shaped(&shape, vec![Value::Int(1), Value::Int(2)]);
        let LoweredValue::RecordVec(fields) = lowered_record_from_runtime(&record).unwrap() else {
            panic!("compact record");
        };
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].1, LoweredValue::Int(2));
    }

    #[test]
    fn runtime_record_projection_retains_tree_lookup_for_wide_records() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let record = (0..64).map(|index| (Arc::from(format!("field_{index:02}")), Value::Int(index))).collect::<RecordMap>();
        let LoweredValue::Record(fields) = lowered_record_from_runtime(&record).unwrap() else {
            panic!("wide records must retain tree lookup");
        };
        assert_eq!(fields.len(), 64);
        for index in 0..64 {
            assert_eq!(fields.get(format!("field_{index:02}").as_str()), Some(&LoweredValue::Int(index)));
        }
    }

    #[test]
    fn runtime_record_projection_keeps_foreign_keys_string_owned() {
        let source_symbols = crate::symbol::SymbolOwner::new();
        let record = source_symbols.with_current(|| {
            let shape = RecordShape::new(vec![Arc::from("zeta"), Arc::from("alpha λ")]);
            RecordMap::shaped(&shape, vec![Value::Int(7), Value::Str(Arc::from("original"))])
        });
        drop(source_symbols);
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let span = Span::new(SourceId::new(0), 0, 1);
        let before = symbols.dynamic_stats();
        let lowered = lowered_record_from_runtime(&record).unwrap();
        assert_eq!(symbols.dynamic_stats(), before);
        assert_eq!(lowered.clone().into_value(), Value::Record(record.clone()));
        let LoweredValue::Record(fields) = &lowered else {
            panic!("foreign data keys must retain string ownership");
        };
        assert_eq!(fields.keys().map(|name| name.as_ref()).collect::<Vec<_>>(), ["alpha λ", "zeta"]);
        let original = lowered.clone();
        let updated = lowered_record_update_batch(lowered, vec![(vec![Name::intern("alpha λ")], LoweredValue::Str(Arc::from("changed")), span)], span).unwrap();
        assert_eq!(original.into_value(), Value::Record(record));
        let Value::Record(updated) = updated.into_value() else { panic!("updated record"); };
        assert_eq!(updated.get("alpha λ"), Some(&Value::Str(Arc::from("changed"))));
        assert_eq!(updated.get("zeta"), Some(&Value::Int(7)));
    }

    #[test]
    fn runtime_record_projection_compacts_program_owned_keys() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        Name::intern("program_projection_zeta");
        Name::intern("program_projection_alpha λ");
        let record = RecordMap::from([
            (Arc::from("program_projection_zeta"), Value::Int(7)),
            (Arc::from("program_projection_alpha λ"), Value::Int(9)),
        ]);
        let before = symbols.dynamic_stats();
        let lowered = lowered_record_from_runtime(&record).unwrap();
        assert_eq!(symbols.dynamic_stats(), before);
        let LoweredValue::RecordVec(fields) = &lowered else { panic!("program-owned compact record"); };
        assert_eq!(fields.iter().map(|(name, _)| name.as_str().to_string()).collect::<Vec<_>>(), ["program_projection_alpha λ", "program_projection_zeta"]);
        assert_eq!(lowered.into_value(), Value::Record(record));
    }

    #[test]
    fn record_update_detaches_shared_ancestors_and_retains_untouched_storage() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let span = Span::new(SourceId::new(0), 0, 1);
        let a = Name::intern("a");
        let b = Name::intern("b");
        let c = Name::intern("c");
        let untouched = Name::intern("untouched");
        let inner = crate::runtime::eval::record_fields_from_vec(vec![(b, LoweredValue::Int(1)), (c, LoweredValue::Int(2))]);
        let retained = crate::runtime::eval::record_fields_from_vec(vec![(b, LoweredValue::Int(5))]);
        let base = crate::runtime::eval::record_fields_from_vec(vec![
            (a, LoweredValue::RecordVec(inner.clone())),
            (untouched, LoweredValue::RecordVec(retained.clone())),
        ]);
        let updated = lowered_record_update_batch(
            LoweredValue::RecordVec(base.clone()),
            vec![
                (vec![a, b], LoweredValue::Int(3), span),
                (vec![a, c], LoweredValue::Int(4), span),
            ],
            span,
        )
        .unwrap();
        let LoweredValue::RecordVec(updated) = updated else {
            panic!("record representation");
        };
        assert!(!Arc::ptr_eq(&base, &updated));
        let LoweredValue::RecordVec(changed) = &updated[0].1 else {
            panic!("changed ancestor");
        };
        assert!(!Arc::ptr_eq(&inner, changed));
        assert!(matches!(changed[0].1, LoweredValue::Int(3)));
        assert!(matches!(changed[1].1, LoweredValue::Int(4)));
        assert!(matches!(inner[0].1, LoweredValue::Int(1)));
        let LoweredValue::RecordVec(shared) = &updated[1].1 else {
            panic!("untouched sibling");
        };
        assert!(Arc::ptr_eq(&retained, shared));
    }

    #[test]
    fn record_update_freezes_large_list_replacements() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let span = Span::new(SourceId::new(0), 0, 1);
        let items = Name::intern("items");
        let base = crate::runtime::eval::record_fields_from_vec(vec![(items, LoweredValue::List(Vec::new()))]);
        let large = vec![LoweredValue::Int(1); 16];
        let updated = lowered_record_update_batch(
            LoweredValue::RecordVec(base.clone()),
            vec![(vec![items], LoweredValue::List(large), span)],
            span,
        )
        .unwrap();
        let LoweredValue::RecordVec(fields) = updated else {
            panic!("record representation");
        };
        assert!(matches!(&fields[0].1, LoweredValue::DenseList(values) if values.len() == 16));
        let strings = vec![LoweredValue::Str("x".into()); 16];
        let updated = lowered_record_update_batch(
            LoweredValue::RecordVec(base.clone()),
            vec![(vec![items], LoweredValue::List(strings), span)],
            span,
        )
        .unwrap();
        let LoweredValue::RecordVec(fields) = updated else {
            panic!("record representation");
        };
        assert!(matches!(&fields[0].1, LoweredValue::SharedList(values) if values.len() == 16));
        let small = lowered_record_update_batch(
            LoweredValue::RecordVec(base),
            vec![(vec![items], LoweredValue::List(vec![LoweredValue::Int(1); 15]), span)],
            span,
        )
        .unwrap();
        let LoweredValue::RecordVec(fields) = small else {
            panic!("record representation");
        };
        assert!(matches!(&fields[0].1, LoweredValue::List(values) if values.len() == 15));
    }
}
