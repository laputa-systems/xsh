//! Which reads of a slot may take the value instead of sharing it.
//!
//! A record, list or map is changed in place only while one reference holds
//! it. `state = step(state)` and `var next = state` in `step` each leave a
//! second one behind in a slot that nothing reads again, so every step copied
//! the collections in `state`.

use super::schema::{ExprView, StmtView};
use super::static_calls::StaticArgument;
use super::wire_shape::{PayloadShape, WordRole};
use super::{ExecutableOwner, FullDriverTag, FullExecution, FullStore, FullTag, IR_NONE, IrData};
use crate::syntax::node::AssignOp;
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

    fn find_hand_overs(&self) -> Option<Vec<u32>> {
        let store = self.store();
        let mut found = Vec::new();
        if let ExecutableOwner::Function(function) = ExecutableOwner::from_raw(self.owner).ok()? {
            // A parameter that the whole function names once, where its body
            // can run only once, has no other reader.
            let view = self.program().function_view_at(function.index())?;
            let params = view.header().ok()?.params.len();
            for (instruction, slot) in self.reads_outside_loops(function.index())? {
                if (slot as usize) < params && slot_words(store, self.instruction_range.clone(), slot)? == 1 {
                    found.push(instruction);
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
            for argument in &self.static_call(call).ok()?.arguments {
                if let StaticArgument::Expression { instruction, splice: false } = argument
                    && self.parameter_read(*instruction) == Some(slot)
                    && only_reader_before_write(store, call, slot)?
                {
                    found.push(*instruction);
                }
            }
        }
        Some(found)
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
    fn reads_outside_loops(&self, function: usize) -> Option<Vec<(u32, u32)>> {
        let store = self.store();
        let mut walk = SlotWalk { store, slot: u32::MAX, found: 0, pending: Vec::new() };
        let body = store.blocks.get(store.functions[function].body.checked_sub(1)? as usize)?;
        let words = store.extra.get(body.instructions.bounds(store.extra.len())?)?;
        walk.pending.extend(words.get(1..)?.iter().map(|&statement| (WordRole::Stmt, statement as usize)));
        let mut reads = Vec::new();
        while let Some((role, id)) = walk.pending.pop() {
            if matches!(role, WordRole::Pattern | WordRole::Stage) { continue; }
            let tag = *store.tags.get(id)?;
            if tag.may_repeat() { continue; }
            if let Some(slot) = self.parameter_read(id as u32) { reads.push((id as u32, slot)); }
            walk.row(tag.payload_shape(), store.data[id])?;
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
    let mut walk = SlotWalk { store, slot, found: 0, pending: Vec::new() };
    for instruction in range {
        walk.row(store.tags[instruction].payload_shape(), store.data[instruction])?;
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
    let mut walk = SlotWalk { store, slot, found: 0, pending: vec![(WordRole::Expr, root as usize)] };
    while let Some((role, id)) = walk.pending.pop() {
        match role {
            WordRole::Pattern => walk.row(store.patterns.get(id)?.payload_shape(), store.pattern_data[id])?,
            WordRole::Stage => walk.row(store.stages.get(id)?.payload_shape(), store.stage_data[id])?,
            _ => {
                let tag = *store.tags.get(id)?;
                if matches!(tag, FullTag::StmtBreak | FullTag::StmtBreakValue | FullTag::StmtContinue) { return Some(false); }
                walk.row(tag.payload_shape(), store.data[id])?;
            }
        }
    }
    Some(walk.found == 1)
}

struct SlotWalk<'a> {
    store: &'a FullStore,
    slot: u32,
    found: usize,
    pending: Vec<(WordRole, usize)>,
}

impl SlotWalk<'_> {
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
                self.shape(&variants.iter().find(|(candidate, _)| *candidate == tag)?.1, cursor, end)?;
            }
            PayloadShape::Repeat(element) => for _ in 0..self.take(cursor, end)? { self.shape(element, cursor, end)?; },
            PayloadShape::Block(_, element) => {
                let block = self.store.blocks.get(self.take(cursor, end)?.checked_sub(1)? as usize)?;
                let range = block.instructions.bounds(self.store.extra.len())?;
                let mut cursor = range.start;
                self.shape(element, &mut cursor, range.end)?;
            }
            PayloadShape::Named(_, definition) => self.shape(definition(), cursor, end)?,
            // A text pattern binds holes of its own; its words follow a list
            // this walk does not size.
            PayloadShape::TextPattern => return None,
        }
        Some(())
    }
}
