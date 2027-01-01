//! Which reads of a slot may take the value instead of sharing it.
//!
//! A record, list or map is changed in place only while one reference holds
//! it. `state = step(state)` and `var next = state` in `step` each leave a
//! second one behind in a slot that nothing reads again, so every step copied
//! the collections in `state`.

use super::decode::CallArgView;
use super::schema::{ExprView, PatternView, StmtView};
use super::wire_shape::{PayloadShape, SimplePayload, WordRole, choice_variant, simple_payload_table};
use super::{ExecutableOwner, FullDriverTag, FullExecution, FullStore, FullTag, IR_NONE, IrData};
use crate::modules::RuntimeOp;
use crate::syntax::node::AssignOp;
use smallvec::SmallVec;
use std::sync::atomic::{AtomicU8, Ordering};

const KEEPS: u8 = 1;
const HANDS_OVER: u8 = 2;

impl super::FullProgram {
    /// Whether a function of this program reads or writes a `var` it captures.
    pub(in crate::runtime::eval) fn has_captured_variables(&self) -> bool {
        let store = &self.store;
        let marks = store.in_place.get().expect("verified full IR has an in-place mark table");
        *marks.captures_variables.get_or_init(|| store.captures.iter().any(|capture| capture.slot_and_flags & (1 << 31) != 0))
    }
}

impl FullExecution<'_> {
    /// Whether nothing reads the slot that slot read `instruction` names
    /// between this read and the slot's next write, on any path.
    #[inline]
    pub(in crate::runtime::eval) fn hands_over(&self, instruction: u32) -> bool {
        let marks = self.store().in_place.get().expect("verified full IR has an in-place mark table");
        match marks.hand_overs[instruction as usize].load(Ordering::Relaxed) {
            0 => self.learn_hand_overs(instruction, &marks.hand_overs),
            known => known == HANDS_OVER,
        }
    }

    #[cold]
    fn learn_hand_overs(&self, instruction: u32, sites: &[AtomicU8]) -> bool {
        for site in &sites[self.instruction_range.clone()] {
            site.store(KEEPS, Ordering::Relaxed);
        }
        sites[instruction as usize].store(KEEPS, Ordering::Relaxed);
        for site in self.find_hand_overs().unwrap_or_default() {
            sites[site as usize].store(HANDS_OVER, Ordering::Relaxed);
        }
        sites[instruction as usize].load(Ordering::Relaxed) == HANDS_OVER
    }

    fn find_hand_overs(&self) -> Option<SmallVec<[u32; 16]>> {
        let store = self.store();
        let mut found = SmallVec::new();
        if let ExecutableOwner::Function(function) = ExecutableOwner::from_raw(self.owner).ok()? {
            // A parameter that the whole function names once, where its body
            // can run only once, has no other reader.
            let view = self.program().function_view_at(function.index())?;
            let params = view.header().ok()?.params.len();
            let reads = self.reads_outside_loops(function.index())?;
            for (instruction, slot) in &reads {
                if (*slot as usize) < params && slot_words(store, self.instruction_range.clone(), *slot)? == 1 {
                    found.push(*instruction);
                }
            }
            // A parameter that `bytes.with_bytes(data, ...) ?? data` names
            // twice hands its receiver over: the fallback only runs when the
            // write failed, which puts the receiver back in its slot.
            for slot in 0..params as u32 {
                if slot_words(store, self.instruction_range.clone(), slot)? != 2 {
                    continue;
                }
                let Some((receiver, missing)) = self.bytes_with_optional_fallback_reads(slot) else { continue };
                let outside = |instruction: u32| reads.iter().any(|&(read, read_slot)| read == instruction && read_slot == slot);
                if outside(receiver) && outside(missing) {
                    found.push(receiver);
                }
            }
        }
        // `slot = call(slot)` writes the slot before anything else that names
        // it runs, unless a failure or a timeout can be caught, or a
        // statement run again, inside it, or an argument leaves for the rest
        // of the body without making the call.
        let tags = &store.tags[self.instruction_range.clone()];
        if tags.iter().any(|tag| matches!(
            tag,
            FullTag::ExprCapture | FullTag::ExprContextScope | FullTag::ExprRetry | FullTag::StmtDefer
        )) {
            return Some(found);
        }
        for (offset, _) in tags.iter().enumerate().filter(|(_, tag)| **tag == FullTag::StmtAssign) {
            let (tag, payload) = self.instruction_id((self.instruction_range.start + offset) as u32).ok()?;
            let StmtView::Assign { slot, op: AssignOp::Set, value, .. } = StmtView::decode(self, tag, payload).ok()? else { continue };
            let mut call = value.raw();
            let (tag, payload) = self.instruction_id(call).ok()?;
            if tag == FullTag::ExprTry {
                let ExprView::Try { value, .. } = ExprView::decode(self, tag, payload).ok()? else { return None };
                call = value.raw();
            }
            if !store.tags.get(call as usize)?.is_static_call() { continue; }
            if !self.only_reader_is_owner(slot)? { continue; }
            let slot = slot as u32;
            for instruction in self.static_call_argument_values(call)? {
                if self.parameter_read(instruction) == Some(slot)
                    && only_reader_before_write(store, call, slot)?
                {
                    found.push(instruction);
                }
            }
        }
        for (offset, _) in tags.iter().enumerate().filter(|(_, tag)| **tag == FullTag::StmtAssign) {
            let (tag, payload) = self.instruction_id((self.instruction_range.start + offset) as u32).ok()?;
            let StmtView::Assign { slot, op: AssignOp::Set, value, .. } = StmtView::decode(self, tag, payload).ok()? else { continue };
            let Some((receiver, present)) = optional_bytes_write_receiver(self, value.raw(), slot) else { continue };
            if !self.only_reader_is_owner(slot)? { continue; }
            found.push(receiver);
            found.push(present);
        }
        Some(found)
    }

    /// The instruction of each single-expression argument of a static call
    /// in this function, from the call's encoded view. Scanning a body for the
    /// calls that can hand a slot over must not prepare a call site for a
    /// callee nothing runs: `static_call` also decodes the callee's header and
    /// parameter types, which a large record parameter makes costly.
    fn static_call_argument_values(&self, call: u32) -> Option<SmallVec<[u32; 8]>> {
        let (tag, payload) = self.instruction_id(call).ok()?;
        let args = match ExprView::decode(self, tag, payload).ok()? {
            ExprView::Call { args, .. }
            | ExprView::DirectPureCall { args, .. }
            | ExprView::ExternalCall { args, .. }
            | ExprView::SelfCall { args, .. } => args,
            _ => return None,
        };
        let mut values = SmallVec::new();
        for argument in args {
            if let CallArgView::Single(value) = argument.ok()? { values.push(value.raw()); }
        }
        Some(values)
    }

    /// The receiver read and the `null` arm read of a parameter that
    /// `bytes.with_bytes(data, ...) ?? data` names: the receiver read takes
    /// the parameter's bytes, and a failed write restores them before the
    /// `null` arm reads it.
    fn bytes_with_optional_fallback_reads(&self, slot: u32) -> Option<(u32, u32)> {
        for instruction in self.instruction_range.clone() {
            let index = u32::try_from(instruction).ok()?;
            let (tag, payload) = self.instruction_id(index).ok()?;
            if tag != FullTag::ExprMatch {
                continue;
            }
            let Some((subject, missing, _)) = self.optional_fallback_parts(tag, payload) else { continue };
            let (subject_tag, subject_payload) = self.instruction_id(subject).ok()?;
            if subject_tag != FullTag::ExprModuleCall {
                continue;
            }
            let Ok(ExprView::ModuleCall { op, mut args, .. }) = ExprView::decode(self, subject_tag, subject_payload) else { continue };
            if !matches!(op, RuntimeOp::BytesWithLe | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes) {
                continue;
            }
            let Some(Ok(Some(receiver))) = args.next() else { continue };
            if self.parameter_read(receiver.raw()) == Some(slot) && self.parameter_read(missing) == Some(slot) {
                return Some((receiver.raw(), missing));
            }
        }
        None
    }

    /// Whether no code outside this function or script step can read `slot`,
    /// during a call it makes or after one that fails.
    fn only_reader_is_owner(&self, slot: usize) -> Option<bool> {
        let store = self.store();
        let step = match ExecutableOwner::from_raw(self.owner).ok()? {
            ExecutableOwner::Function(_) => return Some(store.mutable_outer_slot(self.owner, slot).ok()?.is_none()),
            ExecutableOwner::Driver(step) => store.driver_steps.get(step)?,
        };
        let slots = store.driver_slots.get(step.slots.bounds(store.driver_slots.len())?)?;
        Some(slots.iter().filter(|bound| bound.slot as usize == slot && bound.binding_identity != IR_NONE).all(|bound| {
            !store.captures.iter().any(|capture| capture.binding_identity == bound.binding_identity)
                && !store.driver_steps.iter().any(|step| step.tag == FullDriverTag::Defer)
        }))
    }

    /// The parameter reads the function's body reaches without entering
    /// anything it may run more than once.
    fn reads_outside_loops(&self, function: usize) -> Option<SmallVec<[(u32, u32); 8]>> {
        let store = self.store();
        let mut walk = SlotWalk { store, slot: u32::MAX, found: 0, pending: SmallVec::new() };
        let body = store.blocks.get(store.functions[function].body.checked_sub(1)? as usize)?;
        let words = store.extra.get(body.instructions.bounds(store.extra.len())?)?;
        walk.pending.extend(words.get(1..)?.iter().map(|&statement| (WordRole::Stmt, statement as usize)));
        let mut reads = SmallVec::new();
        while let Some((role, id)) = walk.pending.pop() {
            if matches!(role, WordRole::Pattern | WordRole::Stage) { continue; }
            let tag = *store.tags.get(id)?;
            if tag.may_repeat() { continue; }
            if let Some(slot) = self.parameter_read(id as u32) { reads.push((id as u32, slot)); }
            walk.instruction_row(tag, store.data[id])?;
        }
        Some(reads)
    }

    fn parameter_read(&self, instruction: u32) -> Option<u32> {
        let (tag, payload) = self.instruction_id(instruction).ok()?;
        if tag != FullTag::ExprParam { return None; }
        match ExprView::decode(self, tag, payload).ok()? {
            ExprView::Param(slot) => u32::try_from(slot).ok(),
            _ => None,
        }
    }
}

impl FullTag {
    /// Whether an operand of this instruction can run again before the
    /// function returns. A tag this names wrongly only costs a copy; one it
    /// misses would hand over a value that is read twice.
    fn may_repeat(self) -> bool {
        matches!(
            self,
            Self::StmtFor | Self::StmtForRecord | Self::StmtForStrLines | Self::StmtWhile | Self::StmtWhileBool
                | Self::StmtPatternWhile | Self::StmtScanLines | Self::StmtScanBytes | Self::StmtLoop | Self::StmtDefer
                | Self::ExprLoop | Self::ExprListComp | Self::ExprListBuild | Self::ExprMapComp | Self::ExprPipeline
                | Self::ExprRetry | Self::ExprWait
        )
    }
}

/// How often the instructions in `range`, with their patterns and stages,
/// name `slot`.
fn slot_words(store: &FullStore, range: std::ops::Range<usize>, slot: u32) -> Option<usize> {
    let mut walk = SlotWalk { store, slot, found: 0, pending: SmallVec::new() };
    for instruction in range {
        walk.instruction_row(store.tags[instruction], store.data[instruction])?;
        while let Some((role, id)) = walk.pending.pop() {
            match role {
                WordRole::Pattern => walk.row(store.patterns.get(id)?.payload_shape(), store.pattern_data[id])?,
                WordRole::Stage => walk.row(store.stages.get(id)?.payload_shape(), store.stage_data[id])?,
                _ => {}
            }
        }
    }
    Some(walk.found)
}

/// Whether the call at `root` names `slot` once and holds no `break` or
/// `continue`, which would skip the write that refills the slot. One that stays
/// inside the call is refused too; that only costs a copy.
fn only_reader_before_write(store: &FullStore, root: u32, slot: u32) -> Option<bool> {
    let mut walk = SlotWalk { store, slot, found: 0, pending: smallvec::smallvec![(WordRole::Expr, root as usize)] };
    while let Some((role, id)) = walk.pending.pop() {
        match role {
            WordRole::Pattern => walk.row(store.patterns.get(id)?.payload_shape(), store.pattern_data[id])?,
            WordRole::Stage => walk.row(store.stages.get(id)?.payload_shape(), store.stage_data[id])?,
            _ => {
                let tag = *store.tags.get(id)?;
                if matches!(tag, FullTag::StmtBreak | FullTag::StmtBreakValue | FullTag::StmtContinue) { return Some(false); }
                walk.instruction_row(tag, store.data[id])?;
            }
        }
    }
    Some(walk.found == 1)
}

fn expression_param_slot(execution: &FullExecution<'_>, instruction: u32) -> Option<usize> {
    let (tag, payload) = execution.instruction_id(instruction).ok()?;
    if tag != FullTag::ExprParam {
        return None;
    }
    let ExprView::Param(slot) = ExprView::decode(execution, tag, payload).ok()? else { return None };
    Some(slot)
}

fn pattern_bind_slot(execution: &FullExecution<'_>, pattern: u32) -> Option<usize> {
    let (tag, payload) = execution.pattern(pattern).ok()?;
    let PatternView::Bind { slot } = PatternView::decode(execution, tag, payload).ok()? else { return None };
    Some(slot)
}

fn pattern_is_null(execution: &FullExecution<'_>, pattern: u32) -> Option<bool> {
    let (tag, payload) = execution.pattern(pattern).ok()?;
    let PatternView::Literal(value) = PatternView::decode(execution, tag, payload).ok()? else { return None };
    value.is_null().ok()
}

fn slot_words_in_expression(store: &FullStore, root: u32, slot: u32) -> Option<usize> {
    let mut walk = SlotWalk { store, slot, found: 0, pending: smallvec::smallvec![(WordRole::Expr, root as usize)] };
    while let Some((role, id)) = walk.pending.pop() {
        match role {
            WordRole::Pattern => walk.row(store.patterns.get(id)?.payload_shape(), store.pattern_data[id])?,
            WordRole::Stage => walk.row(store.stages.get(id)?.payload_shape(), store.stage_data[id])?,
            _ => {
                let tag = *store.tags.get(id)?;
                if matches!(tag, FullTag::StmtBreak | FullTag::StmtBreakValue | FullTag::StmtContinue) { return None; }
                walk.instruction_row(tag, store.data[id])?;
            }
        }
    }
    Some(walk.found)
}

/// The matched value, the `null` arm's body and the present arm's body of the
/// two-arm match that `value ?? fallback` lowers to on an optional: `null`
/// takes the fallback arm and any other value is the present arm's bound
/// value, whose body is the parameter it binds.
impl FullExecution<'_> {
    pub(in crate::runtime::eval) fn optional_fallback_parts(
        &self,
        tag: FullTag,
        payload: super::FullPayload<'_>,
    ) -> Option<(u32, u32, u32)> {
        if tag != FullTag::ExprMatch {
            return None;
        }
        let ExprView::MatchExpr { value, arms, .. } = ExprView::decode(self, tag, payload).ok()? else { return None };
        let mut arms = arms;
        let (absent_pattern, absent_guard, absent_body) = arms.next()?.ok()?;
        let (present_pattern, present_guard, present_body) = arms.next()?.ok()?;
        if arms.next().is_some() || absent_guard.is_some() || present_guard.is_some() {
            return None;
        }
        if pattern_is_null(self, absent_pattern.raw()) != Some(true) {
            return None;
        }
        let slot = pattern_bind_slot(self, present_pattern.raw())?;
        if expression_param_slot(self, present_body.raw())? != slot {
            return None;
        }
        Some((value.raw(), absent_body.raw(), present_body.raw()))
    }
}

fn optional_bytes_write_receiver(execution: &FullExecution<'_>, value: u32, slot: usize) -> Option<(u32, u32)> {
    let (tag, payload) = execution.instruction_id(value).ok()?;
    if tag != FullTag::ExprMatch {
        return None;
    }
    let ExprView::MatchExpr { value: subject, arms, .. } = ExprView::decode(execution, tag, payload).ok()? else { return None };
    let (subject_tag, subject_payload) = execution.instruction_id(subject.raw()).ok()?;
    if subject_tag != FullTag::ExprModuleCall {
        return None;
    }
    let ExprView::ModuleCall { op, args, .. } = ExprView::decode(execution, subject_tag, subject_payload).ok()? else { return None };
    if !matches!(op, RuntimeOp::BytesWithLe | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes) {
        return None;
    }
    let mut args = args;
    let Some(receiver) = args.next()?.ok()? else { return None };
    if expression_param_slot(execution, receiver.raw())? != slot {
        return None;
    }
    let mut arms = arms;
    let (absent_pattern, absent_guard, absent_body) = arms.next()?.ok()?;
    let (present_pattern, present_guard, present_body) = arms.next()?.ok()?;
    if arms.next().is_some() || absent_guard.is_some() || present_guard.is_some() {
        return None;
    }
    if pattern_is_null(execution, absent_pattern.raw()) != Some(true) {
        return None;
    }
    if expression_param_slot(execution, absent_body.raw())? != slot {
        return None;
    }
    let bound = pattern_bind_slot(execution, present_pattern.raw())?;
    if expression_param_slot(execution, present_body.raw())? != bound {
        return None;
    }
    let slot = u32::try_from(slot).ok()?;
    let bound = u32::try_from(bound).ok()?;
    if bound == slot
        || slot_words_in_expression(execution.store(), value, slot)? != 2
        || slot_words_in_expression(execution.store(), value, bound)? != 2
    {
        return None;
    }
    Some((receiver.raw(), present_body.raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::eval::indexed::full::noncompletion_tests;

    #[test]
    fn optional_byte_write_receiver_is_handed_over() {
        let program = noncompletion_tests::checked_program(
            "byte-write-handover.xsh",
            r#"
proc write_fields(count: Int) -> Bytes {
  var data = b"\0\0\0\0\0\0\0\0"
  for index in range(count) {
    data = bytes.with_le(data, index, 4, index % 5) ?? data
  }
  data
}
"#,
        );
        let function = noncompletion_tests::function_index(&program, "write_fields");
        let execution = program.function_view_at(function).unwrap().execution().unwrap();
        let mut receivers = Vec::new();
        for instruction in execution.instruction_range.clone() {
            let Ok((tag, payload)) = execution.instruction_id(instruction as u32) else { continue };
            if tag != FullTag::ExprModuleCall {
                continue;
            }
            let Ok(ExprView::ModuleCall { op, args, .. }) = ExprView::decode(&execution, tag, payload) else { continue };
            if !matches!(op, RuntimeOp::BytesWithLe | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes) {
                continue;
            }
            let mut args = args;
            let Some(receiver) = args.next().and_then(|arg| arg.ok()).flatten() else { continue };
            receivers.push((instruction as u32, receiver.raw(), execution.hands_over(receiver.raw())));
        }
        assert_eq!(receivers.len(), 1, "{receivers:?}");
        assert!(receivers[0].2, "the byte write receiver read is handed over: {receivers:?}");
    }

    #[test]
    fn scanning_hand_overs_prepares_no_call_in_dead_code() {
        let program = crate::symbol::SymbolOwner::new().with_current(|| noncompletion_tests::checked_program(
            "dead-assignment-calls.xsh",
            r#"
type State = {a: Int, b: Int, c: Int}
pure reset(state: State) -> State { state }
pure parse(state: State, n: Int) -> Int {
  var current = state
  var total = 0
  while false {
    current = reset(current)
  }
  for i in range(n) { total += i }
  total + current.a
}
"#,
        ));
        let function = noncompletion_tests::function_index(&program, "parse");
        program.symbol_owner().with_current(|| {
            let execution = program.function_view_at(function).unwrap().execution().unwrap();
            let assign = execution.instruction_range.clone()
                .find(|&instruction| program.store.tags[instruction] == FullTag::StmtAssign)
                .expect("the dead assignment is in the body");
            execution.hands_over(assign as u32);
            assert_eq!(program.store.static_calls.prepared_count(), 0, "the scan reads call arguments without preparing dead call sites");
        });
    }

    #[test]
    fn bytes_with_parameter_fallback_hands_over_receiver() {
        let program = noncompletion_tests::checked_program(
            "byte-write-parameter-fallback.xsh",
            r#"
pure write_at(data: Bytes, patch: Bytes, at: Int) -> Bytes {
  bytes.with_bytes(data, at, patch) ?? data
}
"#,
        );
        let function = noncompletion_tests::function_index(&program, "write_at");
        let execution = program.function_view_at(function).unwrap().execution().unwrap();
        let mut receivers = Vec::new();
        for instruction in execution.instruction_range.clone() {
            let Ok((tag, payload)) = execution.instruction_id(instruction as u32) else { continue };
            if tag != FullTag::ExprModuleCall {
                continue;
            }
            let Ok(ExprView::ModuleCall { op, args, .. }) = ExprView::decode(&execution, tag, payload) else { continue };
            if !matches!(op, RuntimeOp::BytesWithLe | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes) {
                continue;
            }
            let mut args = args;
            let Some(receiver) = args.next().and_then(|arg| arg.ok()).flatten() else { continue };
            receivers.push((receiver.raw(), execution.hands_over(receiver.raw())));
        }
        assert_eq!(receivers.len(), 1, "{receivers:?}");
        assert!(receivers[0].1, "the parameter receiver read is handed over: {receivers:?}");
    }
}

struct SlotWalk<'a> {
    store: &'a FullStore,
    slot: u32,
    found: usize,
    pending: SmallVec<[(WordRole, usize); 32]>,
}

impl SlotWalk<'_> {
    fn instruction_row(&mut self, tag: FullTag, data: IrData) -> Option<()> {
        match simple_payload_table()[tag as usize] {
            Some(shape) => self.row_simple(shape, data),
            None => self.row(tag.payload_shape(), data),
        }
    }

    fn row_simple(&mut self, shape: &SimplePayload, data: IrData) -> Option<()> {
        if shape.child_program { return None; }
        let range = data.range().bounds(self.store.extra.len())?;
        if range.len() != shape.len as usize { return None; }
        let words = &self.store.extra[range.start..range.end];
        for &(offset, count) in &shape.closed_choices {
            if words[offset as usize] >= count { return None; }
        }
        for &offset in &shape.slots {
            self.found += usize::from(words[offset as usize] == self.slot);
        }
        for &(offset, role) in &shape.checks {
            if matches!(role, WordRole::Expr | WordRole::Stmt | WordRole::Int | WordRole::Bool
                | WordRole::Pattern | WordRole::Stage)
            {
                self.pending.push((role, words[offset as usize] as usize));
            }
        }
        Some(())
    }

    fn row(&mut self, fields: &[PayloadShape], data: IrData) -> Option<()> {
        let range = data.range().bounds(self.store.extra.len())?;
        let mut cursor = range.start;
        for field in fields { self.shape(field, &mut cursor, range.end)?; }
        (cursor == range.end).then_some(())
    }

    fn take(&self, cursor: &mut usize, end: usize) -> Option<u32> {
        let word = (*cursor < end).then(|| self.store.extra[*cursor])?;
        *cursor += 1;
        Some(word)
    }

    fn shape(&mut self, shape: &PayloadShape, cursor: &mut usize, end: usize) -> Option<()> {
        match shape {
            PayloadShape::Word(role) => {
                let word = self.take(cursor, end)?;
                match role {
                    WordRole::Slot => self.found += usize::from(word == self.slot),
                    WordRole::Expr | WordRole::Stmt | WordRole::Int | WordRole::Bool | WordRole::Pattern | WordRole::Stage => {
                        self.pending.push((*role, word as usize));
                    }
                    // Another program's instructions name slots of their own.
                    WordRole::ChildProgram => return None,
                    _ => {}
                }
            }
            PayloadShape::Fields(fields) => for field in fields { self.shape(field, cursor, end)?; },
            PayloadShape::Choice(variants) => {
                let tag = self.take(cursor, end)?;
                self.shape(choice_variant(variants, tag)?, cursor, end)?;
            }
            PayloadShape::Repeat(element) => for _ in 0..self.take(cursor, end)? { self.shape(element, cursor, end)?; },
            PayloadShape::Block(_, element) => {
                let block = self.store.blocks.get(self.take(cursor, end)?.checked_sub(1)? as usize)?;
                let range = block.instructions.bounds(self.store.extra.len())?;
                let mut cursor = range.start;
                self.shape(element, &mut cursor, range.end)?;
            }
            PayloadShape::Named(named) => self.shape(named.shape(), cursor, end)?,
            // A text pattern binds holes of its own; its words follow a list
            // this walk does not size.
            PayloadShape::TextPattern => return None,
        }
        Some(())
    }
}
