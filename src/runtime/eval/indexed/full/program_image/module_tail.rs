use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::runtime::eval) struct ModuleImageTail {
    pub(in crate::runtime::eval) tag_variants: Vec<(Name, usize)>,
    pub(in crate::runtime::eval) error_families: Vec<Name>,
}

impl ImageCodec for ModuleImageTail {
    fn put(&self, output: &mut ImageWriter) -> ImageResult<()> {
        self.tag_variants.put(output)?;
        self.error_families.put(output)
    }

    fn take(input: &mut ImageReader<'_>) -> ImageResult<Self> {
        Ok(Self { tag_variants: ImageCodec::take(input)?, error_families: ImageCodec::take(input)? })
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
