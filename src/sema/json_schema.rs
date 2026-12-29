use super::constants::{ConstantRecord, LiteralConstant};
use super::types::Type;
use super::validated::Validation;
use super::wire_enums::PreparedWireEnums;
use crate::map_key::MapKey;
use crate::symbol::Name;
use std::collections::BTreeMap;
use std::sync::Arc;

type Keywords = BTreeMap<Name, LiteralConstant>;

pub(crate) struct NoJsonForm {
    ty: Type,
    steps_outward: Vec<String>,
}

impl NoJsonForm {
    fn within(mut self, step: impl Into<String>) -> Self {
        self.steps_outward.push(step.into());
        self
    }

    pub(crate) fn message(&self) -> String {
        let place = match self.steps_outward.iter().rev().map(String::as_str).collect::<String>() {
            path if path.is_empty() => String::new(),
            path => format!(" at `${path}`"),
        };
        format!("`{}`{place} has no JSON form, so the type has no JSON Schema", self.ty)
    }
}

pub(crate) fn document_type() -> Type {
    Type::Map(Box::new(Type::Str), Box::new(Type::Any))
}

pub(crate) fn json_schema(ty: &Type, enums: &PreparedWireEnums) -> Result<LiteralConstant, NoJsonForm> {
    let document = keywords(ty, enums)?
        .into_iter()
        .map(|(name, value)| (MapKey::Str(Arc::from(name.as_str().as_str())), value))
        .collect();
    Ok(LiteralConstant::Map(Arc::new(document)))
}

fn keywords(ty: &Type, enums: &PreparedWireEnums) -> Result<Keywords, NoJsonForm> {
    let unsupported = || NoJsonForm { ty: ty.clone(), steps_outward: Vec::new() };
    Ok(match ty {
        Type::Any => Keywords::new(),
        Type::Null => typed("null", []),
        Type::Bool => typed("boolean", []),
        Type::Int => typed("integer", []),
        Type::UInt => typed("integer", [("minimum", LiteralConstant::Int(0))]),
        Type::Float => typed("number", []),
        Type::Str => typed("string", []),
        Type::ErasedRecord => typed("object", []),
        Type::Tag(name) => {
            let mapping = enums.mappings.get(name).ok_or_else(unsupported)?;
            let strings = mapping.variants.values().cloned().map(LiteralConstant::Str).collect();
            typed("string", [("enum", list(strings))])
        }
        Type::List(item) => typed("array", [("items", items(item, enums)?)]),
        Type::Set(item) => typed("array", [("items", items(item, enums)?), ("uniqueItems", LiteralConstant::Bool(true))]),
        Type::Map(key, value) => {
            if **key != Type::Str {
                return Err(unsupported());
            }
            let value = keywords(value, enums).map_err(|missing| missing.within("[*]"))?;
            typed("object", [("additionalProperties", object(value))])
        }
        Type::Record(fields) => {
            let mut properties = Keywords::new();
            let mut required = Vec::new();
            for (name, field) in fields.iter() {
                let schema = keywords(field, enums).map_err(|missing| missing.within(format!(".{name}")))?;
                properties.insert(*name, object(schema));
                if !matches!(field, Type::Optional(_)) {
                    required.push(text(&name.as_str()));
                }
            }
            let mut schema = typed("object", [("properties", object(properties))]);
            if !required.is_empty() {
                schema.insert(Name::intern("required"), list(required));
            }
            schema
        }
        Type::Optional(inner) => nullable(keywords(inner, enums)?),
        Type::Union(members) => {
            let members = members.iter().map(|member| Ok(object(keywords(member, enums)?))).collect::<Result<_, _>>()?;
            Keywords::from([(Name::intern("anyOf"), list(members))])
        }
        Type::Validated(validated) => {
            let mut schema = keywords(validated.base(), enums)?;
            match validated.validation() {
                Validation::NonEmpty => {
                    schema.insert(Name::intern("minItems"), LiteralConstant::Int(1));
                }
                Validation::Range(range) => {
                    schema.insert(Name::intern("minimum"), LiteralConstant::Int(range.low()));
                    schema.insert(Name::intern("maximum"), LiteralConstant::Int(range.high()));
                }
                Validation::Nominal(_) => {}
                Validation::RelPath => return Err(unsupported()),
            }
            schema
        }
        Type::BuiltinParameter(_)
        | Type::Inference(_)
        | Type::Unknown
        | Type::Invalid
        | Type::Duration
        | Type::Bytes
        | Type::Digest
        | Type::Regex
        | Type::Path
        | Type::Stream(_)
        | Type::Module(_)
        | Type::DynamicModule
        | Type::Result(..)
        | Type::Status
        | Type::EnvPathList
        | Type::Error
        | Type::ErrorFamily(_)
        | Type::ErrorVariant { .. }
        | Type::ErrorFacet(_)
        | Type::ProcessError
        | Type::Function(_)
        | Type::Command
        | Type::ProcessHandle
        | Type::NetJob
        | Type::FsRoot
        | Type::FsFile
        | Type::SharedMap
        | Type::FsLock
        | Type::FsTree
        | Type::SshSession
        | Type::SqliteDb
        | Type::TcpListener
        | Type::TcpConnection
        | Type::UdpSocket
        | Type::HttpStream| Type::Http2Connection
        | Type::Unit
        | Type::Callable(_)
        | Type::SchemeCallable(_) => return Err(unsupported()),
    })
}

fn items(item: &Type, enums: &PreparedWireEnums) -> Result<LiteralConstant, NoJsonForm> {
    Ok(object(keywords(item, enums).map_err(|missing| missing.within("[]"))?))
}

fn nullable(mut schema: Keywords) -> Keywords {
    if let Some(ty) = schema.get_mut(&Name::intern("type")) {
        if matches!(ty, LiteralConstant::List(_)) || *ty == text("null") {
            return schema;
        }
        *ty = list(vec![ty.clone(), text("null")]);
        if let Some(LiteralConstant::List(strings)) = schema.get_mut(&Name::intern("enum")) {
            Arc::make_mut(strings).push(LiteralConstant::Null);
        }
    } else if let Some(LiteralConstant::List(members)) = schema.get_mut(&Name::intern("anyOf")) {
        Arc::make_mut(members).push(object(typed("null", [])));
    }
    schema
}

fn typed<const N: usize>(ty: &str, keywords: [(&str, LiteralConstant); N]) -> Keywords {
    std::iter::once(("type", text(ty))).chain(keywords).map(|(name, value)| (Name::intern(name), value)).collect()
}

fn text(value: &str) -> LiteralConstant {
    LiteralConstant::Str(Arc::from(value))
}

fn list(values: Vec<LiteralConstant>) -> LiteralConstant {
    LiteralConstant::List(Arc::new(values))
}

fn object(keywords: Keywords) -> LiteralConstant {
    LiteralConstant::Record(Arc::new(ConstantRecord::structural(keywords)))
}
