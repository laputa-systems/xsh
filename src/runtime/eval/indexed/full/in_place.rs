use super::schema::{InPlaceClass, InstructionKind};
use super::IR_NONE;
use crate::runtime::eval::AssignOp;
use crate::source::Span;
use std::ops::Range;

pub(super) const HEIGHT_LIMIT: u16 = 128;
const UNMARKED: u16 = 0;
const TOO_DEEP: u16 = HEIGHT_LIMIT + 1;

pub(super) fn instruction_from_offset(start: usize, offset: u32) -> Option<usize> {
    (offset != IR_NONE).then(|| start + offset as usize)
}

/// The `else_body` of an `if` row without an else arm.
pub(in crate::runtime::eval) const NO_ELSE: u32 = IR_NONE;

/// An operand of an immediate statement: an in-place expression with no
/// stream-factory or scheme-callable wrapper. `atom` selects the eager-atom
/// evaluation the frame route gives the same instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateOperand {
    pub(in crate::runtime::eval) instruction: u32,
    pub(in crate::runtime::eval) atom: bool,
}

/// One `if` arm. While the verifier walks, `body` is the arm's block; in the
/// installed table it is the first row of that block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateBranch {
    pub(in crate::runtime::eval) condition: ImmediateOperand,
    pub(in crate::runtime::eval) body: u32,
}

/// One string or tag `match` arm; `body` is a block or first row like a
/// branch body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateArm {
    pub(in crate::runtime::eval) key: Box<str>,
    pub(in crate::runtime::eval) body: u32,
}

/// A statement of an admitted block, derived by the verifier so the driver
/// executes it without reopening its instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum ImmediateRow {
    End,
    Let { slot: u32, value: ImmediateOperand },
    /// `span` is absent for a boolean assignment, which reports at the call.
    Assign { slot: u32, op: AssignOp, value: ImmediateOperand, singleton: bool, span: Option<Span> },
    /// `slot = slot + right`: a list held in `slot` is extended in place, any
    /// other value assigns `value`.
    AssignSum { slot: u32, value: ImmediateOperand, right: ImmediateOperand, sum_span: Span, span: Span },
    /// `else_body` is `NO_ELSE` without an else arm; otherwise a block while
    /// walking and a first row once installed, like a branch body.
    If { branches: u32, count: u32, else_body: u32 },
    /// A `match` on a string (`tag == false`) or an enum tag; `fallback` is
    /// `NO_ELSE` or a body like `else_body`.
    Select { tag: bool, value: ImmediateOperand, arms: u32, count: u32, fallback: u32, span: Span },
    Break,
    Continue,
}

pub(super) struct InstructionProof {
    range: Range<usize>,
    marks: Vec<bool>,
    parents: Vec<u32>,
    statements: Vec<u32>,
    immediate: Vec<bool>,
    open: Vec<OpenInstruction>,
    rows: Vec<(u32, ImmediateRow)>,
    branches: Vec<ImmediateBranch>,
    arms: Vec<ImmediateArm>,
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
            rows: Vec::new(),
            branches: Vec::new(),
            arms: Vec::new(),
        }
    }

    /// Records the row of a statement entered as an immediate candidate. It is
    /// installed only if its block is admitted once the whole program verifies.
    pub(super) fn record_row(&mut self, instruction: usize, row: ImmediateRow, branches: &[ImmediateBranch], arms: Vec<ImmediateArm>) {
        let row = match row {
            ImmediateRow::If { else_body, .. } => {
                let start = u32::try_from(self.branches.len()).expect("branch rows fit a u32 index");
                self.branches.extend_from_slice(branches);
                ImmediateRow::If { branches: start, count: branches.len() as u32, else_body }
            }
            ImmediateRow::Select { tag, value, fallback, span, .. } => {
                let start = u32::try_from(self.arms.len()).expect("arm rows fit a u32 index");
                let count = arms.len() as u32;
                self.arms.extend(arms);
                ImmediateRow::Select { tag, value, arms: start, count, fallback, span }
            }
            row => row,
        };
        self.rows.push((instruction as u32, row));
    }

    pub(super) fn copy_rows_into(
        &self, rows: &mut Vec<(u32, ImmediateRow)>, branches: &mut Vec<ImmediateBranch>, arms: &mut Vec<ImmediateArm>,
    ) -> bool {
        if !self.complete() {
            return false;
        }
        let (Ok(branch_base), Ok(arm_base)) = (u32::try_from(branches.len()), u32::try_from(arms.len())) else { return false };
        if u32::try_from(branches.len() + self.branches.len()).is_err() || u32::try_from(arms.len() + self.arms.len()).is_err() {
            return false;
        }
        branches.extend_from_slice(&self.branches);
        arms.extend_from_slice(&self.arms);
        rows.extend(self.rows.iter().map(|&(instruction, row)| match row {
            ImmediateRow::If { branches, count, else_body } => (instruction, ImmediateRow::If { branches: branch_base + branches, count, else_body }),
            ImmediateRow::Select { tag, value, arms, count, fallback, span } => {
                (instruction, ImmediateRow::Select { tag, value, arms: arm_base + arms, count, fallback, span })
            }
            row => (instruction, row),
        }));
        true
    }

    pub(super) fn enter(&mut self, instruction: usize, kind: InstructionKind, class: InPlaceClass, immediate: bool) {
        debug_assert!(self.range.contains(&instruction));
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
            (self.marks[local] && finished.immediate, height)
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
