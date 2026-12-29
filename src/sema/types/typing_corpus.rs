//! The typing corpus: what `Type::matches_expected` answers, recorded for the
//! Lean definition of assignability (`formal/Xsh/Typing/Assignability.lean`)
//! to be checked against. Test builds only.
//!
//! A thread that calls [`start`] records every pair of types
//! `matches_expected` compares, with its verdict, until it calls [`finish`].
//! The test in `src/runtime/eval/lower.rs` checks every repository source this
//! way, adds the pairs of [`generated_types`], and compares the result with the
//! committed `formal/corpus/typing.json`.
//!
//! Each pair is one line `[actual, expected, verdict]`. A type is written as:
//! a primitive's name (`"Int"`); `["List", t]`, `["Map", k, v]`, `["Set", t]`,
//! `["Stream", t]`, `["Opt", t]`, `["Result", ok, err]`;
//! `["Rec", [[name, t], ...]]` with fields sorted by name; `["Union", [t, ...]]`;
//! `["Fn", kind]` for a dynamic callable handle; `["Callable", kind, params,
//! return, effects]` where each parameter is `[name, t, defaulted, rest]` and
//! effects are `null` (unknown or unrestricted), `"?"` (symbolic) or a sorted
//! list of effect names; `["Module", exact, [[name, export], ...]]` with exports
//! sorted by name, each `["Value", optional, t]`, `["Callable", optional,
//! kind, params, return, effects]` or `["Generic", optional, kind]`;
//! `["Scheme", id]`, `["Tag", name]`, `["ErrFamily", name]`,
//! `["ErrVariant", family, variant]`, `["ErrFacet", name]`;
//! `["NonEmpty", element]`, `"RelPath"`, `["Nominal", name, [[field, t], ...]]`
//! and `["Range", base, low, high]`. Kinds are `"pure"`, `"proc"` and
//! `"stream"`. Scheme callable ids are numbered from 0 within each pair, in
//! the order they appear, so equal ids stay equal.
//!
//! A pair is left out when the Lean type language cannot express one of its
//! types: a recovery or inference type, a builtin type parameter,
//! `SqliteDb` and the socket types. A pair whose
//! actual holds a statically imported module and whose expected holds a
//! module contract is left out too: the checker instantiates generalized
//! exports there, which needs a module origin the Lean type has not got
//! (SPEC 4.9).

use super::{CallableKind, CallableType, ModuleExportType, ModuleOrigin, Type};
use crate::sema::validated::Validation;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

thread_local! {
    static LOG: RefCell<Option<BTreeSet<String>>> = const { RefCell::new(None) };
}

/// Starts recording this thread's comparisons.
#[cfg(debug_assertions)]
pub(crate) fn start() {
    LOG.with(|log| *log.borrow_mut() = Some(BTreeSet::new()));
}

/// Stops recording on this thread and returns the corpus lines recorded.
#[cfg(debug_assertions)]
pub(crate) fn finish() -> BTreeSet<String> {
    LOG.with(|log| log.borrow_mut().take()).unwrap_or_default()
}

pub(super) fn record(actual: &Type, expected: &Type, verdict: bool) {
    let recording = LOG.with(|log| log.borrow().is_some());
    if !recording {
        return;
    }
    if let Some(line) = line(actual, expected, verdict) {
        LOG.with(|log| {
            if let Some(log) = log.borrow_mut().as_mut() {
                log.insert(line);
            }
        });
    }
}

/// The corpus line for one comparison, or `None` when the Lean type language
/// cannot express it.
pub(crate) fn line(actual: &Type, expected: &Type, verdict: bool) -> Option<String> {
    if holds_origin(actual, ModuleOrigin::is_static) && holds_origin(expected, ModuleOrigin::is_contract) {
        return None;
    }
    let mut encoder = Encoder::default();
    let mut out = String::from("[");
    encoder.ty(actual, &mut out)?;
    out.push(',');
    encoder.ty(expected, &mut out)?;
    out.push(',');
    out.push_str(if verdict { "true" } else { "false" });
    out.push(']');
    Some(out)
}

/// Ordinary SPEC 4.6 witnesses: [actual, payload, constructed optional, verdict].
#[cfg(debug_assertions)]
pub(crate) fn optional_witnesses() -> String {
    use crate::sema::wrapper_operation::WrapperProjection;

    let optional_str = Type::Optional(Box::new(Type::Str));
    let cases = [
        (Type::Null, Type::Str),
        (Type::Str, Type::Str),
        (Type::Int, Type::Str),
        (optional_str.clone(), optional_str),
    ];
    let mut rows = Vec::new();
    for (actual, payload) in cases {
        let expected = WrapperProjection::Optional(payload.clone()).guarded_result();
        let mut encoder = Encoder::default();
        let mut row = String::from("[");
        for ty in [&actual, &payload, &expected] {
            encoder.ty(ty, &mut row).expect("ordinary optional witness type");
            row.push(',');
        }
        write!(row, "{}]", actual.matches_expected(&expected)).unwrap();
        rows.push(row);
    }
    format!("[{}]", rows.join(","))
}

impl ModuleOrigin {
    fn is_static(&self) -> bool {
        !self.static_keys().is_empty()
    }

    fn is_contract(&self) -> bool {
        matches!(self, Self::Contract(_))
    }
}

/// Whether a module whose origin satisfies `test` sits anywhere in `ty`.
fn holds_origin(ty: &Type, test: fn(&ModuleOrigin) -> bool) -> bool {
    let callable = |sig: &CallableType| {
        sig.params.iter().any(|param| holds_origin(&param.ty, test)) || holds_origin(&sig.return_ty, test)
    };
    match ty {
        Type::List(inner) | Type::Stream(inner) | Type::Set(inner) | Type::Optional(inner) => holds_origin(inner, test),
        Type::Map(key, value) | Type::Result(key, value) => holds_origin(key, test) || holds_origin(value, test),
        Type::Record(fields) => fields.values().any(|field| holds_origin(field, test)),
        Type::Union(members) => members.iter().any(|member| holds_origin(member, test)),
        Type::Callable(typed) => callable(&typed.sig),
        Type::Validated(validated) => holds_origin(validated.base(), test),
        Type::Module(module) => {
            test(&module.origin)
                || module.exports.values().any(|export| match export {
                    ModuleExportType::Value { ty, .. } => holds_origin(ty, test),
                    ModuleExportType::Callable { sig, .. } => callable(sig),
                    ModuleExportType::GenericCallable { .. } => false,
                })
        }
        _ => false,
    }
}

#[derive(Default)]
struct Encoder {
    schemes: BTreeMap<super::SchemeCallableId, usize>,
}

fn string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ch if (ch as u32) < 0x20 || ch == '\u{2028}' || ch == '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

fn kind(kind: CallableKind) -> &'static str {
    match kind {
        CallableKind::Pure => "\"pure\"",
        CallableKind::Proc => "\"proc\"",
        CallableKind::Stream => "\"stream\"",
    }
}

fn boolean(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

impl Encoder {
    fn tagged(&mut self, tag: &str, items: &[&Type], out: &mut String) -> Option<()> {
        out.push('[');
        string(tag, out);
        for item in items {
            out.push(',');
            self.ty(item, out)?;
        }
        out.push(']');
        Some(())
    }

    fn fields<'a>(&mut self, fields: impl Iterator<Item = (String, &'a Type)>, out: &mut String) -> Option<()> {
        let mut fields: Vec<_> = fields.collect();
        fields.sort_by(|left, right| left.0.cmp(&right.0));
        out.push('[');
        for (index, (name, ty)) in fields.into_iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('[');
            string(&name, out);
            out.push(',');
            self.ty(ty, out)?;
            out.push(']');
        }
        out.push(']');
        Some(())
    }

    fn ty(&mut self, ty: &Type, out: &mut String) -> Option<()> {
        let primitive = match ty {
            Type::BuiltinParameter(_) | Type::Inference(_) | Type::Unknown | Type::Invalid | Type::SqliteDb | Type::FsTree
            | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection => {
                return None;
            }
            Type::Any => "Any",
            Type::Null => "Null",
            Type::Bool => "Bool",
            Type::Int => "Int",
            Type::UInt => "UInt",
            Type::Float => "Float",
            Type::Duration => "Duration",
            Type::Str => "Str",
            Type::Bytes => "Bytes",
            Type::Digest => "Digest",
            Type::Regex => "Regex",
            Type::Path => "Path",
            Type::ErasedRecord => "ErasedRecord",
            Type::DynamicModule => "DynamicModule",
            Type::Status => "Status",
            Type::EnvPathList => "EnvPathList",
            Type::Error => "Error",
            Type::ProcessError => "ProcessError",
            Type::Command => "Command",
            Type::ProcessHandle => "ProcessHandle",
            Type::NetJob => "NetJob",
            Type::FsRoot => "FsRoot",
            Type::FsFile => "FsFile",
            Type::SharedMap => "SharedMap",
            Type::FsLock => "FsLock",
            Type::SshSession => "SshSession",
            Type::Unit => "Unit",
            Type::List(inner) => return self.tagged("List", &[inner], out),
            Type::Map(key, value) => return self.tagged("Map", &[key, value], out),
            Type::Stream(inner) => return self.tagged("Stream", &[inner], out),
            Type::Set(inner) => return self.tagged("Set", &[inner], out),
            Type::Optional(inner) => return self.tagged("Opt", &[inner], out),
            Type::Result(ok, err) => return self.tagged("Result", &[ok, err], out),
            Type::Record(fields) => {
                out.push_str("[\"Rec\",");
                self.fields(fields.iter().map(|(name, ty)| (name.to_string(), ty)), out)?;
                out.push(']');
                return Some(());
            }
            Type::Union(members) => {
                if members.len() < 2 {
                    return None;
                }
                out.push_str("[\"Union\",[");
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    self.ty(member, out)?;
                }
                out.push_str("]]");
                return Some(());
            }
            Type::Function(callable) => {
                let _ = write!(out, "[\"Fn\",{}]", kind(*callable));
                return Some(());
            }
            Type::Callable(typed) => {
                out.push_str("[\"Callable\",");
                return self.signature(typed.kind, &typed.sig, out);
            }
            Type::SchemeCallable(id) => {
                let next = self.schemes.len();
                let number = *self.schemes.entry(*id).or_insert(next);
                let _ = write!(out, "[\"Scheme\",\"s{number}\"]");
                return Some(());
            }
            Type::Tag(name) => {
                out.push_str("[\"Tag\",");
                string(&name.to_string(), out);
                out.push(']');
                return Some(());
            }
            Type::ErrorFamily(name) => {
                out.push_str("[\"ErrFamily\",");
                string(&name.to_string(), out);
                out.push(']');
                return Some(());
            }
            Type::ErrorVariant { family, variant } => {
                out.push_str("[\"ErrVariant\",");
                string(&family.to_string(), out);
                out.push(',');
                string(&variant.to_string(), out);
                out.push(']');
                return Some(());
            }
            Type::ErrorFacet(name) => {
                out.push_str("[\"ErrFacet\",");
                string(&name.to_string(), out);
                out.push(']');
                return Some(());
            }
            Type::Validated(validated) => {
                return match (validated.validation(), validated.base()) {
                    (Validation::NonEmpty, Type::List(element)) => self.tagged("NonEmpty", &[element], out),
                    (Validation::RelPath, Type::Path) => {
                        out.push_str("\"RelPath\"");
                        Some(())
                    }
                    (Validation::Nominal(name), Type::Record(fields)) => {
                        out.push_str("[\"Nominal\",");
                        string(&name.to_string(), out);
                        out.push(',');
                        self.fields(fields.iter().map(|(name, ty)| (name.to_string(), ty)), out)?;
                        out.push(']');
                        Some(())
                    }
                    (Validation::Range(range), base @ (Type::Int | Type::UInt)) => {
                        let base = if *base == Type::Int { "Int" } else { "UInt" };
                        let _ = write!(out, "[\"Range\",\"{base}\",{},{}]", range.low(), range.high());
                        Some(())
                    }
                    _ => None,
                };
            }
            Type::Module(module) => {
                let _ = write!(out, "[\"Module\",{},[", boolean(module.exact));
                let mut exports: Vec<_> = module.exports.iter().map(|(name, export)| (name.to_string(), export)).collect();
                exports.sort_by(|left, right| left.0.cmp(&right.0));
                for (index, (name, export)) in exports.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push('[');
                    string(&name, out);
                    out.push(',');
                    match export {
                        ModuleExportType::Value { ty, optional } => {
                            let _ = write!(out, "[\"Value\",{},", boolean(*optional));
                            self.ty(ty, out)?;
                            out.push(']');
                        }
                        ModuleExportType::Callable { kind: callable, sig, optional } => {
                            let _ = write!(out, "[\"Callable\",{},", boolean(*optional));
                            self.signature(*callable, sig, out)?;
                        }
                        ModuleExportType::GenericCallable { kind: callable, optional } => {
                            let _ = write!(out, "[\"Generic\",{},{}]", boolean(*optional), kind(*callable));
                        }
                    }
                    out.push(']');
                }
                out.push_str("]]");
                return Some(());
            }
        };
        string(primitive, out);
        Some(())
    }

    /// Writes `kind, params, return, effects]` (the caller wrote the
    /// opening bracket and tag).
    fn signature(&mut self, callable: CallableKind, sig: &CallableType, out: &mut String) -> Option<()> {
        let effects = sig.effects.concrete();
        let _ = write!(out, "{},[", kind(callable));
        for (index, param) in sig.params.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('[');
            string(&param.name.to_string(), out);
            out.push(',');
            self.ty(&param.ty, out)?;
            let _ = write!(out, ",{},{}]", boolean(param.defaulted), boolean(param.rest));
        }
        out.push_str("],");
        self.ty(&sig.return_ty, out)?;
        out.push(',');
        match effects {
            Err(_) => out.push_str("\"?\""),
            Ok(None) => out.push_str("null"),
            Ok(Some(effects)) => {
                let mut names: Vec<_> = effects.iter().map(|effect| effect.as_str()).collect();
                names.sort_unstable();
                names.dedup();
                out.push('[');
                for (index, name) in names.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    string(name, out);
                }
                out.push(']');
            }
        }
        out.push(']');
        Some(())
    }
}

/// Small types whose every pair the corpus holds: each primitive the checker
/// compares, containers, records, unions, validated types, callables with
/// effects and modules, chosen so that every rule of the relation decides some
/// pair both ways.
#[cfg(debug_assertions)]
pub(crate) fn generated_types() -> Vec<Type> {
    use super::{CallableParamType, CallableEffects, ModuleType, TypedCallable};
    use crate::sema::validated::{IntRange, ValidatedType};
    use crate::symbol::Name;
    use crate::syntax::node::Effect;

    let validated = |validation, base| Type::Validated(Box::new(ValidatedType::new(validation, base).expect("a valid base")));
    let range = |low, high| Validation::Range(IntRange::new(low, high).expect("a nonempty range"));
    let record = |fields: &[(&str, Type)]| {
        Type::Record(fields.iter().map(|(name, ty)| (Name::intern(name), ty.clone())).collect::<BTreeMap<_, _>>().into())
    };
    let list = |ty: &Type| Type::List(Box::new(ty.clone()));
    let optional = |ty: &Type| Type::Optional(Box::new(ty.clone()));
    let result = |ok: &Type, err: &Type| Type::Result(Box::new(ok.clone()), Box::new(err.clone()));
    let param = |name: &str, ty: Type, defaulted: bool| CallableParamType { name: Name::intern(name), ty, defaulted, rest: false };
    let signature = |params: Vec<CallableParamType>, return_ty: Type, effects: CallableEffects| CallableType {
        params,
        return_ty: Box::new(return_ty),
        effects,
    };
    let callable = |kind, sig| Type::Callable(TypedCallable { kind, sig }.into());
    let module = |exact: bool, exports: Vec<(&str, ModuleExportType)>| {
        let exports: BTreeMap<_, _> = exports.into_iter().map(|(name, export)| (Name::intern(name), export)).collect();
        Type::Module(if exact { ModuleType::exact(exports) } else { ModuleType::open(exports) }.into())
    };
    let fail = Name::intern("Fail");

    let rel_path = validated(Validation::RelPath, Type::Path);
    let non_empty_int = validated(Validation::NonEmpty, list(&Type::Int));
    let small = validated(range(0, 10), Type::Int);
    let point = validated(Validation::Nominal(Name::intern("Point")), record(&[("x", Type::Int)]));
    let scalars = [
        Type::Any,
        Type::Null,
        Type::Int,
        Type::UInt,
        Type::Str,
        Type::Path,
        rel_path.clone(),
        small.clone(),
        non_empty_int.clone(),
    ];

    let mut types = vec![
        Type::Bool,
        Type::Float,
        Type::Duration,
        Type::Bytes,
        Type::Digest,
        Type::Regex,
        Type::Unit,
        Type::Status,
        Type::EnvPathList,
        Type::ErasedRecord,
        Type::DynamicModule,
        Type::Command,
        Type::ProcessHandle,
        Type::NetJob,
        Type::FsRoot,
        Type::FsFile,
        Type::SharedMap,
        Type::FsLock,
        Type::SshSession,
        Type::Error,
        Type::ProcessError,
        Type::ErrorFamily(fail),
        Type::ErrorFamily(Name::PROCESS_ERROR),
        Type::ErrorVariant { family: fail, variant: Name::intern("Oops") },
        Type::ErrorVariant { family: Name::PROCESS_ERROR, variant: Name::intern("Exit") },
        Type::ErrorFacet(Name::intern("Timeout")),
        Type::Tag(Name::intern("Color")),
        Type::Tag(Name::intern("Shape")),
        Type::Function(CallableKind::Pure),
        Type::Function(CallableKind::Proc),
        Type::Function(CallableKind::Stream),
        validated(Validation::NonEmpty, list(&Type::UInt)),
        validated(Validation::NonEmpty, list(&rel_path)),
        validated(range(0, 10), Type::UInt),
        validated(range(0, 5), Type::Int),
        point.clone(),
        validated(Validation::Nominal(Name::intern("Size")), record(&[("x", Type::Int)])),
        validated(Validation::Nominal(Name::intern("Point")), record(&[("x", rel_path.clone())])),
    ];
    for scalar in &scalars {
        types.push(scalar.clone());
        types.push(list(scalar));
        types.push(Type::Set(Box::new(scalar.clone())));
        types.push(Type::Stream(Box::new(scalar.clone())));
        types.push(Type::Map(Box::new(Type::Str), Box::new(scalar.clone())));
        types.push(Type::Map(Box::new(scalar.clone()), Box::new(Type::Int)));
        types.push(result(scalar, &Type::Error));
        types.push(record(&[("x", scalar.clone())]));
        if !matches!(scalar, Type::Null | Type::Any) {
            types.push(optional(scalar));
            types.push(list(&optional(scalar)));
        }
    }
    let unions = [
        vec![Type::Int, Type::Str],
        vec![Type::Str, Type::Int],
        vec![Type::UInt, Type::Str],
        vec![Type::Str, Type::Path],
        vec![Type::Str, rel_path.clone()],
        vec![Type::Int, Type::Str, Type::Path],
        vec![small.clone(), Type::Str],
    ];
    for members in unions {
        let union = Type::Union(members);
        types.push(optional(&union));
        types.push(list(&union));
        types.push(union);
    }
    types.extend([
        record(&[]),
        record(&[("x", Type::Int), ("y", Type::Str)]),
        record(&[("x", Type::UInt), ("y", Type::Str)]),
        list(&record(&[("x", Type::Int), ("y", Type::Str)])),
        list(&point),
        result(&Type::Int, &Type::ErrorFamily(fail)),
        result(&Type::Int, &Type::ErrorVariant { family: fail, variant: Name::intern("Oops") }),
        result(&Type::Int, &Type::ProcessError),
        result(&Type::UInt, &Type::Error),
        optional(&list(&Type::Int)),
        optional(&non_empty_int),
    ]);

    let finite = |effects: &[Effect]| CallableEffects::finite(effects.iter().cloned());
    let int_to_int = |effects| signature(vec![param("x", Type::Int, false)], Type::Int, effects);
    let callables = vec![
        callable(CallableKind::Proc, int_to_int(finite(&[]))),
        callable(CallableKind::Proc, int_to_int(finite(&[Effect::Fs]))),
        callable(CallableKind::Proc, int_to_int(finite(&[Effect::Io]))),
        callable(CallableKind::Proc, int_to_int(finite(&[Effect::Fs, Effect::Net]))),
        callable(CallableKind::Proc, int_to_int(CallableEffects::unknown())),
        callable(CallableKind::Proc, signature(vec![param("x", Type::Int, true)], Type::Int, finite(&[]))),
        callable(CallableKind::Proc, signature(vec![param("y", Type::Int, false)], Type::Int, finite(&[]))),
        callable(CallableKind::Proc, signature(vec![param("x", Type::UInt, false)], Type::Int, finite(&[]))),
        callable(CallableKind::Proc, signature(vec![param("x", Type::Int, false)], Type::UInt, finite(&[]))),
        callable(CallableKind::Proc, signature(vec![param("x", Type::Int, false)], rel_path.clone(), finite(&[]))),
        callable(CallableKind::Proc, signature(vec![param("x", Type::Int, false)], Type::Path, finite(&[]))),
        callable(CallableKind::Proc, signature(vec![], result(&Type::Int, &Type::ErrorFamily(fail)), finite(&[Effect::Error]))),
        callable(CallableKind::Proc, signature(vec![], result(&Type::Int, &Type::Error), finite(&[Effect::Error]))),
        callable(CallableKind::Proc, signature(vec![], result(&non_empty_int, &Type::Error), finite(&[Effect::Error]))),
        callable(CallableKind::Proc, signature(vec![], result(&list(&Type::Int), &Type::Error), finite(&[Effect::Error]))),
        callable(CallableKind::Pure, int_to_int(finite(&[]))),
        callable(CallableKind::Pure, signature(vec![param("x", Type::Int, false)], Type::UInt, finite(&[]))),
        callable(CallableKind::Stream, signature(vec![], Type::Int, finite(&[]))),
    ];
    types.extend(callables.iter().cloned());

    let value = |ty: Type, optional: bool| ModuleExportType::Value { ty, optional };
    let export = |kind, sig, optional| ModuleExportType::Callable { kind, sig, optional };
    types.extend([
        module(false, vec![]),
        module(true, vec![]),
        module(false, vec![("a", value(Type::Int, false))]),
        module(true, vec![("a", value(Type::Int, false))]),
        module(false, vec![("a", value(Type::UInt, false))]),
        module(false, vec![("a", value(Type::Int, true))]),
        module(true, vec![("a", value(Type::Int, false)), ("b", value(Type::Str, false))]),
        module(false, vec![("b", value(Type::Str, false))]),
        module(false, vec![("f", export(CallableKind::Proc, int_to_int(finite(&[Effect::Fs])), false))]),
        module(false, vec![("f", export(CallableKind::Proc, int_to_int(finite(&[])), false))]),
        module(false, vec![("f", export(CallableKind::Proc, int_to_int(CallableEffects::unknown()), false))]),
        module(false, vec![("f", export(CallableKind::Pure, int_to_int(finite(&[])), false))]),
        module(false, vec![("f", export(CallableKind::Proc, signature(vec![param("x", Type::UInt, false)], Type::UInt, finite(&[Effect::Fs])), false))]),
        module(false, vec![("f", export(CallableKind::Proc, signature(vec![param("x", Type::Any, false)], Type::Int, finite(&[Effect::Fs])), false))]),
        module(false, vec![("f", value(callables[1].clone(), false))]),
        module(false, vec![("f", value(callables[15].clone(), false))]),
        module(false, vec![("f", ModuleExportType::GenericCallable { kind: CallableKind::Proc, optional: false })]),
        module(false, vec![("f", ModuleExportType::GenericCallable { kind: CallableKind::Pure, optional: false })]),
    ]);
    types
}

/// Each row holds the written members, the actual type, admissibility and
/// the first member accepting that actual type (or null).
#[cfg(debug_assertions)]
pub(crate) fn union_rows() -> String {
    use crate::sema::validated::ValidatedType;
    use crate::symbol::Name;
    let record = |names: &[&str]| Type::Record(names.iter()
        .map(|name| (Name::intern(name), Type::Int)).collect::<BTreeMap<_, _>>().into());
    let nominal = |name: &str| Type::Validated(Box::new(ValidatedType::new(
        Validation::Nominal(Name::intern(name)), record(&["x"]),
    ).expect("a record base")));
    let signature = Type::Callable(super::TypedCallable {
        kind: CallableKind::Pure,
        sig: CallableType {
            params: vec![],
            return_ty: Box::new(Type::Int),
            effects: super::CallableEffects::finite([]),
        },
    }.into());
    let scheme = Type::SchemeCallable(crate::sema::scheme_callable::SchemeCallableOwner::fresh().id(0));
    let rows = [
        (vec![Type::Int], Type::Int),
        (vec![Type::Int, Type::Str], Type::Str),
        (vec![Type::Str, Type::Int], Type::Bool),
        (vec![Type::Int, Type::Int], Type::Int),
        (vec![Type::UInt, Type::Int], Type::UInt),
        (vec![Type::Path, Type::Any], Type::Path),
        (vec![Type::Null, Type::Int], Type::Null),
        (vec![Type::Optional(Box::new(Type::Int)), Type::Bool], Type::Bool),
        (vec![Type::Union(vec![Type::Int, Type::Str]), Type::Path], Type::Int),
        (vec![Type::Stream(Box::new(Type::Int)), Type::Str], Type::Str),
        (vec![Type::Function(CallableKind::Pure), Type::Str], Type::Str),
        (vec![signature, Type::Int], Type::Int),
        (vec![scheme, Type::Int], Type::Int),
        (vec![nominal("Point"), nominal("Size")], Type::Int),
        (vec![record(&["x"]), record(&["y"])], record(&["x", "y"])),
        (vec![record(&["y"]), record(&["x"])], record(&["x", "y"])),
    ];
    let mut lines = Vec::new();
    for (members, actual) in rows {
        let mut encoder = Encoder::default();
        let mut line = String::from("[[");
        for (index, member) in members.iter().enumerate() {
            if index > 0 { line.push(','); }
            encoder.ty(member, &mut line).expect("corpus member");
        }
        line.push_str("],");
        encoder.ty(&actual, &mut line).expect("corpus actual");
        write!(line, ",{},", super::union_member_error(&members).is_none()).unwrap();
        if let Some(selected) = super::first_accepting_union_member(&members, |ty| actual.matches_expected(ty)) {
            encoder.ty(selected, &mut line).expect("corpus member");
        } else {
            line.push_str("null");
        }
        line.push(']');
        lines.push(line);
    }
    format!("[{}]", lines.join(","))
}
