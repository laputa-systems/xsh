#[cfg(test)]
use super::IrRange;
use super::{
    FullCodec, FullStore, stage_view_decoder, FullCursor, Name, LoweredFunctionKey, Span, Arc,
    NameText, PathValue, PreparedConstantValue, RegexValue, Type, LoweredType, LoweredValue,
    LoweredPipelineStage, BuildExprId, BuildStmtId, BuildIntId, BuildBoolId, BuildPatternId,
    RuntimeOp, AssignOp, BinaryOp, RunKind, RedirectionKind, FloatValue, DurationValue,
    LoweredStrPredicate, ReduceByOp, HashAlgorithm, CallableKind, QualifiedName, FunctionName,
    FormatSpec, LoweredModuleExport, LoweredValueCheck, LoweredTypeCheck, SmallVec, BTreeMap,
    FxHashMap, LoweredRecordUpdates, LoweredAssignPath, LoweredAssignStep, LoweredCompQualifiers,
    LoweredCompQualifier, FullValueTag, FullBlock, BLOCK_LIST, IrData,
    RawFullRows, IR_NONE,
};
use crate::runtime::eval::indexed::full::wire_shape::{CustomValueShape, PayloadShape, PayloadWords, SimplePayload, WordRole};
use crate::runtime::eval::indexed::semantic::RawSemanticTables;

fn word(role: WordRole) -> PayloadShape {
    PayloadShape::Word(role)
}

fn closed(count: u32) -> PayloadShape {
    PayloadShape::Choice((0..count).map(|tag| (tag, PayloadShape::Fields(Vec::new()))).collect())
}

pub(in crate::runtime::eval::indexed::full) fn codec_width<T: FullCodec>(operands: &[u32]) -> u32 {
    let store = FullStore::default();
    let decoder = stage_view_decoder(&store);
    let width = (0u32..).take_while(|tag| {
        let words = std::iter::once(*tag).chain(operands.iter().copied()).collect::<Vec<_>>();
        T::decode(&decoder, &mut FullCursor::new(&words)).is_ok()
    }).count();
    u32::try_from(width).expect("a closed codec decodes fewer than u32::MAX tags")
}

fn shape<T: PayloadWords>() -> PayloadShape {
    T::shape()
}

macro_rules! word_shapes {
    ($($ty:ty => $role:ident),* $(,)?) => {$(
        impl PayloadWords for $ty {
            fn shape() -> PayloadShape { word(WordRole::$role) }
        }
    )*};
}

word_shapes! {
    u32 => Raw,
    usize => Slot,
    Name => Symbol,
    LoweredFunctionKey => Function,
    Span => Location,
    Arc<str> => String,
    NameText => String,
    String => String,
    Arc<[u8]> => Bytes,
    Vec<u8> => Bytes,
    PathValue => Bytes,
    PreparedConstantValue => Constant,
    Arc<crate::runtime::eval::ModuleCallPlan> => ModulePlan,
    Arc<crate::sema::wire_enums::WireEnumMapping> => WireEnum,
    RegexValue => Regex,
    Type => Type,
    Arc<Type> => Type,
    LoweredType => LoweredType,
    Arc<crate::runtime::eval::require::PreparedSchema> => Schema,
    crate::map_key::MapKey => Value,
    LoweredValue => Value,
    LoweredPipelineStage => Stage,
    BuildExprId => Expr,
    BuildStmtId => Stmt,
    BuildIntId => Int,
    BuildBoolId => Bool,
    BuildPatternId => Pattern,
    crate::runtime::eval::EndDistance => EndDistance,
    crate::runtime::eval::DeferKind => DeferKind,
    RuntimeOp => RuntimeOp,
    AssignOp => AssignOp,
    BinaryOp => BinaryOp,
    RunKind => RunKind,
    RedirectionKind => RedirectionKind,
}

macro_rules! double_word_shapes {
    ($($ty:ty),* $(,)?) => {$(
        impl PayloadWords for $ty {
            fn shape() -> PayloadShape { PayloadShape::Fields(vec![word(WordRole::Raw), word(WordRole::Raw)]) }
        }
    )*};
}

double_word_shapes!(i64, u64, FloatValue, DurationValue);

macro_rules! closed_shapes {
    ($($ty:ty),* $(,)?) => {$(
        impl PayloadWords for $ty {
            fn shape() -> PayloadShape {
                static WIDTH: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
                closed(*WIDTH.get_or_init(|| codec_width::<$ty>(&[])))
            }
        }
    )*};
}

closed_shapes! {
    bool,
    LoweredStrPredicate,
    ReduceByOp,
    HashAlgorithm,
    crate::syntax::arena::UnknownFields,
    crate::syntax::arena::ContextScopeKind,
    crate::syntax::arena::RetrySchedule,
    CallableKind,
}

impl PayloadWords for QualifiedName {
    fn shape() -> PayloadShape {
        PayloadShape::Fields(vec![shape::<Name>(), shape::<Name>()])
    }
}

impl PayloadWords for FunctionName {
    fn shape() -> PayloadShape {
        PayloadShape::Choice(vec![
            (0, PayloadShape::Fields(vec![shape::<Name>()])),
            (1, shape::<QualifiedName>()),
        ])
    }
}

impl PayloadWords for FormatSpec {
    fn shape() -> PayloadShape {
        static WIDTH: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        PayloadShape::Fields(vec![closed(*WIDTH.get_or_init(|| codec_width::<FormatSpec>(&[0]))), word(WordRole::Raw)])
    }
}

impl PayloadWords for LoweredModuleExport {
    fn shape() -> PayloadShape {
        PayloadShape::Fields(vec![shape::<Name>(), PayloadShape::Choice(vec![
            (0, PayloadShape::Fields(vec![word(WordRole::BindingIdentity)])),
            (3, PayloadShape::Fields(vec![shape::<CallableKind>(), shape::<Name>()])),
            (4, PayloadShape::Fields(vec![shape::<CallableKind>(), shape::<Name>()])),
        ])])
    }
}

impl PayloadWords for crate::runtime::eval::IndexOperand<BuildExprId> {
    fn shape() -> PayloadShape {
        PayloadShape::Choice(vec![
            (0, PayloadShape::Fields(vec![shape::<BuildExprId>()])),
            (1, PayloadShape::Fields(vec![shape::<crate::runtime::eval::EndDistance>()])),
        ])
    }
}

impl PayloadWords for LoweredValueCheck {
    fn shape() -> PayloadShape {
        PayloadShape::Choice(vec![
            (0, shape::<LoweredTypeCheck>()),
            (1, PayloadShape::Fields(vec![word(WordRole::Materialization)])),
            (2, PayloadShape::Fields(vec![word(WordRole::SchemaExpectation)])),
            (3, PayloadShape::Fields(vec![word(WordRole::Raw)])),
            (4, PayloadShape::Fields(vec![word(WordRole::Raw)])),
            (5, PayloadShape::Fields(Vec::new())),
        ])
    }
}

impl<T: PayloadWords> PayloadWords for Option<T> {
    fn shape() -> PayloadShape {
        PayloadShape::Choice(vec![(0, PayloadShape::Fields(Vec::new())), (1, T::shape())])
    }
}

impl<T: PayloadWords> PayloadWords for Box<T> {
    fn shape() -> PayloadShape {
        T::shape()
    }
}

impl<A: PayloadWords, B: PayloadWords> PayloadWords for (A, B) {
    fn shape() -> PayloadShape {
        PayloadShape::Fields(vec![A::shape(), B::shape()])
    }
}

impl<A: PayloadWords, B: PayloadWords, C: PayloadWords> PayloadWords for (A, B, C) {
    fn shape() -> PayloadShape {
        PayloadShape::Fields(vec![A::shape(), B::shape(), C::shape()])
    }
}

impl<A: smallvec::Array> PayloadWords for SmallVec<A> where A::Item: PayloadWords {
    fn shape() -> PayloadShape {
        PayloadShape::Repeat(Box::new(A::Item::shape()))
    }
}

impl<K: PayloadWords, V: PayloadWords> PayloadWords for BTreeMap<K, V> {
    fn shape() -> PayloadShape {
        PayloadShape::Repeat(Box::new(PayloadShape::Fields(vec![K::shape(), V::shape()])))
    }
}

impl<V: PayloadWords> PayloadWords for FxHashMap<Arc<str>, V> {
    fn shape() -> PayloadShape {
        PayloadShape::Repeat(Box::new(PayloadShape::Fields(vec![shape::<Arc<str>>(), V::shape()])))
    }
}

impl PayloadWords for LoweredRecordUpdates {
    fn shape() -> PayloadShape {
        shape::<Vec<(Vec<Name>, BuildExprId, Span)>>()
    }
}

impl PayloadWords for LoweredAssignPath {
    fn shape() -> PayloadShape {
        shape::<Vec<LoweredAssignStep>>()
    }
}

impl PayloadWords for LoweredCompQualifiers {
    fn shape() -> PayloadShape {
        shape::<Vec<LoweredCompQualifier>>()
    }
}

impl CustomValueShape for FullValueTag {
    fn custom_payload_shape(self) -> Vec<PayloadShape> {
        match self {
            FullValueTag::Set => vec![PayloadShape::Repeat(Box::new(shape::<crate::map_key::MapKey>()))],
            other => panic!("value tag {other:?} has a declared payload, not a custom one"),
        }
    }
}

impl PayloadWords for crate::runtime::eval::indexed::full::DenseListPayload {
    fn shape() -> PayloadShape {
        let words = PayloadShape::Repeat(Box::new(PayloadShape::Fields(vec![word(WordRole::Raw), word(WordRole::Raw)])));
        PayloadShape::Choice(vec![
            (0, PayloadShape::Fields(vec![word(WordRole::Raw), words.clone()])),
            (1, PayloadShape::Fields(vec![word(WordRole::Raw), words.clone(), words.clone()])),
            (2, PayloadShape::Fields(vec![word(WordRole::Raw), word(WordRole::Raw), words])),
        ])
    }
}

pub(super) struct PayloadScan<'a> {
    extra: &'a [u32],
    blocks: &'a [FullBlock],
    symbols: Vec<u64>,
    budget: usize,
    depth: usize,
}

const MAX_NAMED_DEPTH: usize = 2 * crate::syntax::arena::MAX_NESTING_DEPTH as usize;

impl<'a> PayloadScan<'a> {
    fn new(extra: &'a [u32], blocks: &'a [FullBlock]) -> Self {
        Self { extra, blocks, symbols: vec![0; extra.len().div_ceil(64)], budget: extra.len().saturating_mul(4).saturating_add(64), depth: 0 }
    }

    fn charge(&mut self, words: usize) -> Result<(), String> {
        self.budget = self.budget.checked_sub(words).ok_or("payload rows reach more words than the image holds")?;
        Ok(())
    }

    fn take(&self, cursor: &mut usize, end: usize) -> Result<u32, String> {
        if *cursor >= end {
            return Err("payload ends before its shape".into());
        }
        let word = self.extra[*cursor];
        *cursor += 1;
        Ok(word)
    }

    fn block(&mut self, raw: u32, flags: u8) -> Result<(usize, usize), String> {
        let block = raw.checked_sub(1).and_then(|index| self.blocks.get(index as usize))
            .ok_or_else(|| format!("block {raw} is not in the block table"))?;
        if block.flags & 1 != flags {
            return Err(format!("block {raw} has sequence kind {} where {flags} is required", block.flags & 1));
        }
        let start = block.instructions.start as usize;
        let end = start.checked_add(block.instructions.len as usize).filter(|end| *end <= self.extra.len())
            .ok_or_else(|| format!("block {raw} leaves the word table"))?;
        self.charge(end - start)?;
        Ok((start, end))
    }

    fn exact(&mut self, shape: &PayloadShape, start: usize, end: usize) -> Result<(), String> {
        let mut cursor = start;
        self.shape(shape, &mut cursor, end)?;
        Self::finish(cursor, end)
    }

    fn finish(cursor: usize, end: usize) -> Result<(), String> {
        if cursor != end {
            return Err(format!("words {cursor}..{end} follow a complete payload"));
        }
        Ok(())
    }

    #[inline]
    fn leaf(&mut self, role: WordRole, cursor: &mut usize, end: usize) -> Result<(), String> {
        let at = *cursor;
        self.take(cursor, end)?;
        if role == WordRole::Symbol {
            self.symbols[at >> 6] |= 1 << (at & 63);
        }
        Ok(())
    }


    #[inline]
    fn field(&mut self, shape: &PayloadShape, cursor: &mut usize, end: usize) -> Result<(), String> {
        match shape {
            PayloadShape::Word(role) => self.leaf(*role, cursor, end),
            other => self.shape(other, cursor, end),
        }
    }

    fn shape(&mut self, shape: &PayloadShape, cursor: &mut usize, end: usize) -> Result<(), String> {
        match shape {
            PayloadShape::Word(role) => self.leaf(*role, cursor, end)?,
            PayloadShape::Fields(fields) => {
                for field in fields {
                    self.field(field, cursor, end)?;
                }
            }
            PayloadShape::Choice(variants) => {
                let tag = self.take(cursor, end)?;
                let variant = crate::runtime::eval::indexed::full::wire_shape::choice_variant(variants, tag)
                    .ok_or_else(|| format!("choice tag {tag} is not declared"))?;
                self.field(variant, cursor, end)?;
            }
            PayloadShape::Repeat(element) => {
                let count = self.take(cursor, end)? as usize;
                if count > end - *cursor {
                    return Err(format!("{count} repeated elements cannot fit {} words", end - *cursor));
                }
                self.charge(count)?;
                if let PayloadShape::Word(role) = **element {
                    for _ in 0..count {
                        self.leaf(role, cursor, end)?;
                    }
                } else {
                    for _ in 0..count {
                        self.shape(element, cursor, end)?;
                    }
                }
            }
            PayloadShape::Block(flags, element) => {
                let raw = self.take(cursor, end)?;
                let (start, block_end) = self.block(raw, *flags)?;
                self.exact(element, start, block_end)?;
            }
            PayloadShape::Named(named) => {
                if self.depth == MAX_NAMED_DEPTH {
                    return Err("payload shapes nest more deeply than a parsed program can".into());
                }
                self.depth += 1;
                let nested = self.shape(named.shape(), cursor, end);
                self.depth -= 1;
                nested.map_err(|error| format!("{}: {error}", named.name()))?;
            }
            PayloadShape::TextPattern => {
                let holes = PayloadShape::Block(BLOCK_LIST, Box::new(PayloadShape::Repeat(Box::new(word(WordRole::Pattern)))));
                let raw = self.extra.get(*cursor).copied().filter(|_| *cursor < end)
                    .ok_or_else(|| "text pattern has no hole list".to_string())?;
                let (start, block_end) = self.block(raw, BLOCK_LIST)?;
                if start == block_end {
                    return Err("text pattern hole list has no count".into());
                }
                let count = self.extra[start] as usize;
                self.shape(&holes, cursor, end)?;
                let tail = PayloadShape::Fields(std::iter::repeat_n(word(WordRole::TextHole), count)
                    .chain(std::iter::repeat_n(word(WordRole::String), count + 1)).collect());
                self.shape(&tail, cursor, end)?;
            }
        }
        Ok(())
    }

    fn row(&mut self, fields: &[PayloadShape], data: IrData, row: impl Fn() -> String) -> Result<(), String> {
        let start = data.lhs as usize;
        let end = start.checked_add(data.rhs as usize).filter(|end| *end <= self.extra.len())
            .ok_or_else(|| format!("{} payload leaves the word table", row()))?;
        self.charge(end - start).map_err(|error| format!("{}: {error}", row()))?;
        let mut cursor = start;
        for field in fields {
            self.field(field, &mut cursor, end).map_err(|error| format!("{}: {error}", row()))?;
        }
        Self::finish(cursor, end).map_err(|error| format!("{}: {error}", row()))
    }

    fn row_simple(&mut self, shape: &SimplePayload, data: IrData, row: impl Fn() -> String) -> Result<(), String> {
        let start = data.lhs as usize;
        let end = start.checked_add(data.rhs as usize).filter(|end| *end <= self.extra.len())
            .ok_or_else(|| format!("{} payload leaves the word table", row()))?;
        self.charge(end - start).map_err(|error| format!("{}: {error}", row()))?;
        let expected = shape.len as usize;
        if end - start < expected {
            return Err(format!("{}: a payload ends before its shape", row()));
        }
        if end - start > expected {
            return Err(format!("{}: words {}..{} follow a complete payload", row(), start + expected, end));
        }
        for &(offset, role) in &shape.checks {
            if role == WordRole::Symbol {
                let at = start + offset as usize;
                self.symbols[at >> 6] |= 1 << (at & 63);
            }
        }
        for &(offset, count) in &shape.closed_choices {
            let tag = self.extra[start + offset as usize];
            if tag >= count {
                return Err(format!("{}: choice tag {tag} is not declared", row()));
            }
        }
        Ok(())
    }
}

pub(super) fn extra_symbol_positions(rows: &RawFullRows) -> Result<Vec<usize>, String> {
    let mut scan = PayloadScan::new(&rows.extra, &rows.blocks);
    if rows.data.len() != rows.tags.len() || rows.pattern_data.len() != rows.patterns.len()
        || rows.stage_data.len() != rows.stages.len() || rows.value_data.len() != rows.values.len() {
        return Err("a row table and its payload table differ in length".into());
    }
    for (index, (tag, data)) in rows.tags.iter().zip(&rows.data).enumerate() {
        if let Some(roles) = tag.simple_payload() {
            scan.row_simple(roles, *data, || format!("instruction {index} {tag:?}"))?;
        } else {
            scan.row(tag.payload_shape(), *data, || format!("instruction {index} {tag:?}"))?;
        }
    }
    for (index, (tag, data)) in rows.patterns.iter().zip(&rows.pattern_data).enumerate() {
        scan.row(tag.payload_shape(), *data, || format!("pattern {index} {tag:?}"))?;
    }
    for (index, (tag, data)) in rows.stages.iter().zip(&rows.stage_data).enumerate() {
        scan.row(tag.payload_shape(), *data, || format!("stage {index} {tag:?}"))?;
    }
    for (index, (tag, data)) in rows.values.iter().zip(&rows.value_data).enumerate() {
        scan.row(tag.payload_shape(), *data, || format!("value {index} {tag:?}"))?;
    }
    for (index, step) in rows.driver_steps.iter().enumerate() {
        scan.row(step.tag.payload_shape(), step.data, || format!("driver step {index} {:?}", step.tag))?;
    }
    let mut positions = Vec::new();
    for (word_index, word) in scan.symbols.iter().enumerate() {
        let mut bits = *word;
        while bits != 0 {
            let bit = bits.trailing_zeros() as usize;
            positions.push((word_index << 6) | bit);
            bits &= bits - 1;
        }
    }
    Ok(positions)
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::runtime::eval::indexed::full) enum SemanticSymbol {
    TypeLhs(usize),
    TypeRhs(usize),
    SignatureWord(usize),
}

pub(super) fn semantic_symbol_positions(tables: &RawSemanticTables) -> Result<Vec<SemanticSymbol>, String> {
    use crate::runtime::eval::indexed::semantic::TypeTag;
    if tables.type_tags.len() != tables.type_data.len() {
        return Err("semantic type tags and data differ in length".into());
    }
    let mut positions = Vec::new();
    let mut words = tables.signature_extra.len();
    for (index, tag) in tables.type_tags.iter().enumerate() {
        match tag {
            TypeTag::ErrorFamily | TypeTag::ErrorFacet | TypeTag::Tag => positions.push(SemanticSymbol::TypeLhs(index)),
            TypeTag::ErrorVariant => positions.extend([SemanticSymbol::TypeLhs(index), SemanticSymbol::TypeRhs(index)]),
            TypeTag::Nominal => positions.push(SemanticSymbol::TypeRhs(index)),
            _ => {}
        }
    }
    for (index, range) in tables.signature_data.iter().enumerate() {
        let start = range.lhs as usize;
        let payload = start.checked_add(range.rhs as usize).and_then(|end| tables.signature_extra.get(start..end))
            .ok_or_else(|| format!("signature {index} leaves the signature word table"))?;
        words = words.checked_sub(payload.len()).ok_or("signatures reach more words than the image holds")?;
        let [_, effects, params, ..] = payload else { return Err(format!("signature {index} has no header")) };
        let effects = if *effects == IR_NONE { 0 } else { *effects as usize };
        let params = *params as usize;
        if params.checked_mul(3).and_then(|words| words.checked_add(effects)).and_then(|words| words.checked_add(3)) != Some(payload.len()) {
            return Err(format!("signature {index} has {} words for {effects} effects and {params} parameters", payload.len()));
        }
        positions.extend((0..params).map(|param| SemanticSymbol::SignatureWord(start + 3 + effects + 3 * param)));
    }
    Ok(positions)
}

impl SemanticSymbol {
    pub(super) fn read_word(self, tables: &RawSemanticTables) -> u32 {
        match self {
            Self::TypeLhs(index) => tables.type_data[index].lhs,
            Self::TypeRhs(index) => tables.type_data[index].rhs,
            Self::SignatureWord(index) => tables.signature_extra[index],
        }
    }

    pub(in crate::runtime::eval::indexed::full) fn word(self, tables: &mut RawSemanticTables) -> &mut u32 {
        match self {
            Self::TypeLhs(index) => &mut tables.type_data[index].lhs,
            Self::TypeRhs(index) => &mut tables.type_data[index].rhs,
            Self::SignatureWord(index) => &mut tables.signature_extra[index],
        }
    }
}

#[test]
fn a_payload_scan_refuses_blocks_shared_past_its_word_table() {
    let width = 1000;
    let mut extra = vec![1];
    let outer = extra.len();
    extra.push(width);
    extra.extend(std::iter::repeat_n(2, width as usize));
    let inner = extra.len();
    extra.push(width);
    extra.extend(std::iter::repeat_n(0, width as usize));
    let block = |start: usize| FullBlock { instructions: IrRange::new(start as u32, width + 1), result: 0, owner: 0, flags: BLOCK_LIST, reserved: [0; 3] };
    let blocks = [block(outer), block(inner)];
    let words = PayloadShape::Block(BLOCK_LIST, Box::new(PayloadShape::Repeat(Box::new(word(WordRole::Raw)))));
    let nested = PayloadShape::Block(BLOCK_LIST, Box::new(PayloadShape::Repeat(Box::new(words.clone()))));
    let mut scan = PayloadScan::new(&extra[..inner], &blocks[..1]);
    assert!(scan.row(std::slice::from_ref(&nested), IrData { lhs: 0, rhs: 1 }, || "row".into()).is_err(), "the scan follows a block outside its table");
    let mut scan = PayloadScan::new(&extra, &blocks);
    let refused = scan.row(&[nested], IrData { lhs: 0, rhs: 1 }, || "row".into());
    assert!(refused.as_ref().is_err_and(|error| error.contains("more words than the image holds")), "{refused:?}");
    let mut scan = PayloadScan::new(&extra, &blocks);
    assert_eq!(scan.row(&[words], IrData { lhs: 0, rhs: 1 }, || "row".into()), Ok(()));
}

#[test]
fn semantic_symbol_reads_match_identity_remap_for_each_position_kind() {
    use crate::runtime::eval::indexed::semantic::TypeTag;
    let mut tables = RawSemanticTables {
        scheme_callable_owner: crate::sema::scheme_callable::SchemeCallableOwner::fresh(),
        scheme_callable_count: 0,
        type_tags: vec![TypeTag::ErrorVariant],
        type_data: vec![IrData { lhs: 17, rhs: 23 }],
        type_extra: Vec::new(),
        signature_data: vec![IrData { lhs: 0, rhs: 6 }],
        signature_extra: vec![0, IR_NONE, 1, 31, 0, 0],
        shapes: Vec::new(),
        shape_fields: Vec::new(),
    };
    let positions = semantic_symbol_positions(&tables).unwrap();
    assert_eq!(positions, vec![SemanticSymbol::TypeLhs(0), SemanticSymbol::TypeRhs(0), SemanticSymbol::SignatureWord(3)]);
    let read: Vec<_> = positions.iter().map(|position| position.read_word(&tables)).collect();
    let remapped: Vec<_> = positions.into_iter().map(|position| *position.word(&mut tables)).collect();
    assert_eq!(read, vec![17, 23, 31]);
    assert_eq!(read, remapped);
}

#[test]
fn semantic_symbol_positions_refuse_signatures_that_share_their_words() {
    let params = 300;
    let mut payload = vec![0, IR_NONE, params];
    payload.extend(std::iter::repeat_n(0, 3 * params as usize));
    let range = IrData { lhs: 0, rhs: payload.len() as u32 };
    let tables = |signatures: usize| RawSemanticTables {
        scheme_callable_owner: crate::sema::scheme_callable::SchemeCallableOwner::fresh(),
        scheme_callable_count: 0,
        type_tags: Vec::new(),
        type_data: Vec::new(),
        type_extra: Vec::new(),
        signature_data: vec![range; signatures],
        signature_extra: payload.clone(),
        shapes: Vec::new(),
        shape_fields: Vec::new(),
    };
    assert_eq!(semantic_symbol_positions(&tables(1)).map(|positions| positions.len()), Ok(params as usize));
    assert!(semantic_symbol_positions(&tables(1000)).is_err());
}

#[test]
fn a_payload_scan_refuses_targets_nested_past_the_parser_depth() {
    let scan = || {
        let target = shape::<crate::runtime::eval::LoweredCompTarget>();
        let nested = |depth: usize| {
            let mut extra = Vec::new();
            for _ in 0..depth {
                extra.extend([1, 1, 0]);
            }
            extra.push(2);
            extra.extend(std::iter::repeat_n(0, depth));
            extra
        };
        let scan = |extra: &[u32]| PayloadScan::new(extra, &[]).row(std::slice::from_ref(&target), IrData { lhs: 0, rhs: extra.len() as u32 }, || "row".into());
        assert_eq!(scan(&nested(crate::syntax::arena::MAX_NESTING_DEPTH as usize)), Ok(()));
        let refused = scan(&nested(100_000));
        assert!(refused.as_ref().is_err_and(|error| error.contains("nest")), "{refused:?}");
    };
    std::thread::Builder::new().stack_size(16 << 20).spawn(scan).unwrap().join().unwrap();
}
