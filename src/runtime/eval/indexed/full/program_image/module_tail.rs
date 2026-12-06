use super::*;
use crate::sema::check::{CheckedCallableContract, StaticCallableAlias};
use crate::sema::effects::{CheckedEffects, EffectContract, EffectExpr, EffectSet};
use crate::sema::schemes::{
    CallableMonotype, CallableRequirements, CallableScheme, SchemeEffectParameterId, SchemeParameter, SchemeRowParameter,
    SchemeRowParameterId, SchemeRowTail, SchemeType, SchemeTypeParameterId, TypeScheme,
};

#[derive(Clone, Debug, PartialEq)]
pub(in crate::runtime::eval) struct ModuleImageTail {
    pub(in crate::runtime::eval) exported_functions: Vec<(Name, CallableKind)>,
    pub(in crate::runtime::eval) exported_let_names: Vec<Name>,
    pub(in crate::runtime::eval) export_signatures: Vec<(Name, crate::runtime::eval::ModuleExportSignature)>,
    pub(in crate::runtime::eval) export_callable_aliases: Vec<(Name, StaticCallableAlias)>,
    pub(in crate::runtime::eval) local_schemes: Vec<((Name, CallableKind), Arc<TypeScheme>)>,
    pub(in crate::runtime::eval) qualified_schemes: Vec<(QualifiedName, Arc<TypeScheme>)>,
    pub(in crate::runtime::eval) checked_contracts: Vec<((Option<Name>, Name, CallableKind), CheckedCallableContract)>,
    pub(in crate::runtime::eval) tag_variants: Vec<(Name, usize)>,
    pub(in crate::runtime::eval) error_families: Vec<Name>,
}

image_structs! {
    ModuleImageTail {
        exported_functions, exported_let_names, export_signatures, export_callable_aliases, local_schemes,
        qualified_schemes, checked_contracts, tag_variants, error_families,
    }
    crate::runtime::eval::ModuleExportSignature { kind, sig }
    StaticCallableAlias { name, method_call, signature, kind, definition }
    SchemeRowParameter { id, lacks }
    SchemeParameter { name, ty, schema_expectation, defaulted, rest }
}

image_enums! {
    SchemeRowTail { Closed = 0, Parameter(parameter) = 1 }
}

macro_rules! scheme_binder_ids {
    ($($ty:ty),* $(,)?) => {$(
        impl ImageCodec for $ty {
            fn put(&self, output: &mut ImageWriter) -> ImageResult<()> { self.0.put(output) }
            fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> { Ok(Self(u32::take(input)?)) }
        }
    )*};
}

scheme_binder_ids!(SchemeTypeParameterId, SchemeRowParameterId, SchemeEffectParameterId);

impl<A: ImageCodec, B: ImageCodec, C: ImageCodec> ImageCodec for (A, B, C) {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.0.put(output)?;
        self.1.put(output)?;
        self.2.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok((A::take(input)?, B::take(input)?, C::take(input)?))
    }
}

impl ImageCodec for QualifiedName {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.namespace.put(output)?;
        self.member.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self::new(Name::take(input)?, Name::take(input)?))
    }
}

impl ImageCodec for EffectContract<SchemeEffectParameterId> {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            EffectContract::Unknown => 0u8.put(output),
            EffectContract::Known(expression) => {
                1u8.put(output)?;
                expression.direct().bits().put(output)?;
                expression.variables().map(|(id, mask)| (*id, mask.bits())).collect::<Vec<_>>().put(output)
            }
        }
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        match u8::take(input)? {
            0 => Ok(EffectContract::Unknown),
            1 => {
                let direct = EffectSet::from_bits(u8::take(input)?).ok_or_else(|| ImageError::Malformed("invalid effect bits".into()))?;
                let mut expression = EffectExpr::finite(direct);
                let mut previous = None;
                for (variable, bits) in Vec::<(SchemeEffectParameterId, u8)>::take(input)? {
                    if previous.is_some_and(|previous| previous >= variable) {
                        return malformed("effect parameters are not strictly ordered");
                    }
                    previous = Some(variable);
                    let mask = EffectSet::from_bits(bits).filter(|mask| !mask.is_empty()).ok_or_else(|| ImageError::Malformed("invalid effect mask".into()))?;
                    expression = expression.union(EffectExpr::variable(variable).masked(mask));
                }
                Ok(EffectContract::Known(expression))
            }
            _ => malformed("scheme effect contract tag is invalid"),
        }
    }
}

impl ImageCodec for CheckedEffects {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> { self.contract().put(output) }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> { Ok(Self::from_contract(ImageCodec::take(input)?)) }
}

impl ImageCodec for CallableMonotype {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.params().to_vec().put(output)?;
        self.return_type().put(output)?;
        self.return_schema().cloned().put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self::new(ImageCodec::take(input)?, ImageCodec::take(input)?, ImageCodec::take(input)?))
    }
}

impl ImageCodec for SchemeType {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        match self {
            Self::Ground(ty) => { 0u8.put(output)?; ty.put(output) }
            Self::SchemeCallable(_) => unsupported("a module tail scheme names a scheme callable"),
            Self::Parameter(parameter) => { 2u8.put(output)?; parameter.put(output) }
            Self::Callable { kind, monotype, effects } => { 3u8.put(output)?; kind.put(output)?; monotype.put(output)?; effects.put(output) }
            Self::List(item) => { 4u8.put(output)?; item.put(output) }
            Self::Map(key, value) => { 5u8.put(output)?; key.put(output)?; value.put(output) }
            Self::Stream(item) => { 6u8.put(output)?; item.put(output) }
            Self::Set(item) => { 7u8.put(output)?; item.put(output) }
            Self::Result(value, error) => { 8u8.put(output)?; value.put(output)?; error.put(output) }
            Self::Optional(item) => { 9u8.put(output)?; item.put(output) }
            Self::Record { fields, tail } => { 10u8.put(output)?; fields.put(output)?; tail.put(output) }
            Self::Union(members) => { 11u8.put(output)?; members.put(output) }
            Self::Validated(validation, base) => { 12u8.put(output)?; validation.put(output)?; base.put(output) }
        }
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        input.nested(|input| Ok(match input.u8()? {
            0 => Self::Ground(ImageCodec::take(input)?),
            2 => Self::Parameter(ImageCodec::take(input)?),
            3 => Self::Callable { kind: ImageCodec::take(input)?, monotype: ImageCodec::take(input)?, effects: ImageCodec::take(input)? },
            4 => Self::List(ImageCodec::take(input)?),
            5 => Self::Map(ImageCodec::take(input)?, ImageCodec::take(input)?),
            6 => Self::Stream(ImageCodec::take(input)?),
            7 => Self::Set(ImageCodec::take(input)?),
            8 => Self::Result(ImageCodec::take(input)?, ImageCodec::take(input)?),
            9 => Self::Optional(ImageCodec::take(input)?),
            10 => Self::Record { fields: ImageCodec::take(input)?, tail: ImageCodec::take(input)? },
            11 => Self::Union(ImageCodec::take(input)?),
            12 => Self::Validated(ImageCodec::take(input)?, ImageCodec::take(input)?),
            _ => return malformed("scheme type tag is invalid"),
        }))
    }
}

impl ImageCodec for TypeScheme {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        if self.callable().requirements() != &CallableRequirements::default() {
            return unsupported("a module tail scheme carries callable requirements");
        }
        self.kind().put(output)?;
        self.type_parameters().to_vec().put(output)?;
        self.row_parameters().to_vec().put(output)?;
        self.params().to_vec().put(output)?;
        self.return_type().put(output)?;
        self.return_schema().cloned().put(output)?;
        self.explicit_return().put(output)?;
        self.effects().put(output)?;
        self.inferred_effects().put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let kind = ImageCodec::take(input)?;
        let callable = CallableScheme::new(
            ImageCodec::take(input)?, ImageCodec::take(input)?, ImageCodec::take(input)?, ImageCodec::take(input)?,
            ImageCodec::take(input)?, ImageCodec::take(input)?, CallableRequirements::default(),
        ).map_err(|error| ImageError::Malformed(format!("module tail scheme is invalid: {error:?}")))?;
        let effects = ImageCodec::take(input)?;
        let inferred = ImageCodec::take(input)?;
        Self::with_callable(kind, Arc::new(callable), effects, inferred)
            .map_err(|error| ImageError::Malformed(format!("module tail scheme is invalid: {error:?}")))
    }
}

impl ImageCodec for CheckedCallableContract {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        let Some((scheme, identities)) = self.image_parts() else {
            return unsupported("a module tail contract carries scheme callables");
        };
        scheme.put(output)?;
        identities.put(output)
    }
    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        let scheme = ImageCodec::take(input)?;
        let identities = ImageCodec::take(input)?;
        let owner = SymbolOwner::current().map_or_else(|| malformed("module tail contracts decode without a symbol owner"), Ok)?;
        Ok(Self::from_image_parts(scheme, owner, identities))
    }
}

pub(super) struct TailIdentities(usize, usize, usize);

impl TailIdentities {
    pub(super) fn of(output: &ImageWriter) -> Self {
        Self(output.type_ids.len(), output.effect_ids.len(), output.owners.len())
    }

    pub(super) fn unchanged(&self, output: &ImageWriter) -> ImageResult<()> {
        if (self.0, self.1, self.2) == (output.type_ids.len(), output.effect_ids.len(), output.owners.len()) {
            Ok(())
        } else {
            unsupported("the module tail names checker identities")
        }
    }
}
