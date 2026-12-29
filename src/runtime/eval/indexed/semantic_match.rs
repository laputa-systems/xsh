//! Whether a runtime value fits a semantic type without materializing it.
//!
//! `Type` trees cost a map node and a box per nested child; a ground check
//! that materializes each type it sees pays that once per distinct type. This
//! walk reads the same type from the semantic pool and answers the same
//! question for the tags it covers. Any tag or limit it does not cover is
//! reported as `None` so the caller takes the materializing path and its
//! exact rules and errors.

use super::semantic::{SemanticPools, TypeTag};
use super::{IrVerifyError, TypeId};
use crate::runtime::eval::type_view::ValueView;
use crate::runtime::eval::LoweredValue;
use crate::sema::types::{CallableKind, Type};
use crate::sema::validated::{IntRange, Validation};
use crate::symbol::{Name, Symbol};
use std::cell::Cell;

const MAX_TYPE_DEPTH: usize = crate::sema::constraints::MAX_TYPE_DEPTH;
const MAX_TYPE_SIZE: usize = crate::sema::constraints::MAX_TYPE_SIZE;

struct SemanticFit<'a> {
    semantic: &'a SemanticPools,
    unsupported: Cell<bool>,
    work: Cell<usize>,
}

/// Whether `value` fits the semantic type `id`, or `None` when the type uses
/// a tag or a limit this walk does not cover.
pub(in crate::runtime::eval) fn value_fits_semantic_type(
    value: ValueView<'_>,
    semantic: &SemanticPools,
    id: TypeId,
) -> Result<Option<bool>, IrVerifyError> {
    let fit = SemanticFit { semantic, unsupported: Cell::new(false), work: Cell::new(0) };
    let accepted = fit.fits(value, id, 0)?;
    if fit.unsupported.get() {
        return Ok(None);
    }
    Ok(Some(accepted))
}

impl SemanticFit<'_> {
    fn unsupported(&self) -> bool {
        self.unsupported.set(true);
        false
    }

    fn child(&self, raw: u32) -> Result<TypeId, IrVerifyError> {
        TypeId::from_raw(raw).ok_or_else(|| IrVerifyError::new("type child id is invalid"))
    }

    fn fits(&self, value: ValueView<'_>, id: TypeId, depth: usize) -> Result<bool, IrVerifyError> {
        let work = self.work.get() + 1;
        if depth > MAX_TYPE_DEPTH || work > MAX_TYPE_SIZE {
            return Ok(self.unsupported());
        }
        self.work.set(work);
        let tag = self.semantic.type_tag(id)?;
        if matches!(value, ValueView::Key(_))
            && !matches!(
                tag,
                TypeTag::Str
                    | TypeTag::Int
                    | TypeTag::UInt
                    | TypeTag::Bool
                    | TypeTag::Bytes
                    | TypeTag::Path
                    | TypeTag::Duration
                    | TypeTag::Any
            )
        {
            return Ok(false);
        }
        let data = self.semantic.type_payload(id)?;
        match tag {
            TypeTag::Any => Ok(true),
            TypeTag::UInt => Ok(value.integer().is_some_and(|found| found >= 0)),
            TypeTag::Null => Ok(value.scalar_type() == Some(Type::Null)),
            TypeTag::Bool => Ok(value.scalar_type() == Some(Type::Bool)),
            TypeTag::Int => Ok(value.scalar_type() == Some(Type::Int)),
            TypeTag::Float => Ok(value.scalar_type() == Some(Type::Float)),
            TypeTag::Duration => Ok(value.scalar_type() == Some(Type::Duration)),
            TypeTag::Str => Ok(value.scalar_type() == Some(Type::Str)),
            TypeTag::Bytes => Ok(value.scalar_type() == Some(Type::Bytes)),
            TypeTag::Digest => Ok(value.scalar_type() == Some(Type::Digest)),
            TypeTag::FsTree => Ok(value.scalar_type() == Some(Type::FsTree)),
            TypeTag::Regex => Ok(value.scalar_type() == Some(Type::Regex)),
            TypeTag::Path => Ok(value.scalar_type() == Some(Type::Path)),
            TypeTag::Status => Ok(value.scalar_type() == Some(Type::Status)),
            TypeTag::ProcessError => Ok(value.scalar_type() == Some(Type::ProcessError)),
            TypeTag::Command => Ok(value.scalar_type() == Some(Type::Command)),
            TypeTag::ProcessHandle => Ok(value.scalar_type() == Some(Type::ProcessHandle)),
            TypeTag::NetJob => Ok(value.scalar_type() == Some(Type::NetJob)),
            TypeTag::FsRoot => Ok(value.scalar_type() == Some(Type::FsRoot)),
            TypeTag::FsFile => Ok(value.scalar_type() == Some(Type::FsFile)),
            TypeTag::SharedMap => Ok(value.scalar_type() == Some(Type::SharedMap)),
            TypeTag::FsLock => Ok(value.scalar_type() == Some(Type::FsLock)),
            TypeTag::SshSession => Ok(value.scalar_type() == Some(Type::SshSession)),
            TypeTag::SqliteDb => Ok(value.scalar_type() == Some(Type::SqliteDb)),
            TypeTag::TcpListener => Ok(value.scalar_type() == Some(Type::TcpListener)),
            TypeTag::TcpConnection => Ok(value.scalar_type() == Some(Type::TcpConnection)),
            TypeTag::UdpSocket => Ok(value.scalar_type() == Some(Type::UdpSocket)),
            TypeTag::HttpStream => Ok(value.scalar_type() == Some(Type::HttpStream)),
            TypeTag::Http2Connection => Ok(value.scalar_type() == Some(Type::Http2Connection)),
            TypeTag::Unit => Ok(value.scalar_type() == Some(Type::Unit)),
            TypeTag::Tag => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                Ok(value.scalar_type() == Some(Type::Tag(name)))
            }
            TypeTag::Function => {
                let Some(kind) = CallableKind::from_encoded(data.lhs) else {
                    return Err(IrVerifyError::new("function kind is invalid"));
                };
                Ok(value.scalar_type() == Some(Type::Function(kind)))
            }
            TypeTag::Error => Ok(matches!(value.scalar_type(), Some(Type::Error | Type::ProcessError))),
            TypeTag::ErrorFamily => {
                let family = Name::from_symbol(Symbol::from_raw(data.lhs));
                Ok(value.error().is_some_and(|error| {
                    crate::runtime::value::error_family_matches(error.family_identity(), family)
                }))
            }
            TypeTag::ErrorVariant => {
                let family = Name::from_symbol(Symbol::from_raw(data.lhs));
                let variant = Name::from_symbol(Symbol::from_raw(data.rhs));
                Ok(value.error().is_some_and(|error| {
                    crate::runtime::value::error_family_matches(error.family_identity(), family)
                        && error.variant_name() == variant
                }))
            }
            TypeTag::ErrorFacet => {
                let facet = Name::from_symbol(Symbol::from_raw(data.lhs));
                Ok(value.error().is_some_and(|error| {
                    facet.with_str(|facet| error.facets.iter().any(|value| value == facet))
                }))
            }
            TypeTag::EnvPathList => Ok(value.environment_path_snapshot().is_some()),
            TypeTag::ErasedRecord => Ok(value.is_record()),
            TypeTag::DynamicModule => Ok(value.module_len().is_some()),
            TypeTag::Module | TypeTag::ExactModule => Ok(self.unsupported()),
            TypeTag::List => {
                let item = self.child(data.lhs)?;
                if let ValueView::Lowered(LoweredValue::DenseList(dense)) = value {
                    if dense.has_int()
                        && !self.fits(ValueView::Lowered(&LoweredValue::Int(0)), item, depth + 1)?
                    {
                        return Ok(false);
                    }
                    if dense.has_null()
                        && !self.fits(ValueView::Lowered(&LoweredValue::Null), item, depth + 1)?
                    {
                        return Ok(false);
                    }
                    return Ok(true);
                }
                self.all_list(value, item, depth)
            }
            TypeTag::Map => {
                let key = self.child(data.lhs)?;
                let item = self.child(data.rhs)?;
                if value.map_fields() {
                    if self.semantic.type_tag(key)? != TypeTag::Str {
                        return Ok(false);
                    }
                    return self.all_record_values(value, item, depth);
                }
                let error = std::cell::RefCell::new(None);
                let accepted = value.all_map(|found, value| {
                    self.fits(ValueView::Key(found), key, depth + 1).unwrap_or_else(|failure| {
                        error.borrow_mut().replace(failure);
                        false
                    }) && self.fits(value, item, depth + 1).unwrap_or_else(|failure| {
                        error.borrow_mut().replace(failure);
                        false
                    })
                });
                match error.into_inner() {
                    Some(failure) => Err(failure),
                    None => Ok(accepted),
                }
            }
            TypeTag::Set => {
                let item = self.child(data.lhs)?;
                let Some(items) = value.set() else { return Ok(false); };
                for key in items {
                    if !self.fits(ValueView::Key(key.as_ref()), item, depth + 1)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            TypeTag::Stream => Ok(value.stream().is_some()),
            TypeTag::Record => {
                let (names, types) = self.semantic.record_fields(id)?;
                if !value.is_record() {
                    return Ok(false);
                }
                for (name, raw) in names.iter().copied().zip(types.iter().copied()) {
                    let field_type = self.child(raw)?;
                    let Some(field) = value.field(name) else { return Ok(false); };
                    if !self.fits(field, field_type, depth + 1)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            TypeTag::Optional => {
                if value.scalar_type() == Some(Type::Null) {
                    return Ok(true);
                }
                let inner = self.child(data.lhs)?;
                self.fits(value, inner, depth + 1)
            }
            TypeTag::Result => {
                let (ok, error) = (self.child(data.lhs)?, self.child(data.rhs)?);
                let Some((success, inner)) = value.result() else { return Ok(false); };
                self.fits(inner, if success { ok } else { error }, depth + 1)
            }
            TypeTag::Union => {
                for raw in self.semantic.union_members(id)?.iter().copied() {
                    let member = self.child(raw)?;
                    if self.fits(value, member, depth + 1)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            TypeTag::Validated => {
                let Some(validation) = Validation::from_code(data.rhs) else {
                    return Err(IrVerifyError::new("validated type names no validation"));
                };
                let base = self.child(data.lhs)?;
                if !self.validation_base_supported(validation, base)? {
                    return Ok(self.unsupported());
                }
                Ok(self.fits(value, base, depth + 1)? && value.passes(validation))
            }
            TypeTag::Nominal => {
                let base = self.child(data.lhs)?;
                if self.semantic.type_tag(base)? != TypeTag::Record {
                    return Ok(self.unsupported());
                }
                self.fits(value, base, depth + 1)
            }
            TypeTag::Bounded => {
                let (low, high) = self.semantic.bounds(id)?;
                let Some(range) = IntRange::new(low, high) else {
                    return Ok(self.unsupported());
                };
                let base = self.child(data.lhs)?;
                let supported = match self.semantic.type_tag(base)? {
                    TypeTag::Int => true,
                    TypeTag::UInt => range.low() >= 0,
                    _ => false,
                };
                if !supported {
                    return Ok(self.unsupported());
                }
                Ok(self.fits(value, base, depth + 1)? && value.passes(Validation::Range(range)))
            }
            TypeTag::Callable => {
                let kind = self.semantic.typed_callable_kind(id)?;
                Ok(kind != CallableKind::Stream && value.scalar_type() == Some(Type::Function(kind)))
            }
            TypeTag::SchemeCallable => Ok(false),
        }
    }

    fn validation_base_supported(
        &self,
        validation: Validation,
        base: TypeId,
    ) -> Result<bool, IrVerifyError> {
        let tag = self.semantic.type_tag(base)?;
        Ok(match validation {
            Validation::NonEmpty => tag == TypeTag::List,
            Validation::RelPath => tag == TypeTag::Path,
            Validation::Nominal(_) => tag == TypeTag::Record,
            Validation::Range(range) => match tag {
                TypeTag::Int => true,
                TypeTag::UInt => range.low() >= 0,
                _ => false,
            },
        })
    }

    fn all_list(&self, value: ValueView<'_>, item: TypeId, depth: usize) -> Result<bool, IrVerifyError> {
        let error = std::cell::RefCell::new(None);
        let accepted = value.all_list(|element| {
            self.fits(element, item, depth + 1).unwrap_or_else(|failure| {
                error.borrow_mut().replace(failure);
                false
            })
        });
        match error.into_inner() {
            Some(failure) => Err(failure),
            None => Ok(accepted),
        }
    }

    fn all_record_values(&self, value: ValueView<'_>, item: TypeId, depth: usize) -> Result<bool, IrVerifyError> {
        let error = std::cell::RefCell::new(None);
        let accepted = value.all_record_values(|element| {
            self.fits(element, item, depth + 1).unwrap_or_else(|failure| {
                error.borrow_mut().replace(failure);
                false
            })
        });
        match error.into_inner() {
            Some(failure) => Err(failure),
            None => Ok(accepted),
        }
    }
}
