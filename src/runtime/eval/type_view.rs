use super::{LoweredValue, MapKey, ResultValue, RuntimeError, Type, Value, format_duration};
use crate::map_key::MapKeyRef;
use crate::runtime::value::FsEntryValue;
use crate::sema::types::ModuleExportType;
use crate::source::Span;
use crate::sema::constants::SchemaComponent;
use crate::sema::validated::{Validation, is_rel_path};
use crate::symbol::Name;
use smallvec::SmallVec;
use std::collections::{BTreeMap, BTreeSet};

/// Contract path buffer stays inline for shallow nesting so borrowed
/// checks never reach the heap; deeper paths spill transparently.
pub(super) type ContractPath = SmallVec<[SchemaComponent; 8]>;

/// Type checks borrow stored children and expose computed fields without
/// materializing a record, cloning a value, or pulling a stream.
#[derive(Clone, Copy)]
pub(super) enum ValueView<'a> {
    Runtime(&'a Value),
    Lowered(&'a LoweredValue),
    Key(MapKeyRef<'a>),
    Int(i64),
    Str,
    Bytes,
    Path(&'a [u8]),
    Map(&'a BTreeMap<MapKey, LoweredValue>),
    EmptyMap,
}

impl<'a> ValueView<'a> {
    fn push_wire_display(output: &mut String, mapping: &crate::sema::wire_enums::WireEnumMapping, variant: &str, span: Span) -> Result<(), RuntimeError> {
        match mapping.variants.get(&Name::intern(variant)) {
            Some(text) => output.push_str(text),
            None => return Err(RuntimeError::new("display-conversion", "enum variant has no wire string").with_span(span)),
        }
        Ok(())
    }

    pub(super) fn push_display(self, output: &mut String, span: Span) -> Result<(), RuntimeError> {
        match self {
            Self::Runtime(Value::Str(v))
            | Self::Lowered(LoweredValue::Str(v)) => output.push_str(v),
            Self::Lowered(LoweredValue::StrView(value)) => output.push_str(value.as_str()),
            Self::Runtime(Value::Int(v))
            | Self::Lowered(LoweredValue::Int(v)) => output.push_str(&v.to_string()),
            Self::Runtime(Value::Float(v))
            | Self::Lowered(LoweredValue::Float(v)) => output.push_str(&v.format()),
            Self::Runtime(Value::Duration(v))
            | Self::Lowered(LoweredValue::Duration(v)) => {
                output.push_str(&format_duration(v.millis))
            }
            Self::Runtime(Value::Bool(v))
            | Self::Lowered(LoweredValue::Bool(v)) => {
                output.push_str(if *v { "true" } else { "false" })
            }
            Self::Runtime(Value::Path(v))
            | Self::Lowered(LoweredValue::Path(v)) => output.push_str(&v.display()),
            Self::Lowered(LoweredValue::Status(v)) => {
                output.push_str(&format!("{:?}", v.kind).to_lowercase())
            }
            Self::Lowered(LoweredValue::Tag(tag)) if tag.fields.is_empty() && tag.wire.is_some() => {
                Self::push_wire_display(output, tag.wire.as_ref().expect("guarded wire mapping"), &tag.name, span)?;
            }
            Self::Runtime(Value::Tag { name, fields, wire: Some(mapping), .. }) if fields.is_empty() => {
                Self::push_wire_display(output, mapping, name, span)?;
            }
            Self::Lowered(LoweredValue::Error(v)) if matches!(v.as_ref(), Value::Error(_)) =>
                output.push_str(v.error_message().expect("Error values have a message")),
            Self::Lowered(LoweredValue::Error(_)) => output.push_str("error"),
            Self::Lowered(LoweredValue::ResultOk(v)) => {
                Self::Lowered(v).push_display(output, span)?;
            }
            Self::Lowered(LoweredValue::ResultErr(v)) => {
                output.push_str(v.error_message().unwrap_or("error"));
            }
            value => return Err(RuntimeError::new(
                "display-conversion",
                format!("cannot display {}", value.type_name()),
            ).with_span(span)),
        }
        Ok(())
    }

    pub(super) fn environment_path_snapshot(self) -> Option<&'a crate::runtime::value::EnvPathListSnapshot> {
        match self {
            Self::Runtime(Value::EnvPathList(paths)) | Self::Lowered(LoweredValue::EnvPathList(paths)) => Some(paths),
            _ => None,
        }
    }

    pub(super) fn scalar_type(self) -> Option<Type> {
        Some(match self {
            Self::Int(_) | Self::Key(MapKeyRef::Int(_)) => Type::Int,
            Self::Str | Self::Key(MapKeyRef::Str(_)) => Type::Str,
            Self::Bytes | Self::Key(MapKeyRef::Bytes(_)) => Type::Bytes,
            Self::Path(_) | Self::Key(MapKeyRef::Path(_)) => Type::Path,
            Self::Key(MapKeyRef::Bool(_)) => Type::Bool,
            Self::Key(MapKeyRef::Duration(_)) => Type::Duration,
            Self::Runtime(value) => match value {
                Value::Null => Type::Null,
                Value::Bool(_) => Type::Bool,
                Value::Int(_) => Type::Int,
                Value::Float(_) => Type::Float,
                Value::Duration(_) => Type::Duration,
                Value::Str(_) => Type::Str,
                Value::Bytes(_) => Type::Bytes,
                Value::Digest(_) => Type::Digest,
                Value::FsTree(_) => Type::FsTree,
                Value::Regex(_) => Type::Regex,
                Value::Path(_) => Type::Path,
                Value::Status(_) => Type::Status,
                Value::EnvPathList(_) => return None,
                Value::Error(_) => Type::Error,
                Value::RunError(_) => Type::ProcessError,
                Value::Callable(callable) => Type::Function(callable.kind()),
                Value::Command(_) => Type::Command,
                Value::ProcessHandle(_) => Type::ProcessHandle,
                Value::NetJob(_) => Type::NetJob,
                Value::FsRoot(_) => Type::FsRoot,
                Value::FsFile(_) => Type::FsFile,
                Value::SharedMap(_) => Type::SharedMap,
                Value::FsLock(_) => Type::FsLock,
                Value::SshSession(_) => Type::SshSession,
                Value::SqliteDb(_) => Type::SqliteDb,
                Value::NetSocket(socket) => socket.endpoint.value_type(),
                Value::Unit => Type::Unit,
                Value::Tag { type_name, .. } => Type::Tag(*type_name),
                Value::List(_) | Value::Map(_) | Value::Set(_) | Value::Stream(_)
                | Value::Record(_) | Value::FsEntry(_) | Value::Module(_) | Value::Result(_) => return None,
            },
            Self::Lowered(value) => match value {
                LoweredValue::Null => Type::Null,
                LoweredValue::Bool(_) => Type::Bool,
                LoweredValue::Int(_) => Type::Int,
                LoweredValue::Float(_) => Type::Float,
                LoweredValue::Duration(_) => Type::Duration,
                LoweredValue::Str(_) | LoweredValue::StrView(_) => Type::Str,
                LoweredValue::Bytes(_) | LoweredValue::BytesView(_) => Type::Bytes,
                LoweredValue::Digest(_) => Type::Digest,
                LoweredValue::FsTree(_) => Type::FsTree,
                LoweredValue::Regex(_) => Type::Regex,
                LoweredValue::Path(_) => Type::Path,
                LoweredValue::EnvPathList(_) => return None,
                LoweredValue::Status(_) => Type::Status,
                LoweredValue::Error(value) => {
                    if matches!(value.as_ref(), Value::RunError(_)) { Type::ProcessError } else { Type::Error }
                }
                LoweredValue::Callable(callable) => Type::Function(callable.kind()),
                LoweredValue::Command(_) => Type::Command,
                LoweredValue::ProcessHandle(_) => Type::ProcessHandle,
                LoweredValue::NetJob(_) => Type::NetJob,
                LoweredValue::FsRoot(_) => Type::FsRoot,
                LoweredValue::FsFile(_) => Type::FsFile,
                LoweredValue::SharedMap(_) => Type::SharedMap,
                LoweredValue::FsLock(_) => Type::FsLock,
                LoweredValue::SshSession(_) => Type::SshSession,
                LoweredValue::SqliteDb(_) => Type::SqliteDb,
                LoweredValue::NetSocket(socket) => socket.endpoint.value_type(),
                LoweredValue::Unit => Type::Unit,
                LoweredValue::Tag(tag) => Type::Tag(tag.type_name),
                LoweredValue::UnavailableBinding | LoweredValue::OmittedArgument | LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_)
                | LoweredValue::Map(_) | LoweredValue::Set(_) | LoweredValue::Stream(_)
                | LoweredValue::Record(_) | LoweredValue::RecordVec(_) | LoweredValue::FsEntry(_)
                | LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_) | LoweredValue::Module(_)
                | LoweredValue::ResultOk(_) | LoweredValue::ResultErr(_) => return None,
            },
            Self::Map(_) | Self::EmptyMap => return None,
        })
    }

    fn is_map(self) -> bool {
        matches!(
            self,
            Self::Runtime(Value::Map(_))
                | Self::Lowered(LoweredValue::Map(_))
                | Self::Map(_)
                | Self::EmptyMap
        )
    }

    pub(super) fn stream(self) -> Option<&'a crate::runtime::value::StreamValue> {
        match self {
            Self::Runtime(Value::Stream(stream)) | Self::Lowered(LoweredValue::Stream(stream)) => Some(stream),
            _ => None,
        }
    }

    fn is_stream(self) -> bool {
        matches!(
            self,
            Self::Runtime(Value::Stream(_)) | Self::Lowered(LoweredValue::Stream(_))
        )
    }

    pub(super) fn type_name(self) -> &'static str {
        if matches!(self, Self::Lowered(LoweredValue::OmittedArgument)) {
            return "omitted argument";
        }
        if let Some(ty) = self.scalar_type() {
            return match ty {
                // The lowered executor exposes process errors as its Error
                // storage value, and diagnostics retain that public name.
                Type::ProcessError => "Error",
                Type::Tag(_) => "Tag",
                Type::Function(kind) => kind.value_type_name(),
                ty => ty
                    .builtin_type_name()
                    .expect("runtime scalar types have builtin names")
                    .as_str(),
            };
        }
        if self.list_len().is_some() {
            return "List";
        }
        if self.is_map() {
            return "Map";
        }
        if self.set().is_some() {
            return "Set";
        }
        if self.is_stream() {
            return "Stream";
        }
        if self.is_record() {
            return "Record";
        }
        if self.module_len().is_some() {
            return "Module";
        }
        if self.result().is_some() {
            return "Result";
        }
        unreachable!("every runtime value view has a type name")
    }

    pub(super) fn integer(self) -> Option<i64> {
        match self {
            Self::Runtime(Value::Int(value)) | Self::Lowered(LoweredValue::Int(value)) => Some(*value),
            Self::Int(value) | Self::Key(MapKeyRef::Int(value)) => Some(value),
            _ => None,
        }
    }

    fn path_bytes(self) -> Option<&'a [u8]> {
        match self {
            Self::Runtime(Value::Path(path)) | Self::Lowered(LoweredValue::Path(path)) => Some(&path.bytes),
            Self::Path(bytes) | Self::Key(MapKeyRef::Path(bytes)) => Some(bytes),
            _ => None,
        }
    }

    pub(super) fn list_len(self) -> Option<usize> {
        match self {
            Self::Runtime(Value::EnvPathList(paths)) | Self::Lowered(LoweredValue::EnvPathList(paths)) => Some(paths.entries().len()),
            Self::Runtime(Value::List(items)) => Some(items.len()),
            Self::Lowered(LoweredValue::List(items)) => Some(items.len()),
            Self::Lowered(LoweredValue::SharedList(items)) => Some(items.len()),
            Self::Lowered(LoweredValue::DenseList(items)) => Some(items.len()),
            _ => None,
        }
    }

    pub(super) fn all_list(self, mut accepts: impl FnMut(Self) -> bool) -> bool {
        match self {
            Self::Runtime(Value::EnvPathList(paths)) | Self::Lowered(LoweredValue::EnvPathList(paths)) => paths.entries().iter().all(|path| accepts(Self::Path(&path.bytes))),
            Self::Runtime(Value::List(items)) => items.iter().all(|item| accepts(Self::Runtime(item))),
            Self::Lowered(LoweredValue::List(items)) => items.iter().all(|item| accepts(Self::Lowered(item))),
            Self::Lowered(LoweredValue::SharedList(items)) => items.iter().all(|item| accepts(Self::Lowered(item))),
            _ => false,
        }
    }

    pub(super) fn set(self) -> Option<&'a BTreeSet<MapKey>> {
        match self {
            Self::Runtime(Value::Set(items)) => Some(items),
            Self::Lowered(LoweredValue::Set(items)) => Some(items),
            _ => None,
        }
    }

    pub(super) fn map_fields(self) -> bool {
        matches!(self, Self::Runtime(Value::Record(_))
            | Self::Lowered(LoweredValue::Record(_) | LoweredValue::RecordVec(_)))
    }

    pub(super) fn all_map(self, mut accepts: impl FnMut(MapKeyRef<'_>, Self) -> bool) -> bool {
        match self {
            Self::Runtime(Value::Map(items)) => items.iter().all(|(key, item)| accepts(key.as_ref(), Self::Runtime(item))),
            Self::Lowered(LoweredValue::Map(items)) => items.iter().all(|(key, item)| accepts(key.as_ref(), Self::Lowered(item))),
            Self::Map(items) => items.iter().all(|(key, item)| accepts(key.as_ref(), Self::Lowered(item))),
            Self::EmptyMap => true,
            // An entry cannot materialize metadata it was created without.
            Self::Runtime(Value::FsEntry(_)) | Self::Lowered(LoweredValue::FsEntry(_)) => false,
            _ => false,
        }
    }

    pub(super) fn all_record_values(self, mut accepts: impl FnMut(Self) -> bool) -> bool {
        match self {
            Self::Runtime(Value::Record(fields)) => fields.values().all(|value| accepts(Self::Runtime(value))),
            Self::Lowered(LoweredValue::Record(fields)) => fields.values().all(|value| accepts(Self::Lowered(value))),
            Self::Lowered(LoweredValue::RecordVec(fields)) => fields.iter().all(|(_, value)| accepts(Self::Lowered(value))),
            _ => false,
        }
    }

    pub(super) fn is_record(self) -> bool {
        matches!(self, Self::Runtime(Value::Record(_) | Value::FsEntry(_))
            | Self::Lowered(LoweredValue::Record(_) | LoweredValue::RecordVec(_) | LoweredValue::FsEntry(_)
                | LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)))
    }

    pub(super) fn field(self, name: Name) -> Option<Self> {
        match self {
            Self::Runtime(Value::Record(fields) | Value::Module(fields)) => fields.get_name(name).map(Self::Runtime),
            Self::Lowered(LoweredValue::Record(fields) | LoweredValue::Module(fields)) => name.with_str(|name| fields.get::<str>(name).map(Self::Lowered)),
            Self::Lowered(LoweredValue::RecordVec(fields)) => super::lowered_record_vec_get(fields, name).map(Self::Lowered),
            Self::Runtime(Value::FsEntry(entry)) | Self::Lowered(LoweredValue::FsEntry(entry)) => name.with_str(|name| Self::entry_field(entry, name)),
            Self::Lowered(LoweredValue::Stats { blanks, code, comments }) => name.with_str(|name| match name {
                "blanks" => Some(Self::Int(*blanks)),
                "blobs" => Some(Self::EmptyMap),
                "code" => Some(Self::Int(*code)),
                "comments" => Some(Self::Int(*comments)),
                _ => None,
            }),
            Self::Lowered(LoweredValue::StatsBlob(stats)) => name.with_str(|name| match name {
                "blanks" => Some(Self::Int(stats.blanks)),
                "blobs" => Some(Self::Map(&stats.blobs)),
                "code" => Some(Self::Int(stats.code)),
                "comments" => Some(Self::Int(stats.comments)),
                _ => None,
            }),
            _ => None,
        }
    }

    fn entry_field(entry: &'a FsEntryValue, name: &str) -> Option<Self> {
        match name {
            "path" if !entry.path_bytes().contains(&0) => Some(Self::Path(entry.path_bytes())),
            "name" | "ext" | "kind" => Some(Self::Str),
            "name_bytes" => Some(Self::Bytes),
            _ => None,
        }
    }

    pub(super) fn module_len(self) -> Option<usize> {
        match self {
            Self::Runtime(Value::Module(fields)) => Some(fields.len()),
            Self::Lowered(LoweredValue::Module(fields)) => Some(fields.len()),
            _ => None,
        }
    }

    pub(super) fn result(self) -> Option<(bool, Self)> {
        match self {
            Self::Runtime(Value::Result(ResultValue::Ok(value))) => Some((true, Self::Runtime(value))),
            Self::Runtime(Value::Result(ResultValue::Err(value))) => Some((false, Self::Runtime(value))),
            Self::Lowered(LoweredValue::ResultOk(value)) => Some((true, Self::Lowered(value))),
            Self::Lowered(LoweredValue::ResultErr(value)) => Some((false, Self::Runtime(value))),
            _ => None,
        }
    }

    pub(super) fn error(self) -> Option<&'a RuntimeError> {
        match self {
            Self::Runtime(Value::Error(error)) => Some(error),
            Self::Lowered(LoweredValue::Error(value)) => Self::Runtime(value).error(),
            _ => None,
        }
    }

    pub(super) fn passes(self, validation: Validation) -> bool {
        match validation {
            Validation::NonEmpty => self.list_len().is_some_and(|len| len > 0),
            Validation::RelPath => self.path_bytes().is_some_and(is_rel_path),
            // Nominal identity has no runtime representation; the checker
            // restricts identity tests to values whose static type vouches for it.
            Validation::Nominal(_) => true,
            Validation::Range(range) => self.integer().is_some_and(|value| range.contains(value)),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum RetainedValueContract<'a> {
    SchemeCallable(crate::sema::types::SchemeCallableId),
    Callable(CallableContractView<'a>),
    GenericCallable(crate::sema::types::CallableKind),
    Stream(&'a Type),
    EnvironmentPathList,
}

#[derive(Clone, Copy)]
pub(super) enum CallableContractView<'a> {
    Value(&'a crate::sema::types::TypedCallable),
    Export { kind: crate::sema::types::CallableKind, sig: &'a crate::sema::types::CallableType },
}

impl CallableContractView<'_> {
    pub(super) fn kind(self) -> crate::sema::types::CallableKind {
        match self { Self::Value(callable) => callable.kind, Self::Export { kind, .. } => kind }
    }

    pub(super) fn accepts(self, actual: &crate::sema::types::TypedCallable) -> bool {
        if self.kind() != actual.kind { return false; }
        match self {
            Self::Value(expected) => expected.mismatch(actual.kind, &actual.sig, true).is_none(),
            Self::Export { sig: expected, .. } => crate::sema::types::contract_signature_mismatch(&actual.sig, expected).is_none(),
        }
    }
}

pub(super) fn value_matches_static_type(value: ValueView<'_>, ty: &Type) -> bool {
    value_matches_type_with_contracts(value, ty, &mut |value, contract| match contract {
        RetainedValueContract::EnvironmentPathList => value.environment_path_snapshot().is_some(),
        contract => runtime_contract_matches(value, contract),
    })
}

pub(super) fn value_matches_runtime_type(value: ValueView<'_>, ty: &Type) -> bool {
    value_matches_type_with_contracts(value, ty, &mut runtime_contract_matches)
}

fn runtime_contract_matches(value: ValueView<'_>, contract: RetainedValueContract<'_>) -> bool {
    match contract {
        RetainedValueContract::Callable(callable) => callable.kind() != crate::sema::types::CallableKind::Stream && value.scalar_type() == Some(Type::Function(callable.kind())),
        RetainedValueContract::SchemeCallable(_) | RetainedValueContract::GenericCallable(_) | RetainedValueContract::EnvironmentPathList => false,
        RetainedValueContract::Stream(_) => value.stream().is_some(),
    }
}

pub(super) fn value_matches_type_with_contracts(
    value: ValueView<'_>, ty: &Type,
    accepts_contract: &mut impl FnMut(ValueView<'_>, RetainedValueContract<'_>) -> bool,
) -> bool {
    value_matches_type_with_contract_paths(value, ty, &mut ContractPath::new(), &mut |value, contract, _| accepts_contract(value, contract))
}

pub(super) fn value_matches_type_with_contract_paths(
    value: ValueView<'_>, ty: &Type, path: &mut ContractPath,
    accepts_contract: &mut impl FnMut(ValueView<'_>, RetainedValueContract<'_>, &[crate::sema::constants::SchemaComponent]) -> bool,
) -> bool {
    fn child(
        value: ValueView<'_>, ty: &Type, path: &mut ContractPath, component: SchemaComponent,
        accepts: &mut impl FnMut(ValueView<'_>, RetainedValueContract<'_>, &[SchemaComponent]) -> bool,
    ) -> bool {
        path.push(component);
        let result = value_matches_type_with_contract_paths(value, ty, path, accepts);
        path.pop();
        result
    }
    if matches!(value, ValueView::Key(_)) && !matches!(ty,
        Type::Str | Type::Int | Type::UInt | Type::Bool | Type::Bytes
        | Type::Path | Type::Duration | Type::Any | Type::Unknown | Type::Invalid)
    {
        return false;
    }
    match ty {
        Type::BuiltinParameter(_) | Type::Inference(_) => false,
        Type::Any | Type::Unknown | Type::Invalid => true,
        Type::UInt => value.integer().is_some_and(|value| value >= 0),
        Type::Null | Type::Bool | Type::Int | Type::Float | Type::Duration
        | Type::Str | Type::Bytes | Type::Digest | Type::FsTree | Type::Regex | Type::Path
        | Type::Status | Type::ProcessError | Type::Function(_) | Type::Command | Type::ProcessHandle | Type::NetJob
        | Type::FsRoot | Type::FsFile | Type::SharedMap | Type::FsLock | Type::SshSession | Type::SqliteDb | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection
        | Type::Unit | Type::Tag(_) => value.scalar_type().as_ref() == Some(ty),
        Type::EnvPathList => accepts_contract(value, RetainedValueContract::EnvironmentPathList, path),
        Type::List(item) => match value {
            ValueView::Lowered(LoweredValue::DenseList(items)) => {
                let int = LoweredValue::Int(0);
                let null = LoweredValue::Null;
                let flag = LoweredValue::Bool(true);
                (!items.has_int()
                    || child(ValueView::Lowered(&int), item, path, SchemaComponent::Item, accepts_contract))
                    && (!items.has_null()
                        || child(ValueView::Lowered(&null), item, path, SchemaComponent::Item, accepts_contract))
                    && (!items.has_bool()
                        || child(ValueView::Lowered(&flag), item, path, SchemaComponent::Item, accepts_contract))
            }
            value => value.all_list(|value| child(value, item, path, SchemaComponent::Item, accepts_contract)),
        },
        Type::Map(key, item) => {
            if value.map_fields() {
                key.as_ref() == &Type::Str && value.all_record_values(|value| child(value, item, path, SchemaComponent::Value, accepts_contract))
            } else {
                value.all_map(|found_key, value| child(ValueView::Key(found_key), key, path, SchemaComponent::Key, accepts_contract) && child(value, item, path, SchemaComponent::Value, accepts_contract))
            }
        }
        Type::Set(item) => value.set().is_some_and(|items| items.iter().all(|key| child(ValueView::Key(key.as_ref()), item, path, SchemaComponent::Item, accepts_contract))),
        Type::Stream(item) => accepts_contract(value, RetainedValueContract::Stream(item), path),
        Type::ErasedRecord => value.is_record(),
        Type::Record(fields) => {
            if !value.is_record() { return false; }
            if let ValueView::Lowered(LoweredValue::RecordVec(items)) = value {
                let lookup = super::RecordFieldLookup::new(items);
                return fields.iter().all(|(name, ty)| {
                    lookup.get(*name).is_some_and(|field| child(ValueView::Lowered(field), ty, path, SchemaComponent::Field(*name), accepts_contract))
                });
            }
            fields.iter().all(|(name, ty)| value.field(*name).is_some_and(|field| child(field, ty, path, SchemaComponent::Field(*name), accepts_contract)))
        }
        Type::Module(contract) => {
            let Some(len) = value.module_len() else { return false; };
            let mut present = 0;
            contract.iter().all(|(name, export)| match value.field(*name) {
                Some(field) => {
                    present += 1;
                    match export {
                        ModuleExportType::Value { ty, .. } => child(field, ty, path, SchemaComponent::Field(*name), accepts_contract),
                        ModuleExportType::Callable { kind, sig, .. } => {
                            path.push(SchemaComponent::Field(*name));
                            let result = accepts_contract(field, RetainedValueContract::Callable(CallableContractView::Export { kind: *kind, sig }), path);
                            path.pop();
                            result
                        }
                        ModuleExportType::GenericCallable { kind, .. } => accepts_contract(field, RetainedValueContract::GenericCallable(*kind), path),
                    }
                }
                None => export.optional(),
            }) && (!contract.exact || present == len)
        }
        Type::DynamicModule => value.module_len().is_some(),
        Type::Result(ok, error) => value.result().is_some_and(|(success, value)| child(value, if success { ok } else { error }, path, if success { SchemaComponent::Success } else { SchemaComponent::Error }, accepts_contract)),
        Type::Error => matches!(value.scalar_type(), Some(Type::Error | Type::ProcessError)),
        Type::ErrorFamily(family) => value.error().is_some_and(|error| crate::runtime::value::error_family_matches(error.family_identity(), *family)),
        Type::ErrorVariant { family, variant } => value.error().is_some_and(|error| crate::runtime::value::error_family_matches(error.family_identity(), *family) && error.variant_name() == *variant),
        Type::ErrorFacet(facet) => value.error().is_some_and(|error| facet.with_str(|facet| error.facets.iter().any(|value| value == facet))),
        Type::SchemeCallable(id) => accepts_contract(value, RetainedValueContract::SchemeCallable(*id), path),
        Type::Callable(callable) => accepts_contract(value, RetainedValueContract::Callable(CallableContractView::Value(callable)), path),
        Type::Optional(inner) => value.scalar_type() == Some(Type::Null) || child(value, inner, path, SchemaComponent::Optional, accepts_contract),
        Type::Union(members) => members.iter().enumerate()
            .any(|(index, ty)| child(value, ty, path, SchemaComponent::UnionMember(index as u32), accepts_contract)),
        Type::Validated(validated) => value_matches_type_with_contract_paths(value, validated.base(), path, accepts_contract) && value.passes(validated.validation()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem_track::{CountingAllocator, begin_stage, enable_tracking, end_stage};
    use crate::product_allocator::Allocator;
    use crate::runtime::process::ProcessStatus;
    use crate::runtime::value::{
        DurationValue, FloatValue, PathValue, RecordMap, run_error_constructor,
    };
    use crate::sema::types::ModuleType;
    use crate::source::SourceId;
    use crate::symbol::SymbolOwner;
    use std::sync::Arc;

    #[global_allocator]
    static ALLOCATOR: CountingAllocator<Allocator> = CountingAllocator::new(Allocator);

    #[test]
    fn display_views_share_scalar_output_and_keep_lowered_outcomes() {
        let span = Span::new(SourceId::new(0), 0, 0);
        let values = [
            (
                Value::Str("text".into()),
                LoweredValue::Str("text".into()),
                "text",
            ),
            (Value::Int(42), LoweredValue::Int(42), "42"),
            (
                Value::Float(FloatValue::new(1.5)),
                LoweredValue::Float(FloatValue::new(1.5)),
                "1.5",
            ),
            (
                Value::Duration(DurationValue { millis: 1_000 }),
                LoweredValue::Duration(DurationValue { millis: 1_000 }),
                "1s",
            ),
            (Value::Bool(true), LoweredValue::Bool(true), "true"),
            (
                Value::Path(PathValue::new("/tmp/item").unwrap()),
                LoweredValue::Path(PathValue::new("/tmp/item").unwrap()),
                "/tmp/item",
            ),
        ];

        for (runtime, lowered, expected) in values {
            let mut runtime_text = String::new();
            ValueView::Runtime(&runtime)
                .push_display(&mut runtime_text, span)
                .unwrap();
            let mut lowered_text = String::new();
            ValueView::Lowered(&lowered)
                .push_display(&mut lowered_text, span)
                .unwrap();
            assert_eq!(runtime_text, expected);
            assert_eq!(lowered_text, expected);
        }

        let mut status_text = String::new();
        ValueView::Lowered(&LoweredValue::Status(Box::new(ProcessStatus::exited(1))))
            .push_display(&mut status_text, span)
            .unwrap();
        assert_eq!(status_text, "exit");

        let process_error = run_error_constructor("process", "command failed");
        let mut direct_error_text = String::new();
        ValueView::Lowered(&LoweredValue::Error(Box::new(process_error.clone())))
            .push_display(&mut direct_error_text, span)
            .unwrap();
        let mut result_error_text = String::new();
        ValueView::Lowered(&LoweredValue::ResultErr(Box::new(process_error)))
            .push_display(&mut result_error_text, span)
            .unwrap();
        assert_eq!(direct_error_text, "error");
        assert_eq!(result_error_text, "command failed");

        let error = ValueView::Key(MapKeyRef::Str("synthetic"))
            .push_display(&mut String::new(), span)
            .unwrap_err();
        assert_eq!(error.kind, "display-conversion");
        assert_eq!(error.message, "cannot display Str");
        assert_eq!(error.span, Some(span));
    }

    #[test]
    fn process_error_type_name_matches_the_lowered_executor() {
        let runtime = crate::runtime::value::run_error_constructor("test", "failure");
        let lowered = LoweredValue::Error(Box::new(runtime.clone()));

        assert_eq!(runtime.type_name(), "Error");
        assert_eq!(lowered.type_name(), "Error");
    }

    #[test]
    fn lowered_view_type_names_keep_internal_argument_and_slice_labels() {
        let text = LoweredValue::StrView(
            super::super::LoweredStrView::try_new(Arc::from("text"), 0, 4).unwrap(),
        );
        let bytes = LoweredValue::BytesView(
            super::super::LoweredBytesView::try_new(b"text".as_slice().into(), 0, 4).unwrap(),
        );

        assert_eq!(LoweredValue::OmittedArgument.type_name(), "omitted argument");
        assert_eq!(text.type_name(), "Str");
        assert_eq!(bytes.type_name(), "Bytes");
    }

    // Allocation accounting needs the host allocator boundary; native tests
    // cover the same shapes and their visible type-test outcomes.
    #[test]
    fn borrowed_type_checks_allocate_nothing_for_nested_maps_records_and_modules() {
        SymbolOwner::new().with_current(|| {
            let items = Name::intern("items");
            let item_type = Type::List(Box::new(Type::Optional(Box::new(Type::UInt))));
            let record_type = Type::Record(BTreeMap::from([(items, item_type)]).into());
            let runtime = Value::Record(RecordMap::from_name_values(vec![
                (items, Value::List(vec![Value::Int(7), Value::Null])),
            ]));
            let lowered = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![
                (items, LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(7), LoweredValue::Null]))),
            ]));
            let fields = Value::Record(RecordMap::from_name_values(vec![(items, Value::Int(7))]));
            let map_type = Type::Map(Box::new(Type::Str), Box::new(Type::UInt));
            let value = Name::intern("value");
            let runtime_module = Value::Module(RecordMap::from_name_values(vec![
                (value, runtime),
            ]));
            let lowered_module = LoweredValue::Module(Arc::new(BTreeMap::from([
                (Arc::from("value"), lowered),
            ])));
            let module_type = Type::Module(crate::sema::types::Composite::new(ModuleType::exact(BTreeMap::from([
                (value, ModuleExportType::Value { ty: record_type, optional: false }),
            ]))));
            let stats = LoweredValue::Stats { blanks: 1, code: 2, comments: 3 };
            let stats_blob = LoweredValue::StatsBlob(Box::new(super::super::LoweredStatsValue {
                blanks: 1,
                blobs: BTreeMap::from([(MapKey::Str(Arc::from("text")), LoweredValue::Int(4))]),
                code: 2,
                comments: 3,
            }));
            let blobs = Name::intern("blobs");
            // Another owner releasing slots invalidates the thread's spelling
            // cache. Borrowed field access must stay allocation-free afterward.
            let _ = blobs.as_str();
            let released = SymbolOwner::new();
            released.with_current(|| { Name::intern("released allocation fixture symbol"); });
            drop(released);
            let stats_type = Type::Record(BTreeMap::from([
                (blobs, Type::Map(Box::new(Type::Str), Box::new(Type::UInt))),
            ]).into());
            let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime/value.rs");
            let entry = Value::FsEntry(FsEntryValue::new(source.clone(), std::fs::metadata(source).unwrap().file_type()));
            let entry_type = Type::Record(BTreeMap::from([
                (Name::intern("path"), Type::Path),
                (Name::intern("name"), Type::Str),
                (Name::intern("ext"), Type::Str),
                (Name::intern("kind"), Type::Str),
            ]).into());

            enable_tracking();
            begin_stage();
            let names = [
                ValueView::Runtime(&runtime_module).type_name(),
                ValueView::Lowered(&lowered_module).type_name(),
                ValueView::Runtime(&fields).type_name(),
                ValueView::Lowered(&stats).type_name(),
                ValueView::Lowered(&stats_blob).type_name(),
                ValueView::Runtime(&entry).type_name(),
            ];
            let matched = [
                value_matches_static_type(ValueView::Runtime(&runtime_module), &module_type),
                value_matches_static_type(ValueView::Lowered(&lowered_module), &module_type),
                value_matches_static_type(ValueView::Runtime(&fields), &map_type),
                value_matches_static_type(ValueView::Lowered(&stats), &stats_type),
                value_matches_static_type(ValueView::Lowered(&stats_blob), &stats_type),
                value_matches_static_type(ValueView::Runtime(&entry), &entry_type),
            ];
            let traffic = end_stage();
            assert_eq!(names, ["Module", "Module", "Record", "Record", "Record", "Record"]);
            assert!(matched.into_iter().all(|matched| matched));
            assert!(traffic.tracking_active);
            assert_eq!(traffic.alloc_count, 0);
            assert_eq!(traffic.alloc_bytes, 0);
        });
    }

    // The host constructor can receive a path the kernel could never list;
    // native scripts cannot create a directory entry whose name contains NUL.
    #[test]
    fn filesystem_entry_path_type_checks_keep_path_construction_failures() {
        use std::os::unix::ffi::OsStringExt;
        SymbolOwner::new().with_current(|| {
            let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime/value.rs");
            let path = std::path::PathBuf::from(std::ffi::OsString::from_vec(b"invalid\0path".to_vec()));
            let entry = Value::FsEntry(FsEntryValue::new(path, std::fs::metadata(source).unwrap().file_type()));
            let ty = Type::Record(BTreeMap::from([(Name::intern("path"), Type::Any)]).into());
            assert!(!value_matches_static_type(ValueView::Runtime(&entry), &ty));
        });
    }
}
