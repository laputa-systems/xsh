#![allow(clippy::single_call_fn)]

use crate::runtime::value::{RuntimeError, Value};
use super::user::{AccountField, account_id, account_write_error};
use crate::source::Span;
use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn current(span: Span) -> Result<Value, RuntimeError> {
    by_gid(rustix::process::getgid().as_raw(), span)
}

pub(crate) fn lookup(name: &str, span: Span) -> Result<Value, RuntimeError> {
    let name = CString::new(name).map_err(|_| {
        RuntimeError::new("group-name", "group name cannot contain NUL").with_span(span)
    })?;
    let mut group: libc::group = unsafe { std::mem::zeroed() };
    let mut result = std::ptr::null_mut();
    let mut buffer = vec![0u8; group_buffer_size()];
    let rc = unsafe {
        libc::getgrnam_r(
            name.as_ptr(),
            &mut group,
            buffer.as_mut_ptr().cast::<libc::c_char>(),
            buffer.len(),
            &mut result,
        )
    };
    group_result(rc, result, group, span)
}

pub(crate) fn by_gid(gid: u32, span: Span) -> Result<Value, RuntimeError> {
    let mut group: libc::group = unsafe { std::mem::zeroed() };
    let mut result = std::ptr::null_mut();
    let mut buffer = vec![0u8; group_buffer_size()];
    let rc = unsafe {
        libc::getgrgid_r(
            gid as libc::gid_t,
            &mut group,
            buffer.as_mut_ptr().cast::<libc::c_char>(),
            buffer.len(),
            &mut result,
        )
    };
    group_result(rc, result, group, span)
}

pub(crate) fn add(name: &str, gid: Option<i64>, span: Span) -> Result<Value, RuntimeError> {
    validate_name(name, "group-name", span)?;
    let name_field = AccountField::new(name, "group-add", span)?;
    let path = group_file();
    let mut text = read_optional(&path, span, "group-add")?;
    let groups = parse_group(&text, span, "group-add")?;
    if groups.iter().any(|entry| entry.name == name) {
        return Err(RuntimeError::new("group-add", "group already exists").with_span(span));
    }
    let gid = gid.unwrap_or_else(|| next_id(groups.iter().map(|entry| entry.gid)));
    account_id(gid, "group-add", span)?;
    if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); }
    text.push_str(&format!("{}:x:{}:\n", name_field.0, gid));
    super::fs::write_atomic(path, text.as_bytes(), super::fs::Durability::Full, span).map_err(|error| account_write_error(error, "group-add"))?;
    Ok(Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("name"), Value::Str(name.into())),
        (Arc::from("gid"), Value::Int(gid)),
        (Arc::from("members"), Value::List(Vec::new())),
    ])))
}

pub(crate) fn remove(name: &str, span: Span) -> Result<Value, RuntimeError> {
    validate_name(name, "group-name", span)?;
    let path = group_file();
    let text = read_optional(&path, span, "group-remove")?;
    let groups = parse_group(&text, span, "group-remove")?;
    if !groups.iter().any(|entry| entry.name == name) {
        return Err(RuntimeError::new("group-remove", "group was not found").with_span(span));
    }
    let filtered = text.split_inclusive('\n').filter(|line| line.split(':').next() != Some(name)).collect::<String>();
    super::fs::write_atomic(path, filtered.as_bytes(), super::fs::Durability::Full, span).map_err(|error| account_write_error(error, "group-remove"))?;
    Ok(Value::Unit)
}

pub(crate) fn gid_from_i64(gid: i64, span: Span) -> Result<u32, RuntimeError> {
    if !(0..=u32::MAX as i64).contains(&gid) {
        return Err(RuntimeError::new("gid-range", "gid is out of range").with_span(span));
    }
    Ok(gid as u32)
}

fn group_result(
    rc: libc::c_int,
    result: *mut libc::group,
    group: libc::group,
    span: Span,
) -> Result<Value, RuntimeError> {
    if rc != 0 {
        return Err(RuntimeError::new(
            "group-lookup",
            std::io::Error::from_raw_os_error(rc).to_string(),
        )
        .with_span(span));
    }
    if result.is_null() {
        return Err(RuntimeError::new("group-not-found", "group was not found").with_span(span));
    }
    Ok(group_record(&group))
}

fn group_record(group: &libc::group) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (
            Arc::from("name"),
            Value::Str(cstr_to_string(group.gr_name).into()),
        ),
        (Arc::from("gid"), Value::Int(group.gr_gid as i64)),
        (
            Arc::from("members"),
            Value::List(group_members(group.gr_mem)),
        ),
    ]))
}

/// macOS Libinfo packs the `gr_mem` array after the group's strings without
/// aligning it, in getgrent's entry and in getgr*_r caller buffers alike.
fn group_members(mut members: *mut *mut libc::c_char) -> Vec<Value> {
    let mut values = Vec::new();
    if members.is_null() {
        return values;
    }
    loop {
        // SAFETY: `members` points into a NULL-terminated gr_mem array that libc keeps valid until the next lookup; the slot may be unaligned.
        let member = unsafe { members.read_unaligned() };
        if member.is_null() {
            break;
        }
        values.push(Value::Str(cstr_to_string(member).into()));
        // SAFETY: the slot just read was not the terminator, so the next slot is within the same array.
        members = unsafe { members.add(1) };
    }
    values
}

fn group_buffer_size() -> usize {
    let size = unsafe { libc::sysconf(libc::_SC_GETGR_R_SIZE_MAX) };
    if size > 0 { size as usize } else { 16_384 }
}

fn cstr_to_string(ptr: *const libc::c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }
}

struct GroupEntry<'a> {
    name: &'a str,
    gid: i64,
}

fn parse_group<'a>(text: &'a str, span: Span, kind: &str) -> Result<Vec<GroupEntry<'a>>, RuntimeError> {
    text.split_terminator('\n').map(|line| {
        let fields = line.split(':').collect::<Vec<_>>();
        if fields.len() != 4 || fields.iter().any(|field| AccountField::new(field, kind, span).is_err()) {
            return Err(RuntimeError::new(kind, "invalid group record").with_span(span));
        }
        let gid = fields[2].parse::<u32>().map_err(|_| RuntimeError::new(kind, "invalid group gid").with_span(span))?;
        account_id(i64::from(gid), kind, span)?;
        Ok(GroupEntry { name: fields[0], gid: i64::from(gid) })
    }).collect()
}

fn validate_name(name: &str, kind: &str, span: Span) -> Result<(), RuntimeError> {
    if name.is_empty()
        || name.contains(':')
        || name.contains('\n')
        || name.contains('\r')
        || name.contains('\0')
        || name.starts_with('-')
    {
        return Err(RuntimeError::new(kind, "invalid name").with_span(span));
    }
    Ok(())
}

fn next_id(ids: impl Iterator<Item = i64>) -> i64 {
    ids.max().unwrap_or(999).saturating_add(1).max(1000)
}

fn group_file() -> PathBuf {
    #[cfg(feature = "native-tests")]
    if let Some(path) = std::env::var_os("XSH_GROUP_FILE") {
        return PathBuf::from(path);
    }
    PathBuf::from("/etc/group")
}

fn read_optional(path: &Path, span: Span, kind: &str) -> Result<String, RuntimeError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(RuntimeError::host(kind, &error).with_span(span)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_span() -> Span {
        Span::new(crate::source::SourceId::new(0), 0, 0)
    }

    fn database_groups() -> Vec<(String, libc::gid_t)> {
        let mut groups = Vec::new();
        // SAFETY: rewinds the process group enumeration; no other test enumerates groups.
        unsafe { libc::setgrent() };
        loop {
            // SAFETY: the returned entry is copied out before the next getgrent or endgrent call.
            let entry = unsafe { libc::getgrent() };
            if entry.is_null() { break; }
            // SAFETY: non-null getgrent results point to a valid entry until the next call.
            let entry = unsafe { &*entry };
            group_members(entry.gr_mem);
            groups.push((cstr_to_string(entry.gr_name), entry.gr_gid));
        }
        // SAFETY: closes the enumeration opened above.
        unsafe { libc::endgrent() };
        groups
    }

    fn name_and_gid(record: &Value) -> (String, i64) {
        let Value::Record(fields) = record else { panic!("group lookup returned {record:?}") };
        let Some(Value::List(members)) = fields.get("members") else { panic!("group record has no member list: {record:?}") };
        assert!(members.iter().all(|member| matches!(member, Value::Str(_))), "{record:?}");
        match (fields.get("name"), fields.get("gid")) {
            (Some(Value::Str(name)), Some(Value::Int(gid))) => (name.to_string(), *gid),
            _ => panic!("group record has no name or gid: {record:?}"),
        }
    }

    #[test]
    fn every_database_group_reads_back_by_name_and_gid() {
        let groups = database_groups();
        assert!(!groups.is_empty(), "the group database lists no groups");
        for (name, gid) in &groups {
            let by_name = name_and_gid(&lookup(name, test_span()).unwrap());
            assert_eq!(by_name, (name.clone(), i64::from(*gid)));
            let (_, by_gid) = name_and_gid(&by_gid(*gid, test_span()).unwrap());
            assert_eq!(by_gid, i64::from(*gid), "group {name}");
        }
    }
}
