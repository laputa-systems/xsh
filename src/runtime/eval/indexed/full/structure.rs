use super::{
    in_place, IrVerifyError, FullStore, BLOCK_SEQUENCE_KIND_MASK, schema, BLOCK_LIST, IrData,
    FullVerifier, FullProgram, IR_NONE, IrFunctionId, driver_owner_index, BLOCK_STATEMENTS,
    BLOCK_FUNCTION_BODY, ImmediateRows, InstructionMarks, Arc, PreparedFieldSpellings,
    FullValueTag, DENSE_BOOL_WIDTH_BITS, DENSE_LIST_WIDTH_BYTES,
};
use super::program_image::ImageKind;
use super::wire_shape::{PayloadShape, SimplePayload, WordRole};
use crate::prepared_cache::receipt::{ImagePhase, image_phase};

/// An invariant that an unchecked read of a verified store relies on.
/// `FullVerifier::verify_structure` establishes every one in a linear walk,
/// and each `unsafe` site in the evaluator names the invariants it reads
/// under in its `SAFETY:` comment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum StructuralInvariant {
    /// Columns indexed by one id have one length.
    Columns,
    /// Every instruction, pattern, stage, value, driver-step and block
    /// payload range lies inside the word table.
    PayloadRanges,
    /// Every payload holds exactly the words its tag's shape declares, so a
    /// decoder that reads by the shape never reads past it.
    PayloadShapes,
    /// Every instruction, pattern, stage and value id a payload names is in
    /// bounds of its column, and an instruction id names an instruction of
    /// the kind its role declares.
    RowIds,
    /// Every block id a payload or function names is nonzero, in bounds and
    /// of the kind its role declares, with an owner in bounds.
    BlockIds,
    /// Every string id a payload names is in bounds, and every pooled string
    /// range is in bounds and UTF-8.
    Strings,
    /// Every location id a payload or driver step names is in bounds of both
    /// location columns, inside its source text.
    Locations,
    /// Function and driver instruction ranges lie inside the instruction
    /// column.
    OwnerRanges,
}

impl StructuralInvariant {
    #[cfg(test)]
    pub(in crate::runtime::eval) const ALL: [Self; 8] = [
        Self::Columns, Self::PayloadRanges, Self::PayloadShapes, Self::RowIds, Self::BlockIds, Self::Strings, Self::Locations,
        Self::OwnerRanges,
    ];

    fn refuse(self, detail: impl std::fmt::Display) -> IrVerifyError {
        IrVerifyError::new(format!("structure {self:?}: {detail}"))
    }
}

use StructuralInvariant as S;

const MAX_NAMED_DEPTH: usize = 2 * crate::syntax::arena::MAX_NESTING_DEPTH as usize;

struct PayloadWalk<'a> {
    store: &'a FullStore,
    budget: usize,
    depth: usize,
    observed_symbols: Option<Box<[u64]>>,
}

impl<'a> PayloadWalk<'a> {
    fn new(store: &'a FullStore) -> Self {
        Self {
            store,
            budget: store.extra.len().saturating_mul(4).saturating_add(64),
            depth: 0,
            observed_symbols: store.extra_symbols.as_ref().map(|bitmap| vec![0u64; bitmap.len()].into_boxed_slice()),
        }
    }

    fn note_symbol(&mut self, at: usize) -> Result<(), IrVerifyError> {
        if let Some(observed) = &mut self.observed_symbols {
            let Some(word) = observed.get_mut(at >> 6) else {
                return Err(S::PayloadShapes.refuse("a symbol word leaves the symbol bitmap"));
            };
            *word |= 1 << (at & 63);
        }
        Ok(())
    }

    fn finish_symbols(self) -> Result<(), IrVerifyError> {
        if let (Some(observed), Some(expected)) = (self.observed_symbols, self.store.extra_symbols.as_deref())
            && observed.as_ref() != expected
        {
            return Err(S::PayloadShapes.refuse("symbol bitmap disagrees with payload symbol words"));
        }
        Ok(())
    }

    fn charge(&mut self, words: usize) -> Result<(), IrVerifyError> {
        self.budget = self.budget.checked_sub(words).ok_or_else(|| S::PayloadShapes.refuse("payload rows reach more words than the store holds"))?;
        Ok(())
    }

    #[inline]
    fn take(&self, cursor: &mut usize, end: usize) -> Result<u32, IrVerifyError> {
        if *cursor >= end {
            return Err(S::PayloadShapes.refuse("a payload ends before its shape"));
        }
        let word = self.store.extra[*cursor];
        *cursor += 1;
        Ok(word)
    }

    fn block(&mut self, raw: u32, flags: u8) -> Result<(usize, usize), IrVerifyError> {
        let block = raw.checked_sub(1).and_then(|index| self.store.blocks.get(index as usize))
            .ok_or_else(|| S::BlockIds.refuse(format_args!("block {raw} is not in the block table")))?;
        if block.flags & BLOCK_SEQUENCE_KIND_MASK != flags {
            return Err(S::BlockIds.refuse(format_args!("block {raw} is not of sequence kind {flags}")));
        }
        let range = block.instructions.bounds(self.store.extra.len())
            .ok_or_else(|| S::PayloadRanges.refuse(format_args!("block {raw} leaves the word table")))?;
        self.charge(range.len())?;
        Ok((range.start, range.end))
    }

    #[inline]
    fn word(&self, role: WordRole, word: u32) -> Result<(), IrVerifyError> {
        use schema::InstructionKind;
        let store = self.store;
        match role {
            WordRole::Expr => self.instruction_of(word, InstructionKind::Expr),
            WordRole::Stmt => self.instruction_of(word, InstructionKind::Stmt),
            WordRole::Int => self.instruction_of(word, InstructionKind::Int),
            WordRole::Bool => self.instruction_of(word, InstructionKind::Bool),
            WordRole::Pattern if (word as usize) < store.patterns.len() => Ok(()),
            WordRole::Pattern => Err(S::RowIds.refuse(format_args!("pattern {word} is out of bounds"))),
            WordRole::Stage if (word as usize) < store.stages.len() => Ok(()),
            WordRole::Stage => Err(S::RowIds.refuse(format_args!("stage {word} is out of bounds"))),
            WordRole::Value if (word as usize) < store.values.len() => Ok(()),
            WordRole::Value => Err(S::RowIds.refuse(format_args!("value {word} is out of bounds"))),
            WordRole::String if word != 0 && (word as usize) <= store.strings.len() => Ok(()),
            WordRole::String => Err(S::Strings.refuse(format_args!("string id {word} is out of bounds"))),
            WordRole::Location if word != 0 && (word as usize) <= store.locations.len() => Ok(()),
            WordRole::Location => Err(S::Locations.refuse(format_args!("location id {word} is out of bounds"))),
            _ => Ok(()),
        }
    }

    #[inline]
    fn instruction_of(&self, word: u32, kind: schema::InstructionKind) -> Result<(), IrVerifyError> {
        if self.store.tags.get(word as usize).is_some_and(|tag| tag.kind() == kind) {
            Ok(())
        } else {
            Err(S::RowIds.refuse(format_args!("instruction {word} is not a {kind:?} instruction")))
        }
    }

    fn exact(&mut self, shape: &PayloadShape, start: usize, end: usize) -> Result<(), IrVerifyError> {
        let mut cursor = start;
        self.shape(shape, &mut cursor, end)?;
        Self::finish(cursor, end)
    }

    fn finish(cursor: usize, end: usize) -> Result<(), IrVerifyError> {
        if cursor != end {
            return Err(S::PayloadShapes.refuse(format_args!("words {cursor}..{end} follow a complete payload")));
        }
        Ok(())
    }

    #[inline]
    fn leaf(&mut self, role: WordRole, cursor: &mut usize, end: usize) -> Result<(), IrVerifyError> {
        let at = *cursor;
        let word = self.take(cursor, end)?;
        self.checked_word(role, word, at)
    }

    #[inline]
    fn checked_word(&mut self, role: WordRole, word: u32, at: usize) -> Result<(), IrVerifyError> {
        match role {
            WordRole::Symbol => self.note_symbol(at),
            WordRole::Expr | WordRole::Stmt | WordRole::Int | WordRole::Bool | WordRole::Pattern
            | WordRole::Stage | WordRole::Value | WordRole::String | WordRole::Location => self.word(role, word),
            _ => Ok(()),
        }
    }

    #[inline]
    fn field(&mut self, shape: &PayloadShape, cursor: &mut usize, end: usize) -> Result<(), IrVerifyError> {
        match shape {
            PayloadShape::Word(role) => self.leaf(*role, cursor, end),
            other => self.shape(other, cursor, end),
        }
    }

    fn shape(&mut self, shape: &PayloadShape, cursor: &mut usize, end: usize) -> Result<(), IrVerifyError> {
        match shape {
            PayloadShape::Word(role) => self.leaf(*role, cursor, end)?,
            PayloadShape::Fields(fields) => {
                for field in fields {
                    self.field(field, cursor, end)?;
                }
            }
            PayloadShape::Choice(variants) => {
                let tag = self.take(cursor, end)?;
                let variant = super::wire_shape::choice_variant(variants, tag)
                    .ok_or_else(|| S::PayloadShapes.refuse(format_args!("choice tag {tag} is not declared")))?;
                self.field(variant, cursor, end)?;
            }
            PayloadShape::Repeat(element) => {
                let count = self.take(cursor, end)? as usize;
                if count > end - *cursor {
                    return Err(S::PayloadShapes.refuse(format_args!("{count} repeated elements cannot fit {} words", end - *cursor)));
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
                    return Err(S::PayloadShapes.refuse("payload shapes nest more deeply than a parsed program can"));
                }
                self.depth += 1;
                let nested = self.shape(named.shape(), cursor, end);
                self.depth -= 1;
                nested?;
            }
            PayloadShape::TextPattern => {
                if *cursor >= end {
                    return Err(S::PayloadShapes.refuse("a text pattern has no hole list"));
                }
                let (start, block_end) = self.block(self.store.extra[*cursor], BLOCK_LIST)?;
                if start == block_end {
                    return Err(S::PayloadShapes.refuse("a text pattern hole list has no count"));
                }
                let count = self.store.extra[start] as usize;
                let holes = PayloadShape::Block(BLOCK_LIST, Box::new(PayloadShape::Repeat(Box::new(PayloadShape::Word(WordRole::Pattern)))));
                self.shape(&holes, cursor, end)?;
                let words = count.checked_mul(2).and_then(|words| words.checked_add(1))
                    .filter(|words| *words <= end - *cursor)
                    .ok_or_else(|| S::PayloadShapes.refuse("a text pattern has fewer words than its holes"))?;
                self.charge(words)?;
                for _ in 0..count {
                    self.take(cursor, end)?;
                }
                for _ in 0..=count {
                    let word = self.take(cursor, end)?;
                    self.word(WordRole::String, word)?;
                }
            }
        }
        Ok(())
    }

    fn row(&mut self, fields: &[PayloadShape], data: IrData, row: impl Fn() -> String) -> Result<(), IrVerifyError> {
        let range = data.range().bounds(self.store.extra.len())
            .ok_or_else(|| S::PayloadRanges.refuse(format_args!("{} payload leaves the word table", row())))?;
        self.charge(range.len())?;
        let mut cursor = range.start;
        for field in fields {
            self.field(field, &mut cursor, range.end).map_err(|error| IrVerifyError::new(format!("{}: {}", row(), error.message)))?;
        }
        Self::finish(cursor, range.end).map_err(|error| IrVerifyError::new(format!("{}: {}", row(), error.message)))
    }

    fn row_simple(&mut self, shape: &SimplePayload, data: IrData, row: impl Fn() -> String) -> Result<(), IrVerifyError> {
        let range = data.range().bounds(self.store.extra.len())
            .ok_or_else(|| S::PayloadRanges.refuse(format_args!("{} payload leaves the word table", row())))?;
        self.charge(range.len())?;
        let expected = shape.len as usize;
        if range.len() < expected {
            return Err(IrVerifyError::new(format!("{}: {}", row(), S::PayloadShapes.refuse("a payload ends before its shape").message)));
        }
        if range.len() > expected {
            return Err(IrVerifyError::new(format!("{}: {}", row(), S::PayloadShapes.refuse(format_args!("words {}..{} follow a complete payload", range.start + expected, range.end)).message)));
        }
        for &(offset, role) in &shape.checks {
            let at = range.start + offset as usize;
            let word = self.store.extra[at];
            self.checked_word(role, word, at).map_err(|error| IrVerifyError::new(format!("{}: {}", row(), error.message)))?;
        }
        for &(offset, count) in &shape.closed_choices {
            let tag = self.store.extra[range.start + offset as usize];
            if tag >= count {
                let error = S::PayloadShapes.refuse(format_args!("choice tag {tag} is not declared"));
                return Err(IrVerifyError::new(format!("{}: {}", row(), error.message)));
            }
        }
        Ok(())
    }
}

/// The width and presence-bitmap length of a tagged dense list payload. The
/// shape walk bounds the payload and its repetition counts; this relates the
/// bitmap's word count to the element count it describes.
fn verify_dense_value(store: &FullStore, data: IrData, tag: FullValueTag) -> Result<(), IrVerifyError> {
    if tag != FullValueTag::DenseList {
        return Ok(());
    }
    let start = data.lhs as usize;
    let kind = store.extra[start];
    let width = store.extra[start + 1];
    if kind == 2 {
        if width != DENSE_BOOL_WIDTH_BITS {
            return Err(IrVerifyError::new(format!(
                "dense bool list width is {width} bits where one is required"
            )));
        }
        let len = store.extra[start + 2] as usize;
        let words = store.extra[start + 3] as usize;
        if words != len.div_ceil(64) {
            return Err(IrVerifyError::new(format!(
                "dense bool list has {words} bitmap words for {len} elements"
            )));
        }
        if len % 64 != 0 {
            let last = start + 4 + 2 * (words - 1);
            let last_word = (store.extra[last] as u64) | ((store.extra[last + 1] as u64) << 32);
            if last_word >> (len % 64) != 0 {
                return Err(IrVerifyError::new(format!(
                    "dense bool list has bits past {len} elements"
                )));
            }
        }
        return Ok(());
    }
    if width != DENSE_LIST_WIDTH_BYTES {
        return Err(IrVerifyError::new(format!(
            "dense list width is {width} bytes where eight is required"
        )));
    }
    if kind == 1 {
        let len = store.extra[start + 2] as usize;
        let words = store.extra[start + 3 + 2 * len] as usize;
        if words != len.div_ceil(64) {
            return Err(IrVerifyError::new(format!(
                "dense optional list has {words} presence words for {len} elements"
            )));
        }
    }
    Ok(())
}

impl FullVerifier {
    /// Establishes every `StructuralInvariant` of `program` in time linear
    /// in its tables. A program that passes cannot make an unchecked read of
    /// the evaluator leave its tables, whatever its semantics.
    pub(super) fn verify_structure(program: &FullProgram) -> Result<(), IrVerifyError> {
        let store = &program.store;
        Self::structural_columns(program)?;
        for index in 0..store.strings.len() {
            let raw = u32::try_from(index + 1).map_err(|_| S::Strings.refuse("the string column overflows its ids"))?;
            store.string(raw).map_err(|error| S::Strings.refuse(&error.message))?;
        }
        for (location, &source) in store.locations.iter().zip(&store.location_sources) {
            let text = program.sources.get(source).map(|file| file.text()).ok_or_else(|| S::Locations.refuse("a location names no loaded source"))?;
            let end = (location.start as usize).checked_add(location.len as usize);
            if end.is_none_or(|end| end > text.len()) {
                return Err(S::Locations.refuse("a location leaves its source text"));
            }
        }
        for (index, block) in store.blocks.iter().enumerate() {
            block.instructions.bounds(store.extra.len())
                .ok_or_else(|| S::PayloadRanges.refuse(format_args!("block {} leaves the word table", index + 1)))?;
            let owner_in_bounds = block.owner == IR_NONE
                || IrFunctionId::from_raw(block.owner).is_some_and(|id| id.index() < store.functions.len())
                || driver_owner_index(block.owner).is_some_and(|step| step < store.driver_steps.len());
            if !owner_in_bounds || block.flags & !(BLOCK_STATEMENTS | BLOCK_FUNCTION_BODY) != 0 || block.result != IR_NONE {
                return Err(S::BlockIds.refuse(format_args!("block {} has an invalid owner, kind or result", index + 1)));
            }
        }
        for index in 0..store.functions.len() {
            store.function_instruction_range(index).map_err(|error| S::OwnerRanges.refuse(&error.message))?;
        }
        for index in 0..store.driver_steps.len() {
            store.driver_instruction_range(index).map_err(|error| S::OwnerRanges.refuse(&error.message))?;
        }
        let mut walk = PayloadWalk::new(store);
        let statements = PayloadShape::Repeat(Box::new(PayloadShape::Word(WordRole::Stmt)));
        for (index, function) in store.functions.iter().enumerate() {
            let (start, end) = walk.block(function.body, BLOCK_STATEMENTS)
                .map_err(|error| IrVerifyError::new(format!("function {index} body: {}", error.message)))?;
            walk.exact(&statements, start, end)
                .map_err(|error| IrVerifyError::new(format!("function {index} body: {}", error.message)))?;
        }
        for (index, step) in store.driver_steps.iter().enumerate() {
            walk.word(WordRole::Location, step.location)
                .map_err(|error| IrVerifyError::new(format!("driver step {index}: {}", error.message)))?;
        }
        let simple_payloads = super::wire_shape::simple_payload_table();
        for (index, (tag, data)) in store.tags.iter().zip(&store.data).enumerate() {
            if let Some(shape) = simple_payloads[*tag as usize] {
                walk.row_simple(shape, *data, || format!("instruction {index} {tag:?}"))?;
            } else {
                walk.row(tag.payload_shape(), *data, || format!("instruction {index} {tag:?}"))?;
            }
        }
        for (index, (tag, data)) in store.patterns.iter().zip(&store.pattern_data).enumerate() {
            walk.row(tag.payload_shape(), *data, || format!("pattern {index} {tag:?}"))?;
        }
        for (index, (tag, data)) in store.stages.iter().zip(&store.stage_data).enumerate() {
            walk.row(tag.payload_shape(), *data, || format!("stage {index} {tag:?}"))?;
        }
        for (index, (tag, data)) in store.values.iter().zip(&store.value_data).enumerate() {
            walk.row(tag.payload_shape(), *data, || format!("value {index} {tag:?}"))?;
            verify_dense_value(store, *data, *tag)
                .map_err(|error| IrVerifyError::new(format!("value {index} {tag:?}: {}", error.message)))?;
        }
        for (index, step) in store.driver_steps.iter().enumerate() {
            walk.row(step.tag.payload_shape(), step.data, || format!("driver step {index} {:?}", step.tag))?;
        }
        walk.finish_symbols()
    }

    /// The structural pass of an entry program, which carries no link rows.
    pub(super) fn verify_entry_structure(program: &FullProgram) -> Result<(), IrVerifyError> {
        if !program.store.links.is_empty() { return Err(IrVerifyError::new("an entry program carries link rows")); }
        Self::verify_structure(program)
    }

    fn structural_columns(program: &FullProgram) -> Result<(), IrVerifyError> {
        let store = &program.store;
        let instructions = store.tags.len();
        let functions = store.functions.len();
        let aligned = [
            (store.data.len(), instructions),
            (store.resource_transfers.len(), instructions),
            (store.checked_call_target_required.len(), instructions),
            (program.statement_spans.len(), instructions),
            (store.pattern_data.len(), store.patterns.len()),
            (store.stage_data.len(), store.stages.len()),
            (store.value_data.len(), store.values.len()),
            (store.location_sources.len(), store.locations.len()),
            (store.function_instruction_starts.len(), functions),
            (store.function_metadata.len(), functions),
            (store.function_return_schemas.len(), functions),
            (store.function_parameter_schemas.len(), functions),
            (program.function_definition_spans.len(), functions),
        ];
        if aligned.iter().any(|(left, right)| left != right) {
            return Err(S::Columns.refuse("columns indexed by one id differ in length"));
        }
        Ok(())
    }
}

/// A program whose structure the structural pass established and whose
/// semantic proof is installed. Only the full verifier, or the structural
/// pass together with a bounds-checked persisted proof, mints one, so a hit
/// cannot hand the evaluator a program that skipped either.
pub(in crate::runtime::eval) struct VerifiedProgram(FullProgram);

impl VerifiedProgram {
    pub(in crate::runtime::eval) fn program(&self) -> &FullProgram {
        &self.0
    }

    pub(in crate::runtime::eval) fn into_program(self) -> FullProgram {
        self.0
    }

    /// Test-only characterization of all retained instruction and driver rows.
    /// The deliberately tiny literal subset is not an execution authorization:
    /// source observation, runtime identity and real dispatch parity are separate.
    #[cfg(all(test, feature = "native-lex"))]
    pub(in crate::runtime::eval) fn characterize_static_reuse(&self) -> crate::runtime::eval::prepared_image::StaticReuseCharacterization {
        use super::{FullDriverTag as D, FullTag as T, FullValueTag as V, RuntimeOp as O};
        use crate::runtime::eval::prepared_image::StaticReuseCharacterization;
        let program = self.program();
        let store = &program.store;
        let mut report = StaticReuseCharacterization::default();
        report.retained_functions = store.functions.len();
        if report.retained_functions != 0 {
            report.refusals.insert("function-inventory");
        }
        if program.dynamic_identities.is_some() || !store.links.is_empty() {
            report.refusals.insert("external-or-dynamic-linkage");
        }
        if !store.registered_calls.is_empty() || !store.prepared_module_call_plans.is_empty()
            || !store.checked_call_targets.is_empty()
        {
            report.refusals.insert("call-plan");
        }
        for op in store.runtime_ops.iter().copied()
            .chain(store.registered_calls.values().map(|plan| plan.signature.op))
        {
            report.runtime_operations.insert(format!("{op:?}"));
            // No registered runtime operation is admitted to the initial
            // literal subset. Preserve more specific reasons for known
            // code-loading and executable/operand identity routes.
            report.refusals.insert("runtime-operation");
            match op {
                O::ModuleLoad | O::TestRunScript | O::TestRunXsh | O::TestRunXshtTrace => {
                    report.refusals.insert("runtime-source-loading");
                }
                O::AppletCurrentExe | O::AppletTestHost | O::AppletCurrentEuid
                | O::ProcessScriptPath | O::ProcessCurrentPid | O::ProcessArgvWords
                | O::ModulePath | O::CliApplet => {
                    report.refusals.insert("runtime-identity");
                }
                _ => {}
            }
        }
        for &tag in &store.tags {
            *report.instruction_tags.entry(tag.name()).or_default() += 1;
            match tag {
                T::ExprNull | T::ExprUnit | T::ExprInt | T::ExprUInt | T::ExprFloat
                | T::ExprDuration | T::ExprBool | T::ExprStr | T::IntInt | T::BoolBool
                | T::StmtPrint => {}
                T::ExprExternalCall | T::ExprDynamicCall | T::ExprTypedCall
                | T::ExprFunctionRef | T::ExprCall | T::ExprDirectPureCall | T::ExprSelfCall => {
                    report.refusals.insert("callable-instruction");
                }
                T::ExprRunCapture | T::ExprRunPipeline | T::ExprSpawnRun | T::ExprSpawnCommand
                | T::ExprWait | T::ExprProcessCommandArgv | T::StmtRun => {
                    report.refusals.insert("process-instruction");
                }
                _ => { report.refusals.insert("unsupported-instruction"); }
            }
        }
        for step in &store.driver_steps {
            *report.driver_tags.entry(format!("{:?}", step.tag)).or_default() += 1;
            match step.tag {
                D::Skip | D::Stmt | D::Expr | D::Discard => {}
                D::Use => { report.refusals.insert("module-driver"); }
                _ => { report.refusals.insert("unsupported-driver"); }
            }
        }
        if store.driver_programs.len() != 1 {
            report.refusals.insert("driver-program-inventory");
        }
        for &tag in &store.values {
            *report.value_tags.entry(format!("{tag:?}")).or_default() += 1;
            if !matches!(tag, V::Null | V::Unit | V::Int | V::Float | V::Duration | V::Bool | V::Str) {
                report.refusals.insert("unsupported-value");
            }
        }
        if !store.patterns.is_empty() || !store.stages.is_empty()
            || !store.prepared_constants.is_empty() || !store.prepared_regexes.is_empty()
            || !store.prepared_schemas.is_empty() || store.resource_transfers.iter().any(|&mark| mark)
        {
            report.refusals.insert("auxiliary-store");
        }
        report
    }
}

fn refuse_proof(detail: impl std::fmt::Display) -> IrVerifyError {
    IrVerifyError::new(format!("proof {detail}"))
}

struct ProofBounds<'a> {
    store: &'a FullStore,
    rows: usize,
    slots: u32,
    table: &'a ImmediateRows,
}

impl ProofBounds<'_> {
    fn instruction(&self, instruction: u32) -> Result<(), IrVerifyError> {
        if (instruction as usize) < self.store.tags.len() { Ok(()) } else { Err(refuse_proof(format_args!("names instruction {instruction} outside the program"))) }
    }

    fn slot(&self, slot: u32) -> Result<(), IrVerifyError> {
        if slot < self.slots { Ok(()) } else { Err(refuse_proof(format_args!("names slot {slot} beyond every owner's slots"))) }
    }

    fn row(&self, row: u32) -> Result<(), IrVerifyError> {
        if (row as usize) < self.rows { Ok(()) } else { Err(refuse_proof(format_args!("names row {row} outside its table"))) }
    }

    fn optional_row(&self, row: u32) -> Result<(), IrVerifyError> {
        if row == in_place::NO_ELSE { Ok(()) } else { self.row(row) }
    }

    fn node(&self, node: u32) -> Result<(), IrVerifyError> {
        if (node as usize) < self.table.nodes.len() { Ok(()) } else { Err(refuse_proof(format_args!("names node {node} outside its table"))) }
    }

    fn operand(&self, operand: &in_place::ImmediateOperand) -> Result<(), IrVerifyError> {
        match operand.mode {
            in_place::OperandMode::Lazy if (operand.instruction as usize) < self.table.lazies.len() => {
                if operand.node != in_place::NO_NODE {
                    return Err(refuse_proof("pairs a lazy operand with a decoded node"));
                }
            }
            in_place::OperandMode::Lazy => return Err(refuse_proof("names a lazy operand outside its table")),
            in_place::OperandMode::InPlace | in_place::OperandMode::Atom => self.instruction(operand.instruction)?,
        }
        if operand.node == in_place::NO_NODE { Ok(()) } else { self.node(operand.node) }
    }

    fn sequence(&self, start: u32, count: u32, len: usize, what: &str) -> Result<(), IrVerifyError> {
        if (start as usize).checked_add(count as usize).is_some_and(|end| end <= len) {
            Ok(())
        } else {
            Err(refuse_proof(format_args!("names {what} {start}+{count} outside their table")))
        }
    }

    fn check_row(&self, row: &in_place::ImmediateRow) -> Result<(), IrVerifyError> {
        use in_place::ImmediateRow as R;
        match row {
            R::End | R::Break | R::Continue | R::Frames => Ok(()),
            R::Let { slot, value } => { self.slot(*slot)?; self.operand(value) }
            R::Assign { slot, value, .. } => { self.slot(*slot)?; self.operand(value) }
            R::AssignSum { slot, value, right, .. } => { self.slot(*slot)?; self.operand(value)?; self.operand(right) }
            R::If { branches, count, else_body } => {
                self.sequence(*branches, *count, self.table.branches.len(), "branches")?;
                self.optional_row(*else_body)
            }
            R::Select { value, arms, count, fallback, .. } => {
                self.operand(value)?;
                self.sequence(*arms, *count, self.table.arms.len(), "arms")?;
                self.optional_row(*fallback)
            }
            R::Return { value } => self.operand(value),
            R::Call { slot, value, .. } => { self.slot(*slot)?; self.instruction(*value) }
        }
    }

    fn is_int_node(node: &in_place::ImmediateNode) -> bool {
        use in_place::ImmediateNode as N;
        matches!(
            node,
            N::Int(_) | N::IntSlot { .. } | N::IntBinary { .. } | N::IntField { .. }
                | N::IntListIndex { .. } | N::IntByteAt { .. } | N::IntByteLen { .. } | N::IntCountLines { .. }
        )
    }

    fn is_bool_node(node: &in_place::ImmediateNode) -> bool {
        use in_place::ImmediateNode as N;
        matches!(
            node,
            N::Bool(_) | N::BoolSlot(_) | N::BoolNot(_) | N::IntCompare { .. }
                | N::StrPredicate { .. } | N::StrContains { .. } | N::TrimEmpty { .. } | N::TrimStrPredicate { .. }
        )
    }

    fn check_nodes(&self) -> Result<(), IrVerifyError> {
        use super::BinaryOp;
        use in_place::ImmediateNode as N;
        let nodes = &self.table.nodes;
        let mut heights = vec![0u16; nodes.len()];
        let mut used = vec![false; nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            let mut take_child = |child: u32, expect_int: Option<bool>| -> Result<u16, IrVerifyError> {
                self.node(child)?;
                let child = child as usize;
                if child >= index {
                    return Err(refuse_proof(format_args!("immediate node {index} has cyclic or forward child {child}")));
                }
                if std::mem::replace(&mut used[child], true) {
                    return Err(refuse_proof(format_args!("immediate node {child} is shared by multiple parents")));
                }
                match expect_int {
                    Some(true) if !Self::is_int_node(&nodes[child]) => {
                        return Err(refuse_proof(format_args!("immediate node {index} expects an integer child")));
                    }
                    Some(false) if !Self::is_bool_node(&nodes[child]) => {
                        return Err(refuse_proof(format_args!("immediate node {index} expects a boolean child")));
                    }
                    _ => {}
                }
                Ok(heights[child])
            };
            let max_child = match node {
                N::Int(_) | N::Bool(_) | N::Str(_) => 0,
                N::IntSlot { slot, .. } | N::IntField { slot, .. } | N::IntByteLen { slot, .. } | N::IntCountLines { slot, .. }
                | N::StrPredicate { slot, .. } | N::StrContains { slot, .. } | N::TrimEmpty { slot, .. } | N::TrimStrPredicate { slot, .. } => {
                    self.slot(*slot)?;
                    0
                }
                N::BoolSlot(slot) | N::Param(slot) => {
                    self.slot(*slot)?;
                    0
                }
                N::IntBinary { op, left, right, .. } => {
                    if !matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem) {
                        return Err(refuse_proof(format_args!("immediate node {index} names a non-arithmetic int op")));
                    }
                    take_child(*left, Some(true))?.max(take_child(*right, Some(true))?)
                }
                N::IntCompare { op, left, right } => {
                    if !matches!(op, BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge) {
                        return Err(refuse_proof(format_args!("immediate node {index} names a non-comparison op")));
                    }
                    take_child(*left, Some(true))?.max(take_child(*right, Some(true))?)
                }
                N::Binary { left, right, .. } => {
                    take_child(*left, None)?.max(take_child(*right, None)?)
                }
                N::Tag { fields, .. } => {
                    let mut height = 0u16;
                    for field in fields {
                        height = height.max(take_child(*field, None)?);
                    }
                    height
                }
                N::IntListIndex { slot, index: idx, .. } => {
                    self.slot(*slot)?;
                    take_child(*idx, Some(true))?
                }
                N::IntByteAt { slot, index: idx, default, .. } => {
                    self.slot(*slot)?;
                    let h = take_child(*idx, Some(true))?;
                    if *default == in_place::NO_NODE { h } else { h.max(take_child(*default, Some(true))?) }
                }
                N::BoolNot(value) => take_child(*value, Some(false))?,
            };
            let height = max_child.saturating_add(1);
            if height > in_place::HEIGHT_LIMIT {
                return Err(refuse_proof(format_args!("immediate node {index} exceeds the height limit")));
            }
            heights[index] = height;
        }
        Ok(())
    }

    fn check_lazies(&self) -> Result<(), IrVerifyError> {
        let lazies = &self.table.lazies;
        let mut heights = vec![0u16; lazies.len()];
        let mut used = vec![false; lazies.len()];
        for (index, lazy) in lazies.iter().enumerate() {
            self.operand(&lazy.left)?;
            self.operand(&lazy.right)?;
            self.instruction(lazy.sites.0)?;
            self.instruction(lazy.sites.1)?;
            let mut max_child = 0u16;
            for operand in [&lazy.left, &lazy.right] {
                if operand.mode == in_place::OperandMode::Lazy {
                    let child = operand.instruction as usize;
                    if child >= index {
                        return Err(refuse_proof(format_args!("immediate lazy {index} has cyclic or forward child {child}")));
                    }
                    if std::mem::replace(&mut used[child], true) {
                        return Err(refuse_proof(format_args!("immediate lazy {child} is shared by multiple parents")));
                    }
                    max_child = max_child.max(heights[child]);
                }
            }
            let height = max_child.saturating_add(1);
            if height > in_place::HEIGHT_LIMIT {
                return Err(refuse_proof(format_args!("immediate lazy {index} exceeds the height limit")));
            }
            heights[index] = height;
        }
        Ok(())
    }

    fn check_row_forest(&self) -> Result<(), IrVerifyError> {
        let rows = &self.table.rows;
        if rows.is_empty() {
            return Ok(());
        }
        if *rows.last().expect("non-empty rows") != in_place::ImmediateRow::End {
            return Err(refuse_proof("immediate row table does not terminate with End"));
        }
        let is_segment_start = |row: u32| -> bool {
            row == 0 || rows[row as usize - 1] == in_place::ImmediateRow::End
        };
        for &start in &self.table.blocks {
            if start != in_place::NO_ELSE && !is_segment_start(start) {
                return Err(refuse_proof("names an immediate block inside another block"));
            }
        }
        let mut row_seg = Vec::with_capacity(rows.len());
        let mut seg_count = 0usize;
        for row in rows {
            row_seg.push(seg_count as u32);
            if *row == in_place::ImmediateRow::End {
                seg_count += 1;
            }
        }
        let mut parent = vec![IR_NONE; seg_count];
        let mut link = |u: u32, target: u32| -> Result<(), IrVerifyError> {
            if !is_segment_start(target) {
                return Err(refuse_proof("immediate control row targets the middle of a block"));
            }
            let v = row_seg[target as usize] as usize;
            if v == u as usize || parent[v] != IR_NONE {
                return Err(refuse_proof("immediate row graph shares or cycles a child block"));
            }
            parent[v] = u;
            Ok(())
        };
        for (index, row) in rows.iter().enumerate() {
            let u = row_seg[index];
            match *row {
                in_place::ImmediateRow::If { branches, count, else_body } => {
                    for branch in &self.table.branches[branches as usize..branches as usize + count as usize] {
                        link(u, branch.body)?;
                    }
                    if else_body != in_place::NO_ELSE {
                        link(u, else_body)?;
                    }
                }
                in_place::ImmediateRow::Select { arms, count, fallback, .. } => {
                    for arm in &self.table.arms[arms as usize..arms as usize + count as usize] {
                        link(u, arm.body)?;
                    }
                    if fallback != in_place::NO_ELSE {
                        link(u, fallback)?;
                    }
                }
                _ => {}
            }
        }
        // Iterative memoized parent walk: detect cycles and bound nesting depth.
        let max_depth = in_place::HEIGHT_LIMIT as usize + 1;
        let mut depth = vec![0u16; seg_count];
        let mut trail = Vec::new();
        for start in 0..seg_count {
            if depth[start] != 0 {
                continue;
            }
            trail.clear();
            let mut cur = start;
            let base = loop {
                if depth[cur] == u16::MAX {
                    return Err(refuse_proof("immediate row blocks form a cycle"));
                }
                if depth[cur] != 0 {
                    break depth[cur] as usize;
                }
                depth[cur] = u16::MAX;
                trail.push(cur);
                let next = parent[cur];
                if next == IR_NONE {
                    break 0;
                }
                cur = next as usize;
            };
            if base + trail.len() > max_depth {
                return Err(refuse_proof("immediate row block nesting exceeds the height limit"));
            }
            for (offset, &seg) in trail.iter().rev().enumerate() {
                depth[seg] = (base + offset + 1) as u16;
            }
        }
        Ok(())
    }

    fn check(&self, in_place: &[bool]) -> Result<(), IrVerifyError> {
        use super::FullTag;
        let store = self.store;
        let table = self.table;
        if in_place.len() != store.tags.len() || table.blocks.len() != store.blocks.len() || table.statements.len() != table.rows.len()
            || [table.rows.len(), table.branches.len(), table.arms.len(), table.lazies.len(), table.nodes.len()].into_iter().any(|len| len >= IR_NONE as usize) {
            return Err(refuse_proof("tables differ in length from the program they prove"));
        }
        for (index, &marked) in in_place.iter().enumerate() {
            if !marked { continue; }
            let tag = store.tags[index];
            if tag.in_place_class() != super::schema::InPlaceClass::Operands
                && !matches!(tag, FullTag::ExprValueBlock | FullTag::StmtValue)
            {
                return Err(refuse_proof("marks a scheduled instruction as in-place"));
            }
        }
        for &start in &table.blocks {
            self.optional_row(start)?;
        }
        for (row, &statement) in table.rows.iter().zip(&table.statements) {
            if (*row == in_place::ImmediateRow::End) != (statement == IR_NONE) {
                return Err(refuse_proof("pairs an end row with a statement or a statement row with none"));
            }
            if statement != IR_NONE {
                self.instruction(statement)?;
            }
            self.check_row(row)?;
        }
        for branch in &table.branches {
            self.operand(&branch.condition)?;
            self.row(branch.body)?;
        }
        for arm in &table.arms {
            if (arm.key.0 as usize).checked_add(arm.key.1 as usize).is_none_or(|end| end > store.string_bytes.len()) {
                return Err(refuse_proof("names an arm key outside the string pool"));
            }
            self.row(arm.body)?;
        }
        self.check_lazies()?;
        self.check_nodes()?;
        self.check_row_forest()?;
        let mut previous = None;
        for (body, range) in &table.ranges {
            if table.blocks.get(*body as usize).is_none_or(|&start| start == IR_NONE) || previous.is_some_and(|previous| previous >= *body) {
                return Err(refuse_proof("names a counted range of no admitted block, or out of order"));
            }
            previous = Some(*body);
            self.instruction(range.iter)?;
            self.operand(&range.start)?;
            self.operand(&range.end)?;
        }
        Ok(())
    }
}

impl FullVerifier {
    /// The structural pass and the full verifier of a stored image, which
    /// installs the semantic proof `encode_proof` persists.
    pub(super) fn verify_image(mut program: FullProgram, kind: ImageKind<'_>) -> Result<VerifiedProgram, IrVerifyError> {
        Self::verify_image_structure(&program, kind)?;
        program.store.extra_symbols = None;
        image_phase(ImagePhase::Full, || match kind {
            ImageKind::Entry => Self::verify_entry(&program),
            ImageKind::Module(_) => Self::verify(&program),
        })?;
        Ok(VerifiedProgram(program))
    }

    fn verify_image_structure(program: &FullProgram, kind: ImageKind<'_>) -> Result<(), IrVerifyError> {
        image_phase(ImagePhase::Structure, || match kind {
            ImageKind::Entry => Self::verify_entry_structure(program),
            ImageKind::Module(_) => Self::verify_structure(program),
        })
    }

    /// The structural pass of a stored image followed by the persisted
    /// semantic proof, installed only after every index it holds is checked
    /// against the program. A proof that names something outside the
    /// program is refused, and the caller falls back to the full verifier.
    pub(super) fn trust_image(
        mut program: FullProgram,
        kind: ImageKind<'_>,
        proof: impl FnOnce(&FullProgram) -> Result<(Vec<bool>, ImmediateRows), IrVerifyError>,
    ) -> Result<VerifiedProgram, (FullProgram, IrVerifyError)> {
        if let Err(error) = Self::verify_image_structure(&program, kind) {
            return Err((program, error));
        }
        program.store.extra_symbols = None;
        let installed = image_phase(ImagePhase::Proof, || {
            let (in_place, immediate) = proof(&program)?;
            let store = &program.store;
            let slots = store.functions.iter().map(|function| function.slot_count)
                .chain(store.driver_steps.iter().map(|step| step.slot_count)).max().unwrap_or(0);
            ProofBounds { store, rows: immediate.rows.len(), slots, table: &immediate }.check(&in_place)?;
            let marks = InstructionMarks::new(in_place, immediate, Arc::new(PreparedFieldSpellings::new()));
            store.in_place.set(marks).map_err(|_| refuse_proof("found a proof already installed"))
        });
        match installed {
            Ok(()) => Ok(VerifiedProgram(program)),
            Err(error) => Err((program, error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StructuralInvariant;

    fn rust_files(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(directory).expect("list evaluator sources") {
            let path = entry.expect("read evaluator source entry").path();
            if path.is_dir() {
                rust_files(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    fn code_mentions_unsafe(line: &str) -> bool {
        let code = line.split("//").next().unwrap_or_default();
        let mut quoted = false;
        let mut escaped = false;
        let mut word = String::new();
        for character in code.chars().chain(std::iter::once(' ')) {
            if quoted && !escaped && character == '\\' {
                escaped = true;
                continue;
            }
            if character == '"' && !escaped {
                quoted = !quoted;
            }
            escaped = false;
            if !quoted && (character.is_alphanumeric() || character == '_') {
                word.push(character);
                continue;
            }
            if word == "unsafe" {
                return true;
            }
            word.clear();
        }
        false
    }

    fn named_invariants(clause: &str) -> Result<Vec<StructuralInvariant>, String> {
        if clause.trim() == "none" {
            return Ok(Vec::new());
        }
        clause.split(',').map(|name| {
            let name = name.trim();
            StructuralInvariant::ALL.into_iter().find(|invariant| format!("{invariant:?}") == name)
                .ok_or_else(|| format!("`{name}` is not a StructuralInvariant"))
        }).collect()
    }

    fn safety_clause(lines: &[&str], at: usize) -> Result<Vec<StructuralInvariant>, String> {
        let comment = lines[..at].iter().rev()
            .take_while(|line| { let line = line.trim_start(); line.starts_with("//") || line.starts_with("#[") })
            .map(|line| line.trim_start())
            .collect::<Vec<_>>();
        let text = comment.iter().rev().copied().collect::<Vec<_>>().join(" ");
        if !text.contains("SAFETY:") && !text.contains("# Safety") {
            return Err("has no SAFETY comment directly above it".into());
        }
        let start = text.find("structure(").ok_or("names no `structure(...)` clause")? + "structure(".len();
        let end = text[start..].find(')').ok_or("leaves its `structure(` clause open")?;
        named_invariants(&text[start..start + end])
    }

    #[test]
    fn every_unsafe_site_in_the_evaluator_names_the_structural_invariants_it_reads_under() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime/eval");
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        files.sort();
        let mut problems = Vec::new();
        let mut sites = 0;
        for path in files {
            let text = std::fs::read_to_string(&path).expect("read evaluator source");
            let lines = text.lines().collect::<Vec<_>>();
            for (index, line) in lines.iter().enumerate() {
                if !code_mentions_unsafe(line) {
                    continue;
                }
                sites += 1;
                if let Err(problem) = safety_clause(&lines, index) {
                    problems.push(format!("{}:{}: `unsafe` {problem}", path.strip_prefix(&root).unwrap_or(&path).display(), index + 1));
                }
            }
        }
        assert!(sites > 0, "the audit found no unsafe site under {}", root.display());
        assert!(problems.is_empty(), "every unsafe site in src/runtime/eval needs a `// SAFETY: structure(Invariant, ...)` comment (or `structure(none)` when it reads no prepared IR) directly above it:\n{}", problems.join("\n"));
    }

    #[test]
    fn a_safety_clause_names_only_structural_invariants() {
        assert_eq!(named_invariants("RowIds, PayloadRanges"), Ok(vec![StructuralInvariant::RowIds, StructuralInvariant::PayloadRanges]));
        assert_eq!(named_invariants("none"), Ok(Vec::new()));
        assert!(named_invariants("Rowids").is_err());
        let lines = ["    // SAFETY: structure(Strings): the pool is UTF-8.", "    unsafe { x }"];
        assert_eq!(safety_clause(&lines, 1), Ok(vec![StructuralInvariant::Strings]));
        assert!(safety_clause(&["    let y = 1;", "    unsafe { x }"], 1).is_err());
        assert!(safety_clause(&["    // SAFETY: trust me", "    unsafe { x }"], 1).is_err());
        assert!(code_mentions_unsafe("let a = unsafe { b };"));
        assert!(!code_mentions_unsafe("fn root_slot_take_unsafe(&self) {}"));
        assert!(!code_mentions_unsafe("assert!(x, \"an envelope is unsafe here\");"));
        assert!(!code_mentions_unsafe("// unsafe in a comment"));
    }
}

#[cfg(test)]
mod forgery_tests {
    use super::super::{FullProgram, FullVerifier, IrData};
    use super::StructuralInvariant;

    const SOURCE: &str = r#"type Row = {name: Str, size: Int}
pure label(row: Row) -> Str { f"{row.name}:{row.size}" }
proc total(rows: List[Row]) -> Int {
    var sum = 0
    for row in rows {
        if row.size > 1 { sum += row.size } else { sum -= 1 }
    }
    sum
}
let rows = [Row(name: "a", size: 2), Row(name: "b", size: 1)]
let kind = match rows.len() { 0 => "none"; 1 => "one"; else => "many" }
assert total(rows) == 1
assert label(rows[0]) == "a:2"
assert kind == "many"
"#;

    pub(in crate::runtime::eval::indexed::full) fn prepare(source: &str) -> FullProgram {
        let file = "structure.xsh";
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(file, crate::loader::entry_source_from_text(file, source.to_owned()), Vec::new());
        let renderer = crate::diagnostic::DiagnosticRenderer::new();
        assert!(parsed.diagnostics.is_empty(), "{}", renderer.render(&parsed.diagnostics, &sources));
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let declarations = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{}", renderer.render(&declarations.diagnostics, &sources));
        let mut program = super::super::FullBuilder::build_compact(&parsed.arena, &declarations, source, std::sync::Arc::new(sources), source_id).unwrap();
        program.store.in_place.take();
        program
    }

    fn refused(program: &FullProgram, invariant: StructuralInvariant) {
        let error = FullVerifier::verify_structure(program).expect_err("the structural pass accepted a forgery");
        assert!(error.message.contains(&format!("structure {invariant:?}:")), "expected {invariant:?}, got {}", error.message);
    }

    fn first_word_of_role(program: &FullProgram, role: super::WordRole) -> usize {
        let store = &program.store;
        for (tag, data) in store.tags.iter().zip(&store.data) {
            let start = data.lhs as usize;
            let mut position = start;
            for shape in tag.payload_shape() {
                match shape {
                    super::PayloadShape::Word(found) if *found == role => return position,
                    super::PayloadShape::Word(_) => position += 1,
                    _ => break,
                }
            }
        }
        panic!("no instruction payload starts with a {role:?} word")
    }

    #[test]
    fn the_structural_pass_accepts_built_programs_and_refuses_each_invariant_violation() {
        let program = prepare(SOURCE);
        FullVerifier::verify_structure(&program).unwrap();
        FullVerifier::verify(&program).unwrap();
        let program = prepare(SOURCE);
        let forge = |edit: &dyn Fn(&mut FullProgram)| {
            let mut forged = program.clone();
            edit(&mut forged);
            forged
        };
        refused(&forge(&|forged| { forged.store.data.pop(); }), StructuralInvariant::Columns);
        refused(&forge(&|forged| { forged.store.location_sources.pop(); }), StructuralInvariant::Columns);
        let words = program.store.extra.len() as u32;
        refused(&forge(&|forged| forged.store.data[0] = IrData { lhs: words, rhs: 1 }), StructuralInvariant::PayloadRanges);
        refused(&forge(&|forged| forged.store.blocks[0].instructions.len = words + 1), StructuralInvariant::PayloadRanges);
        let widened = program.store.data.iter().position(|data| data.rhs > 0 && (data.lhs + data.rhs) < words).unwrap();
        refused(&forge(&|forged| forged.store.data[widened].rhs += 1), StructuralInvariant::PayloadShapes);
        let narrowed = program.store.data.iter().position(|data| data.rhs > 0).unwrap();
        let narrow = |forged: &mut FullProgram| forged.store.data[narrowed].rhs -= 1;
        assert!(FullVerifier::verify_structure(&forge(&narrow)).is_err());
        let instructions = program.store.tags.len() as u32;
        let expr = first_word_of_role(&program, super::WordRole::Expr);
        refused(&forge(&|forged| forged.store.extra[expr] = instructions), StructuralInvariant::RowIds);
        refused(&forge(&|forged| forged.store.extra[expr] = u32::MAX), StructuralInvariant::RowIds);
        let statement = program.store.tags.iter().position(|tag| tag.kind() == super::super::schema::InstructionKind::Stmt).unwrap() as u32;
        refused(&forge(&|forged| forged.store.extra[expr] = statement), StructuralInvariant::RowIds);
        let body = program.store.functions[0].body;
        refused(&forge(&|forged| forged.store.functions[0].body = 0), StructuralInvariant::BlockIds);
        refused(&forge(&|forged| forged.store.functions[0].body = forged.store.blocks.len() as u32 + 1), StructuralInvariant::BlockIds);
        refused(&forge(&|forged| forged.store.blocks[body as usize - 1].flags ^= super::super::BLOCK_SEQUENCE_KIND_MASK), StructuralInvariant::BlockIds);
        refused(&forge(&|forged| forged.store.blocks[0].owner = super::super::DRIVER_OWNER_BIT | 0x7fff), StructuralInvariant::BlockIds);
        let string = first_word_of_role(&program, super::WordRole::String);
        refused(&forge(&|forged| forged.store.extra[string] = 0), StructuralInvariant::Strings);
        refused(&forge(&|forged| forged.store.extra[string] = forged.store.strings.len() as u32 + 1), StructuralInvariant::Strings);
        let pooled = program.store.strings.iter().position(|range| range.len > 0).unwrap();
        refused(&forge(&|forged| { let start = forged.store.strings[pooled].start as usize; forged.store.string_bytes[start] = 0xff; }), StructuralInvariant::Strings);
        refused(&forge(&|forged| forged.store.strings[pooled].len = forged.store.string_bytes.len() as u32 + 1), StructuralInvariant::Strings);
        refused(&forge(&|forged| forged.store.driver_steps[0].location = 0), StructuralInvariant::Locations);
        refused(&forge(&|forged| forged.store.driver_steps[0].location = forged.store.locations.len() as u32 + 1), StructuralInvariant::Locations);
        refused(&forge(&|forged| forged.store.locations[0].len = u32::MAX), StructuralInvariant::Locations);
        refused(&forge(&|forged| forged.store.function_instruction_starts[0] = instructions + 1), StructuralInvariant::OwnerRanges);
        refused(&forge(&|forged| forged.store.driver_steps[0].instruction_start = instructions + 1), StructuralInvariant::OwnerRanges);
    }

    #[test]
    fn the_structural_pass_refuses_a_forged_closed_choice_tag() {
        let program = prepare("let flag = true\nassert flag\n");
        FullVerifier::verify_structure(&program).unwrap();
        let index = program.store.tags.iter().position(|tag| *tag == super::super::FullTag::ExprBool)
            .expect("the source has a boolean value");
        let shape = super::super::wire_shape::simple_payload_table()[super::super::FullTag::ExprBool as usize]
            .expect("a boolean payload is flat");
        let &(offset, count) = shape.closed_choices.first().expect("a boolean payload is a closed choice");
        let mut forged = program.clone();
        let word = forged.store.data[index].lhs as usize + offset as usize;
        forged.store.extra[word] = count;
        refused(&forged, StructuralInvariant::PayloadShapes);
    }

    #[test]
    fn the_structural_pass_refuses_a_symbol_bitmap_that_disagrees_with_the_payload_words() {
        let program = prepare(SOURCE);
        FullVerifier::verify_structure(&program).unwrap();
        let words = program.store.extra.len();
        let mut empty = program.clone();
        empty.store.extra_symbols = Some(vec![0u64; words.div_ceil(64)].into_boxed_slice());
        refused(&empty, StructuralInvariant::PayloadShapes);
        let mut wrong_length = program.clone();
        wrong_length.store.extra_symbols = Some(vec![0u64; words.div_ceil(64) + 1].into_boxed_slice());
        refused(&wrong_length, StructuralInvariant::PayloadShapes);
        // A bitmap that marks the right symbol words is accepted and dropped by
        // the verifying passes.
        let rows = crate::runtime::eval::indexed::full::program_image::RawFullRows::capture(&program).unwrap();
        let (extra, _) = crate::runtime::eval::indexed::full::program_image::packed_symbol_positions(&rows).unwrap();
        let mut bitmap = vec![0u64; words.div_ceil(64)];
        for position in extra {
            bitmap[position >> 6] |= 1 << (position & 63);
        }
        let mut marked = program.clone();
        marked.store.extra_symbols = Some(bitmap.into_boxed_slice());
        FullVerifier::verify_structure(&marked).unwrap();
    }

    const BOUNDS_ERRORS: [&str; 14] = [
        "full IR instruction is out of bounds",
        "full IR extra range is out of bounds",
        "full IR payload ended early",
        "full IR payload has trailing words",
        "full IR block id is invalid",
        "full IR block id is out of bounds",
        "pattern id is out of bounds",
        "full IR string id is invalid",
        "full IR string id is out of bounds",
        "full IR string range is out of bounds",
        "full IR string is not UTF-8",
        "location id is invalid",
        "location id is out of bounds",
        "location source is out of bounds",
    ];

    fn checked_decoders_stay_in_bounds(label: &str, forged: &FullProgram) {
        if FullVerifier::verify_structure(forged).is_err() {
            return;
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| FullVerifier::verify(forged)));
        match outcome {
            Ok(Err(error)) => assert!(
                !BOUNDS_ERRORS.iter().any(|bounds| error.message.contains(bounds)),
                "{label}: the structural pass accepted a program whose checked decoders leave a table: {}",
                error.message,
            ),
            Ok(Ok(())) => {}
            Err(panic) => {
                let message = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned())).unwrap_or_default();
                assert!(!message.contains("out of bounds") && !message.contains("out of range"), "{label}: a checked decoder indexed past a table: {message}");
            }
        }
    }

    #[test]
    fn every_mutation_the_structural_pass_accepts_keeps_the_checked_decoders_in_bounds() {
        std::thread::Builder::new().stack_size(64 << 20).spawn(|| {
            let program = prepare(SOURCE);
            let _symbols = program.symbol_owner().enter();
            let store = &program.store;
            let limits = [store.tags.len(), store.patterns.len(), store.strings.len(), store.locations.len(), store.blocks.len()];
            for position in 0..store.extra.len() {
                let word = store.extra[position];
                let mut values = vec![0, 1, word.wrapping_add(1), word.wrapping_sub(1), u32::MAX, word ^ (1 << 31)];
                values.extend(limits.iter().flat_map(|&limit| [limit as u32, limit as u32 + 1]));
                for value in values {
                    if value == word {
                        continue;
                    }
                    let mut forged = program.clone();
                    forged.store.extra[position] = value;
                    checked_decoders_stay_in_bounds(&format!("extra[{position}] = {value}"), &forged);
                }
            }
            for index in 0..store.data.len() {
                for (lhs, rhs) in [(1, 0), (0, 1), (u32::MAX, 0), (0, u32::MAX)] {
                    let mut forged = program.clone();
                    let data = &mut forged.store.data[index];
                    data.lhs = data.lhs.wrapping_sub(lhs);
                    data.rhs = data.rhs.wrapping_add(rhs);
                    checked_decoders_stay_in_bounds(&format!("data[{index}]"), &forged);
                }
            }
            for index in 0..store.blocks.len() {
                for (start, len) in [(1, 0), (0, 1), (0, u32::MAX)] {
                    let mut forged = program.clone();
                    let range = &mut forged.store.blocks[index].instructions;
                    range.start = range.start.wrapping_add(start);
                    range.len = range.len.wrapping_add(len);
                    checked_decoders_stay_in_bounds(&format!("blocks[{index}]"), &forged);
                }
            }
        }).unwrap().join().unwrap();
    }

    #[test]
    fn dense_value_rows_relate_their_presence_words_to_the_element_count() {
        use super::super::FullStore;
        use super::{verify_dense_value, FullValueTag};
        let mut store = FullStore::default();
        store.extra = vec![0, 8, 1, 7, 0];
        let ints = IrData { lhs: 0, rhs: 5 };
        assert!(verify_dense_value(&store, ints, FullValueTag::DenseList).is_ok());
        store.extra[1] = 4;
        assert!(verify_dense_value(&store, ints, FullValueTag::DenseList).is_err());
        let mut store = FullStore::default();
        store.extra = vec![1, 8, 65];
        store.extra.extend(std::iter::repeat_n(0u32, 130));
        store.extra.extend([2u32, 1, 0, 0, 0]);
        let opt = IrData { lhs: 0, rhs: store.extra.len() as u32 };
        assert!(verify_dense_value(&store, opt, FullValueTag::DenseList).is_ok());
        store.extra[133] = 1;
        assert!(verify_dense_value(&store, opt, FullValueTag::DenseList).is_err());
        let mut store = FullStore::default();
        store.extra = vec![2, 1, 65, 2, 0b10101, 0, 1, 0];
        let bools = IrData { lhs: 0, rhs: store.extra.len() as u32 };
        assert!(verify_dense_value(&store, bools, FullValueTag::DenseList).is_ok());
        store.extra[1] = 8;
        assert!(verify_dense_value(&store, bools, FullValueTag::DenseList).is_err());
        store.extra[1] = 1;
        store.extra[3] = 1;
        assert!(verify_dense_value(&store, bools, FullValueTag::DenseList).is_err());
        store.extra = vec![2, 1, 5, 1, 1 << 5, 0];
        let past = IrData { lhs: 0, rhs: store.extra.len() as u32 };
        assert!(verify_dense_value(&store, past, FullValueTag::DenseList).is_err());
    }
}
