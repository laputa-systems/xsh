use super::schema::{InPlaceClass, InstructionKind};
use super::IR_NONE;
use std::ops::Range;

pub(super) const HEIGHT_LIMIT: u16 = 128;
const UNMARKED: u16 = 0;
const TOO_DEEP: u16 = HEIGHT_LIMIT + 1;

pub(super) fn instruction_from_offset(start: usize, offset: u32) -> Option<usize> {
    (offset != IR_NONE).then(|| start + offset as usize)
}

pub(super) struct InstructionProof {
    range: Range<usize>,
    marks: Vec<bool>,
    parents: Vec<u32>,
    statements: Vec<u32>,
    immediate: Vec<bool>,
    open: Vec<OpenInstruction>,
}

struct OpenInstruction {
    local: usize,
    height: u16,
    depth: u16,
    immediate: bool,
    statement: bool,
}

impl InstructionProof {
    pub(super) fn new(range: Range<usize>) -> Self {
        let len = range.len();
        Self {
            range,
            marks: vec![false; len],
            parents: vec![IR_NONE; len],
            statements: vec![IR_NONE; len],
            immediate: vec![false; len],
            open: Vec::new(),
        }
    }

    pub(super) fn enter(&mut self, instruction: usize, kind: InstructionKind, class: InPlaceClass, immediate: bool) {
        debug_assert!(self.range.contains(&instruction));
        debug_assert!(!immediate || kind == InstructionKind::Stmt);
        if let Some(parent) = self.open.last() {
            let parent = u32::try_from(parent.local)
                .expect("instruction owner range fits a u32 parent index");
            self.parents[instruction - self.range.start] = parent;
        }
        let statement = kind == InstructionKind::Stmt;
        self.statements[instruction - self.range.start] = if statement {
            (instruction - self.range.start) as u32
        } else {
            self.open.last().map_or(IR_NONE, |parent| self.statements[parent.local])
        };
        let height = match class {
            InPlaceClass::Operands => 1,
            InPlaceClass::Scheduled => UNMARKED,
        };
        self.open.push(OpenInstruction { local: instruction - self.range.start, height, depth: 1, immediate, statement });
    }

    pub(super) fn finish(&mut self, instruction: usize) {
        let local = instruction - self.range.start;
        let finished = self.open.pop().expect("instruction proof was entered");
        debug_assert_eq!(finished.local, local, "generated verification is properly nested");
        let height = finished.height;
        self.marks[local] = (1..=HEIGHT_LIMIT).contains(&height);
        let (immediate, depth) = if finished.statement {
            (finished.immediate && finished.depth <= HEIGHT_LIMIT, finished.depth)
        } else {
            (self.marks[local], height)
        };
        self.immediate[local] = finished.statement && immediate;

        if let Some(parent) = self.open.last_mut() {
            parent.immediate &= immediate;
            parent.depth = parent.depth.max(depth.saturating_add(1).min(TOO_DEEP));
            if parent.height == UNMARKED || height == UNMARKED {
                parent.height = UNMARKED;
            } else {
                parent.height = parent.height.max(height.saturating_add(1).min(TOO_DEEP));
            }
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.open.is_empty()
    }

    pub(super) fn complete_for(&self, range: &Range<usize>) -> bool {
        self.range == *range && self.complete()
    }

    pub(super) fn copy_marks_into(&self, output: &mut [bool]) -> bool {
        let Some(target) = output.get_mut(self.range.clone()) else {
            return false;
        };
        if !self.complete() || target.len() != self.marks.len() {
            return false;
        }
        target.copy_from_slice(&self.marks);
        true
    }

    pub(super) fn copy_immediate_into(&self, output: &mut [bool]) -> bool {
        let Some(target) = output.get_mut(self.range.clone()) else {
            return false;
        };
        if !self.complete() || target.len() != self.immediate.len() {
            return false;
        }
        target.copy_from_slice(&self.immediate);
        true
    }

    pub(super) fn ancestry(&self, range: &Range<usize>) -> Option<(&[u32], &[u32])> {
        self.complete_for(range).then_some((self.parents.as_slice(), self.statements.as_slice()))
    }

    pub(super) fn parent_of(&self, instruction: usize) -> Option<usize> {
        if !self.range.contains(&instruction) {
            return None;
        }
        instruction_from_offset(self.range.start, self.parents[instruction - self.range.start])
    }

    pub(super) fn statement_of(&self, instruction: usize) -> Option<usize> {
        if !self.range.contains(&instruction) { return None; }
        instruction_from_offset(self.range.start, self.statements[instruction - self.range.start])
    }
}
