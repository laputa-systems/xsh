use super::{
    LoweredRunArg, LoweredRunArgKind, LoweredRunEnv, LoweredRunOption, LoweredRunOperands,
    LoweredRunRedirection, LoweredRunPipelineSegment, LoweredRunTailOperand,
    LoweredProcessCommandArgv, LoweredRunCapture, LoweredSpawnRun,
    LoweredTypeCheck, LoweredValueCheck, ScanBytes, ScanCheck, ScanCondition, LoweredCallArg, LoweredFmtPart,
    LoweredRecordEntry, LoweredAssignStep, LoweredCompTarget, LoweredCompQualifier,
    LoweredErrorExpr,
    LoweredPipelineStage,
};

use super::{
    Arc, BuildBoolId, BuildExprId, BuildIntId, BuildPatternId, BuildStmtId,
    Cell, OnceCell, DurationValue, FloatValue, FormatSpec, FullCodec, FullCursor, FullDecoder, RefCell,
    FullExecution, FullStore, FunctionName, HashAlgorithm, IrBlockId, IrFunctionId,
    IrVerifyError, LoweredFunctionKey, LoweredModuleExport,
    LoweredStrPredicate, LoweredTopLevelSlot, LoweredType, LoweredValue, Name,
    NameText, PathValue, PreparedConstantValue, QualifiedName, RedirectionKind, RegexValue,
    ReduceByOp, RunKind, Span, Type, TypeId,
};
use super::schema::InstructionKind;
use crate::syntax::node::FormatSpecKind;
use std::marker::PhantomData;

/// The verified store and owner of a borrowed field. No verifier traversal
/// state is retained or rebuilt while execution reads its operands.
#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct DecodeContext<'a> {
    pub(super) store: &'a FullStore,
    owner: u32,
    start: usize,
    end: usize,
    slots: u32,
    verified: bool,
}

impl<'a> DecodeContext<'a> {
    pub(super) fn new<'e>(execution: &'e FullExecution<'_>) -> DecodeContext<'e> {
        DecodeContext {
            store: execution.store(),
            owner: execution.owner,
            start: execution.instruction_range.start,
            end: execution.instruction_range.end,
            slots: execution.slot_count,
            verified: execution.verified,
        }
    }

    /// The context of `payload`'s own store and proof, so that reading it
    /// under another program's execution cannot index an unrelated store.
    #[inline(always)]
    pub(super) fn for_payload(execution: &'a FullExecution<'_>, payload: &super::FullPayload<'a>) -> Self {
        Self {
            store: payload.store,
            owner: execution.owner,
            start: execution.instruction_range.start,
            end: execution.instruction_range.end,
            slots: execution.slot_count,
            verified: payload.cursor.verified,
        }
    }

    pub(super) fn from_decoder(decoder: &FullDecoder<'a>) -> Self {
        Self {
            store: decoder.store,
            owner: decoder.owner,
            start: decoder.instruction_range.start,
            end: decoder.instruction_range.end,
            slots: decoder.slot_count,
            verified: decoder.verified,
        }
    }

    fn decoder(self) -> FullDecoder<'a> {
        FullDecoder {
            unavailable_slot: None,
            store: self.store,
            owner: self.owner,
            instruction_range: self.start..self.end,
            instruction_states: None,
            borrowed_instruction_parents: None,
            producer_prefix: None,
            instruction_proof: None,
            block_states: None,
            slot_count: self.slots,
            pattern_ceiling: Cell::new(usize::MAX),
            local_immutable_lets: RefCell::default(),
            binding_identity_stack: OnceCell::new(),
            binding_identity_types: OnceCell::new(),
            proven_callable_writers: RefCell::default(),
            decoded_views: super::DecodedViews::default(),
            function_signature_index: None,
            return_analysis: RefCell::default(),
            reads_outer_slots: false,
        prepared_constant_work: Cell::new(0),
            verified: self.verified,
        }
    }

    #[inline(always)]
    fn block(
        self,
        input: &mut FullCursor<'_>,
        expected_flags: u8,
    ) -> Result<(IrBlockId, FullCursor<'a>), IrVerifyError> {
        let raw = input.raw()?;
        if self.verified {
            // SAFETY: structure(BlockIds): block ids a verified decoder reads are nonzero.
            let id = unsafe { IrBlockId::from_raw(raw).unwrap_unchecked() };
            // SAFETY: structure(BlockIds): block ids a verified decoder reads are in bounds of the block column.
            let block = unsafe { *self.store.blocks.get_unchecked(id.index()) };
            debug_assert!(block.owner == super::IR_NONE || block.owner == self.owner);
            debug_assert_eq!(block.flags & super::BLOCK_SEQUENCE_KIND_MASK, expected_flags);
            debug_assert_eq!(block.result, super::IR_NONE);
            return Ok((
                id,
                // SAFETY: structure(PayloadRanges): every block payload range lies inside the word table.
                FullCursor::verified(unsafe { self.store.payload_unchecked(block.instructions) }),
            ));
        }
        let id = IrBlockId::from_raw(raw)
            .ok_or_else(|| IrVerifyError::new("full IR block id is invalid"))?;
        let block = self
            .store
            .blocks
            .get(id.index())
            .copied()
            .ok_or_else(|| IrVerifyError::new("full IR block id is out of bounds"))?;
        if block.owner != super::IR_NONE && block.owner != self.owner {
            return Err(IrVerifyError::new(
                "full IR block belongs to another executable owner",
            ));
        }
        if block.flags & super::BLOCK_SEQUENCE_KIND_MASK != expected_flags {
            return Err(IrVerifyError::new("full IR block kind is invalid"));
        }
        if block.result != super::IR_NONE {
            return Err(IrVerifyError::new(
                "full IR statement/list block has an unexpected result",
            ));
        }
        Ok((id, FullCursor::new(self.store.payload(block.instructions)?)))
    }

    /// Opens a tagged stage row without materializing its stored payload.
    pub(super) fn stage_payload(
        self,
        raw: u32,
    ) -> Result<(super::FullStageTag, FullCursor<'a>), IrVerifyError> {
        let index = raw as usize;
        let tag = self.store.stages.get(index).copied()
            .ok_or_else(|| IrVerifyError::new("pipeline stage id is out of bounds"))?;
        let data = self.store.stage_data.get(index).copied()
            .ok_or_else(|| IrVerifyError::new("pipeline stage id is out of bounds"))?;
        Ok((tag, FullCursor::new(self.store.payload(data.range())?)))
    }
}

pub(in crate::runtime::eval) trait BorrowCodec: FullCodec {
    type View<'a>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError>;
}

/// Executable instruction identities carry their operand category and borrow
/// the program that owns the referenced instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct InstructionId<'a, const KIND: u8> {
    raw: u32,
    program: PhantomData<&'a FullStore>,
}

impl<const KIND: u8> InstructionId<'_, KIND> {
    pub(in crate::runtime::eval) fn raw(self) -> u32 { self.raw }
}

pub(in crate::runtime::eval) type ExprInstructionId<'a> =
    InstructionId<'a, { InstructionKind::Expr as u8 }>;
pub(in crate::runtime::eval) type StmtInstructionId<'a> =
    InstructionId<'a, { InstructionKind::Stmt as u8 }>;
pub(in crate::runtime::eval) type IntInstructionId<'a> =
    InstructionId<'a, { InstructionKind::Int as u8 }>;
pub(in crate::runtime::eval) type BoolInstructionId<'a> =
    InstructionId<'a, { InstructionKind::Bool as u8 }>;

/// A stage identity remains tied to the program that supplied its borrowed view.
#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct StageId<'a> {
    raw: u32,
    program: PhantomData<&'a super::FullStore>,
}

impl StageId<'_> {
    pub(in crate::runtime::eval) fn raw(self) -> u32 { self.raw }
}

/// Pairing the identity with its decoded row avoids decoding a stage twice.
pub(in crate::runtime::eval) struct StageRef<'a> {
    pub(in crate::runtime::eval) id: StageId<'a>,
    pub(in crate::runtime::eval) view: super::StageView<'a>,
}

impl<'a> StageRef<'a> {
    pub(super) fn new(raw: u32, view: super::StageView<'a>) -> Self {
        StageRef {
            id: StageId { raw, program: PhantomData },
            view,
        }
    }
}

macro_rules! instruction_id {
    ($build:ty, $kind:ident, $view:ident) => {
        impl BorrowCodec for $build {
            type View<'a> = $view<'a>;
            #[inline(always)]
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                let raw = input.raw()?;
                if context.verified {
                    let index = raw as usize;
                    debug_assert!((context.start..context.end).contains(&index));
                    debug_assert_eq!(context.store.tags.get(index).map(|t| t.kind()), Some(InstructionKind::$kind));
                    return Ok(InstructionId { raw, program: PhantomData });
                }
                let index = raw as usize;
                if !(context.start..context.end).contains(&index) {
                    return Err(IrVerifyError::new("full IR instruction belongs to another function"));
                }
                let tag = context.store.tags.get(index)
                    .ok_or_else(|| IrVerifyError::new("full IR instruction is out of bounds"))?;
                if tag.kind() != InstructionKind::$kind {
                    return Err(IrVerifyError::new("full IR instruction tag has the wrong category"));
                }
                Ok(InstructionId { raw, program: PhantomData })
            }
        }
    };
}
instruction_id!(BuildExprId, Expr, ExprInstructionId);
impl BorrowCodec for crate::runtime::eval::IndexOperand<BuildExprId> {
    type View<'a> = crate::runtime::eval::IndexOperand<ExprInstructionId<'a>>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self::View<'a>, IrVerifyError> {
        match input.raw()? {
            0 => Ok(crate::runtime::eval::IndexOperand::Ordinary(BuildExprId::borrow(context, input)?)),
            1 => Ok(crate::runtime::eval::IndexOperand::NegativeLiteral(crate::runtime::eval::EndDistance::borrow(context, input)?)),
            _ => Err(IrVerifyError::new("index operand kind is invalid")),
        }
    }
}

instruction_id!(BuildStmtId, Stmt, StmtInstructionId);
instruction_id!(BuildIntId, Int, IntInstructionId);
instruction_id!(BuildBoolId, Bool, BoolInstructionId);

/// A pattern identity is distinct from an instruction or a literal identity.
#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct PatternId<'a> {
    raw: u32,
    #[cfg(test)]
    store: &'a FullStore,
    #[cfg(not(test))]
    store: PhantomData<&'a FullStore>,
}
impl PatternId<'_> {
    pub(in crate::runtime::eval) fn raw(self) -> u32 { self.raw }

    #[cfg(test)]
    pub(super) fn raw_for_store(self, store: &FullStore) -> Result<u32, IrVerifyError> {
        if !std::ptr::eq(self.store, store) {
            return Err(IrVerifyError::new("pattern identity belongs to another program"));
        }
        Ok(self.raw)
    }
}
impl BorrowCodec for BuildPatternId {
    type View<'a> = PatternId<'a>;
    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        let raw = input.raw()?;
        if !context.verified {
            context.store.patterns.get(raw as usize)
                .ok_or_else(|| IrVerifyError::new("pattern id is out of bounds"))?;
        } else {
            debug_assert!((raw as usize) < context.store.patterns.len());
        }
        Ok(PatternId {
            raw,
            #[cfg(test)]
            store: context.store,
            #[cfg(not(test))]
            store: PhantomData,
        })
    }
}

impl BorrowCodec for usize {
    type View<'a> = Self;

    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        if context.verified {
            let slot = input.raw()? as usize;
            debug_assert!(slot < context.slots as usize);
            return Ok(slot);
        }
        input.slot(context.slots)
    }
}

impl BorrowCodec for Span {
    type View<'a> = Self;

    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        let raw = input.raw()?;
        if context.verified {
            // SAFETY: structure(Locations): every payload location id is in bounds of both location columns.
            return Ok(unsafe { context.store.verified_span(raw) });
        }
        context.store.span(raw)
    }
}

impl BorrowCodec for i64 {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        let low = input.raw()? as u64;
        let high = input.raw()? as u64;
        Ok((low | (high << 32)) as i64)
    }
}

impl BorrowCodec for u64 {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        let low = input.raw()? as u64;
        let high = input.raw()? as u64;
        Ok(low | (high << 32))
    }
}

impl BorrowCodec for FloatValue {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        Ok(Self(f64::from_bits(u64::borrow(context, input)?)))
    }
}

impl BorrowCodec for DurationValue {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        Ok(Self { millis: u64::borrow(context, input)? })
    }
}

impl BorrowCodec for QualifiedName {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        Ok(Self::new(Name::borrow(context, input)?, Name::borrow(context, input)?))
    }
}

impl BorrowCodec for LoweredStrPredicate {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        match input.raw()? {
            0 => Ok(Self::StartsWith),
            1 => Ok(Self::EndsWith),
            _ => Err(IrVerifyError::new("string predicate is invalid")),
        }
    }
}

impl BorrowCodec for ReduceByOp {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        match input.raw()? {
            0 => Ok(Self::Sum),
            1 => Ok(Self::Min),
            2 => Ok(Self::Max),
            _ => Err(IrVerifyError::new("reduce-by operation is invalid")),
        }
    }
}

impl BorrowCodec for HashAlgorithm {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        match input.raw()? {
            0 => Ok(Self::Md5),
            1 => Ok(Self::Sha1),
            2 => Ok(Self::Sha256),
            3 => Ok(Self::Sha512),
            _ => Err(IrVerifyError::new("hash algorithm is invalid")),
        }
    }
}

impl BorrowCodec for FormatSpec {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        let kind = match input.raw()? {
            0 => FormatSpecKind::RightAlign,
            1 => FormatSpecKind::LeftAlign,
            2 => FormatSpecKind::ZeroPad,
            _ => return Err(IrVerifyError::new("format specifier kind is invalid")),
        };
        Ok(Self { kind, width: input.raw()? as usize })
    }
}

impl BorrowCodec for crate::runtime::eval::EndDistance {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        Self::new(input.raw()?)
            .ok_or_else(|| IrVerifyError::new("an index from the end counts from one"))
    }
}

impl BorrowCodec for crate::syntax::arena::UnknownFields {
    type View<'a> = Self;
    #[inline(always)]
    fn borrow<'a>(_context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self, IrVerifyError> {
        match input.raw()? {
            0 => Ok(Self::Preserve),
            1 => Ok(Self::Reject),
            2 => Ok(Self::Strip),
            _ => Err(IrVerifyError::new("unknown-field policy is invalid")),
        }
    }
}

macro_rules! text_field {
    ($($ty:ty),* $(,)?) => {$(
        impl BorrowCodec for $ty {
            type View<'a> = &'a str;
            #[inline(always)]
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                let raw = input.raw()?;
                if context.verified {
                    // SAFETY: structure(Strings): every payload string id is in bounds of a UTF-8 string pool.
                    return Ok(unsafe { context.store.verified_string(raw) });
                }
                context.store.string(raw)
            }
        }
    )*};
}
text_field!(Arc<str>, NameText, String);

macro_rules! bytes_field {
    ($($ty:ty),* $(,)?) => {$(
        impl BorrowCodec for $ty {
            type View<'a> = &'a [u8];
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                context.store.bytes(input.raw()?)
            }
        }
    )*};
}
bytes_field!(Arc<[u8]>, Vec<u8>, PathValue);

macro_rules! pool_field {
    ($ty:ty, $field:ident, $value:ty, $message:literal) => {
        impl BorrowCodec for $ty {
            type View<'a> = &'a $value;
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                context.store.$field.get(input.raw()? as usize)
                    .ok_or_else(|| IrVerifyError::new($message))
            }
        }
    };
}
pool_field!(RegexValue, prepared_regexes, RegexValue, "prepared regex is out of bounds");
pool_field!(PreparedConstantValue, prepared_constants, PreparedConstantValue<super::TypeId>, "prepared constant is out of bounds");
pool_field!(Arc<crate::runtime::eval::ModuleCallPlan>, prepared_module_call_plans, Arc<crate::runtime::eval::ModuleCallPlan>, "prepared module call plan is out of bounds");
pool_field!(Arc<crate::sema::wire_enums::WireEnumMapping>, wire_enums, Arc<crate::sema::wire_enums::WireEnumMapping>, "wire enum mapping is out of bounds");
pool_field!(Arc<super::super::super::require::PreparedSchema>, prepared_schemas, Arc<super::super::super::require::PreparedSchema>, "prepared schema is out of bounds");

/// A semantic type is read from its indexed pool when its consumer needs the
/// type's behavior; decoding its identity does not reconstruct a `Type` tree.
#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct TypeRef<'a> {
    pub(in crate::runtime::eval) id: TypeId,
    store: &'a FullStore,
}
impl TypeRef<'_> {
    pub(in crate::runtime::eval) fn materialize(self) -> Result<Type, IrVerifyError> {
        self.store.semantic.to_type(self.id)
    }

    /// Driver execution needs a lowered runtime kind after validation has borrowed its type ID.
    pub(in crate::runtime::eval) fn materialize_lowered(self) -> Result<LoweredType, IrVerifyError> {
        super::lowered_type_from_type(&self.materialize()?)
    }
}
impl<'a> TypeRef<'a> {
    pub(in crate::runtime::eval) fn retained(self) -> Result<&'a Type, IrVerifyError> {
        self.store.checked_types.get(self.store.semantic.type_count(), self.id.index(), || self.materialize().map(Arc::new)).map(Arc::as_ref)
    }

    /// Whether a runtime value fits this semantic type, answered from the
    /// semantic pool without materializing a `Type`; `None` when the walk
    /// leaves the type to `retained()` and the `Type` rules.
    pub(in crate::runtime::eval) fn value_fits(
        self,
        value: crate::runtime::eval::type_view::ValueView<'_>,
    ) -> Result<Option<bool>, IrVerifyError> {
        super::super::semantic_match::value_fits_semantic_type(value, &self.store.semantic, self.id)
    }

    /// Whether `unvalidated()` of this type is a list: the tags a validated,
    /// nominal or bounded wrapper strips before the base type.
    pub(in crate::runtime::eval) fn unvalidated_is_list(self) -> Result<bool, IrVerifyError> {
        use super::super::semantic::TypeTag;
        let mut id = self.id;
        loop {
            match self.store.semantic.type_tag(id)? {
                TypeTag::List => return Ok(true),
                TypeTag::Validated | TypeTag::Nominal | TypeTag::Bounded => {
                    let base = self.store.semantic.type_payload(id)?.lhs;
                    id = TypeId::from_raw(base)
                        .ok_or_else(|| IrVerifyError::new("type child id is invalid"))?;
                }
                _ => return Ok(false),
            }
        }
    }

    /// Whether materializing this type yields `Type::Int` or `Type::Bool`.
    /// Only the raw `Int` and `Bool` tags materialize to those scalars;
    /// wrapped, bounded and nominal types materialize to `Type::Validated`.
    pub(in crate::runtime::eval) fn is_int_or_bool(self) -> bool {
        use super::super::semantic::TypeTag;
        matches!(self.store.semantic.type_tag(self.id), Ok(TypeTag::Int | TypeTag::Bool))
    }

    /// The field names of a record type whose every field type is `Int`,
    /// read from the semantic pool without materializing the record tree.
    pub(in crate::runtime::eval) fn integer_record_names(self) -> Result<smallvec::SmallVec<[Name; 8]>, IrVerifyError> {
        use super::super::semantic::TypeTag;
        if self.store.semantic.type_tag(self.id)? != TypeTag::Record {
            return Err(IrVerifyError::new("record literal type is not a record"));
        }
        let (names, types) = self.store.semantic.record_fields(self.id)?;
        for raw in types {
            let id = TypeId::from_raw(*raw).ok_or_else(|| IrVerifyError::new("record field type id is invalid"))?;
            if self.store.semantic.type_tag(id)? != TypeTag::Int {
                return Err(IrVerifyError::new("record field is not an integer field"));
            }
        }
        Ok(names.iter().copied().collect())
    }

    pub(in crate::runtime::eval) fn integer_record_fields(self) -> Result<Option<&'a [Name]>, IrVerifyError> {
        use super::super::semantic::TypeTag;
        if self.store.semantic.type_tag(self.id)? != TypeTag::Record {
            return Ok(None);
        }
        let (names, types) = self.store.semantic.record_fields(self.id)?;
        for raw in types {
            let id = TypeId::from_raw(*raw).ok_or_else(|| IrVerifyError::new("record field type id is invalid"))?;
            if self.store.semantic.type_tag(id)? != TypeTag::Int {
                return Ok(None);
            }
        }
        Ok(Some(names))
    }
}
macro_rules! type_field {
    ($($ty:ty),* $(,)?) => {$(
        impl BorrowCodec for $ty {
            type View<'a> = TypeRef<'a>;
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                let id = TypeId::from_raw(input.raw()?)
                    .ok_or_else(|| IrVerifyError::new("semantic type id is invalid"))?;
                if !context.verified {
                    context.store.semantic.type_tag(id)?;
                }
                Ok(TypeRef { id, store: context.store })
            }
        }
    )*};
}
type_field!(Type);

impl BorrowCodec for Arc<Type> {
    type View<'a> = TypeRef<'a>;

    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self::View<'a>, IrVerifyError> {
        <Type as BorrowCodec>::borrow(context, input)
    }
}

#[derive(Clone, Copy)]
pub(in crate::runtime::eval) enum LoweredTypeRef<'a> { Semantic(TypeRef<'a>), SchemeCallable }

impl LoweredTypeRef<'_> {
    pub(in crate::runtime::eval) fn materialize_lowered(self) -> Result<LoweredType, IrVerifyError> {
        match self { Self::Semantic(ty) => ty.materialize_lowered(), Self::SchemeCallable => Ok(LoweredType::SchemeCallable) }
    }
}

impl BorrowCodec for LoweredType {
    type View<'a> = LoweredTypeRef<'a>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self::View<'a>, IrVerifyError> {
        let raw = input.raw()?;
        if raw == super::IR_NONE { return Ok(LoweredTypeRef::SchemeCallable); }
        let id = TypeId::from_raw(raw).ok_or_else(|| IrVerifyError::new("lowered type id is invalid"))?;
        if !context.verified {
            context.store.semantic.type_tag(id)?;
        }
        Ok(LoweredTypeRef::Semantic(TypeRef { id, store: context.store }))
    }
}

impl BorrowCodec for LoweredModuleExport {
    type View<'a> = LoweredModuleExport;

    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        <Self as FullCodec>::decode(&context.decoder(), input)
    }
}

impl LoweredTopLevelSlotView<'_> {
    pub(in crate::runtime::eval) fn materialize(self) -> Result<LoweredTopLevelSlot, IrVerifyError> {
        Ok(LoweredTopLevelSlot {
            name: self.name,
            slot: self.slot,
            kind: self.kind.materialize_lowered()?,
            checked_type: None,
            binding_identity: None,
            runtime_identity: None,
            mutable: self.mutable,
            use_span: None,
        })
    }
}

#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct ValueRef<'a> {
    raw: u32,
    context: DecodeContext<'a>,
}
impl ValueRef<'_> {
    pub(super) fn is_null(self) -> Result<bool, IrVerifyError> {
        self.context.store.values.get(self.raw as usize).map(|tag| *tag == super::FullValueTag::Null)
            .ok_or_else(|| IrVerifyError::new("value id is out of bounds"))
    }

    pub(in crate::runtime::eval) fn with_scalar_view<R>(self, mut charge: impl FnMut(usize) -> Result<(), IrVerifyError>, inspect: impl FnOnce(crate::runtime::eval::type_view::ValueView<'_>) -> Result<R, IrVerifyError>) -> Result<R, IrVerifyError> {
        use super::FullValueTag as V;
        use crate::map_key::MapKeyRef;
        use crate::runtime::eval::type_view::ValueView;
        let tag = *self.context.store.values.get(self.raw as usize).ok_or_else(|| IrVerifyError::new("value id is out of bounds"))?;
        let data = *self.context.store.value_data.get(self.raw as usize).ok_or_else(|| IrVerifyError::new("value payload is out of bounds"))?;
        let words = self.context.store.payload(data.range())?;
        charge(1 + words.len())?;
        match tag {
            V::Str if words.len() == 1 => inspect(ValueView::Key(MapKeyRef::Str(self.context.store.string(*words.first().ok_or_else(|| IrVerifyError::new("scalar string payload is absent"))?)?))),
            V::Bytes if words.len() == 1 => inspect(ValueView::Key(MapKeyRef::Bytes(self.context.store.bytes(*words.first().ok_or_else(|| IrVerifyError::new("scalar byte payload is absent"))?)?))),
            V::Null | V::Unit | V::Int | V::Float | V::Duration | V::Bool => {
                let value = self.materialize()?;
                inspect(ValueView::Lowered(&value))
            }
            V::Path => {
                charge(self.context.store.bytes(*words.first().ok_or_else(|| IrVerifyError::new("scalar path payload is absent"))?)?.len())?;
                let value = self.materialize()?;
                inspect(ValueView::Lowered(&value))
            }
            _ => Err(IrVerifyError::new("literal value is not scalar")),
        }
    }

    /// Compares a constant scalar value against a slot without materializing
    /// its `LoweredValue`; string and byte payloads stay borrowed. `None` asks
    /// the caller for full materialization and semantic equality.
    pub(in crate::runtime::eval) fn equals_slot(
        self,
        slot: &crate::runtime::eval::LoweredValue,
    ) -> Result<Option<bool>, IrVerifyError> {
        use super::FullValueTag as V;
        use crate::runtime::eval::LoweredValue;
        let index = self.raw as usize;
        let tag = self.context.store.values.get(index).copied()
            .ok_or_else(|| IrVerifyError::new("literal value id is out of bounds"))?;
        let data = self.context.store.value_data[index];
        let words = self.context.store.payload(data.range())?;
        let mut payload = if self.context.verified { FullCursor::verified(words) } else { FullCursor::new(words) };
        let result = match tag {
            V::Null => Some(matches!(slot, LoweredValue::Null)),
            V::Unit => Some(matches!(slot, LoweredValue::Unit)),
            V::Int => Some(matches!(slot, LoweredValue::Int(value) if *value == i64::borrow(self.context, &mut payload)?)),
            V::Float => Some(matches!(slot, LoweredValue::Float(value) if value.0 == FloatValue::borrow(self.context, &mut payload)?.0)),
            V::Duration => Some(matches!(slot, LoweredValue::Duration(value) if *value == DurationValue::borrow(self.context, &mut payload)?)),
            V::Bool => Some(matches!(slot, LoweredValue::Bool(value) if *value == bool::borrow(self.context, &mut payload)?)),
            V::Str => {
                let text = self.context.store.string(payload.raw()?)?;
                Some(crate::runtime::eval::lowered_ops::lowered_str_value(slot).is_some_and(|value| value == text))
            }
            V::Bytes => {
                let bytes = self.context.store.bytes(payload.raw()?)?;
                Some(crate::runtime::eval::lowered_ops::lowered_bytes_value(slot).is_some_and(|value| value == bytes))
            }
            _ => None,
        };
        if result.is_some() {
            payload.finish()?;
        }
        Ok(result)
    }

    pub(in crate::runtime::eval) fn materialize(self) -> Result<LoweredValue, IrVerifyError> {
        use super::FullValueTag as V;
        let index = self.raw as usize;
        let tag = self.context.store.values.get(index).copied()
            .ok_or_else(|| IrVerifyError::new("literal value id is out of bounds"))?;
        let data = self.context.store.value_data[index];
        let words = self.context.store.payload(data.range())?;
        let mut payload = if self.context.verified { FullCursor::verified(words) } else { FullCursor::new(words) };
        let value = match tag {
            V::Null => LoweredValue::Null,
            V::Unit => LoweredValue::Unit,
            V::Int => LoweredValue::Int(i64::borrow(self.context, &mut payload)?),
            V::Float => LoweredValue::Float(FloatValue::borrow(self.context, &mut payload)?),
            V::Duration => LoweredValue::Duration(DurationValue::borrow(self.context, &mut payload)?),
            V::Bool => LoweredValue::Bool(bool::borrow(self.context, &mut payload)?),
            V::Str => LoweredValue::Str(Arc::from(self.context.store.string(payload.raw()?)?)),
            V::Bytes => LoweredValue::Bytes(self.context.store.bytes(payload.raw()?)?.into()),
            V::Regex => LoweredValue::Regex(Box::new(
                self.context.store.prepared_regexes.get(payload.raw()? as usize).cloned()
                    .ok_or_else(|| IrVerifyError::new("prepared regex is out of bounds"))?,
            )),
            V::Path => LoweredValue::Path(
                PathValue::new(self.context.store.bytes(payload.raw()?)?.to_vec())
                    .map_err(|error| IrVerifyError::new(error.message.clone()))?,
            ),
            _ => return LoweredValue::decode(&self.context.decoder(), &mut FullCursor::new(&[self.raw])),
        };
        payload.finish()?;
        Ok(value)
    }
}
impl BorrowCodec for LoweredValue {
    type View<'a> = ValueRef<'a>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        let raw = input.raw()?;
        context.store.values.get(raw as usize)
            .ok_or_else(|| IrVerifyError::new("value id is out of bounds"))?;
        Ok(ValueRef { raw, context })
    }
}

impl<T: BorrowCodec> BorrowCodec for Option<T> {
    type View<'a> = Option<T::View<'a>>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        match input.raw()? {
            0 => Ok(None),
            1 => T::borrow(context, input).map(Some),
            _ => Err(IrVerifyError::new("optional payload tag is invalid")),
        }
    }
}
impl<T: BorrowCodec> BorrowCodec for Box<T> {
    type View<'a> = T::View<'a>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> { T::borrow(context, input) }
}

pub(in crate::runtime::eval) trait VectorElement: FullCodec { const BLOCK_FLAGS: u8; }

/// A list view keeps its encoded entries borrowed. Traversal reads one typed
/// entry at a time, so opening a list never materializes its children.
pub(in crate::runtime::eval) struct ListView<'a, T> {
    context: DecodeContext<'a>,
    block: super::IrBlockId,
    input: FullCursor<'a>,
    remaining: usize,
    element: PhantomData<T>,
}

impl<T> Clone for ListView<'_, T> {
    fn clone(&self) -> Self {
        ListView { context: self.context, block: self.block, input: self.input, remaining: self.remaining, element: PhantomData }
    }
}

/// A typed list cursor can resume only against the store and block it came from.
pub(in crate::runtime::eval) struct ListPosition<T> {
    store: usize,
    block: super::IrBlockId,
    offset: usize,
    remaining: usize,
    element: PhantomData<fn() -> T>,
}

impl<T> Copy for ListPosition<T> {}

impl<T> Clone for ListPosition<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> ListPosition<T> {
    pub(in crate::runtime::eval) fn is_exhausted(&self) -> bool {
        self.remaining == 0
    }
}

impl<T> ListView<'_, T> {
    pub(in crate::runtime::eval) fn len(&self) -> usize { self.remaining }

    #[cfg(test)]
    pub(super) fn block_identity_for_test(&self) -> super::IrBlockId {
        self.block
    }

    pub(in crate::runtime::eval) fn preflight(&mut self) -> Result<(), IrVerifyError>
    where
        T: BorrowCodec,
    {
        if self.context.verified {
            return Ok(());
        }
        // Validate every element before effects while leaving the borrowed view reusable.
        let position = ListView::position(self);
        for entry in self.by_ref() {
            entry?;
        }
        self.resume(position)
    }

    pub(in crate::runtime::eval) fn position(&self) -> ListPosition<T> {
        ListPosition {
            store: self.context.store as *const super::FullStore as usize,
            block: self.block,
            offset: self.input.index,
            remaining: self.remaining,
            element: PhantomData,
        }
    }

    pub(in crate::runtime::eval) fn resume(
        &mut self,
        position: ListPosition<T>,
    ) -> Result<(), IrVerifyError> {
        let Some(&length) = self.input.words.first() else {
            return Err(IrVerifyError::new("list cursor is invalid"));
        };
        if self.context.store as *const super::FullStore as usize != position.store
            || self.block != position.block
            || position.offset == 0
            || position.offset > self.input.words.len()
            || position.remaining > length as usize
            || (position.remaining == 0 && position.offset != self.input.words.len())
            || (position.remaining > 0 && position.offset == self.input.words.len())
        {
            return Err(IrVerifyError::new("list cursor is invalid"));
        }
        self.input.index = position.offset;
        self.remaining = position.remaining;
        Ok(())
    }
}
impl<'a, T> ListView<'a, T> {
    fn from_block(
        context: DecodeContext<'a>,
        block: super::IrBlockId,
        mut input: FullCursor<'a>,
    ) -> Result<Self, IrVerifyError> {
        let remaining = input.raw()? as usize;
        if remaining == 0 { input.finish()?; }
        Ok(ListView { context, block, input, remaining, element: PhantomData })
    }
}
impl ListView<'_, BuildStmtId> {
    pub(in crate::runtime::eval) fn block_id(&self) -> u32 { self.block.raw() }
    pub(in crate::runtime::eval) fn block_identity(&self) -> IrBlockId { self.block }
}
/// Position among the preflighted statement IDs of one immutable executable owner.
pub(in crate::runtime::eval) struct StatementListPosition {
    store: usize,
    owner: u32,
    words: std::ops::Range<usize>,
}

impl StatementListPosition {
    pub(in crate::runtime::eval) fn open(execution: &FullExecution<'_>, raw: u32) -> Result<Self, IrVerifyError> {
        Self::from_view(execution.statement_block_view(raw)?)
    }

    pub(in crate::runtime::eval) fn open_id(execution: &FullExecution<'_>, id: IrBlockId) -> Result<Self, IrVerifyError> {
        Self::from_view(execution.statement_block_view_id(id)?)
    }

    fn from_view(statements: ListView<'_, BuildStmtId>) -> Result<Self, IrVerifyError> {
        let context = statements.context;
        let block = context.store.blocks[statements.block.index()];
        let count = statements.len();
        if !context.verified {
            for statement in statements {
                statement?;
            }
        }
        let begin = block.instructions.start as usize + 1;
        let words = begin..begin + count;
        Ok(Self { store: context.store as *const FullStore as usize, owner: context.owner, words })
    }

    #[inline(always)]
    pub(in crate::runtime::eval) fn next(&mut self, execution: &FullExecution<'_>) -> Result<Option<u32>, IrVerifyError> {
        let store = execution.store();
        if self.store != store as *const FullStore as usize || self.owner != execution.owner {
            return Err(IrVerifyError::new("statement cursor belongs to another executable owner"));
        }
        Ok(self.words.next().map(|index| store.extra[index]))
    }
}

impl<'a> ListView<'a, LoweredPipelineStage> {
    pub(in crate::runtime::eval) fn next_with_id(
        &mut self,
    ) -> Option<Result<StageRef<'a>, IrVerifyError>> {
        if self.remaining == 0 { return None; }
        self.remaining -= 1;
        let value = LoweredPipelineStage::borrow_with_id(self.context, &mut self.input);
        if self.remaining == 0
            && let Err(error) = self.input.finish()
        {
            return Some(Err(error));
        }
        Some(value)
    }
}
impl<'a, T: BorrowCodec> Iterator for ListView<'a, T> {
    type Item = Result<T::View<'a>, IrVerifyError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 { return None; }
        self.remaining -= 1;
        let value = T::borrow(self.context, &mut self.input);
        if self.remaining == 0
            && let Err(error) = self.input.finish()
        {
            return Some(Err(error));
        }
        Some(value)
    }
}
impl<T: VectorElement> BorrowCodec for Vec<T> where Vec<T>: FullCodec {
    type View<'a> = ListView<'a, T>;
    #[inline(always)]
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        let (block, entries) = context.block(input, T::BLOCK_FLAGS)?;
        ListView::from_block(context, block, entries)
    }
}

impl<'program> FullExecution<'program> {
    /// Opens a statement list after checking its store, owner, and block kind.
    pub(in crate::runtime::eval) fn statement_block_view<'execution>(
        &'execution self,
        raw: u32,
    ) -> Result<ListView<'execution, BuildStmtId>, IrVerifyError> {
        let (block, payload) = self.block_id(raw, super::BLOCK_STATEMENTS)?;
        Self::statement_list_view(self, block, payload)
    }

    /// Opens a statement list from a typed block identity, with the same checks
    /// as the raw-ID path used by instruction and pipeline decoders.
    pub(in crate::runtime::eval) fn statement_block_view_id<'execution>(
        &'execution self,
        id: IrBlockId,
    ) -> Result<ListView<'execution, BuildStmtId>, IrVerifyError> {
        let (block, payload) = self.block_id(id.raw(), super::BLOCK_STATEMENTS)?;
        Self::statement_list_view(self, block, payload)
    }

    fn statement_list_view<'execution>(
        &'execution self,
        block: IrBlockId,
        payload: super::FullPayload<'execution>,
    ) -> Result<ListView<'execution, BuildStmtId>, IrVerifyError> {
        ListView::from_block(
            DecodeContext::new(self),
            block,
            payload.cursor,
        )
    }
}

/// Text pattern fields share one hole count and are stored inline after the
/// hole block, so their borrowed iterators read fixed-length slices in place.
pub(in crate::runtime::eval) struct TextHoleKinds<'a> {
    input: FullCursor<'a>,
    remaining: usize,
}
impl Iterator for TextHoleKinds<'_> {
    type Item = Result<crate::sema::check::TextHoleKind, IrVerifyError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 { return None; }
        self.remaining -= 1;
        let kind = self.input.raw().and_then(super::text_hole_kind);
        if self.remaining == 0
            && let Err(error) = self.input.finish()
        {
            return Some(Err(error));
        }
        Some(kind)
    }
}

pub(in crate::runtime::eval) struct TextPatternSegments<'a> {
    context: DecodeContext<'a>,
    input: FullCursor<'a>,
    remaining: usize,
}
impl<'a> Iterator for TextPatternSegments<'a> {
    type Item = Result<&'a str, IrVerifyError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 { return None; }
        self.remaining -= 1;
        let segment = self.input.raw().and_then(|id| self.context.store.string(id));
        if self.remaining == 0
            && let Err(error) = self.input.finish()
        {
            return Some(Err(error));
        }
        Some(segment)
    }
}

pub(in crate::runtime::eval) struct TextPatternFields<'a> {
    pub(in crate::runtime::eval) holes: ListView<'a, BuildPatternId>,
    pub(in crate::runtime::eval) kinds: TextHoleKinds<'a>,
    pub(in crate::runtime::eval) segments: TextPatternSegments<'a>,
}
impl<'a> TextPatternFields<'a> {
    pub(super) fn borrow(
        context: DecodeContext<'a>,
        input: &mut FullCursor<'a>,
    ) -> Result<Self, IrVerifyError> {
        let holes = Vec::<BuildPatternId>::borrow(context, input)?;
        let count = holes.len();

        let kinds_start = input.index;
        for _ in 0..count {
            super::text_hole_kind(input.raw()?)?;
        }
        let kinds = TextHoleKinds {
            input: FullCursor::new(&input.words[kinds_start..input.index]),
            remaining: count,
        };

        let segment_count = count
            .checked_add(1)
            .ok_or_else(|| IrVerifyError::new("text pattern segment count overflows"))?;
        let segments_start = input.index;
        for _ in 0..segment_count {
            context.store.string(input.raw()?)?;
        }
        let segments = TextPatternSegments {
            context,
            input: FullCursor::new(&input.words[segments_start..input.index]),
            remaining: segment_count,
        };

        Ok(Self { holes, kinds, segments })
    }
}

macro_rules! tuple_field {
    ($($ty:ident),+) => {
        impl<$($ty: BorrowCodec),+> BorrowCodec for ($($ty,)+) {
            type View<'a> = ($($ty::View<'a>,)+);
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                Ok(($($ty::borrow(context, input)?,)+))
            }
        }
    };
}
tuple_field!(A, B);
tuple_field!(A, B, C);

pub(in crate::runtime::eval) struct InlineList<'a, T> {
    context: DecodeContext<'a>,
    input: FullCursor<'a>,
    remaining: usize,
    element: PhantomData<T>,
}
impl<T> Clone for InlineList<'_, T> {
    fn clone(&self) -> Self {
        InlineList { context: self.context, input: self.input, remaining: self.remaining, element: PhantomData }
    }
}
impl<'a, T: BorrowCodec> InlineList<'a, T> {
    fn borrow(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self, IrVerifyError> {
        let remaining = input.raw()? as usize;
        let start = input.index;
        for _ in 0..remaining { T::borrow(context, input)?; }
        Ok(Self { context, input: FullCursor::new(&input.words[start..input.index]), remaining, element: PhantomData })
    }
}
impl<'a, T: BorrowCodec> Iterator for InlineList<'a, T> {
    type Item = Result<T::View<'a>, IrVerifyError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 { return None; }
        self.remaining -= 1;
        Some(T::borrow(self.context, &mut self.input))
    }
}
impl<A: smallvec::Array> BorrowCodec for smallvec::SmallVec<A>
where A::Item: BorrowCodec {
    type View<'a> = InlineList<'a, A::Item>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> { InlineList::borrow(context, input) }
}
impl<T: BorrowCodec> BorrowCodec for rustc_hash::FxHashMap<Arc<str>, T>
where rustc_hash::FxHashMap<Arc<str>, T>: FullCodec {
    type View<'a> = InlineList<'a, (Arc<str>, T)>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> { InlineList::borrow(context, input) }
}

#[derive(Clone, Copy)]
pub(in crate::runtime::eval) enum FunctionNameView {
    Name(Name),
    Qualified(QualifiedName),
}
impl BorrowCodec for FunctionName {
    type View<'a> = FunctionNameView;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        match input.raw()? {
            0 => Ok(FunctionNameView::Name(Name::borrow(context, input)?)),
            1 => Ok(FunctionNameView::Qualified(QualifiedName::borrow(context, input)?)),
            _ => Err(IrVerifyError::new("function name tag is invalid")),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct FunctionRef<'a> {
    pub(in crate::runtime::eval) id: IrFunctionId,
    store: &'a FullStore,
}
impl FunctionRef<'_> {
    pub(in crate::runtime::eval) fn identity(
        self,
        execution: &FullExecution<'_>,
    ) -> Result<(LoweredFunctionKey, crate::sema::types::CallableKind), IrVerifyError> {
        if !std::ptr::eq(self.store, execution.store()) {
            return Err(IrVerifyError::new("function reference belongs to another program"));
        }
        execution.program().function_identity(self.id.index())
    }
}
impl BorrowCodec for LoweredFunctionKey {
    type View<'a> = FunctionRef<'a>;
    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
    -> Result<Self::View<'a>, IrVerifyError> {
        let id = IrFunctionId::from_raw(input.raw()?)
            .ok_or_else(|| IrVerifyError::new("function identity is invalid"))?;
        context.store.functions.get(id.index())
            .ok_or_else(|| IrVerifyError::new("function identity is out of bounds"))?;
        Ok(FunctionRef {
            id,
            store: context.store,
        })
    }
}

macro_rules! wrapped_list {
    ($ty:ty, $items:ty) => {
        impl BorrowCodec for $ty {
            type View<'a> = <$items as BorrowCodec>::View<'a>;
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> { <$items>::borrow(context, input) }
        }
    };
}
wrapped_list!(super::LoweredRecordUpdates, Vec<(Vec<Name>, BuildExprId, Span)>);
wrapped_list!(super::LoweredAssignPath, Vec<super::LoweredAssignStep>);
wrapped_list!(super::LoweredCompQualifiers, Vec<super::LoweredCompQualifier>);

macro_rules! test_field_cursor {
    ($ty:ident { $($field:ident: $field_ty:ty),* $(,)? }) => {
        #[cfg(test)]
        impl $ty {
            pub(super) fn field_cursor<'a>(
                context: DecodeContext<'a>, mut input: FullCursor<'a>, name: &str,
            ) -> Result<FullCursor<'a>, IrVerifyError> {
                $(
                    if name == stringify!($field) { return Ok(input); }
                    <$field_ty>::borrow(context, &mut input)?;
                )*
                Err(IrVerifyError::new("payload field does not exist"))
            }
        }
    };
}

macro_rules! struct_schema {
    ($ty:ident => $view:ident { $($field:ident: $field_ty:ty),* $(,)? }
     $(with { $($omitted_field:ident: $omitted_value:expr),* $(,)? })?
     $(validate |$decoder:ident, $value:ident| $validation:block)?, field_cursor) => {
        struct_schema!(@define $ty => $view { $($field: $field_ty),* }
            $(with { $($omitted_field: $omitted_value),* })?
            $(validate |$decoder, $value| $validation)?);
        test_field_cursor!($ty { $($field: $field_ty),* });
    };
    ($ty:ident => $view:ident { $($field:ident: $field_ty:ty),* $(,)? }
     $(with { $($omitted_field:ident: $omitted_value:expr),* $(,)? })?
     $(validate |$decoder:ident, $value:ident| $validation:block)?) => {
        struct_schema!(@define $ty => $view { $($field: $field_ty),* }
            $(with { $($omitted_field: $omitted_value),* })?
            $(validate |$decoder, $value| $validation)?);
    };
    (@define $ty:ident => $view:ident { $($field:ident: $field_ty:ty),* $(,)? }
     $(with { $($omitted_field:ident: $omitted_value:expr),* $(,)? })?
     $(validate |$decoder:ident, $value:ident| $validation:block)?) => {
        #[derive(Clone)]
        pub(in crate::runtime::eval) struct $view<'a> {
            $(pub(in crate::runtime::eval) $field: <$field_ty as BorrowCodec>::View<'a>,)*
            program: PhantomData<&'a FullStore>,
        }
        impl BorrowCodec for $ty {
            type View<'a> = $view<'a>;
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                Ok($view { $($field: <$field_ty>::borrow(context, input)?,)* program: PhantomData })
            }
        }
        impl super::wire_shape::PayloadWords for $ty {
            fn shape() -> super::wire_shape::PayloadShape {
                super::wire_shape::PayloadShape::Named(super::wire_shape::NamedShape::new(stringify!($ty), || {
                    super::wire_shape::cached_payload!(super::wire_shape::PayloadShape;
                        super::wire_shape::PayloadShape::Fields(vec![$(<$field_ty as super::wire_shape::PayloadWords>::shape()),*]))
                }))
            }
        }
        impl FullCodec for $ty {
            fn encode(&self, builder: &mut super::FullBuilder, output: &mut Vec<u32>)
            -> Result<(), super::IrBuildError> {
                $(self.$field.encode(builder, output)?;)*
                Ok(())
            }
            fn decode(decoder: &FullDecoder<'_>, input: &mut FullCursor<'_>)
            -> Result<Self, IrVerifyError> {
                let value = Self {
                    $($field: <$field_ty>::decode(decoder, input)?,)*
                    $($($omitted_field: $omitted_value,)*)?
                };
                $(let $decoder = decoder; let $value = &value; $validation)?
                Ok(value)
            }
        }
    };
}

macro_rules! encode_payload {
    ([] $builder:ident, $output:ident; [$($field:ident),*]) => {
        $($field.encode($builder, $output)?;)*
    };
    ([|$slot:ident, $encode_builder:ident, $encode_output:ident| $body:block]
     $builder:ident, $output:ident; [$field:ident]) => {
        let $slot = $field;
        let $encode_builder = $builder;
        let $encode_output = $output;
        $body
    };
}

macro_rules! borrow_field {
    ($context:ident, $input:ident; $ty:ty) => { <$ty>::borrow($context, $input)? };
    ($context:ident, $input:ident; $ty:ty as $wire:ty) => {
        <$wire>::borrow($context, $input)? as $ty
    };
}

macro_rules! decode_field {
    ($decoder:ident, $input:ident; $ty:ty) => { <$ty>::decode($decoder, $input)? };
    ($decoder:ident, $input:ident; $ty:ty as $wire:ty) => {
        <$wire>::decode($decoder, $input)? as $ty
    };
}

macro_rules! enum_field_shape {
    ($ty:ty) => { <$ty as super::wire_shape::PayloadWords>::shape() };
    ($ty:ty as $wire:ty) => { <$wire as super::wire_shape::PayloadWords>::shape() };
}

macro_rules! enum_schema {
    (
        $(#[$view_attribute:meta])*
        $ty:ident => $view:ident [$message:literal] {
            $(
                $variant:ident
                $(($($tuple_field:ident: $tuple_ty:ty $(as $wire_ty:ty)?),* $(,)?))?
                $({$($field:ident: $field_ty:ty),* $(,)?})?
                = $tag:literal $(encode |$slot:ident, $encode_builder:ident, $encode_output:ident| $encode:block)?;
            )*
        }
    ) => {
        $(#[$view_attribute])*
        #[derive(Clone)]
        pub(in crate::runtime::eval) enum $view<'a> {
            $(
                $variant $(($(<$tuple_ty as BorrowCodec>::View<'a>),*))?
                $({$($field: <$field_ty as BorrowCodec>::View<'a>),*})?,
            )*
        }
        impl BorrowCodec for $ty {
            type View<'a> = $view<'a>;
            fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>)
            -> Result<Self::View<'a>, IrVerifyError> {
                Ok(match input.raw()? {
                    $(
                        $tag => {
                            $($(let $tuple_field = borrow_field!(context, input; $tuple_ty $(as $wire_ty)?);)*)?
                            $($(let $field = <$field_ty>::borrow(context, input)?;)*)?
                            $view::$variant $(($($tuple_field),*))? $({$($field),*})?
                        }
                    )*
                    _ => return Err(IrVerifyError::new($message)),
                })
            }
        }
        impl super::wire_shape::PayloadWords for $ty {
            fn shape() -> super::wire_shape::PayloadShape {
                super::wire_shape::PayloadShape::Named(super::wire_shape::NamedShape::new(stringify!($ty), || {
                    super::wire_shape::cached_payload!(super::wire_shape::PayloadShape;
                        super::wire_shape::PayloadShape::Choice(vec![$(
                            ($tag, super::wire_shape::PayloadShape::Fields(vec![
                                $($(enum_field_shape!($tuple_ty $(as $wire_ty)?),)*)?
                                $($(<$field_ty as super::wire_shape::PayloadWords>::shape(),)*)?
                            ])),
                        )*]))
                }))
            }
        }
        impl FullCodec for $ty {
            fn encode(&self, builder: &mut super::FullBuilder, output: &mut Vec<u32>)
            -> Result<(), super::IrBuildError> {
                match self {
                    $(
                        Self::$variant $(($($tuple_field),*))? $({$($field),*})? => {
                            output.push($tag);
                            encode_payload!([$(|$slot, $encode_builder, $encode_output| $encode)?]
                                builder, output; [$($($tuple_field),*)? $($($field),*)?]);
                        }
                    )*
                }
                Ok(())
            }
            fn decode(decoder: &FullDecoder<'_>, input: &mut FullCursor<'_>)
            -> Result<Self, IrVerifyError> {
                Ok(match input.raw()? {
                    $(
                        $tag => {
                            $($(let $tuple_field = decode_field!(decoder, input; $tuple_ty $(as $wire_ty)?);)*)?
                            $($(let $field = <$field_ty>::decode(decoder, input)?;)*)?
                            Self::$variant $(($($tuple_field),*))? $({$($field),*})?
                        }
                    )*
                    _ => return Err(IrVerifyError::new($message)),
                })
            }
        }
    };
}

// Exact checker types remain verifier metadata; the encoded row carries only these fields.
struct_schema!(LoweredTopLevelSlot => LoweredTopLevelSlotView {
    name: Name, slot: usize, kind: LoweredType, mutable: bool,
} with { checked_type: None, binding_identity: None, runtime_identity: None, use_span: None });

struct_schema!(LoweredRunArg => RunArgView {
    kind: LoweredRunArgKind, span: Span,
});
struct_schema!(LoweredRunEnv => RunEnvView {
    name: Name, value: LoweredRunArg,
});
struct_schema!(LoweredRunRedirection => RunRedirectionView {
    kind: RedirectionKind, target: LoweredRunArg, span: Span,
});
struct_schema!(LoweredRunOperands => RunOperandsView {
    options: Vec<LoweredRunOption>, env: Vec<LoweredRunEnv>, target: LoweredRunArg,
    tail: Vec<LoweredRunTailOperand>,
} validate |decoder, value| {
    let _ = decoder;
    let mut seen = [false; 3];
    for option in &value.options {
        let index = match option {
            LoweredRunOption::Timeout(_) => 0,
            LoweredRunOption::CpuMax(_) => 1,
            LoweredRunOption::Accept(_) => 2,
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(IrVerifyError::new("run option is duplicated"));
        }
    }
}, field_cursor);
struct_schema!(LoweredRunPipelineSegment => RunPipelineSegmentView {
    kind: RunKind, operands: LoweredRunOperands,
});
struct_schema!(LoweredProcessCommandArgv => ProcessCommandArgvView {
    target: BuildExprId, argv: BuildExprId, cwd: Option<BuildExprId>, env: Option<BuildExprId>,
    stdin: Option<BuildExprId>, stdout: Option<BuildExprId>, stderr: Option<BuildExprId>,
    stdout_append: Option<BuildExprId>, stderr_append: Option<BuildExprId>,
    timeout: Option<BuildExprId>, detach: Option<BuildExprId>, new_session: Option<BuildExprId>,
    ignore_hup: Option<BuildExprId>, cpu_max: Option<BuildExprId>, accept: Option<BuildExprId>,
    same_group: Option<BuildExprId>, env_clear: Option<BuildExprId>, span: Span,
}, field_cursor);
struct_schema!(LoweredRunCapture => RunCaptureView {
    kind: RunKind, operands: LoweredRunOperands, propagate: bool,
    assert_success: bool, span: Span,
}, field_cursor);
struct_schema!(LoweredSpawnRun => SpawnRunView {
    operands: LoweredRunOperands, span: Span,
}, field_cursor);
struct_schema!(LoweredTypeCheck => TypeCheckView {
    ty: Arc<Type>, name: Arc<str>, schema: Option<Arc<super::super::super::require::PreparedSchema>>,
} validate |decoder, check| {
    if !decoder.verified && check.schema.as_ref().is_some_and(|schema| !schema.matches_type(&check.ty)) {
        return Err(IrVerifyError::new("prepared schema does not match its checked type"));
    }
});
#[derive(Clone, Copy)]
#[repr(u32)]
pub(super) enum ValueCheckTag { Ground, Materialization, RecordConstructor, MembershipKey, MapKey, FatalUIntKey }

impl TryFrom<u32> for ValueCheckTag {
    type Error = IrVerifyError;

    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        match raw {
            0 => Ok(Self::Ground),
            1 => Ok(Self::Materialization),
            2 => Ok(Self::RecordConstructor),
            3 => Ok(Self::MembershipKey),
            4 => Ok(Self::MapKey),
            5 => Ok(Self::FatalUIntKey),
            _ => Err(IrVerifyError::new("checked value contract tag is invalid")),
        }
    }
}

#[derive(Clone)]
pub(in crate::runtime::eval) enum ValueCheckView<'a> {
    MembershipKey(u32),
    MapKey(u32),
    FatalUIntKey,
    Ground(TypeCheckView<'a>),
    Materialization(u32),
    RecordConstructor(super::schemes::FullSchemeSchemaExpectationId),
}

fn verify_membership_key_owner(decoder: &FullDecoder<'_>, ordinal: u32) -> Result<(), IrVerifyError> {
    let super::ExecutableOwner::Function(function) = super::ExecutableOwner::from_raw(decoder.owner)? else { return Err(IrVerifyError::new("membership key check has no function owner")); };
    let super::FullCallableContract::Scheme(id) = decoder.store.functions.get(function.index()).ok_or_else(|| IrVerifyError::new("membership key check owner is out of bounds"))?.contract else { return Err(IrVerifyError::new("membership key check has no scoped owner")); };
    let scheme = decoder.store.scheme(id)?;
    let guards = scheme.guards.bounds(decoder.store.scheme_guards.len()).ok_or_else(|| IrVerifyError::new("membership guard range is invalid"))?;
    let packs = std::iter::once(scheme.operations).chain(decoder.store.scheme_guards[guards].iter().map(|guard| guard.operations));
    for pack in packs {
        let range = pack.bounds(decoder.store.scheme_operations.len()).ok_or_else(|| IrVerifyError::new("membership operation range is invalid"))?;
        if matches!(decoder.store.scheme_operations[range].get(ordinal as usize), Some(super::schemes::FullSealedOperation::Membership { .. })) { return Ok(()); }
    }
    Err(IrVerifyError::new("membership key check ordinal has no membership contract"))
}

fn verify_map_key_owner(decoder: &FullDecoder<'_>) -> Result<(), IrVerifyError> {
    let super::ExecutableOwner::Function(function) = super::ExecutableOwner::from_raw(decoder.owner)? else { return Err(IrVerifyError::new("map key check has no function owner")); };
    if !matches!(decoder.store.functions.get(function.index()).map(|function| function.contract), Some(super::FullCallableContract::Scheme(_))) { return Err(IrVerifyError::new("map key check has no scoped owner")); }
    Ok(())
}

impl BorrowCodec for LoweredValueCheck {
    type View<'a> = ValueCheckView<'a>;

    fn borrow<'a>(context: DecodeContext<'a>, input: &mut FullCursor<'a>) -> Result<Self::View<'a>, IrVerifyError> {
        match ValueCheckTag::try_from(input.raw()?)? {
            ValueCheckTag::MembershipKey => {
                let ordinal = input.raw()?;
                if !context.verified { verify_membership_key_owner(&context.decoder(), ordinal)?; }
                Ok(ValueCheckView::MembershipKey(ordinal))
            }
            ValueCheckTag::MapKey => { if !context.verified { verify_map_key_owner(&context.decoder())?; } Ok(ValueCheckView::MapKey(input.raw()?)) },
            ValueCheckTag::FatalUIntKey => Ok(ValueCheckView::FatalUIntKey),
            ValueCheckTag::Ground => LoweredTypeCheck::borrow(context, input).map(ValueCheckView::Ground),
            ValueCheckTag::Materialization => {
                let id = input.raw()?;
                context.store.value_materializations.get(id as usize).ok_or_else(|| IrVerifyError::new("value materialization is out of bounds"))?;
                Ok(ValueCheckView::Materialization(id))
            }
            ValueCheckTag::RecordConstructor => {
                let id = super::schemes::FullSchemeSchemaExpectationId::from_raw(input.raw()?)?;
                if !context.store.has_scheme_schema_expectation(id.index()) {
                    return Err(IrVerifyError::new("record constructor schema is out of bounds"));
                }
                Ok(ValueCheckView::RecordConstructor(id))
            }
        }
    }
}

impl FullCodec for LoweredValueCheck {
    fn encode(&self, builder: &mut super::FullBuilder, output: &mut Vec<u32>) -> Result<(), super::IrBuildError> {
        match self {
            Self::MembershipKey(ordinal) => { output.push(ValueCheckTag::MembershipKey as u32); output.push(*ordinal); }
            Self::MapKey(ordinal) => { output.push(ValueCheckTag::MapKey as u32); output.push(*ordinal); }
            Self::FatalUIntKey => output.push(ValueCheckTag::FatalUIntKey as u32),
            Self::Ground(check) => { output.push(ValueCheckTag::Ground as u32); check.encode(builder, output)?; }
            Self::Materialization(plan) => { output.push(ValueCheckTag::Materialization as u32); output.push(builder.encode_value_materialization(plan)?); }
            Self::RecordConstructor(schema) => { output.push(ValueCheckTag::RecordConstructor as u32); output.push(builder.encode_record_constructor(schema)?.raw()); }
        }
        Ok(())
    }

    fn decode(decoder: &FullDecoder<'_>, input: &mut FullCursor<'_>) -> Result<Self, IrVerifyError> {
        match ValueCheckTag::try_from(input.raw()?)? {
            ValueCheckTag::MembershipKey => {
                let ordinal = input.raw()?;
                verify_membership_key_owner(decoder, ordinal)?;
                Ok(Self::MembershipKey(ordinal))
            }
            ValueCheckTag::MapKey => { verify_map_key_owner(decoder)?; Ok(Self::MapKey(input.raw()?)) },
            ValueCheckTag::FatalUIntKey => Ok(Self::FatalUIntKey),
            ValueCheckTag::Ground => LoweredTypeCheck::decode(decoder, input).map(Self::Ground),
            ValueCheckTag::Materialization => Err(IrVerifyError::new("owned materialization plans cannot be decoded from executable IR")),
            ValueCheckTag::RecordConstructor => Err(IrVerifyError::new("scoped constructor contracts cannot be decoded from executable IR")),
        }
    }

    fn verify(decoder: &FullDecoder<'_>, input: &mut FullCursor<'_>) -> Result<(), IrVerifyError> {
        match ValueCheckTag::try_from(input.raw()?)? {
            ValueCheckTag::MembershipKey => verify_membership_key_owner(decoder, input.raw()?),
            ValueCheckTag::MapKey => { verify_map_key_owner(decoder)?; input.raw()?; Ok(()) },
            ValueCheckTag::FatalUIntKey => Ok(()),
            ValueCheckTag::Ground => LoweredTypeCheck::verify(decoder, input),
            ValueCheckTag::Materialization => decoder.store.value_materializations.get(input.raw()? as usize).map(|_| ())
                .ok_or_else(|| IrVerifyError::new("value materialization is out of bounds")),
            ValueCheckTag::RecordConstructor => {
                let id = super::schemes::FullSchemeSchemaExpectationId::from_raw(input.raw()?)?;
                if decoder.store.has_scheme_schema_expectation(id.index()) { Ok(()) } else { Err(IrVerifyError::new("record constructor schema is out of bounds")) }
            }
        }
    }
}

struct_schema!(ScanBytes => ScanBytesView {
    line_slot: usize, block_depth_slot: usize, code_seen_slot: usize, comment_seen_slot: usize,
    in_string_slot: usize, string_delim_slot: usize, escaped_slot: usize, span: Span,
});
struct_schema!(ScanCheck => ScanCheckView {
    condition: ScanCondition, counter_slot: usize,
});
enum_schema!(ScanCondition => ScanConditionView ["scan condition tag is invalid"] {
    TrimEmpty = 0;
    TrimStartsWith(needle: Vec<u8>) = 1;
    StartsWith(needle: Vec<u8>) = 2;
});
enum_schema!(LoweredRunArgKind => RunArgKindView ["run argument tag is invalid"] {
    Single(value: BuildExprId) = 0;
    SingleOrSplice(value: BuildExprId) = 1;
    Splice(value: BuildExprId) = 2;
});
enum_schema!(LoweredRunOption => RunOptionView ["run option tag is invalid"] {
    Timeout(value: BuildExprId) = 0;
    CpuMax(value: BuildExprId) = 1;
    Accept(value: BuildExprId) = 2;
});
enum_schema!(LoweredRunTailOperand => RunTailOperandView ["run tail operand tag is invalid"] {
    Argument(value: LoweredRunArg) = 0;
    Redirection(value: LoweredRunRedirection) = 1;
});
enum_schema!(LoweredCallArg => CallArgView ["call argument tag is invalid"] {
    Default(slot: usize as u32) = 2 encode |slot, builder, output| {
        // This is a callable parameter index, not a caller frame slot.
        u32::try_from(*slot)
            .map_err(|_| super::IrBuildError::format("argument_slot_overflow", None, 0, 0))?
            .encode(builder, output)?;
    };
    Single(value: BuildExprId) = 0;
    Splice(value: BuildExprId) = 1;
});
enum_schema!(LoweredFmtPart => FmtPartView ["format part tag is invalid"] {
    Text(value: Arc<str>) = 0;
    Expr(value: BuildExprId, span: Span, spec: Option<FormatSpec>) = 1;
});
enum_schema!(LoweredRecordEntry => RecordEntryView ["record entry tag is invalid"] {
    Field(name: Name, value: BuildExprId) = 0;
    Spread(value: BuildExprId) = 1;
});
enum_schema!(LoweredAssignStep => AssignStepView ["assignment path step tag is invalid"] {
    Field(name: Name) = 0;
    Index(value: BuildExprId) = 1;
    IndexStore(value: BuildExprId, operation: u32) = 2;
    CompoundOperation(operation: u32) = 3;
    StoreValue(operation: u32) = 4;
});
enum_schema!(LoweredCompTarget => CompTargetView ["comprehension target tag is invalid"] {
    Discard = 2;
    Slot(slot: usize) = 0;
    Record { fields: super::super::super::LoweredCompFields } = 1;
});
impl CompTargetView<'_> {
    pub(in crate::runtime::eval) fn materialize(
        self,
    ) -> Result<LoweredCompTarget, IrVerifyError> {
        Ok(match self {
            Self::Discard => LoweredCompTarget::Discard,
            Self::Slot(slot) => LoweredCompTarget::Slot(slot),
            Self::Record { mut fields } => {
                let mut materialized: super::super::super::LoweredCompFields =
                    smallvec::SmallVec::new();
                for entry in fields.by_ref() {
                    let (name, target, span) = entry?;
                    materialized.push((name, Box::new(target.materialize()?), span));
                }
                LoweredCompTarget::Record { fields: materialized }
            }
        })
    }
}
enum_schema!(LoweredCompQualifier => CompQualifierView ["comprehension qualifier tag is invalid"] {
    For { target: Box<LoweredCompTarget>, iter: BuildExprId, span: Span } = 0;
    If { condition: BuildExprId, span: Span } = 1;
});
enum_schema!(LoweredErrorExpr => ErrorExprView ["error expression tag is invalid"] {
    Structured { family: String, family_identity: String, variant: String,
        fields: Vec<(Arc<str>, BuildExprId)>, facets: Vec<Name> } = 1;
});
