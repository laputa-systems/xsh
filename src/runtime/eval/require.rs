mod lexical;

use super::ValueView;
use super::{
    Evaluator, LoweredTagValue, LoweredTypeCheck, LoweredValue, Name, RuntimeError, Span, Type,
};
use crate::sema::wire_enums::{PreparedWireEnums, WireEnumMapping};
use std::sync::Arc;
use crate::syntax::arena::UnknownFields;

#[derive(Clone, Copy)]
enum SchemaPath<'a> {
    Text(&'a str),
    Field(&'a SchemaPath<'a>, Name),
    Index(&'a SchemaPath<'a>, usize),
    MapKey(&'a SchemaPath<'a>, &'a crate::map_key::MapKey),
}

impl SchemaPath<'_> {
    fn is_root(&self) -> bool {
        matches!(self, Self::Text("$"))
    }
}

impl std::fmt::Display for SchemaPath<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => f.write_str(text),
            Self::Field(parent, field) if parent.is_root() => write!(f, "{field}"),
            Self::Field(parent, field) => write!(f, "{parent}.{field}"),
            Self::Index(parent, index) => write!(f, "{parent}[{index}]"),
            Self::MapKey(parent, key) => match key {
                crate::map_key::MapKey::Str(text) => write!(f, "{parent}[{text:?}]"),
                crate::map_key::MapKey::Int(value) => write!(f, "{parent}[{value}]"),
                crate::map_key::MapKey::Bool(value) => write!(f, "{parent}[{value}]"),
                crate::map_key::MapKey::Duration(millis) => write!(f, "{parent}[{millis}ms]"),
                _ => write!(f, "{parent}[{key:?}]"),
            },
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PreparedModuleSchema {
    pub(super) ty: Type,
    pub(super) context: crate::sema::constants::SchemaExpectation,
    pub(super) identities: Arc<std::collections::BTreeMap<crate::syntax::arena::TypeDefId, crate::sema::check::SchemaIdentity>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum PreparedSchema {
    UnknownFields(UnknownFields, Arc<PreparedSchema>),
    Validate(Type),
    Module(Arc<PreparedModuleSchema>),
    Record(Vec<(Name, Arc<PreparedSchema>)>),
    List(Arc<PreparedSchema>),
    Map(Type, Arc<PreparedSchema>),
    Optional(Arc<PreparedSchema>),
    WireEnum(Arc<WireEnumMapping>),
    Union(Type, Vec<Arc<PreparedSchema>>),
    Validated(Type, Arc<PreparedSchema>),
    Set(Type),
}

impl PreparedModuleSchema {
    fn valid(&self) -> bool {
        let mut contexts = vec![&self.context];
        while let Some(context) = contexts.pop() {
            for instance in &context.instances {
                if !self.identities.contains_key(&instance.definition)
                    || instance.arguments.iter().any(|argument| argument.contains_inference() || argument.contains_recovery())
                { return false; }
            }
            contexts.extend(context.children.values());
        }
        true
    }
}

impl PreparedSchema {
    pub(super) fn compile(ty: &Type, enums: &PreparedWireEnums) -> Arc<Self> {
        Self::compile_policy(ty, enums, UnknownFields::Preserve)
    }

    pub(super) fn compile_boundary(ty: &Type, enums: &PreparedWireEnums, policy: UnknownFields) -> Arc<Self> {
        let schema = Self::compile_policy(ty, enums, policy);
        if policy == UnknownFields::Preserve { schema } else { Arc::new(Self::UnknownFields(policy, schema)) }
    }

    pub(super) fn preserves_fields(&self) -> bool {
        match self {
            Self::UnknownFields(_, _) => false,
            Self::Record(fields) => fields.iter().all(|(_, schema)| schema.preserves_fields()),
            Self::List(schema) | Self::Map(_, schema) | Self::Optional(schema) | Self::Validated(_, schema) => schema.preserves_fields(),
            Self::Union(_, members) => members.iter().all(|schema| schema.preserves_fields()),
            _ => true,
        }
    }

    pub(super) fn unknown_fields(&self) -> UnknownFields {
        match self { Self::UnknownFields(policy, _) => *policy, _ => UnknownFields::Preserve }
    }

    fn compile_policy(ty: &Type, enums: &PreparedWireEnums, policy: UnknownFields) -> Arc<Self> {
        Arc::new(match ty {
            Type::Record(fields) if !fields.is_empty() || policy != UnknownFields::Preserve => Self::Record(
                fields
                    .iter()
                    .map(|(name, ty)| (*name, Self::compile_policy(ty, enums, policy)))
                    .collect(),
            ),
            Type::List(item) => Self::List(Self::compile_policy(item, enums, policy)),
            Type::Map(key, item) => Self::Map((**key).clone(), Self::compile_policy(item, enums, policy)),
            Type::Set(element) => Self::Set((**element).clone()),
            Type::Optional(item) => Self::Optional(Self::compile_policy(item, enums, policy)),
            Type::Union(members) => {
                let schemas = members
                    .iter()
                    .map(|member| Self::compile_policy(member, enums, policy))
                    .collect::<Vec<_>>();
                Self::Union(ty.clone(), schemas)
            }
            Type::Validated(validated) => {
                Self::Validated(ty.clone(), Self::compile_policy(validated.base(), enums, policy))
            }
            Type::Tag(name) if enums.mappings.contains_key(name) => {
                Self::WireEnum(enums.mappings[name].clone())
            }
            ty => Self::Validate(ty.clone()),
        })
    }

    fn rebuilds_value(&self) -> bool {
        match self {
            Self::UnknownFields(_, _) | Self::WireEnum(_) | Self::Set(_) | Self::List(_) => true,
            Self::Record(fields) => fields.iter().any(|(_, schema)| schema.rebuilds_value()),
            Self::Map(_, _) => true,
            Self::Optional(schema)
            | Self::Validated(_, schema) => schema.rebuilds_value(),
            Self::Union(_, members) => members.iter().any(|schema| schema.rebuilds_value()),
            Self::Validate(_) | Self::Module(_) => false,
        }
    }

    pub(super) fn valid(&self) -> bool {
        match self {
            Self::UnknownFields(policy, schema) => *policy != UnknownFields::Preserve && schema.valid() && schema.policy_complete(),
            Self::WireEnum(mapping) => {
                !mapping.variants.is_empty()
                    && mapping
                        .variants
                        .values()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        == mapping.variants.len()
            }
            Self::Record(fields) => fields.iter().all(|(_, schema)| schema.valid()),
            Self::Map(key, schema) => key.is_map_key() && schema.valid(),
            Self::Set(element) => element.is_map_key(),
            Self::List(schema) | Self::Optional(schema) | Self::Validated(_, schema) => {
                schema.valid()
            }
            Self::Union(_, members) => members.iter().all(|schema| schema.valid()),
            Self::Validate(_) => true,
            Self::Module(schema) => matches!(&schema.ty, Type::Module(_)) && schema.valid(),
        }
    }

    fn policy_complete(&self) -> bool {
        fn opaque(ty: &Type) -> bool {
            match ty {
                Type::Record(_) => false,
                Type::List(item) | Type::Optional(item) => opaque(item),
                Type::Map(_, item) => opaque(item),
                Type::Validated(validated) => opaque(validated.base()),
                Type::Union(members) => members.iter().all(opaque),
                _ => true,
            }
        }
        match self {
            Self::UnknownFields(_, _) => false,
            Self::Validate(ty) => opaque(ty),
            Self::Module(schema) => opaque(&schema.ty),
            Self::Record(fields) => fields.iter().all(|(_, schema)| schema.policy_complete()),
            Self::List(schema) | Self::Optional(schema) | Self::Map(_, schema) | Self::Validated(_, schema) => schema.policy_complete(),
            Self::Union(_, members) => members.iter().all(|schema| schema.policy_complete()),
            Self::WireEnum(_) | Self::Set(_) => true,
        }
    }

    pub(super) fn visit_wire_mappings(
        &self,
        visit: &mut impl FnMut(&Arc<WireEnumMapping>) -> bool,
    ) -> bool {
        match self {
            Self::UnknownFields(_, schema) => schema.visit_wire_mappings(visit),
            Self::WireEnum(mapping) => visit(mapping),
            Self::Record(fields) => fields
                .iter()
                .all(|(_, schema)| schema.visit_wire_mappings(visit)),
            Self::List(schema)
            | Self::Map(_, schema)
            | Self::Optional(schema)
            | Self::Validated(_, schema) => schema.visit_wire_mappings(visit),
            Self::Union(_, members) => members
                .iter()
                .all(|schema| schema.visit_wire_mappings(visit)),
            Self::Validate(_) | Self::Module(_) | Self::Set(_) => true,
        }
    }

    pub(super) fn matches_type(&self, ty: &Type) -> bool {
        match (self, ty) {
            (Self::UnknownFields(_, schema), actual) => schema.matches_type(actual),
            (Self::Validate(expected), actual) => expected == actual,
            (Self::Module(schema), actual) => &schema.ty == actual && schema.valid(),
            (Self::Union(expected, schemas), actual) => {
                expected == actual
                    && matches!(expected, Type::Union(members)
                        if members.len() == schemas.len()
                            && schemas
                                .iter()
                                .zip(members)
                                .all(|(schema, member)| schema.matches_type(member)))
            }
            (Self::Validated(expected, schema), actual) => {
                expected == actual
                    && matches!(expected, Type::Validated(validated)
                        if schema.matches_type(validated.base()))
            }
            (Self::WireEnum(mapping), Type::Tag(name)) => mapping.type_name == *name,
            (Self::Record(schemas), Type::Record(fields)) => {
                schemas.len() == fields.len()
                    && schemas.iter().zip(fields.iter()).all(|((schema_name, schema), (name, ty))| {
                        schema_name == name && schema.matches_type(ty)
                    })
            }
            (Self::Map(key, schema), Type::Map(expected_key, ty)) => {
                key == expected_key.as_ref() && schema.matches_type(ty)
            }
            (Self::Set(element), Type::Set(expected)) => element == expected.as_ref(),
            (Self::List(schema), Type::List(ty)) | (Self::Optional(schema), Type::Optional(ty)) => {
                schema.matches_type(ty)
            }
            _ => false,
        }
    }

    fn decode(
        &self,
        evaluator: &Evaluator,
        value: LoweredValue,
        path: &str,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        self.decode_policy(evaluator, value, path, span, UnknownFields::Preserve, false)
    }

    fn decode_policy(&self, evaluator: &Evaluator, value: LoweredValue, path: &str, span: Span, policy: UnknownFields, lexical: bool) -> Result<LoweredValue, RuntimeError> {
        self.decode_at(evaluator, value, &SchemaPath::Text(path), span, policy, lexical)
    }

    fn decode_at(&self, evaluator: &Evaluator, value: LoweredValue, path: &SchemaPath<'_>, span: Span, policy: UnknownFields, lexical: bool) -> Result<LoweredValue, RuntimeError> {
        let failure = |message: String| {
            let mut error = RuntimeError::new("schema", format!("schema check failed at {path}: {message}")).with_span(span);
            if lexical { error.payload.insert("value_path".into(), super::Value::Str(path.to_string().into())); }
            error
        };
        let value = if lexical {
            super::lowered_ops::lowered_str_value(&value).and_then(|text| self.lexical_atom(text)).unwrap_or(value)
        } else { value };
        match self {
            Self::UnknownFields(policy, schema) => schema.decode_at(evaluator, value, path, span, *policy, lexical),
            Self::Module(schema) => require_module_value(evaluator, value, &schema.ty, Some(schema), &path.to_string(), span),
            Self::Validate(ty) => {
                if matches!((&value, ty), (LoweredValue::Module(_), Type::Module(_))) {
                    require_module_value(evaluator, value, ty, None, &path.to_string(), span)
                } else if super::type_view::value_matches_runtime_type(ValueView::Lowered(&value), ty) {
                    Ok(value)
                } else {
                    Err(failure(format!(
                        "expected {ty}, found {}",
                        value.type_name()
                    )))
                }
            }
            Self::WireEnum(mapping) => {
                if let LoweredValue::Tag(tag) = &value
                    && tag.type_name == mapping.type_name
                    && tag.fields.is_empty()
                    && mapping
                        .variants
                        .contains_key(&Name::intern(tag.name.as_ref()))
                {
                    return Ok(value);
                }
                if let Some(text) = super::lowered_ops::lowered_str_value(&value) {
                    if let Some((variant, _)) = mapping
                        .variants
                        .iter()
                        .find(|(_, wire)| wire.as_ref() == text)
                    {
                        return Ok(LoweredValue::Tag(Arc::new(LoweredTagValue {
                            type_name: mapping.type_name,
                            name: Arc::from(variant.as_str().as_str()),
                            fields: crate::runtime::eval::LoweredTagFields::new(),
                            wire: Some(mapping.clone()),
                        })));
                    }
                    return Err(failure(format!(
                        "unknown wire string {text:?} for {}",
                        mapping.type_name
                    )));
                }
                Err(failure(format!(
                    "expected {}, found {}",
                    mapping.type_name,
                    value.type_name()
                )))
            }
            Self::Optional(schema) => {
                if matches!(value, LoweredValue::Null) {
                    Ok(value)
                } else {
                    schema.decode_at(evaluator, value, path, span, policy, lexical)
                }
            }
            Self::Validated(ty, schema) => {
                let decoded = schema.decode_at(evaluator, value, path, span, policy, lexical)?;
                match ty {
                    Type::Validated(validated)
                        if !super::validated::lowered_value_passes(
                            validated.validation(),
                            &decoded,
                        ) =>
                    {
                        Err(failure(format!(
                            "expected {ty}, found {}",
                            super::validated::lowered_failure(validated.validation(), &decoded)
                        )))
                    }
                    _ => Ok(decoded),
                }
            }
            Self::Union(_, members) if lexical && let Some(text) = super::lowered_ops::lowered_str_value(&value) && !members.iter().any(|schema| schema.admits_text()) => {
                let mut accepted: Option<(LoweredValue, LoweredValue)> = None;
                for schema in members {
                    let primitive = schema.lexical_atom(text).unwrap_or_else(|| value.clone());
                    if accepted.as_ref().is_some_and(|(previous, _)| previous == &primitive) { continue; }
                    if let Ok(candidate) = schema.decode_at(evaluator, primitive.clone(), path, span, policy, true) {
                        if accepted.is_some() { return Err(failure("ambiguous lexical union interpretations".into())); }
                        accepted = Some((primitive, candidate));
                    }
                }
                accepted.map(|(_, value)| value).ok_or_else(|| failure("no lexical union interpretation satisfies the schema".into()))
            }
            Self::Union(ty, members) => {
                let mut decoded = None;
                crate::sema::types::first_accepting_union_member(members, |schema| {
                    decoded = schema.decode_at(evaluator, value.clone(), path, span, policy, lexical && super::lowered_ops::lowered_str_value(&value).is_none()).ok();
                    decoded.is_some()
                });
                decoded
                    .ok_or_else(|| failure(format!("expected {ty}, found {}", value.type_name())))
            }
            Self::Record(fields) => {
                let value = match value {
                    LoweredValue::Map(entries) => {
                        let values = super::lower::take_shared(entries)
                            .into_iter()
                            .map(|(key, item)| match key {
                                crate::map_key::MapKey::Str(name) => Ok((name, item)),
                                _ => Err(failure("expected string keys for Record, found non-string map key".into())),
                            })
                            .collect::<Result<_, _>>()?;
                        LoweredValue::Record(Arc::new(values))
                    }
                    LoweredValue::FsEntry(entry) => {
                        for (field, _) in fields {
                            if let Some(Err(error)) = entry.field_value(&field.as_str()) {
                                return Err(error.with_span(span));
                            }
                        }
                        filesystem_entry_fields(&entry).unwrap_or(LoweredValue::FsEntry(entry))
                    }
                    LoweredValue::Stats { blanks, code, comments } if policy != UnknownFields::Preserve =>
                        LoweredValue::RecordVec(super::record_fields_from_vec(super::lowered_inline_stats_to_record_vec(blanks, code, comments))),
                    LoweredValue::StatsBlob(stats) if policy != UnknownFields::Preserve =>
                        LoweredValue::RecordVec(super::record_fields_from_vec(stats.to_record_vec())),
                    value => value,
                };
                let has_fields = matches!(value, LoweredValue::Record(_) | LoweredValue::RecordVec(_))
                    || (!fields.is_empty() && matches!(value, LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)));
                if !has_fields {
                    return Err(failure(format!("expected Record, found {}", value.type_name())));
                }
                let mut value = value;
                if policy == UnknownFields::Reject {
                    let unexpected = match &value {
                        LoweredValue::Record(values) => values.keys().find(|name| {
                            !Name::with_lookup(name, |name| fields.iter().any(|(field, _)| *field == name))
                                .unwrap_or(false)
                        }).map(|name| name.to_string()),
                        LoweredValue::RecordVec(values) => values.iter().map(|(name, _)| name).find(|name| !fields.iter().any(|(field, _)| field == *name)).map(|name| name.to_string()),
                        _ => None,
                    };
                    if let Some(field) = unexpected {
                        let field_path = if path.is_root() { field.to_string() } else { format!("{path}.{field}") };
                        return Err(RuntimeError::new("schema", format!("schema check failed at {field_path}: unexpected field {field}")).with_span(span));
                    }
                }
                let mut projected = if policy == UnknownFields::Strip { Vec::with_capacity(fields.len()) } else { Vec::new() };
                for (field, schema) in fields {
                    if policy == UnknownFields::Preserve && !lexical
                        && let PreparedSchema::Validate(ty) = &**schema
                        && matches!(value, LoweredValue::RecordVec(_))
                        && let Some(stored) = super::lower::lowered_record_field(&value, *field)
                        && scalar_matches(stored, ty)
                    {
                        continue;
                    }
                    let field_path = SchemaPath::Field(path, *field);
                    let selected =
                        match super::lowered_run::lowered_record_field_value(&value, *field) {
                            Some(selected) => selected,
                            None if !lexical
                                && policy != UnknownFields::Strip
                                && matches!(&**schema, Self::Optional(_)) =>
                            {
                                match &mut value {
                                    LoweredValue::Record(values) => {
                                        Arc::make_mut(values).insert(
                                            Arc::from(field.as_str().as_str()),
                                            LoweredValue::Null,
                                        );
                                    }
                                    LoweredValue::RecordVec(values) => {
                                        let mut fields: Vec<(Name, LoweredValue)> = values.iter().cloned().collect();
                                        fields.push((*field, LoweredValue::Null));
                                        *values = super::record_fields_from_vec(fields);
                                    }
                                    LoweredValue::Stats {
                                        blanks,
                                        code,
                                        comments,
                                    } => {
                                        let mut values = super::lowered_inline_stats_to_record_vec(
                                            *blanks, *code, *comments,
                                        );
                                        values.push((*field, LoweredValue::Null));
                                        value = LoweredValue::RecordVec(super::record_fields_from_vec(values));
                                    }
                                    LoweredValue::StatsBlob(stats) => {
                                        let mut values = stats.to_record_vec();
                                        values.push((*field, LoweredValue::Null));
                                        value = LoweredValue::RecordVec(super::record_fields_from_vec(values));
                                    }
                                    _ => unreachable!("record representations were checked"),
                                }
                                continue;
                            }
                            None => return Err(failure(format!("missing required field {field}"))),
                        };
                    let was_map = matches!(selected, LoweredValue::Map(_));
                    let was_compact_record = matches!(
                        selected,
                        LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)
                    );
                    let storage = match &selected {
                        LoweredValue::Module(_) | LoweredValue::Record(_) | LoweredValue::RecordVec(_) => Some(selected.clone()),
                        _ => None,
                    };
                    let converted = schema.decode_at(evaluator, selected, &field_path, span, policy, lexical)?;
                    let changed_storage = match (&storage, &converted) {
                        (Some(LoweredValue::Module(before)), LoweredValue::Module(after)) => !Arc::ptr_eq(before, after),
                        (Some(LoweredValue::Record(before)), LoweredValue::Record(after)) => !Arc::ptr_eq(before, after),
                        (Some(LoweredValue::RecordVec(before)), LoweredValue::RecordVec(after)) => !Arc::ptr_eq(before, after),
                        _ => false,
                    };
                    if policy == UnknownFields::Strip {
                        projected.push((*field, converted));
                    } else if lexical || policy != UnknownFields::Preserve || schema.rebuilds_value() || changed_storage
                        || was_map && matches!(converted, LoweredValue::Record(_))
                        || was_compact_record && matches!(converted, LoweredValue::RecordVec(_))
                    {
                        *super::lowered_ops::lowered_record_field_mut(&mut value, *field, span)? =
                            converted;
                    }
                }
                if policy == UnknownFields::Strip { Ok(LoweredValue::RecordVec(super::record_fields_from_vec(projected))) } else { Ok(value) }
            }
            Self::List(schema) => {
                if !lexical && policy == UnknownFields::Preserve
                    && let LoweredValue::SharedList(items) = &value
                    && items.iter().all(|item| schema.accepts_unchanged(item))
                {
                    return Ok(value);
                }
                let items = match value {
                    LoweredValue::EnvPathList(paths) => paths.entries().iter().cloned().map(LoweredValue::Path).collect(),
                    LoweredValue::List(items) => items,
                    LoweredValue::SharedList(items) => super::lower::take_shared(items),
                    LoweredValue::DenseList(items) => items.to_values(),
                    value => {
                        return Err(failure(format!(
                            "expected List, found {}",
                            value.type_name()
                        )));
                    }
                };
                let mut items = items;
                for (index, slot) in items.iter_mut().enumerate() {
                    let item = std::mem::replace(slot, LoweredValue::Unit);
                    *slot = schema.decode_at(
                        evaluator,
                        item,
                        &SchemaPath::Index(path, index),
                        span,
                        policy,
                        lexical,
                    )?;
                }
                Ok(LoweredValue::List(items))
            }
            Self::Set(element_type) => {
                let items = match value {
                    LoweredValue::Set(elements) => {
                        return if elements
                            .iter()
                            .all(|element| super::map_key_matches_type(element, element_type))
                        {
                            Ok(LoweredValue::Set(elements))
                        } else {
                            Err(failure(format!("expected Set[{element_type}]")))
                        };
                    }
                    LoweredValue::EnvPathList(paths) => paths.entries().iter().cloned().map(LoweredValue::Path).collect(),
                    LoweredValue::List(items) => items,
                    LoweredValue::SharedList(items) => super::lower::take_shared(items),
                    value => {
                        return Err(failure(format!(
                            "expected Set, found {}",
                            value.type_name()
                        )));
                    }
                };
                let mut elements = std::collections::BTreeSet::new();
                for (index, item) in items.iter().enumerate() {
                    let element = super::lowered_ops::lowered_map_key_ref(item, span)
                        .ok()
                        .map(|element| element.to_owned())
                        .filter(|element| super::map_key_matches_type(element, element_type))
                        .ok_or_else(|| {
                            RuntimeError::new(
                                "schema",
                                format!(
                                    "schema check failed at {path}[{index}]: expected {element_type}, found {}",
                                    item.type_name()
                                ),
                            )
                            .with_span(span)
                        })?;
                    if !elements.insert(element) {
                        return Err(RuntimeError::new(
                            "schema",
                            format!(
                                "schema check failed at {path}[{index}]: a set holds each element once, and this one repeats an earlier element"
                            ),
                        )
                        .with_span(span));
                    }
                }
                Ok(LoweredValue::Set(Arc::new(elements)))
            }
            Self::Map(key_type, schema) => {
                if !lexical && policy == UnknownFields::Preserve
                    && let LoweredValue::Map(items) = &value
                    && keys_match(items, key_type) && schema.accepts_all_unchanged(items)
                {
                    return Ok(value);
                }
                let mut items: MapEntries = match value {
                    LoweredValue::Map(items) => super::lower::take_shared(items),
                    LoweredValue::Record(items) if *key_type == Type::Str => match Arc::try_unwrap(items) {
                        Ok(items) => items.into_iter().map(|(name, value)| (name.into(), value)).collect(),
                        Err(shared) => shared.iter().map(|(name, value)| (Arc::clone(name).into(), value.clone())).collect(),
                    },
                    LoweredValue::RecordVec(items) if *key_type == Type::Str => {
                        items
                            .iter()
                            .map(|(name, value)| (name.as_str().into_arc().into(), value.clone()))
                            .collect()
                    }
                    value => {
                        return Err(failure(format!(
                            "expected Map, found {}",
                            value.type_name()
                        )));
                    }
                };
                for (key, slot) in &mut items {
                    let item_path = SchemaPath::MapKey(path, key);
                    if !super::map_key_matches_type(key, key_type) {
                        return Err(failure(format!("expected {key_type} key at {item_path}")));
                    }
                    let item = std::mem::replace(slot, LoweredValue::Unit);
                    *slot = schema.decode_at(evaluator, item, &item_path, span, policy, lexical)?;
                }
                Ok(LoweredValue::Map(Arc::new(items)))
            }
        }
    }

    fn accepts_unchanged(&self, value: &LoweredValue) -> bool {
        match self {
            Self::Validate(ty) if !matches!(ty, Type::Module(_)) =>
                scalar_matches(value, ty) || super::type_view::value_matches_runtime_type(ValueView::Lowered(value), ty),
            Self::Optional(schema) => matches!(value, LoweredValue::Null) || schema.accepts_unchanged(value),
            Self::List(schema) => match value {
                LoweredValue::SharedList(items) => items.iter().all(|item| schema.accepts_unchanged(item)),
                LoweredValue::DenseList(items) => items.to_values().iter().all(|item| schema.accepts_unchanged(item)),
                _ => false,
            },
            Self::Map(key_type, schema) => match value {
                LoweredValue::Map(items) => keys_match(items, key_type) && schema.accepts_all_unchanged(items),
                _ => false,
            },
            _ => false,
        }
    }

    fn accepts_all_unchanged(&self, items: &MapEntries) -> bool {
        matches!(self, Self::Validate(Type::Any)) || items.values().all(|item| self.accepts_unchanged(item))
    }
}

type MapEntries = std::collections::BTreeMap<crate::map_key::MapKey, LoweredValue>;

/// Whether every key of `items` belongs to `key_type`. Keys sort by kind and
/// then by value, and each key type is one range of that order, so the first
/// and the last key decide it for all.
fn keys_match(items: &MapEntries, key_type: &Type) -> bool {
    [items.first_key_value(), items.last_key_value()].into_iter().flatten().all(|(key, _)| super::map_key_matches_type(key, key_type))
}

fn scalar_matches(value: &LoweredValue, ty: &Type) -> bool {
    matches!(
        (value, ty),
        (LoweredValue::Int(_), Type::Int)
            | (LoweredValue::Str(_) | LoweredValue::StrView(_), Type::Str)
            | (LoweredValue::Bool(_), Type::Bool)
            | (LoweredValue::Float(_), Type::Float)
    )
}

/// The contract check for a module value required as a module contract, or
/// `None` when the pair is not a module and a contract and the ordinary type
/// test applies.
pub(super) fn require_module_contract(
    evaluator: &Evaluator,
    value: &LoweredValue,
    ty: &Type,
    path: &str,
    span: Span,
) -> Option<Result<(), RuntimeError>> {
    match (value, ty) {
        (LoweredValue::Module(module), Type::Module(contract)) => {
            Some(super::module_contract::require_module_contract(
                evaluator, module, contract, path, span,
            ))
        }
        _ => None,
    }
}

fn require_module_value(
    evaluator: &Evaluator, value: LoweredValue, ty: &Type, schema: Option<&Arc<PreparedModuleSchema>>, path: &str, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let contracts = if let Some(schema) = schema {
        let Some(program) = evaluator.indexed_program.as_deref() else { return Err(RuntimeError::new("indexed-ir", "module schema has no owning program").with_span(span)); };
        if !program.owns_requirement_schema(schema) { return Err(RuntimeError::new("indexed-ir", "module schema belongs to another program").with_span(span)); }
        crate::sema::check::module_requirement_contracts(ty, &schema.context, &schema.identities, program.symbol_owner())
    } else { Default::default() };
    let check = |value: &LoweredValue| {
        let (LoweredValue::Module(module), Type::Module(contract)) = (value, ty) else {
            return Err(RuntimeError::new("indexed-ir", "module contract target is absent").with_span(span));
        };
        super::module_contract::require_module_contract_with_schemas(evaluator, module, contract, &contracts, path, span)
    };
    match check(&value) {
        Ok(()) => Ok(value),
        Err(error) if error.kind == "schema" => {
            let value = evaluator.specialize_module_contract(value, ty, &contracts, span)?;
            check(&value)?;
            Ok(value)
        }
        Err(error) => Err(error),
    }
}

fn filesystem_entry_fields(entry: &crate::runtime::value::FsEntryValue) -> Option<LoweredValue> {
    let mut fields = Vec::new();
    for name in [
        "accessed", "blocks_512", "executable", "ext", "gid", "group_executable", "kind",
        "mode", "modified", "name", "name_bytes", "other_executable", "owner_executable", "path", "setgid",
        "setuid", "size", "sticky", "uid", "world_writable",
    ] {
        let Some(Ok(value)) = entry.field_value(name) else { continue; };
        fields.push((Name::intern(name), super::lowered_ops::lowered_value_from_runtime_any(&value)?));
    }
    Some(LoweredValue::RecordVec(super::record_fields_from_vec(fields)))
}

pub(super) fn decode_lexical(evaluator: &Evaluator, format: crate::modules::codec::Format, text: &str, check: &LoweredTypeCheck, span: Span) -> Result<LoweredValue, RuntimeError> {
    lexical::decode(evaluator, format, text, check.schema.as_ref().expect("typed codec prepared schema").clone(), span)
}

pub(super) fn require_value(
    evaluator: &Evaluator,
    value: LoweredValue,
    check: &LoweredTypeCheck,
    span: Span,
) -> LoweredValue {
    wrap_requirement(check_requirement(evaluator, value, check, span))
}

pub(super) fn check_prepared_requirement(
    evaluator: &Evaluator, value: LoweredValue, schema: &PreparedSchema, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if schema.accepts_unchanged(&value) { return Ok(value); }
    schema.decode(evaluator, value, "$", span)
}

fn check_requirement(
    evaluator: &Evaluator, value: LoweredValue, check: &LoweredTypeCheck, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if matches!((&value, check.ty.as_ref()), (LoweredValue::Module(_), Type::Module(_))) {
        let schema = match check.schema.as_deref() { Some(PreparedSchema::Module(schema)) => Some(schema), _ => None };
        require_module_value(evaluator, value, &check.ty, schema, "$", span)
    } else if let Some(schema) = check.schema.as_deref() {
        check_prepared_requirement(evaluator, value, schema, span)
    } else if super::type_view::value_matches_runtime_type(ValueView::Lowered(&value), &check.ty) {
        Ok(value.materialize_validated_list(&check.ty))
    } else {
        Err(RuntimeError::new(
            "schema",
            format!(
                "schema check failed: expected {}, found {}",
                check.name,
                value.type_name()
            ),
        )
        .with_span(span))
    }
}

pub(super) fn wrap_requirement(result: Result<LoweredValue, RuntimeError>) -> LoweredValue {
    match result {
        Ok(value) => LoweredValue::ResultOk(Box::new(value)),
        Err(error) => LoweredValue::ResultErr(Box::new(super::Value::Error(Box::new(error)))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn prepared_requirement_preserves_shared_map_and_list_storage() {
        let evaluator = Evaluator::new(Vec::new());
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let items = Arc::new(vec![LoweredValue::Int(7)]);
        let map = Arc::new(BTreeMap::from([("items".into(), LoweredValue::SharedList(Arc::clone(&items)))]));
        let ty = Type::Map(Type::Str.into(), Type::List(Type::Int.into()).into());
        let schema = PreparedSchema::compile(&ty, &PreparedWireEnums::default());
        let LoweredValue::Map(checked) = check_prepared_requirement(&evaluator, LoweredValue::Map(Arc::clone(&map)), &schema, span).unwrap() else {
            panic!("requirement retains the map");
        };
        assert!(Arc::ptr_eq(&map, &checked));
        let list_schema = PreparedSchema::compile(&Type::List(Type::Int.into()), &PreparedWireEnums::default());
        let LoweredValue::SharedList(checked) = check_prepared_requirement(&evaluator, LoweredValue::SharedList(Arc::clone(&items)), &list_schema, span).unwrap() else {
            panic!("requirement retains the list");
        };
        assert!(Arc::ptr_eq(&items, &checked));
    }

    #[test]
    fn the_first_and_last_key_decide_the_key_type_of_a_map() {
        use crate::map_key::MapKey;
        let all = [
            MapKey::Str("".into()), MapKey::Str("z".into()), MapKey::Int(i64::MIN), MapKey::Int(-1), MapKey::Int(0), MapKey::Int(i64::MAX),
            MapKey::Bool(false), MapKey::Bool(true), MapKey::Bytes(Arc::from(*b"b")), MapKey::Path(Arc::from(*b"p")), MapKey::Duration(5),
        ];
        let types = [Type::Str, Type::Int, Type::UInt, Type::Bool, Type::Bytes, Type::Path, Type::Duration, Type::Any];
        for subset in 0_u32..1 << all.len() {
            let items = all.iter().enumerate().filter(|(index, _)| subset & (1 << index) != 0)
                .map(|(_, key)| (key.clone(), LoweredValue::Null)).collect::<MapEntries>();
            for ty in &types {
                let each = items.keys().all(|key| super::super::map_key_matches_type(key, ty));
                assert_eq!(keys_match(&items, ty), each, "{ty}: {:?}", items.keys());
            }
        }
    }

    #[test]
    fn a_record_required_as_a_map_shares_its_key_text_and_leaves_the_record_alone() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let evaluator = Evaluator::new(Vec::new());
            let span = Span::new(crate::source::SourceId::new(0), 0, 0);
            let schema = |item: Type| PreparedSchema::compile(&Type::Map(Type::Str.into(), item.into()), &PreparedWireEnums::default());
            let keys: Vec<Arc<str>> = ["b", "a", "c"].map(Arc::from).into();
            let nested = Arc::new(vec![LoweredValue::Int(1)]);
            let fields = BTreeMap::from([
                (Arc::clone(&keys[0]), LoweredValue::Str("text".into())),
                (Arc::clone(&keys[1]), LoweredValue::SharedList(Arc::clone(&nested))),
                (Arc::clone(&keys[2]), LoweredValue::Str("other".into())),
            ]);
            let shared = Arc::new(fields.clone());
            for record in [LoweredValue::Record(Arc::clone(&shared)), LoweredValue::Record(Arc::new(fields.clone()))] {
                let LoweredValue::Map(map) = schema(Type::Any).decode(&evaluator, record, "$", span).unwrap() else { panic!("a map") };
                assert_eq!(map.len(), 3);
                for ((key, value), (name, field)) in map.iter().zip(&fields) {
                    let crate::map_key::MapKey::Str(key) = key else { panic!("a text key") };
                    assert!(Arc::ptr_eq(key, name), "{name} was copied");
                    assert_eq!(value, field);
                }
            }
            assert_eq!(*shared, fields, "the conversion changed a record that another value holds");
            let error = schema(Type::Int).decode(&evaluator, LoweredValue::Record(Arc::clone(&shared)), "$", span).unwrap_err();
            assert_eq!(error.message, "schema check failed at $[\"a\"]: expected Int, found List", "the first field in key order is reported");
            let error = schema(Type::Str).decode(&evaluator, LoweredValue::Record(Arc::clone(&shared)), "rows", span).unwrap_err();
            assert_eq!(error.message, "schema check failed at rows[\"a\"]: expected Str, found List");
            assert_eq!(*shared, fields, "a failed conversion changed a record that another value holds");
        });
    }

    #[test]
    fn module_contract_preserves_shared_aggregate_storage() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let evaluator = Evaluator::new(Vec::new());
            let span = Span::new(crate::source::SourceId::new(0), 0, 0);
            let list = Arc::new(vec![LoweredValue::Int(7); 4096]);
            let module = Arc::new(BTreeMap::from([(Arc::from("values"), LoweredValue::SharedList(Arc::clone(&list)))]));
            let contract = crate::sema::types::ModuleType::open(BTreeMap::from([(
                Name::intern("values"),
                crate::sema::types::ModuleExportType::Value { ty: Type::List(Box::new(Type::Int)), optional: false },
            )]));
            let ty = Type::Module(crate::sema::types::Composite::new(contract));
            let check = LoweredTypeCheck { schema: Some(PreparedSchema::compile(&ty, &PreparedWireEnums::default())), ty: Arc::new(ty), name: Arc::from("Plugin") };
            let LoweredValue::ResultOk(result) = require_value(&evaluator, LoweredValue::Module(Arc::clone(&module)), &check, span) else { panic!("module satisfies its contract") };
            let LoweredValue::Module(actual) = *result else { panic!("contract retains the module") };
            assert!(Arc::ptr_eq(&module, &actual));
            let Some(LoweredValue::SharedList(actual_list)) = actual.get("values") else { panic!("contract retains the list") };
            assert!(Arc::ptr_eq(&list, actual_list));
            let field = Name::intern("plugin");
            let wrapper = Name::intern("wrapper");
            let inner = Type::Record(BTreeMap::from([(field, check.ty.as_ref().clone())]).into());
            let outer = Type::Record(BTreeMap::from([(wrapper, inner)]).into());
            let schema = PreparedSchema::compile(&outer, &PreparedWireEnums::default());
            let inner = crate::runtime::eval::record_fields_from_vec(vec![(field, LoweredValue::Module(Arc::clone(&module)))]);
            let wrapped = crate::runtime::eval::record_fields_from_vec(vec![(wrapper, LoweredValue::RecordVec(inner.clone()))]);
            let LoweredValue::RecordVec(fields) = schema.decode(&evaluator, LoweredValue::RecordVec(wrapped.clone()), "$", span).expect("nested module satisfies its contract") else { panic!("contract retains the record") };
            assert!(Arc::ptr_eq(&wrapped, &fields));
            let LoweredValue::RecordVec(nested_record) = &fields[0].1 else { panic!("contract retains the inner record") };
            assert!(Arc::ptr_eq(&inner, nested_record));
            let LoweredValue::Module(nested) = &nested_record[0].1 else { panic!("contract retains the nested module") };
            assert!(Arc::ptr_eq(&module, nested));
            let Some(LoweredValue::SharedList(nested_list)) = nested.get("values") else { panic!("nested module retains the list") };
            assert!(Arc::ptr_eq(&list, nested_list));
        });
    }

    #[test]
    fn record_policies_cover_specialized_stats_representations() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let evaluator = Evaluator::new(Vec::new());
            let enums = PreparedWireEnums::default();
            let span = Span::new(crate::source::SourceId::new(0), 0, 0);
            let code = Name::intern("code");
            let subset = Type::Record(BTreeMap::from([(code, Type::Int)]).into());
            let empty = Type::Record(BTreeMap::new().into());
            let complete = Type::Record(BTreeMap::from([
                (Name::intern("blanks"), Type::Int),
                (Name::intern("blobs"), Type::Map(Box::new(Type::Str), Box::new(Type::Int))),
                (code, Type::Int),
                (Name::intern("comments"), Type::Int),
            ]).into());
            let values = [
                LoweredValue::Stats { blanks: 1, code: 2, comments: 3 },
                LoweredValue::StatsBlob(Box::new(super::super::LoweredStatsValue {
                    blanks: 1,
                    blobs: BTreeMap::from([(crate::map_key::MapKey::Str(Arc::from("retained")), LoweredValue::Int(4))]),
                    code: 2,
                    comments: 3,
                })),
            ];
            for raw in values {
                let original = raw.clone();
                let preserved = PreparedSchema::compile_boundary(&subset, &enums, UnknownFields::Preserve)
                    .decode(&evaluator, raw.clone(), "$", span).unwrap();
                assert_eq!(preserved, original);
                let rejected = PreparedSchema::compile_boundary(&subset, &enums, UnknownFields::Reject)
                    .decode(&evaluator, raw.clone(), "$", span).unwrap_err();
                assert_eq!(rejected.kind, "schema");
                assert!(rejected.message.contains("blanks: unexpected field blanks"), "{}", rejected.message);
                let stripped = PreparedSchema::compile_boundary(&subset, &enums, UnknownFields::Strip)
                    .decode(&evaluator, raw.clone(), "$", span).unwrap();
                assert_eq!(stripped, LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(code, LoweredValue::Int(2))])));
                let exact = PreparedSchema::compile_boundary(&complete, &enums, UnknownFields::Reject)
                    .decode(&evaluator, raw.clone(), "$", span).unwrap();
                assert_eq!(exact, original);
                let empty_projection = PreparedSchema::compile_boundary(&empty, &enums, UnknownFields::Strip)
                    .decode(&evaluator, raw.clone(), "$", span).unwrap();
                assert_eq!(empty_projection, LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(Vec::new())));
                let rejected_empty = PreparedSchema::compile_boundary(&empty, &enums, UnknownFields::Reject)
                    .decode(&evaluator, raw.clone(), "$", span).unwrap_err();
                assert!(rejected_empty.message.contains("blanks: unexpected field blanks"), "{}", rejected_empty.message);
                assert_eq!(raw, original);
            }
        });
    }

    #[test]
    fn schema_paths_render_lazily_like_eager_text() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let root = SchemaPath::Text("$");
            let field = SchemaPath::Field(&root, Name::intern("rows"));
            let item = SchemaPath::Index(&field, 3);
            let nested = SchemaPath::Field(&item, Name::intern("label"));
            let key = crate::map_key::MapKey::Str("a\"b".into());
            let keyed = SchemaPath::MapKey(&nested, &key);
            let number = crate::map_key::MapKey::Int(7);
            let flag = crate::map_key::MapKey::Bool(true);
            let wait = crate::map_key::MapKey::Duration(1500);
            assert_eq!(SchemaPath::Index(&root, 0).to_string(), "$[0]");
            assert_eq!(field.to_string(), "rows");
            assert_eq!(nested.to_string(), "rows[3].label");
            assert_eq!(keyed.to_string(), "rows[3].label[\"a\\\"b\"]");
            assert_eq!(SchemaPath::MapKey(&root, &number).to_string(), "$[7]");
            assert_eq!(SchemaPath::MapKey(&root, &flag).to_string(), "$[true]");
            assert_eq!(SchemaPath::MapKey(&root, &wait).to_string(), "$[1500ms]");
        });
    }

    #[test]
    fn list_of_scalar_records_keeps_rows_and_reports_indexed_field_paths() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let span = Span::new(crate::source::SourceId::new(0), 0, 1);
            let evaluator = Evaluator::new(Vec::new());
            let (index, label) = (Name::intern("index"), Name::intern("label"));
            let target = Type::List(Box::new(Type::Record(BTreeMap::from([(index, Type::Int), (label, Type::Str)]).into())));
            let schema = PreparedSchema::compile(&target, &PreparedWireEnums::default());
            let row = |position: i64, text: &str| LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(index, LoweredValue::Int(position)), (label, LoweredValue::Str(text.into()))]));
            let good = LoweredValue::List(vec![row(0, "a"), row(1, "b")]);
            assert_eq!(schema.decode(&evaluator, good.clone(), "$", span).unwrap(), good);
            let bad = LoweredValue::List(vec![row(0, "a"), LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(index, LoweredValue::Str("x".into())), (label, LoweredValue::Str("b".into()))]))]);
            let error = schema.decode(&evaluator, bad, "$", span).unwrap_err();
            assert_eq!(error.message, "schema check failed at $[1].index: expected Int, found Str");
            let short = LoweredValue::List(vec![LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(label, LoweredValue::Str("a".into()))]))]);
            let error = schema.decode(&evaluator, short, "$", span).unwrap_err();
            assert_eq!(error.message, "schema check failed at $[0]: missing required field index");
        });
    }
}
