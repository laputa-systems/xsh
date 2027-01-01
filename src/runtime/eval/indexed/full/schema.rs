use super::{
    Arc, AssignOp, BinaryOp, BorrowCodec, BuildBoolId, BuildExprId, BuildIntId, BuildPatternId,
    BuildPatternIdSlots, BuildStmtId, DecodeContext, DurationValue,
    EFFECT_CANCELLATION, EFFECT_CWD, EFFECT_DEFER,
    EFFECT_DYNAMIC_CALL, EFFECT_ENV, EFFECT_HOST, EFFECT_PROCESS, EFFECT_PROPAGATE, EFFECT_TRACE,
    CallableKind, DeferKind, FloatValue, FullBuilder, FullCodec, FullCursor, FullDecoder, FullExecution, IR_NONE,
    FullPayload,
    FunctionName, FxHashMap, IrBuildError, IrVerifyError, LoweredAssignPath, LoweredCallArg,
    LoweredCompQualifiers, LoweredCompTarget, LoweredErrorExpr, LoweredFmtPart,
    LoweredFunctionKey, LoweredPipelineStage, LoweredProcessCommandArgv,
    LoweredRecordEntry, LoweredRecordUpdates,
    LoweredRunCapture, LoweredRunPipelineSegment, LoweredSpawnRun,
    LoweredBindingIdentity, LoweredModuleExport, LoweredStrPredicate, LoweredTopLevelSlot,
    LoweredType, LoweredTypeCheck, LoweredValueCheck,
    LoweredValue, Name, NameText, PathValue,
    PreparedConstantValue, QualifiedName, RegexValue, RuntimeOp, ScanBytes, ScanCheck, Span,
    Type, text_hole_kind, verify_node_metadata,
};
use super::decode::{ListView, TextHoleKinds, TextPatternFields, TextPatternSegments};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum FullSchemeTypeTag {
    Ground,
    SchemeCallable,
    Parameter,
    Callable,
    List,
    Map,
    Stream,
    Set,
    Result,
    Optional,
    Record,
    Union,
    Validated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum FullSchemeValidationTag {
    NonEmpty,
    RelPath,
    Nominal,
    Range,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum FullSchemeSchemaComponentTag {
    Field,
    Item,
    Value,
    Key,
    Optional,
    Success,
    Error,
    CallableParameter,
    CallableReturn,
    UnionMember,
}

macro_rules! ignore_field {
    ($field:ident) => { _ };
}

macro_rules! instruction_decoder_method {
    (ExprView, $method:item) => { $method };
    (StmtView, $method:item) => { $method };
    (BoolView, $method:item) => { $method };
    (IntView, $method:item) => { $method };
    ($view:ident, $method:item) => {};
}

macro_rules! instruction_view_kind {
    (
        ExprView;
        $(
            $(#[$attr:meta])*
            $variant:ident
            $(($($tuple_field:ident: $tuple_ty:ty),* $(,)?))?
            $({$($(#[$field_attr:meta])* $field:ident: $field_ty:ty),* $(,)?})?
            => $tag:ident,
        )*
    ) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(in crate::runtime::eval) enum ExprViewKind {
            $($variant,)*
        }

        impl FullTag {
            pub(in crate::runtime::eval) fn expr_view_kind(self) -> Option<ExprViewKind> {
                match self {
                    $(Self::$tag => Some(ExprViewKind::$variant),)*
                    _ => None,
                }
            }
        }
    };
    ($view:ident; $($row:tt)*) => {};
}

macro_rules! pattern_encode_payload {
    (Normal, $builder:ident, $payload:ident) => {};
    (Normal, $builder:ident, $payload:ident, { $($field:ident),* $(,)? }) => {
        $($field.encode($builder, &mut $payload)?;)*
    };
    (Normal, $builder:ident, $payload:ident, ($field:ident)) => {
        $field.encode($builder, &mut $payload)?;
    };
    (Text, $builder:ident, $payload:ident, { $holes:ident, $kinds:ident, $segments:ident $(,)? }) => {
            if $kinds.len() != $holes.len() || $segments.len() != $holes.len() + 1 {
                return Err(IrBuildError::format(
                    "full_ir_text_pattern",
                    None,
                    0,
                    $builder.store.tags.len(),
                ));
            }
            $holes.encode($builder, &mut $payload)?;
            for kind in $kinds {
                $payload.push(*kind as u32);
            }
            for segment in $segments {
                segment.encode($builder, &mut $payload)?;
            }
    };
}

macro_rules! pattern_decode_row {
    ($variant:ident, Normal, $decoder:ident, $payload:ident) => {
        Self::$variant
    };
    ($variant:ident, Normal, $decoder:ident, $payload:ident, { $($field:ident: $field_ty:ty $(=> $verify_ty:ty)?),* $(,)? }) => {
        Self::$variant {
            $($field: <$field_ty>::decode($decoder, &mut $payload)?,)*
        }
    };
    ($variant:ident, Normal, $decoder:ident, $payload:ident, ($field:ident: $field_ty:ty)) => {
        Self::$variant(
            <$field_ty>::decode($decoder, &mut $payload)?,
        )
    };
    ($variant:ident, Text, $decoder:ident, $payload:ident, { $($fields:tt)* }) => {
        {
            let holes = Vec::<BuildPatternId>::decode($decoder, &mut $payload)?;
            let mut kinds = Vec::with_capacity(holes.len());
            for _ in 0..holes.len() {
                kinds.push(text_hole_kind($payload.raw()?)?);
            }
            let mut segments = Vec::with_capacity(holes.len() + 1);
            for _ in 0..=holes.len() {
                segments.push(Arc::<str>::decode($decoder, &mut $payload)?);
            }
            Self::$variant { holes, kinds, segments }
        }
    };
}

macro_rules! pattern_verify_field {
    ($decoder:ident, $payload:ident, $field_ty:ty) => {
        <$field_ty>::verify($decoder, &mut $payload)?;
    };
    ($decoder:ident, $payload:ident, $field_ty:ty => $verify_ty:ty) => {
        <$verify_ty>::verify($decoder, &mut $payload)?;
    };
}

macro_rules! pattern_verify_fields {
    ($decoder:ident, $payload:ident, { $($field:ident: $field_ty:ty $(=> $verify_ty:ty)?),* $(,)? }) => {
        $(pattern_verify_field!($decoder, $payload, $field_ty $(=> $verify_ty)?);)*
    };
}

macro_rules! pattern_verify_constraint {
    (None, $decoder:ident, $index:ident, $payload:ident) => {};
    (CaptureSlots, $decoder:ident, $index:ident, $payload:ident) => {
        $decoder.pattern_capture_slots($index)?;
    };
    (ListRest, $decoder:ident, $index:ident, $payload:ident) => {
        let mut rest_payload = $payload;
        if bool::decode($decoder, &mut rest_payload)? {
            let rest = rest_payload.raw()? as usize;
            if !matches!(
                $decoder.store.patterns.get(rest),
                Some(FullPatternTag::Wildcard | FullPatternTag::Bind)
            ) {
                return Err(IrVerifyError::new("list rest must be a wildcard or binding"));
            }
        }
    };
    (Alternation, $decoder:ident, $index:ident, $payload:ident) => {
        let mut alternatives = $payload;
        let mut children = $decoder.pattern_list_cursor(&mut alternatives)?;
        let count = children.raw()? as usize;
        if count < 2 {
            return Err(IrVerifyError::new(
                "alternative pattern requires at least two choices",
            ));
        }
        let mut common = None;
        for _ in 0..count {
            let child = children.raw()? as usize;
            let captures = $decoder.pattern_capture_slots(child)?;
            if common.as_ref().is_some_and(|common| common != &captures) {
                return Err(IrVerifyError::new(
                    "pattern alternatives must publish identical capture slots",
                ));
            }
            common = Some(captures);
        }
        children.finish()?;
    };
}

macro_rules! pattern_verify_row {
    ($variant:ident, Normal, $decoder:ident, $payload:ident, $index:ident, $semantic_payload:ident, $constraint:ident) => {
        pattern_verify_constraint!($constraint, $decoder, $index, $semantic_payload);
    };
    // Preserve the list-rest failure before verifying its child ID.
    (
        List,
        Normal,
        $decoder:ident,
        $payload:ident,
        $index:ident,
        $semantic_payload:ident,
        ListRest,
        { elements: $elements_ty:ty, rest: $rest_ty:ty }
    ) => {
        <$elements_ty>::verify($decoder, &mut $payload)?;
        let list_rest_payload = $payload;
        pattern_verify_constraint!(ListRest, $decoder, $index, list_rest_payload);
        <$rest_ty>::verify($decoder, &mut $payload)?;
    };
    ($variant:ident, Normal, $decoder:ident, $payload:ident, $index:ident, $semantic_payload:ident, $constraint:ident, { $($field:ident: $field_ty:ty $(=> $verify_ty:ty)?),* $(,)? }) => {
        pattern_verify_fields!($decoder, $payload, { $($field: $field_ty $(=> $verify_ty)?),* });
        pattern_verify_constraint!($constraint, $decoder, $index, $semantic_payload);
    };
    ($variant:ident, Normal, $decoder:ident, $payload:ident, $index:ident, $semantic_payload:ident, $constraint:ident, ($field:ident: $field_ty:ty)) => {
        pattern_verify_field!($decoder, $payload, $field_ty);
        pattern_verify_constraint!($constraint, $decoder, $index, $semantic_payload);
    };
    ($variant:ident, Text, $decoder:ident, $payload:ident, $index:ident, $semantic_payload:ident, $constraint:ident, { holes: $holes_ty:ty, kinds: $kinds_ty:ty, segments: $segments_ty:ty $(,)? }) => {
        let mut children_payload = $semantic_payload;
        Vec::<BuildPatternId>::verify($decoder, &mut $payload)?;
        let mut children = $decoder.pattern_list_cursor(&mut children_payload)?;
        let count = children.raw()? as usize;
        for _ in 0..count {
            let hole = children.raw()? as usize;
            if !matches!(
                $decoder.store.patterns.get(hole),
                Some(FullPatternTag::Wildcard | FullPatternTag::Bind)
            ) {
                return Err(IrVerifyError::new(
                    "text pattern hole must be a wildcard or binding",
                ));
            }
        }
        children.finish()?;
        for _ in 0..count {
            text_hole_kind($payload.raw()?)?;
        }
        for segment_index in 0..=count {
            let segment = $decoder.store.string($payload.raw()?)?;
            if segment.is_empty() && segment_index != 0 && segment_index != count {
                return Err(IrVerifyError::new(
                    "text pattern holes must be separated by text",
                ));
            }
        }
    };
}

macro_rules! pattern_view_field_type {
    ($view_lifetime:lifetime, Normal, $field:ident, $field_ty:ty) => {
        <$field_ty as BorrowCodec>::View<$view_lifetime>
    };
    ($view_lifetime:lifetime, Text, holes, $field_ty:ty) => {
        ListView<$view_lifetime, BuildPatternId>
    };
    ($view_lifetime:lifetime, Text, kinds, $field_ty:ty) => {
        TextHoleKinds<$view_lifetime>
    };
    ($view_lifetime:lifetime, Text, segments, $field_ty:ty) => {
        TextPatternSegments<$view_lifetime>
    };
}

macro_rules! pattern_borrow_row {
    ($variant:ident, Normal, $context:ident, $input:ident) => {
        PatternView::$variant
    };
    ($variant:ident, Normal, $context:ident, $input:ident,
        { $($field:ident: $field_ty:ty $(=> $verify_ty:ty)?),* $(,)? }) => {
        PatternView::$variant {
            $($field: <$field_ty as BorrowCodec>::borrow($context, &mut $input)?,)*
        }
    };
    ($variant:ident, Normal, $context:ident, $input:ident,
        ($field:ident: $field_ty:ty)) => {
        PatternView::$variant(<$field_ty as BorrowCodec>::borrow($context, &mut $input)?)
    };
    ($variant:ident, Text, $context:ident, $input:ident,
        { holes: $holes_ty:ty, kinds: $kinds_ty:ty, segments: $segments_ty:ty $(,)? }) => {
        {
            let fields = TextPatternFields::borrow($context, &mut $input)?;
            PatternView::$variant {
                holes: fields.holes,
                kinds: fields.kinds,
                segments: fields.segments,
            }
        }
    };
}

macro_rules! pattern_payload_shape {
    (Normal) => { Vec::new() };
    (Normal, { $($field:ident: $field_ty:ty),* }) => {
        vec![$(<$field_ty as super::wire_shape::PayloadWords>::shape()),*]
    };
    (Normal, ($tuple_ty:ty)) => { vec![<$tuple_ty as super::wire_shape::PayloadWords>::shape()] };
    (Text, { $($field:ident: $field_ty:ty),* }) => { vec![super::wire_shape::PayloadShape::TextPattern] };
}

macro_rules! pattern_schema {
    (
        $enum_keyword:ident $tag_enum:ident {
            $(
                $(#[$row_meta:meta])*
                $variant:ident = $ordinal:literal
                $({ $($field:ident: $field_ty:ty $(=> $verify_ty:ty)?),* $(,)? })?
                $(($tuple_field:ident: $tuple_ty:ty))?
                [$mode:ident, $constraint:ident]
            ),* $(,)?
        }
    ) => {
        #[derive(Clone, Debug)]
        pub(in crate::runtime::eval) enum BuildPatternRow {
            $(
                $(#[$row_meta])*
                $variant
                $({ $($field: $field_ty,)* })?
                $(($tuple_ty))?
            ,)*
        }

        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u8)]
        pub(in crate::runtime::eval) enum $tag_enum {
            $($variant = $ordinal,)*
        }

        pub(in crate::runtime::eval) const PATTERN_TAGS: &[FullPatternTag] = &[
            $(FullPatternTag::$variant,)*
        ];

        impl $tag_enum {
            pub(in crate::runtime::eval) fn payload_shape(self) -> &'static [super::wire_shape::PayloadShape] {
                match self {
                    $(Self::$variant => super::wire_shape::cached_payload!(Vec<super::wire_shape::PayloadShape>;
                        pattern_payload_shape!($mode
                        $(, { $($field: $field_ty),* })?
                        $(, ($tuple_ty))?
                    )),)*
                }
            }
        }

        pub(in crate::runtime::eval) enum PatternView<'a> {
            $(
                $variant
                $({ $($field: pattern_view_field_type!('a, $mode, $field, $field_ty),)* })?
                $( (pattern_view_field_type!('a, $mode, $tuple_field, $tuple_ty)) )?
            ,)*
        }

        impl<'a> PatternView<'a> {
            pub(in crate::runtime::eval) fn decode<'e>(
                execution: &'e FullExecution<'_>,
                tag: FullPatternTag,
                payload: FullPayload<'e>,
            ) -> Result<PatternView<'e>, IrVerifyError> {
                let context = DecodeContext::for_payload(execution, &payload);
                let mut input = payload.cursor;
                let view = match tag {
                    $(FullPatternTag::$variant => pattern_borrow_row!(
                        $variant, $mode, context, input
                        $(, { $($field: $field_ty $(=> $verify_ty)?),* })?
                        $(, ($tuple_field: $tuple_ty))?
                    ),)*
                };
                input.finish()?;
                Ok(view)
            }

            pub(in crate::runtime::eval) fn decode_from_decoder<'e>(
                decoder: &'e FullDecoder<'_>,
                tag: FullPatternTag,
                payload: FullPayload<'e>,
            ) -> Result<PatternView<'e>, IrVerifyError> {
                payload.check_store_decoder(decoder)?;
                let context = DecodeContext::from_decoder(decoder);
                let mut input = payload.cursor;
                let view = match tag {
                    $(FullPatternTag::$variant => pattern_borrow_row!(
                        $variant, $mode, context, input
                        $(, { $($field: $field_ty $(=> $verify_ty)?),* })?
                        $(, ($tuple_field: $tuple_ty))?
                    ),)*
                };
                input.finish()?;
                Ok(view)
            }
        }

        impl FullCodec for BuildPatternRow {
            fn encode(
                &self,
                builder: &mut FullBuilder,
                output: &mut Vec<u32>,
            ) -> Result<(), IrBuildError> {
                let row = self;
                let mut payload = builder.take_payload();
                let tag = match row {
                    $(Self::$variant
                        $( { $($field),* })?
                        $(($tuple_field))?
                        => {
                            pattern_encode_payload!(
                                $mode, builder, payload
                                $(, { $($field),* })?
                                $(, ($tuple_field))?
                            );
                            FullPatternTag::$variant
                        },)*
                };
                let pattern = builder.push_pattern(tag, &payload);
                builder.recycle_payload(payload);
                output.push(pattern?);
                Ok(())
            }

            fn decode(
                decoder: &FullDecoder<'_>,
                input: &mut FullCursor<'_>,
            ) -> Result<Self, IrVerifyError> {
                let index = input.raw()? as usize;
                let tag = decoder
                    .store
                    .patterns
                    .get(index)
                    .copied()
                    .ok_or_else(|| IrVerifyError::new("pattern id is out of bounds"))?;
                let data = decoder.store.pattern_data[index];
                let mut payload = FullCursor::new(decoder.store.payload(data.range())?);
                let pattern = match tag {
                    $(FullPatternTag::$variant => pattern_decode_row!(
                        $variant, $mode, decoder, payload
                        $(, { $($field: $field_ty $(=> $verify_ty)?),* })?
                        $(, ($tuple_field: $tuple_ty))?
                    ),)*
                };
                payload.finish()?;
                Ok(pattern)
            }

            fn verify(
                decoder: &FullDecoder<'_>,
                input: &mut FullCursor<'_>,
            ) -> Result<(), IrVerifyError> {
                let index = input.raw()? as usize;
                let parent = decoder.pattern_ceiling.get();
                if index >= parent {
                    return Err(IrVerifyError::new("nested pattern must precede its parent"));
                }
                decoder.pattern_ceiling.set(index);
                let tag = decoder
                    .store
                    .patterns
                    .get(index)
                    .copied()
                    .ok_or_else(|| IrVerifyError::new("pattern id is out of bounds"))?;
                let data = decoder.store.pattern_data[index];
                let mut payload = FullCursor::new(decoder.store.payload(data.range())?);
                match tag {
                    $(FullPatternTag::$variant => {
                        let _semantic_payload = payload;
                        pattern_verify_row!(
                            $variant, $mode, decoder, payload, index, _semantic_payload,
                            $constraint
                            $(, { $($field: $field_ty $(=> $verify_ty)?),* })?
                            $(, ($tuple_field: $tuple_ty))?
                        );
                    },)*
                }
                payload.finish()?;
                decoder.pattern_ceiling.set(parent);
                Ok(())
            }
        }
    };
}

macro_rules! instruction_schema {
    (@eager_atom) => {
        false
    };
    (@eager_atom EagerAtom) => {
        true
    };
    (
        $(
            $row:ident => $view:ident [$kind:ident] {
                $(
                    $(#[$attr:meta])*
                    $variant:ident
                    $(($($tuple_field:ident: $tuple_ty:ty),* $(,)?))?
                    $({$($(#[$field_attr:meta])* $field:ident: $field_ty:ty),* $(,)?})?
                    => $tag:ident = $ordinal:literal [$effects:expr; $class:ident; $strategy:ident $(; $classification:ident)?];
                )*
            }
        )*
    ) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u8)]
        pub(in crate::runtime::eval) enum FullTag {
            $($($tag = $ordinal,)*)*
        }

        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u8)]
        pub(in crate::runtime::eval) enum InstructionKind {
            $($kind,)*
        }

        /// Each instruction tag's kind by its byte ordinal.
        pub(in crate::runtime::eval) const KIND_BY_ORDINAL: [InstructionKind; 256] = {
            let mut table = [InstructionKind::Expr; 256];
            $($(table[FullTag::$tag as usize] = InstructionKind::$kind;)*)*
            table
        };

        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(in crate::runtime::eval) enum InPlaceClass {
            Operands,
            Scheduled,
        }

        /// Runtime route, independent of verifier-approved in-place eligibility.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(in crate::runtime::eval) enum FrameStrategy {
            FrameApply,
            FrameControl,
        }

        pub(in crate::runtime::eval) const EAGER_ATOM_BY_ORDINAL: [bool; 256] = {
            let mut table = [false; 256];
            $($(table[FullTag::$tag as usize] = instruction_schema!(@eager_atom $($classification)?);)*)*
            table
        };

        pub(in crate::runtime::eval) const IN_PLACE_CLASS_BY_ORDINAL: [InPlaceClass; 256] = {
            let mut table = [InPlaceClass::Scheduled; 256];
            $($(table[FullTag::$tag as usize] = InPlaceClass::$class;)*)*
            table
        };

        pub(in crate::runtime::eval) const FRAME_STRATEGY_BY_ORDINAL: [FrameStrategy; 256] = {
            let mut table = [FrameStrategy::FrameApply; 256];
            $($(table[FullTag::$tag as usize] = FrameStrategy::$strategy;)*)*
            table
        };

        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(in crate::runtime::eval) enum RouteWitnessCapability {
            RecursiveApply,
            RecursiveControl,
            ScheduledApply,
            ScheduledControl,
        }

        impl FullTag {
            #[cfg(feature = "native-tests")]
            pub(in crate::runtime::eval) fn from_identity(
                name: &str,
                ordinal: u32,
            ) -> Option<Self> {
                match (name, ordinal) {
                    $(
                        $((stringify!($tag), $ordinal) => Some(Self::$tag),)*
                    )*
                    _ => None,
                }
            }

            #[inline]
            pub(in crate::runtime::eval) fn in_place_class(self) -> InPlaceClass {
                IN_PLACE_CLASS_BY_ORDINAL[self as usize]
            }

            #[inline]
            pub(in crate::runtime::eval) fn frame_strategy(self) -> FrameStrategy {
                FRAME_STRATEGY_BY_ORDINAL[self as usize]
            }

            pub(in crate::runtime::eval) fn route_witness_capability(
                self,
            ) -> Option<RouteWitnessCapability> {
                if self.kind() != InstructionKind::Expr {
                    return None;
                }
                Some(match (self.in_place_class(), self.frame_strategy()) {
                    (InPlaceClass::Operands, FrameStrategy::FrameApply) => {
                        RouteWitnessCapability::RecursiveApply
                    }
                    (InPlaceClass::Operands, FrameStrategy::FrameControl) => {
                        RouteWitnessCapability::RecursiveControl
                    }
                    (InPlaceClass::Scheduled, FrameStrategy::FrameApply) => {
                        RouteWitnessCapability::ScheduledApply
                    }
                    (InPlaceClass::Scheduled, FrameStrategy::FrameControl) => {
                        RouteWitnessCapability::ScheduledControl
                    }
                })
            }

            pub(in crate::runtime::eval) fn expression_test_tag(suffix: &str) -> Option<Self> {
                let mut candidate = None;
                $(
                    $(
                        if InstructionKind::$kind == InstructionKind::Expr
                            && expression_tag_test_prefix_matches(stringify!($tag), suffix)
                        {
                            let specificity = stringify!($tag).len();
                            if candidate.is_none_or(|(_, current)| specificity > current) {
                                candidate = Some((Self::$tag, specificity));
                            }
                        }
                    )*
                )*
                candidate.map(|(tag, _)| tag)
            }

            #[inline]
            pub(in crate::runtime::eval) fn is_eager_atom(self) -> bool {
                EAGER_ATOM_BY_ORDINAL[self as usize]
            }

            #[inline]
            pub(in crate::runtime::eval) fn kind(self) -> InstructionKind {
                KIND_BY_ORDINAL[self as usize]
            }

            pub(in crate::runtime::eval) fn effects(self) -> u32 {
                match self {
                    $($(Self::$tag => $effects,)*)*
                }
            }

            pub(in crate::runtime::eval) fn name(self) -> &'static str {
                match self {
                    $($(Self::$tag => stringify!($tag),)*)*
                }
            }
        }

        pub(in crate::runtime::eval) const INSTRUCTION_TAGS: &[FullTag] = &[
            $($(FullTag::$tag,)*)*
        ];

        impl FullTag {
            fn compute_payload_shape(self) -> &'static [super::wire_shape::PayloadShape] {
                match self {
                    $($(Self::$tag => super::wire_shape::cached_payload!(Vec<super::wire_shape::PayloadShape>; vec![
                        $($(<$tuple_ty as super::wire_shape::PayloadWords>::shape(),)*)?
                        $($(<$field_ty as super::wire_shape::PayloadWords>::shape(),)*)?
                    ]),)*)*
                }
            }

            pub(in crate::runtime::eval) fn simple_payload(self) -> Option<&'static super::wire_shape::SimplePayload> {
                match self {
                    $($(Self::$tag => super::wire_shape::cached_payload!(Option<super::wire_shape::SimplePayload>;
                        super::wire_shape::simple_roles(vec![
                            $($(<$tuple_ty as super::wire_shape::PayloadWords>::shape(),)*)?
                            $($(<$field_ty as super::wire_shape::PayloadWords>::shape(),)*)?
                        ])),)*)*
                }.as_ref()
            }

        }

        pub(in crate::runtime::eval) const INSTRUCTION_TAG_NAMES: &[&str] = &[
            $($(stringify!($tag),)*)*
        ];

        $(
            #[derive(Clone, Debug)]
            pub(in crate::runtime::eval) enum $row {
                $(
                    $(#[$attr])*
                    $variant
                    $(($($tuple_ty),*))?
                    $({$($(#[$field_attr])* $field: $field_ty),*})?,
                )*
            }

            #[derive(Clone)]
            pub(in crate::runtime::eval) enum $view<'a> {
                $(
                    $variant
                    $(($(<$tuple_ty as BorrowCodec>::View<'a>),*))?
                    $({$($field: <$field_ty as BorrowCodec>::View<'a>),*})?,
                )*
            }

            instruction_view_kind!($view;
                $(
                    $(#[$attr])*
                    $variant
                    $(($($tuple_field: $tuple_ty),*))?
                    $({$($(#[$field_attr])* $field: $field_ty),*})?
                    => $tag,
                )*
            );

            impl<'a> $view<'a> {
                #[inline]
                pub(in crate::runtime::eval) fn decode<'e>(
                    execution: &'e FullExecution<'_>,
                    tag: FullTag,
                    payload: FullPayload<'e>,
                ) -> Result<$view<'e>, IrVerifyError> {
                    Self::decode_row(DecodeContext::for_payload(execution, &payload), tag, payload.cursor)
                }

                instruction_decoder_method!($view,
                    pub(in crate::runtime::eval) fn decode_from_decoder<'e>(
                        decoder: &FullDecoder<'e>,
                        tag: FullTag,
                        payload: FullPayload<'e>,
                    ) -> Result<$view<'e>, IrVerifyError> {
                        payload.check_store_decoder(decoder)?;
                        Self::decode_row(DecodeContext::from_decoder(decoder), tag, payload.cursor)
                    }
                );

                // Each tag decodes in a function of its own. With every arm in
                // one function, the optimizer merges the arms' result writes into
                // one block that copies the widest variant through stack slots
                // on every decode.
                #[inline]
                fn decode_row<'e>(
                    context: DecodeContext<'e>,
                    tag: FullTag,
                    cursor: FullCursor<'e>,
                ) -> Result<$view<'e>, IrVerifyError> {
                    match tag {
                        $(
                            FullTag::$tag => {
                                #[inline(never)]
                                #[allow(unused_mut)]
                                fn decode_variant<'e>(
                                    _context: DecodeContext<'e>,
                                    mut cursor: FullCursor<'e>,
                                ) -> Result<$view<'e>, IrVerifyError> {
                                    $($(
                                        let $tuple_field = <$tuple_ty>::borrow(_context, &mut cursor)?;
                                    )*)?
                                    $($(
                                        let $field = <$field_ty>::borrow(_context, &mut cursor)?;
                                    )*)?
                                    cursor.finish()?;
                                    Ok($view::$variant
                                        $(($($tuple_field),*))?
                                        $({$($field),*})?)
                                }
                                decode_variant(context, cursor)
                            }
                        )*
                        _ => Err(IrVerifyError::new("full IR instruction tag has the wrong category")),
                    }
                }
            }

            impl FullCodec for $row {
                fn encode(
                    &self,
                    builder: &mut FullBuilder,
                    output: &mut Vec<u32>,
                ) -> Result<(), IrBuildError> {
                    // A row encodes the rows it refers to, so this function is on
                    // the stack once for every level of nesting in a lowered body.
                    // Each variant encodes its fields in a function of its own:
                    // an unoptimized build gives every temporary of every arm a
                    // separate stack slot, and with the arms inline one level of
                    // nesting cost tens of kilobytes of stack.
                    match self {
                        $(
                            Self::$variant $(($(ignore_field!($tuple_field)),*))? $({$($field: _),*})? => {
                                fn encode_variant(
                                    row: &$row,
                                    builder: &mut FullBuilder,
                                    output: &mut Vec<u32>,
                                ) -> Result<(), IrBuildError> {
                                    let $row::$variant $(($($tuple_field),*))? $({$($field),*})? = row else {
                                        unreachable!("the caller matched this variant")
                                    };
                                    #[allow(unused_mut)]
                                    let mut payload = builder.take_payload();
                                    $($($tuple_field.encode(builder, &mut payload)?;)*)?
                                    $($($field.encode(builder, &mut payload)?;)*)?
                                    let instruction = builder.push_instruction(FullTag::$tag, &payload);
                                    builder.recycle_payload(payload);
                                    output.push(instruction?);
                                    Ok(())
                                }
                                encode_variant(self, builder, output)
                            }
                        )*
                    }
                }

                fn decode(
                    _decoder: &FullDecoder<'_>,
                    _input: &mut FullCursor<'_>,
                ) -> Result<Self, IrVerifyError> {
                    Err(IrVerifyError::new("indexed construction rows cannot be decoded from executable IR"))
                }

                fn verify(
                    decoder: &FullDecoder<'_>,
                    input: &mut FullCursor<'_>,
                ) -> Result<(), IrVerifyError> {
                    let (instruction, tag, mut payload) = decoder.instruction(input)?;
                    verify_node_metadata(decoder, instruction, tag, payload)?;
                    // Verification follows the rows an instruction refers to, so
                    // this function is on the stack once for every level of
                    // nesting in a lowered body. Each tag verifies its fields in
                    // a function of its own, which keeps the temporaries of every
                    // other tag out of this frame in an unoptimized build.
                    match tag {
                        $(
                            FullTag::$tag => {
                                fn verify_variant(
                                    _decoder: &FullDecoder<'_>,
                                    _payload: &mut FullCursor<'_>,
                                ) -> Result<(), IrVerifyError> {
                                    $($(<$tuple_ty>::verify(_decoder, _payload)?;)*)?
                                    $($(<$field_ty>::verify(_decoder, _payload)?;)*)?
                                    Ok(())
                                }
                                verify_variant(decoder, &mut payload)
                            }
                        )*
                        _ => Err(IrVerifyError::new("full IR instruction tag has the wrong category")),
                    }?;
                    payload.finish()?;
                    if tag == FullTag::ExprRetry {
                        let payload = decoder.cursor(decoder.store.payload(decoder.store.data[instruction].range())?);
                        decoder.verify_retry_shape(payload)?;
                    }
                    if tag == FullTag::StmtGuard {
                        let payload = decoder.cursor(decoder.store.payload(decoder.store.data[instruction].range())?);
                        decoder.verify_guard_shape(payload)?;
                    }
                    if tag == FullTag::ExprIndex { decoder.verify_index_operand_kind(instruction)?; }
                    if tag == FullTag::ExprTypedCall {
                        let payload = decoder.cursor(
                            decoder.store.payload(decoder.store.data[instruction].range())?,
                        );
                        decoder.verify_typed_call_shape(payload)?;
                    }
                    decoder.finish_instruction(instruction);
                    Ok(())
                }
            }
        )*
    };
}

/// Every instruction tag's payload shape, indexed by its byte ordinal once.
fn payload_shape_table() -> &'static [&'static [super::wire_shape::PayloadShape]; 256] {
    static TABLE: std::sync::OnceLock<[&'static [super::wire_shape::PayloadShape]; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: [&'static [super::wire_shape::PayloadShape]; 256] = [&[]; 256];
        for tag in INSTRUCTION_TAGS {
            table[*tag as usize] = tag.compute_payload_shape();
        }
        table
    })
}

impl FullTag {
    #[inline]
    pub(in crate::runtime::eval) fn payload_shape(self) -> &'static [super::wire_shape::PayloadShape] {
        payload_shape_table()[self as usize]
    }
}

instruction_schema! {
    BuildIntRow => IntView [Int] {
        Int(value: i64) => IntInt = 0 [0; Operands; FrameApply];
        Slot(slot: usize) => IntSlot = 1 [0; Operands; FrameApply];
        Binary {
            op: BinaryOp,
            left: BuildIntId,
            right: BuildIntId,
            span: Span,
        } => IntBinary = 2 [0; Operands; FrameApply];
        StrByteLenSlot {
            slot: usize,
            span: Span,
        } => IntStrByteLenSlot = 3 [0; Operands; FrameApply];
        StrCountLinesSlot {
            slot: usize,
            span: Span,
        } => IntStrCountLinesSlot = 4 [0; Operands; FrameApply];
        StrByteAtSlot {
            slot: usize,
            index: BuildIntId,
            default: Option<BuildIntId>,
            span: Span,
        } => IntStrByteAtSlot = 5 [0; Operands; FrameApply];
        FieldSlot {
            slot: usize,
            field: Name,
            span: Span,
        } => IntFieldSlot = 161 [0; Operands; FrameApply];
        ListIndexSlot {
            slot: usize,
            index: BuildIntId,
            span: Span,
        } => IntListIndexSlot = 162 [0; Operands; FrameApply];
    }
    BuildBoolRow => BoolView [Bool] {
        Bool(value: bool) => BoolBool = 6 [0; Operands; FrameApply];
        Slot(slot: usize) => BoolSlot = 7 [0; Operands; FrameApply];
        Not(value: BuildBoolId) => BoolNot = 8 [0; Operands; FrameApply];
        And(left: BuildBoolId, right: BuildBoolId) => BoolAnd = 9 [0; Operands; FrameApply];
        Or(left: BuildBoolId, right: BuildBoolId) => BoolOr = 10 [0; Operands; FrameApply];
        IntCompare {
            op: BinaryOp,
            left: BuildIntId,
            right: BuildIntId,
        } => BoolIntCompare = 11 [0; Operands; FrameApply];
        StrPredicateSlot {
            slot: usize,
            predicate: LoweredStrPredicate,
            needle: Arc<[u8]>,
            span: Span,
        } => BoolStrPredicateSlot = 12 [0; Operands; FrameApply];
        ContainsSlot {
            slot: usize,
            needle: LoweredValue,
            span: Span,
        } => BoolContainsSlot = 13 [0; Operands; FrameApply];
        StrContainsSlot {
            slot: usize,
            needle: Arc<str>,
            span: Span,
        } => BoolStrContainsSlot = 14 [0; Operands; FrameApply];
        TrimEmptySlot {
            slot: usize,
            span: Span,
        } => BoolTrimEmptySlot = 15 [0; Operands; FrameApply];
        TrimStrPredicateSlot {
            slot: usize,
            predicate: LoweredStrPredicate,
            needle: Arc<[u8]>,
            span: Span,
        } => BoolTrimStrPredicateSlot = 16 [0; Operands; FrameApply];
        LiteralCompareSlot {
            op: BinaryOp,
            slot: usize,
            value: LoweredValue,
        } => BoolLiteralCompareSlot = 17 [0; Operands; FrameApply];
    }
    BuildExprRow => ExprView [Expr] {
        Null => ExprNull = 18 [0; Operands; FrameApply; EagerAtom];
        Unit => ExprUnit = 19 [0; Operands; FrameApply; EagerAtom];
        Int(value: i64) => ExprInt = 20 [0; Operands; FrameApply; EagerAtom];
        UInt(value: i64) => ExprUInt = 158 [0; Operands; FrameApply; EagerAtom];
        Float(value: FloatValue) => ExprFloat = 21 [0; Operands; FrameApply; EagerAtom];
        Duration(value: DurationValue) => ExprDuration = 22 [0; Operands; FrameApply; EagerAtom];
        Bool(value: bool) => ExprBool = 23 [0; Operands; FrameApply; EagerAtom];
        Str(value: Arc<str>) => ExprStr = 24 [0; Operands; FrameApply; EagerAtom];
        Bytes(value: Arc<[u8]>) => ExprBytes = 25 [0; Operands; FrameApply; EagerAtom];
        PreparedRegex(value: RegexValue) => ExprPreparedRegex = 26 [0; Operands; FrameApply; EagerAtom];
        PreparedConstant(value: PreparedConstantValue) => ExprPreparedConstant = 27 [0; Operands; FrameApply; EagerAtom];
        Path(value: PathValue) => ExprPath = 28 [0; Operands; FrameApply; EagerAtom];
        FunctionRef {
            function: FunctionName,
            kind: CallableKind,
        } => ExprFunctionRef = 29 [0; Scheduled; FrameApply];
        PathFrom {
            value: BuildExprId,
            span: Span,
        } => ExprPathFrom = 30 [0; Scheduled; FrameApply];
        Param(slot: usize) => ExprParam = 31 [0; Operands; FrameApply; EagerAtom];
        Binary {
            op: BinaryOp,
            left: BuildExprId,
            right: BuildExprId,
            span: Span,
        } => ExprBinary = 33 [0; Operands; FrameControl];
        IfExpr {
            branches: Vec<(BuildExprId, BuildExprId)>,
            else_value: BuildExprId,
            span: Span,
        } => ExprIf = 34 [0; Operands; FrameControl];
        PatternIf {
            branches: Vec<(BuildExprId, BuildExprId, Vec<usize>)>,
            else_value: BuildExprId,
            span: Span,
        } => ExprPatternIf = 35 [0; Scheduled; FrameControl];
        MatchExpr {
            value: BuildExprId,
            arms: Vec<(BuildPatternId, Option<BuildExprId>, BuildExprId)>,
            span: Span,
        } => ExprMatch = 36 [0; Operands; FrameControl];
        StrMatchExpr {
            value: BuildExprId,
            arms: FxHashMap<Arc<str>, BuildExprId>,
            fallback: Option<BuildExprId>,
            span: Span,
        } => ExprStrMatch = 37 [0; Scheduled; FrameControl];
        TagMatchExpr {
            value: BuildExprId,
            arms: FxHashMap<Arc<str>, BuildExprId>,
            fallback: Option<BuildExprId>,
            span: Span,
        } => ExprTagMatch = 38 [0; Scheduled; FrameControl];
        ResultFallback {
            left: BuildExprId,
            right: BuildExprId,
        } => ExprResultFallback = 39 [0; Operands; FrameControl];
        FmtString(parts: Vec<LoweredFmtPart>) => ExprFmtString = 40 [0; Operands; FrameControl];
        PathFmtString {
            parts: Vec<LoweredFmtPart>,
            span: Span,
        } => ExprPathFmtString = 41 [0; Operands; FrameControl];
        // A `g"..."` glob literal expands against the current cwd at evaluation time.
        Glob {
            pattern: Arc<str>,
            span: Span,
        } => ExprGlob = 42 [0; Scheduled; FrameApply];
        Record(entries: Vec<LoweredRecordEntry>) => ExprRecord = 44 [0; Operands; FrameControl];
        // A missing key identifies a Map spread; keyed entries evaluate key before value.
        MapLiteral(entries: Vec<(Option<BuildExprId>, BuildExprId, Span)>) => ExprMapLiteral = 45 [0; Operands; FrameControl];
        RecordUpdate {
            base: BuildExprId,
            updates: LoweredRecordUpdates,
            span: Span,
        } => ExprRecordUpdate = 46 [0; Operands; FrameControl];
        List(values: Vec<BuildExprId>) => ExprList = 47 [0; Operands; FrameApply];
        // Each element records whether it splices, its value, and its source span.
        ListBuild(values: Vec<(bool, BuildExprId, Span)>) => ExprListBuild = 48 [0; Operands; FrameApply];
        // The `map.empty()` builtin constructor (empty list literals already lower via `List`).
        EmptyMap => ExprEmptyMap = 49 [0; Scheduled; FrameApply];
        Range {
            start: BuildExprId,
            end: BuildExprId,
            span: Span,
        } => ExprRange = 51 [0; Scheduled; FrameApply];
        Tag {
            type_name: Name,
            name: Arc<str>,
            fields: Vec<BuildExprId>,
            wire: Option<Arc<crate::sema::wire_enums::WireEnumMapping>>,
        } => ExprTag = 52 [0; Operands; FrameApply];
        ListComp {
            value: BuildExprId,
            qualifiers: LoweredCompQualifiers,
            span: Span,
        } => ExprListComp = 53 [0; Scheduled; FrameControl];
        MapComp {
            key: BuildExprId,
            value: BuildExprId,
            qualifiers: LoweredCompQualifiers,
            span: Span,
        } => ExprMapComp = 54 [0; Scheduled; FrameControl];
        ListPipeline {
            input: BuildExprId,
            stages: Vec<LoweredPipelineStage>,
            span: Span,
        } => ExprPipeline = 55 [0; Scheduled; FrameControl];
        Field {
            base: BuildExprId,
            name: Name,
            span: Span,
        } => ExprField = 56 [0; Operands; FrameApply];
        Index {
            base: BuildExprId,
            index: crate::runtime::eval::IndexOperand<BuildExprId>,
            span: Span,
            key_span: Span,
        } => ExprIndex = 57 [0; Operands; FrameApply];
        /// `base[-distance]` over a list, where the checker saw the negative
        /// literal.
        IndexFromEnd {
            base: BuildExprId,
            distance: crate::runtime::eval::EndDistance,
            span: Span,
        } => ExprIndexFromEnd = 58 [0; Operands; FrameApply];
        Slice {
            base: BuildExprId,
            start: Option<BuildExprId>,
            end: Option<BuildExprId>,
            span: Span,
        } => ExprSlice = 59 [0; Operands; FrameApply];
        Method {
            receiver: BuildExprId,
            name: NameText,
            args: Vec<BuildExprId>,
            span: Span,
        } => ExprMethod = 60 [0; Operands; FrameControl];
        StrByteLen {
            receiver: BuildExprId,
            span: Span,
        } => ExprStrByteLen = 61 [0; Operands; FrameApply];
        StrByteAt {
            receiver: BuildExprId,
            index: BuildExprId,
            span: Span,
        } => ExprStrByteAt = 62 [0; Operands; FrameApply];
        StrPredicate {
            receiver: BuildExprId,
            predicate: LoweredStrPredicate,
            needle: BuildExprId,
            span: Span,
        } => ExprStrPredicate = 63 [0; Operands; FrameApply];
        TargetVariant { variant: Name, families: Vec<Name> } => ExprTargetVariant = 160 [0; Scheduled; FrameApply];
        Require {
            value: BuildExprId,
            check: LoweredTypeCheck,
            span: Span,
            unknown_fields: crate::syntax::arena::UnknownFields,
        } => ExprRequire = 65 [0; Operands; FrameControl];
        CheckedValue {
            value: BuildExprId,
            check: LoweredValueCheck,
            span: Span,
        } => ExprCheckedValue = 66 [0; Operands; FrameControl];
        // Boxed because captured and spawned runs are cold, unusually wide
        // payloads that would otherwise determine the size of every expression.
        RunCapture(value: Box<LoweredRunCapture>) => ExprRunCapture = 67 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        RunPipeline {
            segments: Vec<LoweredRunPipelineSegment>,
            propagate: bool,
            span: Span,
        } => ExprRunPipeline = 68 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        SpawnRun(value: Box<LoweredSpawnRun>) => ExprSpawnRun = 69 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        SpawnCommand {
            command: BuildExprId,
            span: Span,
        } => ExprSpawnCommand = 70 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        Wait {
            target: BuildExprId,
            span: Span,
        } => ExprWait = 71 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        Capture {
            body: Vec<BuildStmtId>,
            span: Span,
        } => ExprCapture = 72 [0; Scheduled; FrameControl];
        ValueBlock {
            body: Vec<BuildStmtId>,
            span: Span,
        } => ExprValueBlock = 73 [0; Scheduled; FrameControl];
        ErrorContext {
            message: BuildExprId,
            body: Vec<BuildStmtId>,
            span: Span,
        } => ExprErrorContext = 74 [0; Scheduled; FrameControl];
        ContextScope {
            kind: crate::syntax::arena::ContextScopeKind,
            input: BuildExprId,
            body: Vec<BuildStmtId>,
            span: Span,
        } => ExprContextScope = 75 [EFFECT_CWD | EFFECT_ENV | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        Loop {
            body: Vec<BuildStmtId>,
            span: Span,
        } => ExprLoop = 76 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        Retry {
            delays: Vec<BuildExprId>,
            pattern: Option<BuildPatternId>,
            body: Vec<BuildStmtId>,
            span: Span,
            schedule: crate::syntax::arena::RetrySchedule,
        } => ExprRetry = 77 [0; Scheduled; FrameControl];
        FsFiles {
            root: BuildExprId,
            gitignore: Option<BuildExprId>,
            stat: Option<BuildExprId>,
            hidden: Option<BuildExprId>,
            exts: Option<BuildExprId>,
            result_wrapped: bool,
            span: Span,
        } => ExprFsFiles = 78 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        FsWalk {
            root: BuildExprId,
            gitignore: Option<BuildExprId>,
            stat: Option<BuildExprId>,
            hidden: Option<BuildExprId>,
            ignore_names: Option<BuildExprId>,
            result_wrapped: bool,
            span: Span,
        } => ExprFsWalk = 79 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        FsList {
            op: RuntimeOp,
            path: BuildExprId,
            stat: Option<BuildExprId>,
            ordered: Option<BuildExprId>,
            span: Span,
        } => ExprFsList = 80 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        FsTempDir {
            span: Span,
        } => ExprFsTempDir = 81 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        FsMkdir {
            path: BuildExprId,
            parents: Option<BuildExprId>,
            span: Span,
        } => ExprFsMkdir = 82 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        FsRemove {
            path: BuildExprId,
            missing_ok: Option<BuildExprId>,
            span: Span,
        } => ExprFsRemove = 83 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathReadText {
            path: BuildExprId,
            span: Span,
        } => ExprPathReadText = 84 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathReadBytes {
            path: BuildExprId,
            span: Span,
        } => ExprPathReadBytes = 85 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathExists {
            path: BuildExprId,
            span: Span,
        } => ExprPathExists = 86 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathExecutable {
            path: BuildExprId,
            span: Span,
        } => ExprPathExecutable = 87 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathDu {
            path: BuildExprId,
            span: Span,
        } => ExprPathDu = 88 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathMetadata {
            path: BuildExprId,
            span: Span,
        } => ExprPathMetadata = 89 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathReadlink {
            path: BuildExprId,
            span: Span,
        } => ExprPathReadlink = 90 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathResolve {
            path: BuildExprId,
            span: Span,
        } => ExprPathResolve = 91 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathWrite {
            path: BuildExprId,
            data: BuildExprId,
            atomic: bool,
            span: Span,
        } => ExprPathWrite = 92 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathMkdir {
            path: BuildExprId,
            parents: Option<BuildExprId>,
            span: Span,
        } => ExprPathMkdir = 93 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        PathRemove {
            path: BuildExprId,
            missing_ok: Option<BuildExprId>,
            span: Span,
        } => ExprPathRemove = 94 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        ModuleCall {
            op: RuntimeOp,
            call_plan: Option<Arc<crate::runtime::eval::ModuleCallPlan>>,
            args: Vec<Option<BuildExprId>>,
            span: Span,
        } => ExprModuleCall = 99 [EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        ProcessCommandArgv(value: Box<LoweredProcessCommandArgv>) => ExprProcessCommandArgv = 100 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameApply];
        Abort {
            status: BuildExprId,
            span: Span,
        } => ExprAbort = 102 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        Fail {
            message: BuildExprId,
            span: Span,
        } => ExprFail = 103 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameApply];
        Ok(value: BuildExprId) => ExprOk = 104 [0; Operands; FrameControl];
        Err {
            value: BuildExprId,
            cause: Option<BuildExprId>,
        } => ExprErr = 105 [0; Operands; FrameControl];
        // Boxed: `LoweredErrorExpr::Structured` inlines three `String`s plus two
        // `Vec`s (~96 bytes) that would otherwise size every `BuildExprId` variant
        // for the sake of the comparatively rare structured-error-literal case.
        Error(value: Box<LoweredErrorExpr>) => ExprError = 106 [0; Scheduled; FrameApply];
        Try {
            value: BuildExprId,
            span: Span,
        } => ExprTry = 107 [EFFECT_PROPAGATE | EFFECT_TRACE; Operands; FrameControl];
        Call {
            function: LoweredFunctionKey,
            args: Vec<LoweredCallArg>,
            span: Span,
        } => ExprCall = 108 [EFFECT_TRACE; Scheduled; FrameControl];
        DirectPureCall {
            function: LoweredFunctionKey,
            args: Vec<LoweredCallArg>,
            span: Span,
        } => ExprDirectPureCall = 109 [EFFECT_TRACE; Scheduled; FrameControl];
        /// A call to an implementation a loading program published.
        ///
        /// Used only by a dynamically loaded module that links its standard-library
        /// calls to the implementations its loader already prepared, so the callee
        /// has no local function identity to encode.
        ExternalCall {
            function: QualifiedName,
            args: Vec<LoweredCallArg>,
            span: Span,
        } => ExprExternalCall = 110 [EFFECT_TRACE; Scheduled; FrameControl];
        DynamicCall {
            callee: BuildExprId,
            args: Vec<LoweredCallArg>,
            span: Span,
        } => ExprDynamicCall = 111 [EFFECT_DYNAMIC_CALL | EFFECT_TRACE; Scheduled; FrameControl];
        SelfCall {
            args: Vec<LoweredCallArg>,
            span: Span,
        } => ExprSelfCall = 112 [EFFECT_TRACE; Scheduled; FrameControl];
        /// A call through a value of a callable type. `signature` is the checked
        /// `Type::Callable` the arguments were bound against, and `kind` its
        /// actual kind. `args` follows the checked parameter layout.
        TypedCall {
            callee: BuildExprId,
            kind: CallableKind,
            signature: Type,
            args: Vec<LoweredCallArg>,
            span: Span,
        } => ExprTypedCall = 113 [EFFECT_DYNAMIC_CALL | EFFECT_TRACE; Scheduled; FrameControl];
        /// What `Proc.call` returns for the call it wraps: the `Result` the proc
        /// returned, or `Ok` of any other value. A dynamic handle does not say
        /// what its proc returns, so the checker types the call `Result[Any]`
        /// and this makes every proc honor that.
        CodecSchema {
            op: RuntimeOp,
            format: BuildExprId,
            input: BuildExprId,
            check: LoweredTypeCheck,
            span: Span,
        } => ExprCodecSchema = 159 [EFFECT_HOST | EFFECT_TRACE; Operands; FrameControl];
        ProcCallResult(value: BuildExprId) => ExprProcCallResult = 114 [0; Scheduled; FrameControl];
    }
    BuildStmtRow => StmtView [Stmt] {
        Let {
            slot: usize,
            value: BuildExprId,
            annotation: Option<Type>,
        } => StmtLet = 115 [0; Scheduled; FrameControl];
        /// `guard let slot = value else { |failure| ... }`: evaluate
        /// `value` (a `Result`); on `Ok`, bind its inner value to `slot` and
        /// continue; on `Err`, bind the error to `else_param_slot` (if present) and
        /// run `else_body`, which must diverge.
        ///
        /// With `optional`, `value` is an optional instead: `null` runs
        /// `else_body` and any other value is bound to `target` as it is. A null
        /// value carries no error, so an optional guard has no `else_param_slot`.
        Guard {
            target: LoweredCompTarget,
            value: BuildExprId,
            else_param_slot: Option<usize>,
            else_body: Vec<BuildStmtId>,
            span: Span,
            optional: bool,
        } => StmtGuard = 116 [EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameControl];
        LetInt {
            slot: usize,
            value: BuildIntId,
        } => StmtLetInt = 118 [0; Scheduled; FrameControl];
        LetBool {
            slot: usize,
            value: BuildBoolId,
        } => StmtLetBool = 119 [0; Scheduled; FrameControl];
        Assign {
            slot: usize,
            op: AssignOp,
            value: BuildExprId,
            // Validate the final replacement before offering storage to consuming operations.
            check: Option<LoweredTypeCheck>,
            span: Span,
        } => StmtAssign = 120 [0; Scheduled; FrameControl];
        AssignField {
            slot: usize,
            field: Name,
            op: AssignOp,
            value: BuildExprId,
            span: Span,
        } => StmtAssignField = 121 [0; Scheduled; FrameControl];
        AssignFieldInt {
            slot: usize,
            field: Name,
            op: AssignOp,
            value: BuildIntId,
            span: Span,
        } => StmtAssignFieldInt = 122 [0; Scheduled; FrameControl];
        AssignPath {
            slot: usize,
            path: LoweredAssignPath,
            op: AssignOp,
            value: BuildExprId,
            check: Option<LoweredTypeCheck>,
            span: Span,
        } => StmtAssignPath = 123 [0; Scheduled; FrameControl];
        AssignInt {
            slot: usize,
            op: AssignOp,
            value: BuildIntId,
            span: Span,
        } => StmtAssignInt = 124 [0; Scheduled; FrameControl];
        AssignBool {
            slot: usize,
            value: BuildBoolId,
        } => StmtAssignBool = 125 [0; Scheduled; FrameControl];
        Value {
            value: BuildExprId,
        } => StmtValue = 126 [0; Scheduled; FrameControl];
        Assert {
            value: BuildExprId,
            message: Option<BuildExprId>,
            span: Span,
        } => StmtAssert = 127 [0; Scheduled; FrameControl];
        Expr {
            value: BuildExprId,
            span: Span,
        } => StmtExpr = 128 [0; Scheduled; FrameControl];
        If {
            branches: Vec<(BuildExprId, Vec<BuildStmtId>)>,
            else_body: Option<Vec<BuildStmtId>>,
        } => StmtIf = 129 [0; Scheduled; FrameControl];
        IfBool {
            branches: Vec<(BuildBoolId, Vec<BuildStmtId>)>,
            else_body: Option<Vec<BuildStmtId>>,
        } => StmtIfBool = 130 [0; Scheduled; FrameControl];
        While {
            condition: BuildExprId,
            body: Vec<BuildStmtId>,
        } => StmtWhile = 131 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        WhileBool {
            condition: BuildBoolId,
            body: Vec<BuildStmtId>,
        } => StmtWhileBool = 132 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        PatternIf {
            branches: Vec<(BuildExprId, Vec<BuildStmtId>, Vec<usize>)>,
            else_body: Option<Vec<BuildStmtId>>,
            span: Span,
        } => StmtPatternIf = 133 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        PatternWhile {
            condition: BuildExprId,
            body: Vec<BuildStmtId>,
            captures: Vec<usize>,
            span: Span,
        } => StmtPatternWhile = 134 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        Match {
            value: BuildExprId,
            arms: Vec<(BuildPatternId, Option<BuildExprId>, Vec<BuildStmtId>)>,
            span: Span,
        } => StmtMatch = 135 [0; Scheduled; FrameControl];
        StrMatch {
            value: BuildExprId,
            arms: FxHashMap<Arc<str>, Vec<BuildStmtId>>,
            fallback: Option<Vec<BuildStmtId>>,
            span: Span,
        } => StmtStrMatch = 136 [0; Scheduled; FrameControl];
        TagMatch {
            value: BuildExprId,
            arms: FxHashMap<Arc<str>, Vec<BuildStmtId>>,
            fallback: Option<Vec<BuildStmtId>>,
            span: Span,
        } => StmtTagMatch = 137 [0; Scheduled; FrameControl];
        For {
            slot: usize,
            iter: BuildExprId,
            body: Vec<BuildStmtId>,
            span: Span,
        } => StmtFor = 138 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        // Select a recursive record target into independent local values.
        LetRecord {
            source: BuildExprId,
            target: LoweredCompTarget,
            span: Span,
        } => StmtLetRecord = 139 [0; Scheduled; FrameControl];
        // Select the recursive record target anew for each iteration.
        ForRecord {
            target: LoweredCompTarget,
            iter: BuildExprId,
            body: Vec<BuildStmtId>,
            span: Span,
        } => StmtForRecord = 140 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        ForStrLines {
            slot: usize,
            text: BuildExprId,
            body: Vec<BuildStmtId>,
            span: Span,
        } => StmtForStrLines = 141 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        ScanLines {
            text_slot: usize,
            line_slot: usize,
            checks: Vec<ScanCheck>,
            span: Span,
        } => StmtScanLines = 142 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        ScanBytes {
            config: ScanBytes,
        } => StmtScanBytes = 143 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        Print {
            args: Vec<BuildExprId>,
            stderr: bool,
            flush: bool,
            propagate_result: bool,
            span: Span,
        } => StmtPrint = 144 [EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        Run {
            value: BuildExprId,
            propagate_result: bool,
        } => StmtRun = 148 [EFFECT_PROCESS | EFFECT_CANCELLATION | EFFECT_PROPAGATE | EFFECT_HOST | EFFECT_TRACE; Scheduled; FrameControl];
        Loop {
            body: Vec<BuildStmtId>,
        } => StmtLoop = 149 [EFFECT_CANCELLATION; Scheduled; FrameControl];
        Return {
            value: BuildExprId,
        } => StmtReturn = 150 [0; Scheduled; FrameControl];
        Yield {
            value: BuildExprId,
        } => StmtYield = 151 [0; Scheduled; FrameControl];
        YieldDelegate {
            value: BuildExprId,
            span: Span,
        } => StmtYieldDelegate = 152 [0; Scheduled; FrameControl];
        Break => StmtBreak = 153 [0; Scheduled; FrameControl];
        BreakValue {
            value: BuildExprId,
        } => StmtBreakValue = 154 [0; Scheduled; FrameControl];
        Continue => StmtContinue = 155 [0; Scheduled; FrameControl];
        Defer {
            value: BuildExprId,
            kind: DeferKind,
        } => StmtDefer = 156 [EFFECT_DEFER | EFFECT_PROPAGATE | EFFECT_TRACE; Scheduled; FrameControl];
        DefaultParameter {
            slot: usize,
            value: BuildExprId,
            kind: LoweredType,
            check: Option<LoweredTypeCheck>,
            span: Span,
        } => StmtDefaultParameter = 157 [0; Scheduled; FrameControl];
    }
}

pattern_schema! {
    enum FullPatternTag {
        Alias = 0 {
            pattern: BuildPatternId,
            slot: usize,
        } [Normal, CaptureSlots],
        Alternation = 1 {
            patterns: Vec<BuildPatternId>,
        } [Normal, Alternation],
        List = 2 {
            elements: Vec<BuildPatternId>,
            rest: Option<BuildPatternId>,
        } [Normal, ListRest],
        TagType = 3 {
            type_name: Name,
            variants: Vec<Name>,
        } [Normal, None],
        RecordTest = 4 {
            fields: Vec<(Name, BuildPatternId)> => Box<Vec<(Name, BuildPatternId)>>,
        } [Normal, None],
        ResultTest = 5 {
            ok: bool,
            inner: BuildPatternId,
        } [Normal, None],
        TagTest = 6 {
            type_name: Name,
            name: Name,
            fields: Vec<BuildPatternId>,
        } [Normal, None],
        ErrorTest = 7 {
            family: Name,
            variant: Name,
            fields: Vec<(Name, BuildPatternId)> => Box<Vec<(Name, BuildPatternId)>>,
        } [Normal, None],
        Wildcard = 8 [Normal, None],
        /// `name => …`: always matches, binds the scrutinee to `slot`.
        Bind = 9 {
            slot: usize,
        } [Normal, None],
        /// `name is T => …` / `_ is T => …`: matches when the value's runtime type
        /// satisfies `ty`, binding `slot` when present.
        Type = 10 {
            ty: Type,
            slot: Option<usize>,
        } [Normal, None],
        Literal = 11 (value: LoweredValue) [Normal, None],
        ResultOk = 12 {
            slot: Option<usize>,
            unit_only: bool,
        } [Normal, None],
        ResultErr = 13 {
            slot: Option<usize>,
            unit_only: bool,
        } [Normal, None],
        /// `is Facet => …` tests whether the error value carries `facet`.
        /// `result_wrapped` distinguishes `Err(is Facet)` from standalone `is Facet`.
        Facet = 15 {
            facet: Name,
            result_wrapped: bool,
        } [Normal, None],
        Tag = 16 {
            type_name: Name,
            name: Name,
            slots: BuildPatternIdSlots,
        } [Normal, None],
        /// The literal `segments` surround `holes`, one more segment than hole.
        /// Each hole is a wildcard or binding, and `kinds` controls text conversion.
        Text = 17 {
            holes: Vec<BuildPatternId>,
            kinds: Vec<crate::sema::check::TextHoleKind>,
            segments: Vec<Arc<str>>,
        } [Text, None],
    }
}

fn expression_tag_test_prefix_matches(tag_name: &str, test_suffix: &str) -> bool {
    let Some(expression_name) = tag_name.strip_prefix("Expr") else {
        return false;
    };
    let mut prefix = String::with_capacity(expression_name.len() + 2);
    for (index, byte) in expression_name.bytes().enumerate() {
        if byte.is_ascii_uppercase() {
            if index != 0 {
                prefix.push('_');
            }
            prefix.push(char::from(byte.to_ascii_lowercase()));
        } else {
            prefix.push(char::from(byte));
        }
    }
    test_suffix == prefix
        || test_suffix
            .strip_prefix(&prefix)
            .is_some_and(|remaining| remaining.starts_with('_'))
}

#[cfg(test)]
mod tests {
    use super::{
        FrameStrategy, FullPatternTag, FullTag, INSTRUCTION_TAGS, InPlaceClass, InstructionKind,
        PATTERN_TAGS, RouteWitnessCapability,
    };

    #[test]
    fn instruction_classes_include_only_operations_that_never_run_script() {
        let operands = r#"
            IntInt
            IntSlot
            IntBinary
            IntStrByteLenSlot
            IntStrCountLinesSlot
            IntStrByteAtSlot
            IntFieldSlot
            IntListIndexSlot
            BoolBool
            BoolSlot
            BoolNot
            BoolAnd
            BoolOr
            BoolIntCompare
            BoolStrPredicateSlot
            BoolContainsSlot
            BoolStrContainsSlot
            BoolTrimEmptySlot
            BoolTrimStrPredicateSlot
            BoolLiteralCompareSlot
            ExprNull
            ExprUnit
            ExprInt
            ExprUInt
            ExprFloat
            ExprDuration
            ExprBool
            ExprStr
            ExprBytes
            ExprPreparedRegex
            ExprPreparedConstant
            ExprPath
            ExprParam
            ExprBinary
            ExprSlice
            ExprStrByteLen
            ExprStrByteAt
            ExprStrPredicate
            ExprMethod
            ExprIf
            ExprMatch
            ExprResultFallback
            ExprFmtString
            ExprPathFmtString
            ExprRecord
            ExprMapLiteral
            ExprRecordUpdate
            ExprList
            ExprListBuild
            ExprField
            ExprIndex
            ExprIndexFromEnd
            ExprCodecSchema
            ExprRequire
            ExprCheckedValue
            ExprOk
            ExprErr
            ExprTry
            ExprTag
        "#;
        let names: Vec<_> = operands.split_whitespace().collect();
        assert_eq!(names.len(), 59);
        for tag in INSTRUCTION_TAGS {
            let expected = if names.contains(&tag.name()) { InPlaceClass::Operands } else { InPlaceClass::Scheduled };
            assert_eq!(tag.in_place_class(), expected, "{}", tag.name());
        }

        let scheduled_apply = [
            "ExprRange",
            "ExprFunctionRef",
            "ExprPathFrom",
            "ExprGlob",
            "ExprEmptyMap",
            "ExprTargetVariant",
            "ExprAbort",
            "ExprFail",
            "ExprError",
        ];
        assert_eq!(scheduled_apply.len(), 9);
        for name in scheduled_apply {
            let tag = INSTRUCTION_TAGS
                .iter()
                .copied()
                .find(|tag| tag.name() == name)
                .expect("scheduled frame-apply tag is in the instruction schema");
            assert_eq!(tag.frame_strategy(), FrameStrategy::FrameApply, "{name}");
            assert_eq!(tag.in_place_class(), InPlaceClass::Scheduled, "{name}");
        }

        let host_apply = [
            "ExprFsFiles",
            "ExprFsWalk",
            "ExprFsList",
            "ExprFsTempDir",
            "ExprFsMkdir",
            "ExprFsRemove",
            "ExprPathReadText",
            "ExprPathReadBytes",
            "ExprPathExists",
            "ExprPathExecutable",
            "ExprPathDu",
            "ExprPathMetadata",
            "ExprPathReadlink",
            "ExprPathResolve",
            "ExprPathWrite",
            "ExprPathMkdir",
            "ExprPathRemove",
        ];
        assert_eq!(host_apply.len(), 17);
        for name in host_apply {
            let tag = INSTRUCTION_TAGS
                .iter()
                .copied()
                .find(|tag| tag.name() == name)
                .expect("host frame-apply tag is in the instruction schema");
            assert_eq!(tag.frame_strategy(), FrameStrategy::FrameApply, "{name}");
            assert_eq!(tag.in_place_class(), InPlaceClass::Scheduled, "{name}");
        }
    }

    #[test]
    fn frame_apply_strategy_covers_the_ordered_value_cohorts() {
        let eager: Vec<_> = INSTRUCTION_TAGS
            .iter()
            .filter(|tag| tag.frame_strategy() == FrameStrategy::FrameApply)
            .map(|tag| tag.name())
            .collect();
        assert_eq!(
            eager,
            [
                "IntInt",
                "IntSlot",
                "IntBinary",
                "IntStrByteLenSlot",
                "IntStrCountLinesSlot",
                "IntStrByteAtSlot",
                "IntFieldSlot",
                "IntListIndexSlot",
                "BoolBool",
                "BoolSlot",
                "BoolNot",
                "BoolAnd",
                "BoolOr",
                "BoolIntCompare",
                "BoolStrPredicateSlot",
                "BoolContainsSlot",
                "BoolStrContainsSlot",
                "BoolTrimEmptySlot",
                "BoolTrimStrPredicateSlot",
                "BoolLiteralCompareSlot",
                "ExprNull",
                "ExprUnit",
                "ExprInt",
                "ExprUInt",
                "ExprFloat",
                "ExprDuration",
                "ExprBool",
                "ExprStr",
                "ExprBytes",
                "ExprPreparedRegex",
                "ExprPreparedConstant",
                "ExprPath",
                "ExprFunctionRef",
                "ExprPathFrom",
                "ExprParam",
                "ExprGlob",
                "ExprList",
                "ExprListBuild",
                "ExprEmptyMap",
                "ExprRange",
                "ExprTag",
                "ExprField",
                "ExprIndex",
                "ExprIndexFromEnd",
                "ExprSlice",
                "ExprStrByteLen",
                "ExprStrByteAt",
                "ExprStrPredicate",
                "ExprTargetVariant",
                "ExprFsFiles",
                "ExprFsWalk",
                "ExprFsList",
                "ExprFsTempDir",
                "ExprFsMkdir",
                "ExprFsRemove",
                "ExprPathReadText",
                "ExprPathReadBytes",
                "ExprPathExists",
                "ExprPathExecutable",
                "ExprPathDu",
                "ExprPathMetadata",
                "ExprPathReadlink",
                "ExprPathResolve",
                "ExprPathWrite",
                "ExprPathMkdir",
                "ExprPathRemove",
                "ExprProcessCommandArgv",
                "ExprAbort",
                "ExprFail",
                "ExprError",
            ]
        );
        assert_eq!(
            FullTag::StmtLet.frame_strategy(),
            FrameStrategy::FrameControl
        );
        assert_eq!(
            FullTag::ExprLoop.frame_strategy(),
            FrameStrategy::FrameControl
        );
        assert_eq!(
            FullTag::ExprRetry.frame_strategy(),
            FrameStrategy::FrameControl
        );
        for tag in [
            FullTag::ExprBinary,
            FullTag::ExprPatternIf,
            FullTag::ExprStrMatch,
            FullTag::ExprTagMatch,
            FullTag::ExprExternalCall,
            FullTag::StmtStrMatch,
            FullTag::StmtTagMatch,
            FullTag::ExprPipeline,
            FullTag::ExprRunCapture,
            FullTag::ExprRunPipeline,
            FullTag::ExprSpawnRun,
            FullTag::ExprSpawnCommand,
            FullTag::ExprWait,
            FullTag::StmtRun,
        ] {
            assert_eq!(tag.frame_strategy(), FrameStrategy::FrameControl, "{}", tag.name());
        }
    }

    #[test]
    fn route_witness_capabilities_follow_expression_schema_rows() {
        for tag in INSTRUCTION_TAGS {
            assert_eq!(
                tag.route_witness_capability().is_some(),
                tag.kind() == InstructionKind::Expr,
                "{}",
                tag.name(),
            );
        }
        for (tag, capability) in [
            (FullTag::ExprList, RouteWitnessCapability::RecursiveApply),
            (FullTag::ExprEmptyMap, RouteWitnessCapability::ScheduledApply),
            (FullTag::ExprBinary, RouteWitnessCapability::RecursiveControl),
            (FullTag::ExprIf, RouteWitnessCapability::RecursiveControl),
            (FullTag::ExprLoop, RouteWitnessCapability::ScheduledControl),
        ] {
            assert_eq!(tag.route_witness_capability(), Some(capability));
        }
        assert_eq!(
            FullTag::expression_test_tag("if_non_in_place_selection"),
            Some(FullTag::ExprIf),
        );
        assert_eq!(
            FullTag::expression_test_tag("match_non_in_place_selection"),
            Some(FullTag::ExprMatch),
        );
        assert_eq!(
            FullTag::expression_test_tag("path_fmt_string"),
            Some(FullTag::ExprPathFmtString),
        );
    }

    #[test]
    fn eager_atom_classification_matches_schema_rows() {
        let expected = [
            FullTag::ExprNull,
            FullTag::ExprUnit,
            FullTag::ExprInt,
            FullTag::ExprUInt,
            FullTag::ExprFloat,
            FullTag::ExprDuration,
            FullTag::ExprBool,
            FullTag::ExprStr,
            FullTag::ExprBytes,
            FullTag::ExprPreparedRegex,
            FullTag::ExprPreparedConstant,
            FullTag::ExprPath,
            FullTag::ExprParam,
        ];
        let classified: Vec<_> = INSTRUCTION_TAGS
            .iter()
            .copied()
            .filter(|tag| tag.is_eager_atom())
            .collect();
        assert_eq!(classified, expected);

        for tag in INSTRUCTION_TAGS {
            assert_eq!(tag.is_eager_atom(), expected.contains(tag), "{}", tag.name());
        }
        for tag in expected {
            assert_eq!(tag.kind(), InstructionKind::Expr, "{}", tag.name());
            assert_eq!(tag.effects(), 0, "{}", tag.name());
            assert_eq!(tag.in_place_class(), InPlaceClass::Operands, "{}", tag.name());
            assert_eq!(tag.frame_strategy(), FrameStrategy::FrameApply, "{}", tag.name());
        }
    }

    #[test]
    fn frame_apply_strategy_covers_typed_integer_and_boolean_instructions() {
        let typed = [
            FullTag::IntInt,
            FullTag::IntSlot,
            FullTag::IntBinary,
            FullTag::IntStrByteLenSlot,
            FullTag::IntStrCountLinesSlot,
            FullTag::IntStrByteAtSlot,
            FullTag::IntFieldSlot,
            FullTag::IntListIndexSlot,
            FullTag::BoolBool,
            FullTag::BoolSlot,
            FullTag::BoolNot,
            FullTag::BoolAnd,
            FullTag::BoolOr,
            FullTag::BoolIntCompare,
            FullTag::BoolStrPredicateSlot,
            FullTag::BoolContainsSlot,
            FullTag::BoolStrContainsSlot,
            FullTag::BoolTrimEmptySlot,
            FullTag::BoolTrimStrPredicateSlot,
            FullTag::BoolLiteralCompareSlot,
        ];
        for tag in typed {
            assert_eq!(tag.frame_strategy(), FrameStrategy::FrameApply, "{}", tag.name());
        }
        for tag in [
            FullTag::StmtAssignFieldInt,
            FullTag::StmtAssignInt,
            FullTag::StmtAssignBool,
            FullTag::StmtAssert,
        ] {
            assert_eq!(tag.frame_strategy(), FrameStrategy::FrameControl, "{}", tag.name());
        }
    }

    #[test]
    fn pattern_schema_preserves_all_tag_ordinals() {
        assert_eq!(PATTERN_TAGS.len(), 17);
        assert_eq!(
            PATTERN_TAGS.iter().map(|tag| *tag as u8).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17],
        );
        assert_eq!(FullPatternTag::Text as u8, 17);
    }
}

macro_rules! driver_encode_field {
    ($field:ident, $builder:ident, $output:ident, $span:ident) => {
        $field.encode($builder, $output)?;
    };
    ($field:ident, $builder:ident, $output:ident, $span:ident, eager) => {
        $field.encode($builder, $output)?;
    };
    ($field:ident, $builder:ident, $output:ident, $span:ident, child) => {
        $output.push((*$field).ok_or_else(|| {
            IrBuildError::format("driver_use_program", Some($span), 0, 0)
        })?);
    };
    ($field:ident, $builder:ident, $output:ident, $span:ident, slot_count) => {
        $output.push(u32::try_from(*$field).map_err(|_| {
            IrBuildError::format("signal_hook_slot_overflow", Some($span), 0, 0)
        })?);
    };
    ($field:ident, $builder:ident, $output:ident, $span:ident, identity) => {
        $output.push($builder.intern_binding_identity(*$field)?);
    };
}

macro_rules! driver_borrow_field {
    ($field:ident, $ty:ty, $context:ident, $payload:ident) => {
        let $field = <$ty>::borrow($context, &mut $payload.cursor)?;
    };
    ($field:ident, $ty:ty, $context:ident, $payload:ident, eager) => {
        let mut $field = <$ty>::borrow($context, &mut $payload.cursor)?;
        $field.preflight()?;
    };
    ($field:ident, $ty:ty, $context:ident, $payload:ident, slot_count) => {
        let $field = $payload.raw()? as usize;
    };
    ($field:ident, $ty:ty, $context:ident, $payload:ident, $policy:ident) => {
        let $field = <$ty>::borrow($context, &mut $payload.cursor)?;
    };
}

macro_rules! driver_verify_field {
    ($ty:ty, $decoder:ident, $payload:ident, $expected:ident, $child:ident) => {
        <$ty>::verify($decoder, $payload)?;
    };
    ($ty:ty, $decoder:ident, $payload:ident, $expected:ident, $child:ident, eager) => {
        <$ty>::verify($decoder, $payload)?;
    };
    ($ty:ty, $decoder:ident, $payload:ident, $expected:ident, $child:ident, child) => {
        $child = Some(u32::decode($decoder, $payload)?);
    };
    ($ty:ty, $decoder:ident, $payload:ident, $expected:ident, $child:ident, slot_count) => {
        let slot_count = u32::decode($decoder, $payload)?;
        if slot_count != $expected {
            return Err(IrVerifyError::new(
                "signal hook slot count does not match its driver step",
            ));
        }
    };
    ($ty:ty, $decoder:ident, $payload:ident, $expected:ident, $child:ident, identity) => {
        let binding_identity = u32::decode($decoder, $payload)?;
        let identity = $decoder
            .store
            .binding_identities
            .get(binding_identity as usize)
            .ok_or_else(|| IrVerifyError::new("driver binding identity is out of bounds"))?;
        if identity.flags & !0b11 != 0 || identity.reserved != [0; 3] {
            return Err(IrVerifyError::new("driver binding identity metadata is invalid"));
        }
        let name = $decoder.store.string(identity.name)?;
        if name.is_empty() {
            return Err(IrVerifyError::new("driver binding identity name is empty"));
        }
        if identity.owner != IR_NONE {
            $decoder.store.string(identity.owner)?;
        }
        if identity.flags & 1 != 0
            && (identity.flags != 1 || name != "args" || identity.owner != IR_NONE)
        {
            return Err(IrVerifyError::new("built-in binding identity is invalid"));
        }
    };
}

macro_rules! driver_payload_shape {
    ($ty:ty) => { <$ty as super::wire_shape::PayloadWords>::shape() };
    ($ty:ty, eager) => { <$ty as super::wire_shape::PayloadWords>::shape() };
    ($ty:ty, child) => { super::wire_shape::PayloadShape::Word(super::wire_shape::WordRole::ChildProgram) };
    ($ty:ty, slot_count) => { super::wire_shape::PayloadShape::Word(super::wire_shape::WordRole::Raw) };
    ($ty:ty, identity) => { super::wire_shape::PayloadShape::Word(super::wire_shape::WordRole::BindingIdentity) };
}

macro_rules! driver_schema {
    (
        $tag_enum:ident;
        $(
            $variant:ident {
                $($field:ident: $write_ty:ty => $read_ty:ty $([$policy:ident])?),* $(,)?
            }
        )*
    ) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u8)]
        pub(in crate::runtime::eval) enum $tag_enum {
            $($variant,)*
        }

        pub(in crate::runtime::eval) enum DriverPayloadRowRef<'a> {
            $($variant { $($field: &'a $write_ty),* },)*
        }

        impl $tag_enum {
            pub(in crate::runtime::eval) fn payload_shape(self) -> &'static [super::wire_shape::PayloadShape] {
                match self {
                    $(Self::$variant => super::wire_shape::cached_payload!(Vec<super::wire_shape::PayloadShape>;
                        vec![$(driver_payload_shape!($read_ty $(, $policy)?)),*]),)*
                }
            }
        }

        pub(in crate::runtime::eval) enum DriverPayloadView<'a> {
            $($variant {
                $($field: <$read_ty as BorrowCodec>::View<'a>),*
            },)*
        }

        impl DriverPayloadRowRef<'_> {
            pub(in crate::runtime::eval) fn encode(
                self,
                builder: &mut FullBuilder,
                output: &mut Vec<u32>,
                error_span: Span,
            ) -> Result<FullDriverTag, IrBuildError> {
                Ok(match self {
                    $(
                        Self::$variant { $($field),* } => {
                            $(driver_encode_field!($field, builder, output, error_span $(, $policy)?);)*
                            FullDriverTag::$variant
                        }
                    )*
                })
            }
        }

        impl<'a> DriverPayloadView<'a> {
            pub(in crate::runtime::eval) fn decode<'e>(
                execution: &'e FullExecution<'_>,
                tag: FullDriverTag,
                mut payload: FullPayload<'e>,
            ) -> Result<DriverPayloadView<'e>, IrVerifyError> {
                let context = DecodeContext::for_payload(execution, &payload);
                let value = match tag {
                    $(
                        FullDriverTag::$variant => {
                            $(
                                driver_borrow_field!($field, $read_ty, context, payload $(, $policy)?);
                            )*
                            DriverPayloadView::$variant { $($field),* }
                        }
                    )*
                };
                payload.finish()?;
                Ok(value)
            }

            pub(in crate::runtime::eval) fn verify_fields(
                decoder: &FullDecoder<'_>,
                tag: FullDriverTag,
                payload: &mut FullCursor<'_>,
                expected_slot_count: u32,
            ) -> Result<Option<u32>, IrVerifyError> {
                match tag {
                    $(
                        FullDriverTag::$variant => {
                            #[allow(unused_mut, unused_assignments)]
                            let mut child_program = None;
                            $(driver_verify_field!(
                                $read_ty, decoder, payload, expected_slot_count, child_program
                                $(, $policy)?
                            );)*
                            Ok(child_program)
                        }
                    )*
                }
            }
        }
    };
}

// These rows define payload order for encoding, borrowed execution, and verification.
driver_schema! {
    FullDriverTag;
    Skip {}
    Use {
        key: Arc<str> => Arc<str>,
        alias: Option<Name> => Option<Name>,
        path: Vec<Name> => Vec<Name> [eager],
        namespace: Name => Name,
        exports: Vec<LoweredModuleExport> => Vec<LoweredModuleExport> [eager],
        child_program: Option<u32> => u32 [child],
        span: Span => Span,
    }
    Let {
        target: Name => Name,
        ty: Option<LoweredType> => Option<LoweredType>,
        validation: Option<LoweredTypeCheck> => Option<LoweredTypeCheck>,
        annotation: Option<Type> => Option<Type>,
        mutable: bool => bool,
        value: BuildExprId => BuildExprId,
        value_span: Span => Span,
    }
    LetRecord {
        source: BuildExprId => BuildExprId,
        fields: Vec<(Name, usize)> => Vec<(Name, usize)> [eager],
        target: LoweredCompTarget => LoweredCompTarget,
        mutable: bool => bool,
        span: Span => Span,
    }
    Assign {
        target: Name => Name,
        binding_identity: LoweredBindingIdentity => u32 [identity],
        op: AssignOp => AssignOp,
        value: BuildExprId => BuildExprId,
        span: Span => Span,
    }
    Discard {
        value: BuildExprId => BuildExprId,
        span: Span => Span,
    }
    Stmt {
        statement: BuildStmtId => BuildStmtId,
    }
    Expr {
        value: BuildExprId => BuildExprId,
    }
    Defer {
        value: BuildExprId => BuildExprId,
        on_error: bool => bool,
        span: Span => Span,
    }
    SignalHook {
        signal: Name => Name,
        pre_cancel: Option<String> => Option<String>,
        body: Vec<BuildStmtId> => Vec<BuildStmtId>,
        slots: Vec<LoweredTopLevelSlot> => Vec<LoweredTopLevelSlot> [eager],
        slot_count: usize => usize [slot_count],
        span: Span => Span,
    }
}
