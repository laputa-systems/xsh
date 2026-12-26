use super::decode::{RecordEntryView, ValueCheckView};
use super::schema::{ExprView, StmtView};
use super::static_calls::StaticArgument;
use super::{ExecutableOwner, FullCallableContract, FullExecution, FullTag, PreparedInvocationBindings};
use crate::runtime::eval::{IndexOperand, ScriptArgumentWord, ScriptArguments};
use crate::modules::RuntimeOp;
use crate::syntax::node::BinaryOp;
use std::sync::atomic::{AtomicU8, Ordering};

const MAX_INLINE_DEPTH: u8 = 6;
const SCALAR_CONTEXT: u8 = 16;
const SCRIPT_ARGUMENT_WORD_SHIFT: u8 = 5;
/// The tree holds one call, to a function whose body needs no scheduler.
const NESTED_LEAF: u8 = 128;
// The markers below have a depth no proof reaches, so none reads as a tree.
const FRAME_CALL: u8 = u8::MAX - 2;
const LEAF_CALL: u8 = u8::MAX - 3;
const UNAVAILABLE: u8 = u8::MAX - 1;

#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct InlineExpr(u8);

impl InlineExpr {
    #[inline]
    pub(in crate::runtime::eval) fn fits(self, depth: u8, args: &ScriptArguments) -> bool {
        self.0 & NESTED_LEAF == 0 && self.tree_fits(depth, args)
    }

    /// Whether the site is a tree around one leaf call. Its caller has to know
    /// that the call can run before the first operand does.
    #[inline]
    pub(in crate::runtime::eval) fn fits_around_leaf(self, depth: u8, args: &ScriptArguments) -> bool {
        self.0 & NESTED_LEAF != 0 && self.tree_fits(depth, args)
    }

    #[inline]
    fn tree_fits(self, depth: u8, args: &ScriptArguments) -> bool {
        if self.0 & (SCALAR_CONTEXT - 1) > depth {
            return false;
        }
        let words = (self.0 & !NESTED_LEAF) >> SCRIPT_ARGUMENT_WORD_SHIFT;
        (words & ScriptArgumentWord::Text as u8 == 0 || args.matches_word(ScriptArgumentWord::Text))
            && (words & ScriptArgumentWord::Bytes as u8 == 0 || args.matches_word(ScriptArgumentWord::Bytes))
    }

    #[inline]
    pub(in crate::runtime::eval) fn runs_on_frames(self) -> bool {
        matches!(self.0, FRAME_CALL | LEAF_CALL)
    }

    /// Whether the site is a call that runs on frames, or `?` on one, whose
    /// callee's body needs no scheduler.
    #[inline]
    pub(in crate::runtime::eval) fn calls_leaf(self) -> bool {
        self.0 == LEAF_CALL
    }

    #[inline]
    pub(in crate::runtime::eval) fn needs_scalar_context(self) -> bool {
        self.0 & SCALAR_CONTEXT != 0
    }

    fn include(&mut self, child: Self) -> Option<()> {
        if self.0 & child.0 & NESTED_LEAF != 0 { return None; }
        let depth = (self.0 & (SCALAR_CONTEXT - 1)).max(child.0 & (SCALAR_CONTEXT - 1));
        self.0 = depth | ((self.0 | child.0) & !(SCALAR_CONTEXT - 1));
        Some(())
    }
}

/// Module calls that only turn numbers, text and bytes into each other or name
/// a failure. They call nothing back and read no binding, so they can run where
/// a value is due.
fn converts_values(op: RuntimeOp) -> bool {
    matches!(op, RuntimeOp::ErrorFailure | RuntimeOp::BytesConcat | RuntimeOp::BytesFromInts | RuntimeOp::BytesFromText
        | RuntimeOp::BytesPackBe | RuntimeOp::BytesPackFloat | RuntimeOp::BytesPackLe | RuntimeOp::BytesPackSigned
        | RuntimeOp::BytesReadBe | RuntimeOp::BytesReadLe | RuntimeOp::BytesReadSigned
        | RuntimeOp::BytesUnpackBe | RuntimeOp::BytesUnpackFloat | RuntimeOp::BytesUnpackLe | RuntimeOp::BytesUnpackSigned
        | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes | RuntimeOp::BytesWithLe)
}

impl FullExecution<'_> {
    #[inline]
    pub(in crate::runtime::eval) fn inline_expr(&self, instruction: u32) -> InlineExpr {
        let marks = self.store().in_place.get().expect("verified full IR has an in-place mark table");
        let site = &marks.inline_exprs[instruction as usize];
        let cached = site.load(Ordering::Relaxed);
        if cached == 0 {
            self.learn_inline_expr(instruction, site)
        } else {
            InlineExpr(cached - 1)
        }
    }

    #[cold]
    fn learn_inline_expr(&self, instruction: u32, site: &AtomicU8) -> InlineExpr {
        let proof = self.prove_inline_expr(instruction, MAX_INLINE_DEPTH, true).unwrap_or_else(|| {
            InlineExpr(match self.call_runs_on_frames(instruction) {
                true if self.calls_leaf(instruction) => LEAF_CALL,
                true => FRAME_CALL,
                false => UNAVAILABLE,
            })
        });
        site.store(proof.0 + 1, Ordering::Relaxed);
        proof
    }

    /// Whether `instruction` runs inline in any scalar context without a call
    /// that needs a frame and without asking about the script's arguments. A
    /// leaf body asks this of its own rows, so the answer never depends on
    /// which other bodies are leaves.
    pub(super) fn stands_alone(&self, instruction: u32) -> bool {
        self.prove_inline_expr(instruction, MAX_INLINE_DEPTH, false)
            .is_some_and(|proof| proof.0 >> SCRIPT_ARGUMENT_WORD_SHIFT == 0)
    }

    /// `leaves` admits one call to a leaf inside the tree.
    fn prove_inline_expr(&self, instruction: u32, remaining: u8, leaves: bool) -> Option<InlineExpr> {
        let (tag, payload) = self.instruction_id(instruction).ok()?;
        let program = self.program();
        if program.has_scheme_callable_values() && program.scheme_callable_expression(instruction).ok()?.is_some() {
            return None;
        }
        if super::stream_factory_tag(Some(tag)) {
            let owner = ExecutableOwner::from_raw(self.owner).ok()?;
            if let ExecutableOwner::Function(function) = owner
                && matches!(self.store().functions[function.index()].contract, FullCallableContract::Scheme(_))
            {
                return None;
            }
            let mut ty = program.expression_return_type(self.owner, instruction, &PreparedInvocationBindings::default()).ok()?;
            loop {
                match ty {
                    Some(crate::sema::types::Type::Stream(_)) => return None,
                    Some(crate::sema::types::Type::Result(ok, _) | crate::sema::types::Type::Optional(ok)) => ty = Some(*ok),
                    _ => break,
                }
            }
        }
        if self.is_in_place(instruction) || (tag.is_eager_atom() && tag != FullTag::ExprParam) {
            return Some(InlineExpr(0));
        }
        let remaining = remaining.checked_sub(1)?;
        let mut proof = InlineExpr(0);
        let mut child = |id| {
            match self.prove_inline_expr(id, remaining, leaves) {
                Some(operand) => proof.include(operand),
                None if leaves && self.is_nested_leaf(id) => proof.include(InlineExpr(NESTED_LEAF)),
                None => None,
            }
        };
        let needs_scalar_context = match ExprView::decode(self, tag, payload).ok()? {
            ExprView::Record(entries) => {
                for entry in entries {
                    let RecordEntryView::Field(_, value) = entry.ok()? else { return None };
                    child(value.raw())?;
                }
                true
            }
            ExprView::EmptyMap => true,
            ExprView::Tag { fields, .. } => {
                for field in fields {
                    child(field.ok()?.raw())?;
                }
                true
            }
            ExprView::IfExpr { branches, else_value, .. } => {
                for branch in branches {
                    let (condition, value) = branch.ok()?;
                    child(condition.raw())?;
                    child(value.raw())?;
                }
                child(else_value.raw())?;
                true
            }
            ExprView::ValueBlock { mut body, .. } => {
                if body.len() != 1 { return None; }
                let statement = body.next()?.ok()?.raw();
                if self.transfers_resource(statement) { return None; }
                let (tag, payload) = self.instruction_id(statement).ok()?;
                let StmtView::Value { value } = StmtView::decode(self, tag, payload).ok()? else { return None };
                child(value.raw())?;
                true
            }
            ExprView::Method { receiver, name, args, .. } if name != "collect" => {
                child(receiver.raw())?;
                for arg in args {
                    child(arg.ok()?.raw())?;
                }
                false
            }
            ExprView::ModuleCall { op, args, .. } if converts_values(op) => {
                for arg in args {
                    if let Some(arg) = arg.ok()? { child(arg.raw())?; }
                }
                false
            }
            ExprView::Ok(value) | ExprView::Err { value, cause: None } => {
                child(value.raw())?;
                false
            }
            // `?` on a call that needs a frame is a call site of its own.
            ExprView::Try { value, .. } if !self.call_runs_on_frames(instruction) => {
                child(value.raw())?;
                false
            }
            ExprView::Field { base, .. }
                if self.store().wrapper_site(self.owner, instruction).ok()?.is_none() && !program.has_invocation(instruction) =>
            {
                child(base.raw())?;
                false
            }
            // The check runs on the finished value and reads no binding.
            ExprView::CheckedValue { value, check: ValueCheckView::RecordConstructor(_) | ValueCheckView::Ground(_), .. } => {
                child(value.raw())?;
                false
            }
            ExprView::StrByteLen { receiver, .. } => {
                child(receiver.raw())?;
                false
            }
            ExprView::Binary { op, left, right, .. } if !matches!(op, BinaryOp::And | BinaryOp::Or) => {
                child(left.raw())?;
                child(right.raw())?;
                false
            }
            ExprView::Index { base, index: IndexOperand::Ordinary(key), .. } => {
                if self.store().sealed_operation_ordinal(self.owner, instruction).ok()?.is_some() {
                    return None;
                }
                child(base.raw())?;
                child(key.raw())?;
                false
            }
            ExprView::ResultFallback { left, right } if self.store().wrapper_site(self.owner, instruction).ok()?.is_none() => {
                child(left.raw())?;
                child(right.raw())?;
                false
            }
            ExprView::MatchExpr { .. }
                if self.store().wrapper_site(self.owner, instruction).ok()?.is_none() && !program.has_invocation(instruction) =>
            {
                let (value, fallback, _) = self.optional_fallback_parts(tag, payload)?;
                child(value)?;
                child(fallback)?;
                false
            }
            _ if tag == FullTag::ExprDirectPureCall => {
                let words = self.scalar_call(instruction)?.inline_script_argument_words()?;
                proof.0 |= words << SCRIPT_ARGUMENT_WORD_SHIFT;
                true
            }
            _ => return None,
        };
        if needs_scalar_context {
            proof.0 |= SCALAR_CONTEXT;
        }
        Some(InlineExpr(proof.0 + 1))
    }

    /// Whether `instruction` is a leaf call, or `?` on one, that a tree in this
    /// function can run where its value is due.
    fn is_nested_leaf(&self, instruction: u32) -> bool {
        let program = self.program();
        if !matches!(ExecutableOwner::from_raw(self.owner), Ok(ExecutableOwner::Function(_)))
            || program.has_scheme_callable_values()
            || !self.call_runs_on_frames(instruction)
            || !self.calls_leaf(instruction)
        {
            return false;
        }
        let call = match self.instruction_id(instruction).and_then(|(tag, payload)| ExprView::decode(self, tag, payload)) {
            Ok(ExprView::Try { value, .. }) => value.raw(),
            Ok(_) => instruction,
            Err(_) => return false,
        };
        self.static_call(call).is_ok_and(|site| site.arguments.iter().all(|argument| match argument {
            StaticArgument::Expression { instruction, .. } => self.prove_inline_expr(*instruction, 1, true).is_some(),
            _ => true,
        }))
    }
}
