use super::schema::{InPlaceClass, InstructionKind};
use super::{ExecutableOwner, IR_NONE};
use crate::runtime::eval::{AssignOp, LoweredStrPredicate};
use crate::symbol::Name;
use crate::source::Span;
use crate::syntax::node::BinaryOp;
use std::ops::Range;
use std::sync::Arc;

pub(super) const HEIGHT_LIMIT: u16 = 128;
const UNMARKED: u16 = 0;
const TOO_DEEP: u16 = HEIGHT_LIMIT + 1;

pub(super) fn instruction_from_offset(start: usize, offset: u32) -> Option<usize> {
    (offset != IR_NONE).then(|| start + offset as usize)
}

/// The `node` of an operand the verifier did not decode.
pub(in crate::runtime::eval) const NO_NODE: u32 = IR_NONE;

/// The `else_body` of an `if` row without an else arm.
pub(in crate::runtime::eval) const NO_ELSE: u32 = IR_NONE;

/// How the driver evaluates an immediate operand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum OperandMode {
    /// The in-place evaluation of the instruction.
    InPlace,
    /// The eager-atom evaluation the frame route gives the instruction.
    Atom,
    /// A lazy `and` or `or`, whose lazy row the operand's `instruction`
    /// field indexes.
    Lazy,
}

/// An operand of an immediate statement: an in-place expression with no
/// stream-factory or scheme-callable wrapper, or a lazy `and` or `or` of such
/// operands. `node` is the root of the operand's decoded nodes when the
/// verifier decoded it, otherwise `NO_NODE`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateOperand {
    pub(in crate::runtime::eval) instruction: u32,
    pub(in crate::runtime::eval) mode: OperandMode,
    pub(in crate::runtime::eval) node: u32,
}

/// A node of an in-place operand the verifier decoded from the instructions
/// it checked, so the driver evaluates the operand without decoding them.
/// Children are node indexes. Integer nodes (those named `Int...`) have
/// integer children, boolean nodes (`Bool`, `BoolSlot`, `BoolNot`,
/// `IntCompare` and the string predicates) the children their instructions
/// have, and a `Binary` any node. `Int`, `Bool` and `Str` also stand for literal atoms. Each node is decoded from one instruction of one statement's
/// operand, at most `HEIGHT_LIMIT` deep.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum ImmediateNode {
    Int(i64),
    /// A slot read whose value must be `Int`; otherwise it reports at
    /// `span`, the operator's for a right operand, or at the operand's span.
    IntSlot { slot: u32, span: Option<Span> },
    IntBinary { op: BinaryOp, left: u32, right: u32, span: Span },
    IntField { slot: u32, field: Name, span: Span },
    IntListIndex { slot: u32, index: u32, span: Span },
    /// `default` is `NO_NODE` without a default.
    IntByteAt { slot: u32, index: u32, default: u32, span: Span },
    IntByteLen { slot: u32, span: Span },
    IntCountLines { slot: u32, span: Span },
    Bool(bool),
    BoolSlot(u32),
    BoolNot(u32),
    IntCompare { op: BinaryOp, left: u32, right: u32 },
    StrPredicate { slot: u32, predicate: LoweredStrPredicate, needle: Arc<[u8]>, span: Span },
    StrContains { slot: u32, needle: Arc<str>, span: Span },
    TrimEmpty { slot: u32, span: Span },
    TrimStrPredicate { slot: u32, predicate: LoweredStrPredicate, needle: Arc<[u8]>, span: Span },
    Str(Arc<str>),
    /// A parameter atom reading a slot that holds plain data.
    Param(u32),
    /// A binary expression whose operands evaluate at its span.
    Binary { op: BinaryOp, left: u32, right: u32, span: Span },
}

impl ImmediateNode {
    fn rebased(&self, base: u32) -> Self {
        match self {
            Self::IntBinary { op, left, right, span } => Self::IntBinary { op: *op, left: base + left, right: base + right, span: *span },
            Self::IntListIndex { slot, index, span } => Self::IntListIndex { slot: *slot, index: base + index, span: *span },
            Self::IntByteAt { slot, index, default, span } => Self::IntByteAt {
                slot: *slot, index: base + index, default: if *default == NO_NODE { NO_NODE } else { base + default }, span: *span,
            },
            Self::BoolNot(value) => Self::BoolNot(base + value),
            Self::IntCompare { op, left, right } => Self::IntCompare { op: *op, left: base + left, right: base + right },
            Self::Binary { op, left, right, span } => Self::Binary { op: *op, left: base + left, right: base + right, span: *span },
            node => node.clone(),
        }
    }
}

/// A lazy `and` (`and == true`) or `or` whose right operand runs only when
/// the left one does not decide it. `span` is the operator's, where the frame
/// route evaluates both operands and converts them to `Bool`; `sites` are the
/// operands' instructions, whose spans coverage reports.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateLazy {
    pub(in crate::runtime::eval) and: bool,
    pub(in crate::runtime::eval) left: ImmediateOperand,
    pub(in crate::runtime::eval) right: ImmediateOperand,
    pub(in crate::runtime::eval) sites: (u32, u32),
    pub(in crate::runtime::eval) span: Span,
}

impl ImmediateOperand {
    fn rebased(self, (lazy_base, node_base): (u32, u32)) -> Self {
        let instruction = if self.mode == OperandMode::Lazy { lazy_base + self.instruction } else { self.instruction };
        let node = if self.node == NO_NODE { NO_NODE } else { node_base + self.node };
        Self { instruction, node, ..self }
    }
}

/// One `if` arm. While the verifier walks, `body` is the arm's block; in the
/// installed table it is the first row of that block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateBranch {
    pub(in crate::runtime::eval) condition: ImmediateOperand,
    pub(in crate::runtime::eval) body: u32,
}

/// One string or tag `match` arm; `key` is the byte range of its verified
/// key in the store's string pool and `body` is a block or first row like a
/// branch body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateArm {
    pub(in crate::runtime::eval) key: (u32, u32),
    pub(in crate::runtime::eval) body: u32,
}

/// A `for` over `range(start, end)` whose bounds are immediate operands, so
/// the driver counts the range itself instead of pulling a stream. `iter` is
/// the range expression the `for` iterates, which a statement sharing the
/// body must match. `span` is the range expression's, where its bound errors
/// report.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) struct ImmediateRange {
    pub(in crate::runtime::eval) iter: u32,
    pub(in crate::runtime::eval) start: ImmediateOperand,
    pub(in crate::runtime::eval) end: ImmediateOperand,
    pub(in crate::runtime::eval) span: Span,
}

/// How a `Call` row stores the value of its operand, as the frame route's
/// statement of the same kind does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime::eval) enum CallStore {
    Let,
    Assign,
    AssignInt,
    /// Returns the value from the function; `slot` and `op` are unused.
    Return,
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
    /// `return value`, which leaves the block and the function.
    Return { value: ImmediateOperand },
    Break,
    Continue,
    /// A statement the driver hands to the frame route, with the rest of its
    /// block, which the driver resumes at the next row once the statement
    /// completes.
    Frames,
    /// A `let`, assignment or `return` of a call or a tree of operands: the driver tries the frame route's
    /// in-place evaluation of the statement and hands it to frames like a
    /// `Frames` row when that evaluation is pending. `span` is absent for a
    /// `let` or `return`, which evaluates at the call.
    Call { store: CallStore, slot: u32, op: AssignOp, value: u32, span: Option<Span> },
}

#[derive(Default)]
pub(super) struct InstructionProofScratch {
    marks: Vec<bool>,
    parents: Vec<u32>,
    statements: Vec<u32>,
}

/// Reuse capacity, not previous owners' facts. Free an undersized buffer before
/// allocating its replacement, so growing scratch cannot keep two sets alive.
pub(super) fn reset_owner_scratch<T: Clone>(mut buffer: Vec<T>, len: usize, value: T) -> Vec<T> {
    if buffer.capacity() < len {
        drop(buffer);
        return vec![value; len];
    }
    buffer.clear();
    buffer.resize(len, value);
    buffer
}

pub(super) struct InstructionProof {
    range: Range<usize>,
    function: bool,
    marks: Vec<bool>,
    parents: Vec<u32>,
    statements: Vec<u32>,
    open: Vec<OpenInstruction>,
    rows: Vec<ImmediateRow>,
    /// The local statement each row runs, `IR_NONE` once the statement is
    /// found not to be immediate.
    row_statements: Vec<u32>,
    branches: Vec<ImmediateBranch>,
    arms: Vec<ImmediateArm>,
    lazies: Vec<ImmediateLazy>,
    nodes: Vec<ImmediateNode>,
    operand_visits: usize,
    /// The range expression of the `for` statement just entered, with the
    /// loop's body block and bounds, until that expression finishes.
    expected_range: Option<(u32, u32, ImmediateRange)>,
    /// Each body block whose `for` counts a range with immediate bounds.
    ranges: Vec<(u32, ImmediateRange)>,
    /// The `Call` row each row with one runs as when its statement proves
    /// not immediate, ordered by row.
    fallbacks: Vec<(u32, ImmediateRow)>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum OpenRole {
    Expression,
    Statement,
    /// The range expression a `for` statement expects.
    Range,
    /// A lazy `and` or `or`, immediate when its operands are although it is
    /// not in place.
    Lazy,
    /// A block whose only statement gives its value, in place when that value
    /// is.
    ValueBlock,
}

struct OpenInstruction {
    local: u32,
    height: u16,
    depth: u16,
    immediate: bool,
    role: OpenRole,
    /// Inside a body the driver may run.
    driven: bool,
    row: u32,
}

impl InstructionProof {
    #[cfg(test)]
    pub(super) fn new(range: Range<usize>) -> Self {
        Self::with_scratch(range, InstructionProofScratch::default())
    }

    fn with_scratch(range: Range<usize>, scratch: InstructionProofScratch) -> Self {
        let len = range.len();
        Self {
            range,
            function: false,
            marks: reset_owner_scratch(scratch.marks, len, false),
            parents: reset_owner_scratch(scratch.parents, len, IR_NONE),
            statements: reset_owner_scratch(scratch.statements, len, IR_NONE),
            open: Vec::new(),
            rows: Vec::new(),
            row_statements: Vec::new(),
            branches: Vec::new(),
            arms: Vec::new(),
            lazies: Vec::new(),
            nodes: Vec::new(),
            operand_visits: 0,
            expected_range: None,
            ranges: Vec::new(),
            fallbacks: Vec::new(),
        }
    }

    pub(super) fn for_owner(owner: u32, range: Range<usize>) -> Self {
        Self::for_owner_with_scratch(owner, range, InstructionProofScratch::default())
    }

    pub(super) fn for_owner_with_scratch(owner: u32, range: Range<usize>, scratch: InstructionProofScratch) -> Self {
        Self {
            function: matches!(ExecutableOwner::from_raw(owner), Ok(ExecutableOwner::Function(_))),
            ..Self::with_scratch(range, scratch)
        }
    }

    pub(super) fn into_scratch(self) -> InstructionProofScratch {
        InstructionProofScratch { marks: self.marks, parents: self.parents, statements: self.statements }
    }

    /// Whether the instruction about to be entered lies in a function body or
    /// a loop body. Only those bodies and the branches inside them run on the
    /// driver, so only their statements get rows.
    pub(super) fn entering_driven_body(&self) -> bool {
        self.open.last().map_or(self.function, |parent| parent.driven)
    }

    /// Whether the statement about to be entered gives the value of a block
    /// entered as one, so that it is an operand and gets no row.
    pub(super) fn entering_block_value(&self) -> bool {
        self.open.last().is_some_and(|parent| parent.role == OpenRole::ValueBlock)
    }

    /// Records the row of the statement just entered, one of a driven body.
    /// It becomes a `Frames` row unless the statement proves immediate, and is
    /// installed with its block once the whole program verifies.
    pub(super) fn record_row(&mut self, row: ImmediateRow, branches: &[ImmediateBranch], arms: &[ImmediateArm]) {
        let row = match row {
            ImmediateRow::If { else_body, .. } => {
                let start = u32::try_from(self.branches.len()).expect("branch rows fit a u32 index");
                self.branches.extend_from_slice(branches);
                ImmediateRow::If { branches: start, count: branches.len() as u32, else_body }
            }
            ImmediateRow::Select { tag, value, fallback, span, .. } => {
                let start = u32::try_from(self.arms.len()).expect("arm rows fit a u32 index");
                self.arms.extend_from_slice(arms);
                ImmediateRow::Select { tag, value, arms: start, count: arms.len() as u32, fallback, span }
            }
            row => row,
        };
        let open = self.open.last_mut().expect("a row belongs to an entered statement");
        debug_assert!(open.role == OpenRole::Statement && open.row == IR_NONE);
        open.row = u32::try_from(self.rows.len()).expect("statement rows fit a u32 index");
        self.rows.push(row);
        self.row_statements.push(IR_NONE);
    }

    pub(super) fn record_call_fallback(&mut self, row: ImmediateRow) {
        debug_assert!(matches!(row, ImmediateRow::Call { .. }));
        let open = self.open.last().expect("a row belongs to an entered statement");
        debug_assert!(open.role == OpenRole::Statement && open.row != IR_NONE);
        self.fallbacks.push((open.row, row));
    }

    /// Records a lazy operand of the statement about to be entered and
    /// returns its index among this owner's lazy rows.
    pub(super) fn record_lazy(&mut self, lazy: ImmediateLazy) -> u32 {
        let index = u32::try_from(self.lazies.len()).expect("lazy rows fit a u32 index");
        self.lazies.push(lazy);
        index
    }

    /// Counts one instruction visited by an operand decode, which runs before
    /// the walk has proved that no two instructions share a child, and returns
    /// whether the decode may go on. A statement decodes each instruction
    /// beneath it at most twice, for the sum and the right operand of an
    /// `AssignSum` row, so only a refused image exceeds the bound.
    pub(super) fn visit_operand(&mut self) -> bool {
        self.operand_visits = self.operand_visits.saturating_add(1);
        self.operand_visits <= 2 * self.range.len()
    }

    /// Records a decoded operand node and returns its index among this
    /// owner's nodes.
    pub(super) fn record_node(&mut self, node: ImmediateNode) -> Option<u32> {
        let index = u32::try_from(self.nodes.len()).ok().filter(|&index| index != NO_NODE)?;
        self.nodes.push(node);
        Some(index)
    }

    pub(super) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Drops the nodes of an operand that did not decode completely.
    pub(super) fn truncate_nodes(&mut self, len: usize) {
        self.nodes.truncate(len);
    }

    /// Records that the `for` statement just entered iterates the range
    /// expression `iter`. Its body counts the range only if the expression
    /// finishes with both bounds immediate.
    pub(super) fn expect_range(&mut self, iter: usize, body: u32, range: ImmediateRange) {
        debug_assert!(self.open.last().is_some_and(|open| open.role == OpenRole::Statement));
        if let Some(local) = iter.checked_sub(self.range.start).filter(|_| self.range.contains(&iter)) {
            self.expected_range = Some((local as u32, body, range));
        }
    }

    /// Appends this owner's rows to the program's and records, for each
    /// admitted statement, its row in the program's numbering.
    pub(super) fn copy_rows_into(
        &self, immediate: &mut [u32], rows: &mut Vec<ImmediateRow>, branches: &mut Vec<ImmediateBranch>, arms: &mut Vec<ImmediateArm>,
        lazies: &mut Vec<ImmediateLazy>, nodes: &mut Vec<ImmediateNode>, ranges: &mut Vec<(u32, ImmediateRange)>,
    ) -> bool {
        let Some(target) = immediate.get_mut(self.range.clone()) else { return false };
        if !self.complete() {
            return false;
        }
        let (Ok(row_base), Ok(branch_base), Ok(arm_base), Ok(lazy_base), Ok(node_base)) =
            (u32::try_from(rows.len()), u32::try_from(branches.len()), u32::try_from(arms.len()), u32::try_from(lazies.len()), u32::try_from(nodes.len()))
        else {
            return false;
        };
        if [rows.len() + self.rows.len(), branches.len() + self.branches.len(), arms.len() + self.arms.len(), lazies.len() + self.lazies.len()]
            .into_iter()
            .any(|len| u32::try_from(len).is_err())
            || nodes.len() + self.nodes.len() >= NO_NODE as usize
        {
            return false;
        }
        let base = (lazy_base, node_base);
        for (row, &statement) in (row_base..).zip(&self.row_statements) {
            if let Some(target) = target.get_mut(statement as usize) {
                *target = row;
            }
        }
        branches.extend(self.branches.iter().map(|branch| ImmediateBranch { condition: branch.condition.rebased(base), ..*branch }));
        arms.extend_from_slice(&self.arms);
        nodes.extend(self.nodes.iter().map(|node| node.rebased(node_base)));
        lazies.extend(self.lazies.iter().map(|lazy| ImmediateLazy { left: lazy.left.rebased(base), right: lazy.right.rebased(base), ..*lazy }));
        ranges.extend(self.ranges.iter().map(|&(body, range)| {
            (body, ImmediateRange { start: range.start.rebased(base), end: range.end.rebased(base), ..range })
        }));
        rows.extend(self.rows.iter().map(|&row| match row {
            ImmediateRow::Let { slot, value } => ImmediateRow::Let { slot, value: value.rebased(base) },
            ImmediateRow::Assign { slot, op, value, singleton, span } => {
                ImmediateRow::Assign { slot, op, value: value.rebased(base), singleton, span }
            }
            ImmediateRow::AssignSum { slot, value, right, sum_span, span } => {
                ImmediateRow::AssignSum { slot, value: value.rebased(base), right: right.rebased(base), sum_span, span }
            }
            ImmediateRow::If { branches, count, else_body } => ImmediateRow::If { branches: branch_base + branches, count, else_body },
            ImmediateRow::Select { tag, value, arms, count, fallback, span } => {
                ImmediateRow::Select { tag, value: value.rebased(base), arms: arm_base + arms, count, fallback, span }
            }
            ImmediateRow::Return { value } => ImmediateRow::Return { value: value.rebased(base) },
            row @ (ImmediateRow::End | ImmediateRow::Break | ImmediateRow::Continue | ImmediateRow::Frames | ImmediateRow::Call { .. }) => row,
        }));
        true
    }

    /// `looping` marks a loop statement, whose body the driver may run.
    /// `lazy` marks a lazy `and` or `or`.
    pub(super) fn enter(&mut self, instruction: usize, kind: InstructionKind, class: InPlaceClass, immediate: bool, looping: bool, lazy: bool) {
        let role = if kind == InstructionKind::Stmt && !self.entering_block_value() {
            OpenRole::Statement
        } else if lazy {
            OpenRole::Lazy
        } else {
            OpenRole::Expression
        };
        self.enter_as(instruction, kind, class, immediate, looping, role);
    }

    /// Enters a block whose only statement gives its value.
    pub(super) fn enter_value_block(&mut self, instruction: usize, immediate: bool) {
        self.enter_as(instruction, InstructionKind::Expr, InPlaceClass::Operands, immediate, false, OpenRole::ValueBlock);
    }

    fn enter_as(&mut self, instruction: usize, kind: InstructionKind, class: InPlaceClass, immediate: bool, looping: bool, role: OpenRole) {
        debug_assert!(self.range.contains(&instruction));
        let local = u32::try_from(instruction - self.range.start).expect("instruction owner range fits a u32 index");
        let mut driven = looping || self.function;
        if let Some(parent) = self.open.last() {
            self.parents[local as usize] = parent.local;
            driven |= parent.driven;
        }
        let statement = kind == InstructionKind::Stmt;
        let expected = role != OpenRole::Statement && self.expected_range.is_some_and(|(iter, ..)| iter == local);
        let role = if expected { OpenRole::Range } else { role };
        self.statements[local as usize] = if statement {
            local
        } else {
            self.open.last().map_or(IR_NONE, |parent| self.statements[parent.local as usize])
        };
        let height = match class {
            InPlaceClass::Operands => 1,
            InPlaceClass::Scheduled => UNMARKED,
        };
        self.open.push(OpenInstruction { local, height, depth: 1, immediate, role, driven, row: IR_NONE });
    }

    pub(super) fn finish(&mut self, instruction: usize) {
        let local = instruction - self.range.start;
        let finished = self.open.pop().expect("instruction proof was entered");
        debug_assert_eq!(finished.local as usize, local, "generated verification is properly nested");
        let height = finished.height;
        self.marks[local] = (1..=HEIGHT_LIMIT).contains(&height);
        let (mut immediate, mut depth) = if matches!(finished.role, OpenRole::Statement | OpenRole::Lazy) {
            (finished.immediate && finished.depth <= HEIGHT_LIMIT, finished.depth)
        } else {
            (self.marks[local] && finished.immediate, height)
        };
        if let Some(statement) = self.row_statements.get_mut(finished.row as usize) {
            *statement = finished.local;
            if !immediate && !matches!(self.rows[finished.row as usize], ImmediateRow::Call { .. }) {
                let fallback = self.fallbacks.binary_search_by_key(&finished.row, |&(row, _)| row).ok().map(|found| self.fallbacks[found].1);
                self.rows[finished.row as usize] = fallback.unwrap_or(ImmediateRow::Frames);
            }
            if matches!(self.rows[finished.row as usize], ImmediateRow::Frames | ImmediateRow::Call { .. }) {
                depth = 1;
            }
            immediate = true;
        }
        if finished.role == OpenRole::Range && let Some((_, body, range)) = self.expected_range.take() && finished.immediate {
            self.ranges.push((body, range));
        }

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

#[cfg(test)]
mod owner_scratch_tests {
    use super::*;

    #[test]
    fn instruction_proof_reuses_only_reinitialized_owner_buffers() {
        let mut scratch = InstructionProofScratch::default();
        let mut states = Vec::new();
        for (start, len) in [(10, 128), (200, 1), (500, 0), (700, 64), (1000, 256)] {
            let grown = states.capacity() < len;
            let states_ptr = states.as_ptr();
            let proof_ptr = scratch.parents.as_ptr();
            states = reset_owner_scratch(states, len, 0u8);
            let mut proof = InstructionProof::with_scratch(start..start + len, scratch);
            assert_eq!(proof.range, start..start + len);
            assert!(!proof.function);
            assert_eq!(states.as_slice(), vec![0; len]);
            assert_eq!(proof.marks, vec![false; len]);
            assert_eq!(proof.parents, vec![IR_NONE; len]);
            assert_eq!(proof.statements, vec![IR_NONE; len]);
            assert!(proof.open.is_empty() && proof.rows.is_empty() && proof.row_statements.is_empty()
                && proof.branches.is_empty() && proof.arms.is_empty() && proof.lazies.is_empty()
                && proof.nodes.is_empty() && proof.ranges.is_empty() && proof.fallbacks.is_empty());
            assert_eq!(proof.operand_visits, 0);
            assert!(proof.expected_range.is_none());
            if !grown {
                assert_eq!(states.as_ptr(), states_ptr);
                assert_eq!(proof.parents.as_ptr(), proof_ptr);
            }
            // Dirty scratch only. No fabricated program or instruction enters verification.
            states.fill(2);
            proof.marks.fill(true);
            proof.parents.fill(1);
            proof.statements.fill(2);
            scratch = proof.into_scratch();
        }
    }
}
