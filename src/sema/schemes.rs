use super::constants::SchemaExpectation;
use super::types::Type;
use crate::symbol::Name;
use crate::syntax::node::Effect;
use crate::sema::validated::Validation;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct SchemeTypeParameterId(pub(crate) u32);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct SchemeRowParameterId(pub(crate) u32);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SchemeType {
    Ground(Type),
    Parameter(SchemeTypeParameterId),
    List(Box<Self>),
    Map(Box<Self>, Box<Self>),
    Stream(Box<Self>),
    Set(Box<Self>),
    Result(Box<Self>, Box<Self>),
    Optional(Box<Self>),
    Record {
        fields: BTreeMap<Name, Self>,
        tail: SchemeRowTail,
    },
    Union(Vec<Self>),
    Validated(Validation, Box<Self>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SchemeRowTail {
    Closed,
    Parameter(SchemeRowParameterId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SchemeRowParameter {
    pub(crate) id: SchemeRowParameterId,
    pub(crate) lacks: BTreeSet<Name>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SchemeParameter {
    pub(crate) name: Name,
    pub(crate) ty: SchemeType,
    pub(crate) schema_expectation: Option<SchemaExpectation>,
    pub(crate) defaulted: bool,
    pub(crate) rest: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SchemeCallableKind {
    Pure,
    Proc,
    Stream,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TypeScheme {
    kind: SchemeCallableKind,
    type_parameters: Arc<[SchemeTypeParameterId]>,
    row_parameters: Arc<[SchemeRowParameter]>,
    params: Arc<[SchemeParameter]>,
    return_type: SchemeType,
    return_schema: Option<SchemaExpectation>,
    explicit_return: bool,
    effects: Option<Arc<[Effect]>>,
    inferred_effects: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SchemeBuildError {
    RecoveryType,
    UnresolvedType,
    UnresolvedRow,
    RigidVariable,
    InvalidValidatedBase,
    UnboundTypeParameter,
    UnboundRowParameter,
    UnusedTypeParameter,
    UnusedRowParameter,
    DuplicateTypeParameter,
    DuplicateRowParameter,
    RowLacksMismatch,
    GeneralizationNotPure,
}

impl TypeScheme {
    pub(crate) fn new(
        kind: SchemeCallableKind,
        type_parameters: Vec<SchemeTypeParameterId>,
        row_parameters: Vec<SchemeRowParameter>,
        params: Vec<SchemeParameter>,
        return_type: SchemeType,
        return_schema: Option<SchemaExpectation>,
        explicit_return: bool,
        effects: Option<Vec<Effect>>,
        inferred_effects: bool,
    ) -> Result<Self, SchemeBuildError> {
        let type_ids = type_parameters.iter().copied().collect::<BTreeSet<_>>();
        if type_ids.len() != type_parameters.len() {
            return Err(SchemeBuildError::DuplicateTypeParameter);
        }
        let row_ids = row_parameters
            .iter()
            .map(|parameter| parameter.id)
            .collect::<BTreeSet<_>>();
        if row_ids.len() != row_parameters.len() {
            return Err(SchemeBuildError::DuplicateRowParameter);
        }
        let mut used_types = BTreeSet::new();
        let mut used_rows = BTreeSet::new();
        let mut row_requirements = BTreeMap::<SchemeRowParameterId, BTreeSet<Name>>::new();
        for parameter in &params {
            parameter.ty.validate(
                &type_ids,
                &row_ids,
                &mut used_types,
                &mut used_rows,
                &mut row_requirements,
            )?;
        }
        return_type.validate(
            &type_ids,
            &row_ids,
            &mut used_types,
            &mut used_rows,
            &mut row_requirements,
        )?;
        if used_types != type_ids {
            return Err(SchemeBuildError::UnusedTypeParameter);
        }
        if used_rows != row_ids {
            return Err(SchemeBuildError::UnusedRowParameter);
        }
        if row_parameters.iter().any(|parameter| {
            !row_requirements
                .get(&parameter.id)
                .is_some_and(|required| required.is_subset(&parameter.lacks))
        }) {
            return Err(SchemeBuildError::RowLacksMismatch);
        }
        if kind != SchemeCallableKind::Pure
            && (!type_parameters.is_empty() || !row_parameters.is_empty())
        {
            return Err(SchemeBuildError::GeneralizationNotPure);
        }
        Ok(Self {
            kind,
            type_parameters: type_parameters.into(),
            row_parameters: row_parameters.into(),
            params: params.into(),
            return_type,
            return_schema,
            explicit_return,
            effects: effects.map(Arc::from),
            inferred_effects,
        })
    }

    pub(crate) fn kind(&self) -> SchemeCallableKind {
        self.kind
    }

    pub(crate) fn type_parameters(&self) -> &[SchemeTypeParameterId] {
        &self.type_parameters
    }

    pub(crate) fn row_parameters(&self) -> &[SchemeRowParameter] {
        &self.row_parameters
    }

    pub(crate) fn params(&self) -> &[SchemeParameter] {
        &self.params
    }

    pub(crate) fn return_type(&self) -> &SchemeType {
        &self.return_type
    }

    pub(crate) fn return_schema(&self) -> Option<&SchemaExpectation> {
        self.return_schema.as_ref()
    }

    pub(crate) fn explicit_return(&self) -> bool {
        self.explicit_return
    }

    pub(crate) fn effects(&self) -> Option<&[Effect]> {
        self.effects.as_deref()
    }

    pub(crate) fn inferred_effects(&self) -> bool {
        self.inferred_effects
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        use std::mem::size_of;
        let mut bytes = size_of::<Self>();
        bytes = bytes.saturating_add(
            self.type_parameters.len() * size_of::<SchemeTypeParameterId>(),
        );
        bytes = bytes.saturating_add(
            self.row_parameters.len() * size_of::<SchemeRowParameter>(),
        );
        bytes = bytes.saturating_add(self.params.len() * size_of::<SchemeParameter>());
        for parameter in self.params.iter() {
            bytes = bytes.saturating_add(parameter.ty.retained_bytes());
        }
        bytes = bytes.saturating_add(self.return_type.retained_bytes());
        bytes.saturating_add(self.effects.as_ref().map_or(0, |effects| {
            effects.len() * size_of::<Effect>()
        }))
    }
}

impl SchemeType {
    fn validate(
        &self,
        type_ids: &BTreeSet<SchemeTypeParameterId>,
        row_ids: &BTreeSet<SchemeRowParameterId>,
        used_types: &mut BTreeSet<SchemeTypeParameterId>,
        used_rows: &mut BTreeSet<SchemeRowParameterId>,
        row_requirements: &mut BTreeMap<SchemeRowParameterId, BTreeSet<Name>>,
    ) -> Result<(), SchemeBuildError> {
        match self {
            Self::Ground(ty) => validate_ground(ty),
            Self::Parameter(id) => {
                if type_ids.contains(id) {
                    used_types.insert(*id);
                    Ok(())
                } else {
                    Err(SchemeBuildError::UnboundTypeParameter)
                }
            }
            Self::List(ty) | Self::Stream(ty) | Self::Set(ty) | Self::Optional(ty) => {
                ty.validate(type_ids, row_ids, used_types, used_rows, row_requirements)
            }
            Self::Map(key, value) | Self::Result(key, value) => {
                key.validate(type_ids, row_ids, used_types, used_rows, row_requirements)?;
                value.validate(type_ids, row_ids, used_types, used_rows, row_requirements)
            }
            Self::Record { fields, tail } => {
                for ty in fields.values() {
                    ty.validate(type_ids, row_ids, used_types, used_rows, row_requirements)?;
                }
                if let SchemeRowTail::Parameter(id) = tail {
                    if row_ids.contains(id) {
                        used_rows.insert(*id);
                        row_requirements
                            .entry(*id)
                            .or_default()
                            .extend(fields.keys().copied());
                        Ok(())
                    } else {
                        Err(SchemeBuildError::UnboundRowParameter)
                    }
                } else {
                    Ok(())
                }
            }
            Self::Union(types) => {
                for ty in types {
                    ty.validate(type_ids, row_ids, used_types, used_rows, row_requirements)?;
                }
                Ok(())
            }
            Self::Validated(validation, ty) => {
                let valid_base = match validation {
                    Validation::NonEmpty => matches!(ty.as_ref(), Self::List(_)),
                    Validation::RelPath => matches!(ty.as_ref(), Self::Ground(Type::Path)),
                    Validation::Nominal(_) => matches!(ty.as_ref(), Self::Record { .. }),
                    Validation::Range(range) => match ty.as_ref() {
                        Self::Ground(Type::Int) => true,
                        Self::Ground(Type::UInt) => range.low() >= 0,
                        _ => false,
                    },
                };
                if !valid_base {
                    return Err(SchemeBuildError::InvalidValidatedBase);
                }
                ty.validate(type_ids, row_ids, used_types, used_rows, row_requirements)
            }
        }
    }

    fn retained_bytes(&self) -> usize {
        use std::mem::size_of;
        size_of::<Self>()
            + match self {
                Self::Ground(ty) => ty.retained_bytes(),
                Self::Parameter(_) => 0,
                Self::List(ty)
                | Self::Stream(ty)
                | Self::Set(ty)
                | Self::Optional(ty)
                | Self::Validated(_, ty) => ty.retained_bytes(),
                Self::Map(key, value) | Self::Result(key, value) => {
                    key.retained_bytes() + value.retained_bytes()
                }
                Self::Record { fields, .. } => fields
                    .iter()
                    .map(|(name, ty)| name.as_str().len() + ty.retained_bytes())
                    .sum(),
                Self::Union(types) => types.iter().map(Self::retained_bytes).sum(),
            }
    }
}

fn validate_ground(ty: &Type) -> Result<(), SchemeBuildError> {
    if ty.contains_inference() {
        Err(SchemeBuildError::UnresolvedType)
    } else if contains_recovery(ty) {
        Err(SchemeBuildError::RecoveryType)
    } else {
        Ok(())
    }
}

fn contains_recovery(ty: &Type) -> bool {
    match ty {
        Type::Unknown | Type::Invalid => true,
        Type::List(inner)
        | Type::Stream(inner)
        | Type::Set(inner)
        | Type::Optional(inner) => contains_recovery(inner),
        Type::Map(key, value) | Type::Result(key, value) => {
            contains_recovery(key) || contains_recovery(value)
        }
        Type::Record(fields) => fields.values().any(contains_recovery),
        Type::Module(exports) => exports.values().any(|export| match export {
            super::types::ModuleExportType::Value { ty, .. } => contains_recovery(ty),
            super::types::ModuleExportType::Pure { sig, .. }
            | super::types::ModuleExportType::Proc { sig, .. } => {
                contains_recovery(&sig.return_ty)
                    || sig.params.iter().any(|parameter| contains_recovery(&parameter.ty))
            }
        }),
        Type::Union(types) => types.iter().any(contains_recovery),
        Type::Callable(callable) => {
            contains_recovery(&callable.sig.return_ty)
                || callable.sig.params.iter().any(|parameter| contains_recovery(&parameter.ty))
        }
        Type::Validated(validated) => contains_recovery(validated.base()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{SchemeBuildError, SchemeCallableKind, SchemeType, TypeScheme};
    use crate::sema::types::{ModuleExportType, ModuleType, Type};
    use crate::symbol::Name;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn rejects_recovery_ground(ty: Type) {
        assert!(matches!(
            TypeScheme::new(
                SchemeCallableKind::Pure,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                SchemeType::Ground(ty),
                None,
                false,
                Some(Vec::new()),
                false,
            ),
            Err(SchemeBuildError::RecoveryType)
        ));
    }

    #[test]
    fn type_scheme_rejects_recovery_nested_in_sets_and_module_exports() {
        rejects_recovery_ground(Type::Set(Box::new(Type::Unknown)));
        rejects_recovery_ground(Type::Set(Box::new(Type::Invalid)));
        rejects_recovery_ground(Type::Module(Arc::new(ModuleType::open(BTreeMap::from([(
            Name::intern("value"),
            ModuleExportType::Value {
                ty: Type::Unknown,
                optional: false,
            },
        )])))));
    }
}
