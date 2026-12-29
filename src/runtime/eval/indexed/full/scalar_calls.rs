//! Scalar execution plans derived from verified same-program calls.
//!
//! Straight-line and simple branching pure functions whose checked parameter,
//! field, and return contracts stay in Int, Bool, Str, Int-field Record, or
//! forwarding pure callables compile into compact stack bytecode without frame
//! allocation. Checked integer operations retain their spans, and observations
//! (trace, coverage, profile, forced frames) fall back whenever needed.

use super::decode::{CallArgView, FunctionNameView, RecordEntryView, ValueCheckView};
use super::schema::{BoolView, ExprView, FullPatternTag, IntView, PatternView, StmtView};
use super::schemes::{FullCallableContract, FullSchemeId};
use super::{
    BinaryOp, ExecutableOwner, FullExecution, FullProgram, FullTag, FxHashMap, IrBlockId,
    LoweredFunctionKey, PreparedInvocationBindings, PreparedInvocationLayouts, Span, verify_schemes,
};
use crate::runtime::eval::lowered_ops::{BitOp, checked_int_binary, lowered_str_value};
use crate::runtime::eval::{
    FunctionHeader, LoweredParamKind, LoweredReturnKind, LoweredType, LoweredValue, RuntimeError,
};
use crate::sema::types::{CallableKind, Type};
use crate::symbol::Name;
use smallvec::SmallVec;
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

pub(in crate::runtime::eval) const MAX_STEPS: usize = 31;
const MAX_PARAMETERS: usize = 16;
const MAX_LOCALS: usize = 32;
const MAX_INLINE_DEPTH: usize = 4;
// A scalar plan accounts for its own call, up to MAX_INLINE_DEPTH inlined
// calls, and (for a forwarding plan) one call to a plain integer target.
pub(in crate::runtime::eval) const MAX_SCALAR_LOGICAL_FRAMES: usize = MAX_INLINE_DEPTH + 2;
const SMALL_LOCALS: usize = 8;
const CALLER_EXPR_STEPS: usize = 16;
const CALLER_EXPR_LOCALS: usize = CALLER_EXPR_STEPS.div_ceil(2);
const _: () = assert!(MAX_PARAMETERS <= MAX_LOCALS && MAX_LOCALS <= u8::MAX as usize);
const _: () = assert!(CALLER_EXPR_STEPS <= MAX_STEPS);

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime::eval) struct ScalarCallSite {
    pub(in crate::runtime::eval) function: LoweredFunctionKey,
    pub(in crate::runtime::eval) definition_span: Span,
    pub(in crate::runtime::eval) call_span: Span,
}

/// A method a scalar plan runs as its own operation, attributed to the site
/// the frame route dispatches it from.
#[derive(Clone, Copy, Debug)]
pub(in crate::runtime::eval) struct ScalarMethodSite {
    pub(in crate::runtime::eval) receiver: &'static str,
    pub(in crate::runtime::eval) name: &'static str,
    pub(in crate::runtime::eval) span: Span,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime::eval) enum ScalarSite {
    Call(ScalarCallSite),
    Method(ScalarMethodSite),
}

pub(in crate::runtime::eval) trait ScalarCallObserver {
    const OBSERVING: bool;
    fn enter(&mut self, site: ScalarSite);
    fn exit(&mut self);
    fn recording_coverage(&self) -> bool { false }
    fn bool_coverage(&mut self, _span: Span, _value: Option<bool>) {}
    fn if_coverage(&mut self, _span: Span, _branches: u8, _selected: u8) {}
    fn statement_coverage(&mut self, _span: Span) {}
}

pub(in crate::runtime::eval) struct Unobserved;

impl ScalarCallObserver for Unobserved {
    const OBSERVING: bool = false;

    #[inline(always)]
    fn enter(&mut self, _: ScalarSite) {}

    #[inline(always)]
    fn exit(&mut self) {}
}

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime::eval) struct ScalarCallTarget {
    index: u32,
    function: LoweredFunctionKey,
}

impl ScalarCallTarget {
    fn new(index: usize, function: LoweredFunctionKey) -> Option<Self> {
        Some(Self { index: u32::try_from(index).ok()?, function })
    }

    #[inline(always)]
    fn index(self) -> usize {
        self.index as usize
    }
}

#[derive(Debug)]
struct ObservedBody {
    body: ScalarBodyKind,
    sites: Box<[ScalarSite]>,
    forward_call: Option<Span>,
}

impl ObservedBody {
    fn split(body: ScalarBodyKind, sites: SmallVec<[ScalarSite; 4]>, forward_call: Option<Span>) -> (ScalarBodyKind, Option<Box<Self>>) {
        if sites.is_empty() && forward_call.is_none() && !body.has_coverage() {
            return (body, None);
        }
        let primary = body.without_call_markers();
        (primary, Some(Box::new(Self { body, sites: sites.into_vec().into_boxed_slice(), forward_call })))
    }

    fn retained_bytes(&self) -> usize {
        size_of::<Self>() + self.body.retained_bytes() + self.sites.len() * size_of::<ScalarSite>()
    }
}

#[derive(Clone, Copy)]
struct BodyView<'a> {
    kind: &'a ScalarBodyKind,
    sites: &'a [ScalarSite],
    forward_call: Option<Span>,
}

impl<'a> BodyView<'a> {
    #[inline(always)]
    fn select<O: ScalarCallObserver>(primary: &'a ScalarBodyKind, observed: Option<&'a ObservedBody>) -> Self {
        match observed {
            Some(observed) if O::OBSERVING => Self { kind: &observed.body, sites: &observed.sites, forward_call: observed.forward_call },
            _ => Self { kind: primary, sites: &[], forward_call: None },
        }
    }

    /// Runs a body that is one method call, entering its method site when observed.
    #[inline(always)]
    fn observe_method<O: ScalarCallObserver, T>(self, observer: &mut O, method: impl FnOnce() -> T) -> T {
        let [site] = self.sites else { return method() };
        observer.enter(*site);
        let value = method();
        observer.exit();
        value
    }

    #[inline(always)]
    fn forward_int_args<O: ScalarCallObserver>(
        self,
        observer: &mut O,
        target: ScalarCallTarget,
        plan: &ScalarBodyPlan,
        arg_ops: &[Box<[IntBoolOp]>],
        locals: &mut [i64],
    ) -> Result<LoweredValue, RuntimeError> {
        let mut args = [0; MAX_PARAMETERS];
        let args = &mut args[..arg_ops.len()];
        for (arg, ops) in args.iter_mut().zip(arg_ops) {
            *arg = eval_observed_ops(ops, locals, self.sites, observer)?;
        }
        let Some(call_span) = self.forward_call.filter(|_| O::OBSERVING) else {
            return plan.eval_accepted_int_args_observed(args, observer);
        };
        observer.enter(ScalarSite::Call(ScalarCallSite { function: target.function, definition_span: plan.definition_span, call_span }));
        let value = plan.eval_accepted_int_args_observed(args, observer)?;
        if observer.recording_coverage() {
            debug_assert!(plan.allows_forwarded_coverage);
            for &span in plan.statement_spans.iter() {
                observer.statement_coverage(span);
            }
        }
        observer.exit();
        Ok(value)
    }
}

#[derive(Clone, Copy, Debug)]
enum FastIntArg {
    Slot(usize),
    Const(i64),
}

#[derive(Debug)]
pub(in crate::runtime::eval) struct FastCallableSite {
    callee_slot: usize,
    args: Box<[FastIntArg]>,
    cache: AtomicU64,
    call_span: Span,
}

impl FastCallableSite {
    const MAX_ARGS: usize = 8;

    fn prepare(execution: &FullExecution<'_>, instruction: u32) -> Option<Self> {
        if execution.program().has_invocation(instruction) || execution.program().has_application_call(instruction) {
            return None;
        }
        let (tag, payload) = execution.instruction_id(instruction).ok()?;
        let (callee_expr, typed_kind, args, call_span) = match ExprView::decode(execution, tag, payload).ok()? {
            ExprView::DynamicCall { callee, args, span } => (callee.raw(), None, args, span),
            ExprView::TypedCall { callee, kind, args, span, .. } => (callee.raw(), Some(kind), args, span),
            _ => return None,
        };
        if typed_kind.is_some_and(|kind| kind != CallableKind::Pure) || args.len() > Self::MAX_ARGS {
            return None;
        }
        let (ctag, cpayload) = execution.instruction_id(callee_expr).ok()?;
        if ctag != FullTag::ExprParam {
            return None;
        }
        let ExprView::Param(callee_slot) = ExprView::decode(execution, ctag, cpayload).ok()? else {
            return None;
        };
        let mut parsed = Vec::with_capacity(args.len());
        for arg in args {
            let CallArgView::Single(arg_expr) = arg.ok()? else { return None; };
            let (atag, apayload) = execution.instruction_id(arg_expr.raw()).ok()?;
            match atag {
                FullTag::ExprParam => {
                    let ExprView::Param(slot) = ExprView::decode(execution, atag, apayload).ok()? else { return None; };
                    parsed.push(FastIntArg::Slot(slot));
                }
                FullTag::ExprInt => {
                    let ExprView::Int(value) = ExprView::decode(execution, atag, apayload).ok()? else { return None; };
                    parsed.push(FastIntArg::Const(value));
                }
                _ => return None,
            }
        }
        Some(Self {
            callee_slot,
            args: parsed.into_boxed_slice(),
            cache: AtomicU64::new(0),
            call_span,
        })
    }

    pub(in crate::runtime::eval) fn observed_call(&self, slots: &[LoweredValue], plan: &ScalarBodyPlan) -> Option<ScalarCallSite> {
        let Some(LoweredValue::Callable(callable)) = slots.get(self.callee_slot) else {
            return None;
        };
        Some(ScalarCallSite { function: callable_function(callable)?, definition_span: plan.definition_span, call_span: self.call_span })
    }

    #[inline]
    pub(in crate::runtime::eval) fn resolve_target_and_args<'a>(
        &self,
        program: &'a FullProgram,
        slots: &[LoweredValue],
        out_args: &mut [i64; Self::MAX_ARGS],
    ) -> Option<(&'a ScalarBodyPlan, usize)> {
        let Some(LoweredValue::Callable(callable)) = slots.get(self.callee_slot) else {
            return None;
        };
        let target_index = if callable.instance().is_none()
            && callable.module_generation().is_none()
            && callable.kind() == CallableKind::Pure
            && let Some(name) = callable.dispatch_identity().as_name()
        {
            let sym = name.symbol().raw() as u64;
            let cached = self.cache.load(Ordering::Relaxed);
            if cached != 0 && (cached >> 32) == sym {
                ((cached & 0xffff_ffff) - 1) as usize
            } else {
                let idx = resolve_same_program_pure_callable(program, callable)?;
                if let Ok(idx32) = u32::try_from(idx + 1) {
                    self.cache.store((sym << 32) | (idx32 as u64), Ordering::Relaxed);
                }
                idx
            }
        } else {
            resolve_same_program_pure_callable(program, callable)?
        };
        let plan = program.scalar_function_plan(target_index)?;
        let argc = self.args.len();
        for (i, &arg) in self.args.iter().enumerate() {
            out_args[i] = match arg {
                FastIntArg::Const(v) => v,
                FastIntArg::Slot(slot) => match slots.get(slot) {
                    Some(LoweredValue::Int(v)) => *v,
                    _ => return None,
                },
            };
        }
        Some((plan, argc))
    }
}

#[derive(Debug, Default)]
pub(super) struct ScalarCallSites {
    sites: Box<[(u32, OnceLock<Option<Box<ScalarCall>>>)]>,
    callable_sites: Box<[(u32, OnceLock<Option<Box<FastCallableSite>>>)]>,
    functions: Box<[OnceLock<Option<Arc<ScalarBodyPlan>>>]>,
}

impl Clone for ScalarCallSites {
    fn clone(&self) -> Self {
        Self {
            sites: self.sites.iter().map(|&(id, _)| (id, OnceLock::new())).collect(),
            callable_sites: self.callable_sites.iter().map(|&(id, _)| (id, OnceLock::new())).collect(),
            functions: (0..self.functions.len()).map(|_| OnceLock::new()).collect(),
        }
    }
}

impl ScalarCallSites {
    pub(super) fn from_tags(tags: &[FullTag], function_count: usize) -> Self {
        Self {
            sites: tags.iter().enumerate()
                .filter(|(_, tag)| **tag == FullTag::ExprDirectPureCall)
                .map(|(id, _)| (id as u32, OnceLock::new()))
                .collect(),
            callable_sites: tags.iter().enumerate()
                .filter(|(_, tag)| matches!(**tag, FullTag::ExprTypedCall | FullTag::ExprDynamicCall))
                .map(|(id, _)| (id as u32, OnceLock::new()))
                .collect(),
            functions: (0..function_count).map(|_| OnceLock::new()).collect(),
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.sites.len() * size_of::<(u32, OnceLock<Option<Box<ScalarCall>>>)>()
            + self.callable_sites.len() * size_of::<(u32, OnceLock<Option<Box<FastCallableSite>>>)>()
            + self.functions.len() * size_of::<OnceLock<Option<Arc<ScalarBodyPlan>>>>()
            + self.sites.iter().filter_map(|(_, cell)| cell.get()).filter_map(Option::as_deref)
                .map(|call| size_of::<ScalarCall>()
                    + call.body.retained_bytes()
                    + call.arg_sources.len() * size_of::<ScalarArgSource>()
                    + call.applications.as_ref().map_or(0, |bindings| {
                        size_of::<PreparedInvocationBindings>()
                            + size_of::<verify_schemes::CallSubstitution>()
                            + size_of::<PreparedInvocationLayouts>()
                            + bindings.substitution.types.capacity() * size_of::<Type>()
                    }))
                .sum::<usize>()
            + self.callable_sites.iter().filter_map(|(_, cell)| cell.get()).filter_map(Option::as_deref)
                .map(|site| size_of::<FastCallableSite>() + site.args.len() * size_of::<FastIntArg>())
                .sum::<usize>()
            + self.functions.iter().filter_map(OnceLock::get).filter_map(Option::as_ref)
                .map(|plan| size_of::<ScalarBodyPlan>() + plan.retained_bytes())
                .sum::<usize>()
    }
}

#[derive(Clone, Copy, Debug)]
enum IntBoolOp {
    Const(i64),
    LoadLocal(u8),
    StoreLocal(u8),
    Binary { op: BinaryOp, span: Span },
    Compare(BinaryOp),
    BitOp { op: BitOp, span: Span },
    /// Kernel-checked (`RemPow2BitAnd.lean`): `(e % 2^k) == 0` / `!= 0` for `1 <= k <= 62`.
    RemPow2IsZero { mask: i64, negate: bool },
    BoolNot,
    JumpIfFalse(u16),
    Jump(u16),
    Enter(u8),
    Exit,
    RegisterBool(Span),
    ObserveBool(Span),
    SelectIf { span: Span, branches: u8, selected: u8 },
    HitStatement(Span),
}

fn is_coverage_marker(op: IntBoolOp) -> bool {
    matches!(op, IntBoolOp::RegisterBool(_) | IntBoolOp::ObserveBool(_)
        | IntBoolOp::SelectIf { .. } | IntBoolOp::HitStatement(_))
}

fn int_const_value(execution: &FullExecution<'_>, id: u32) -> Option<i64> {
    let (tag, payload) = execution.instruction_id(id).ok()?;
    match tag {
        FullTag::IntInt => match IntView::decode(execution, tag, payload).ok()? {
            IntView::Int(value) => Some(value),
            _ => None,
        },
        FullTag::ExprInt => match ExprView::decode(execution, tag, payload).ok()? {
            ExprView::Int(value) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

fn int_rem_pow2_operand(execution: &FullExecution<'_>, id: u32) -> Option<(u32, i64)> {
    let (tag, payload) = execution.instruction_id(id).ok()?;
    let (lhs, rhs) = match tag {
        FullTag::IntBinary => match IntView::decode(execution, tag, payload).ok()? {
            IntView::Binary { op: BinaryOp::Rem, left, right, .. } => (left.raw(), right.raw()),
            _ => return None,
        },
        FullTag::ExprBinary => match ExprView::decode(execution, tag, payload).ok()? {
            ExprView::Binary { op: BinaryOp::Rem, left, right, .. } => (left.raw(), right.raw()),
            _ => return None,
        },
        _ => return None,
    };
    let mask = crate::runtime::eval::lowered_ops::pow2_rem_zero_mask(int_const_value(execution, rhs)?)?;
    Some((lhs, mask))
}

fn try_rem_pow2_zero(execution: &FullExecution<'_>, op: BinaryOp, left: u32, right: u32) -> Option<(u32, i64, bool)> {
    let negate = crate::runtime::eval::lowered_ops::rem_pow2_zero_negate(op)?;
    if int_const_value(execution, right) == Some(0)
        && let Some((inner, mask)) = int_rem_pow2_operand(execution, left)
    {
        return Some((inner, mask, negate));
    }
    if int_const_value(execution, left) == Some(0)
        && let Some((inner, mask)) = int_rem_pow2_operand(execution, right)
    {
        return Some((inner, mask, negate));
    }
    None
}

fn without_call_markers(ops: &[IntBoolOp]) -> Box<[IntBoolOp]> {
    without_observation_markers(ops, true)
}

// Coverage-only markers never enter the ordinary execution plan. Keep call
// markers when an otherwise covered body has an unsupported observation.
fn without_observation_markers(ops: &[IntBoolOp], strip_calls: bool) -> Box<[IntBoolOp]> {
    let removed = |op: IntBoolOp| is_coverage_marker(op)
        || strip_calls && matches!(op, IntBoolOp::Enter(_) | IntBoolOp::Exit);
    let mut positions = SmallVec::<[u16; 64]>::with_capacity(ops.len() + 1);
    let mut position = 0u16;
    for op in ops {
        positions.push(position);
        if !removed(*op) {
            position += 1;
        }
    }
    positions.push(position);
    ops.iter()
        .filter_map(|op| match *op {
            op if removed(op) => None,
            IntBoolOp::JumpIfFalse(target) => Some(IntBoolOp::JumpIfFalse(positions[target as usize])),
            IntBoolOp::Jump(target) => Some(IntBoolOp::Jump(positions[target as usize])),
            op => Some(op),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScalarParamLayout {
    Int,
    Bool,
    Str,
    Record,
    PureCallable,
}

#[derive(Clone, Copy, Debug)]
struct RecordFieldSlot {
    param_index: u8,
    field: Name,
    local_slot: u8,
}

#[derive(Debug)]
enum ScalarBodyKind {
    IntBool {
        ops: Box<[IntBoolOp]>,
        local_count: u8,
        return_bool: bool,
    },
    RecordReturn {
        prefix_ops: Box<[IntBoolOp]>,
        fields: Box<[(Name, Box<[IntBoolOp]>)]>,
        sorted_order: Box<[u8]>,
        local_count: u8,
    },
    StrTrim {
        param_slot: u8,
    },
    ForwardPureCall {
        callee_param: u8,
        prefix_ops: Box<[IntBoolOp]>,
        arg_ops: Box<[Box<[IntBoolOp]>]>,
        local_count: u8,
    },
}

impl ScalarBodyKind {
    fn has_coverage(&self) -> bool {
        matches!(self, Self::IntBool { ops, .. } if ops.iter().copied().any(is_coverage_marker))
    }

    fn without_call_markers(&self) -> Self {
        match self {
            ScalarBodyKind::IntBool { ops, local_count, return_bool } => ScalarBodyKind::IntBool {
                ops: without_call_markers(ops),
                local_count: *local_count,
                return_bool: *return_bool,
            },
            ScalarBodyKind::RecordReturn { prefix_ops, fields, sorted_order, local_count } => ScalarBodyKind::RecordReturn {
                prefix_ops: without_call_markers(prefix_ops),
                fields: fields.iter().map(|(name, ops)| (*name, without_call_markers(ops))).collect(),
                sorted_order: sorted_order.clone(),
                local_count: *local_count,
            },
            ScalarBodyKind::StrTrim { param_slot } => ScalarBodyKind::StrTrim { param_slot: *param_slot },
            ScalarBodyKind::ForwardPureCall { callee_param, prefix_ops, arg_ops, local_count } => ScalarBodyKind::ForwardPureCall {
                callee_param: *callee_param,
                prefix_ops: without_call_markers(prefix_ops),
                arg_ops: arg_ops.iter().map(|ops| without_call_markers(ops)).collect(),
                local_count: *local_count,
            },
        }
    }

    fn retained_bytes(&self) -> usize {
        match self {
            ScalarBodyKind::IntBool { ops, .. } => ops.len() * size_of::<IntBoolOp>(),
            ScalarBodyKind::RecordReturn { prefix_ops, fields, sorted_order, .. } => {
                prefix_ops.len() * size_of::<IntBoolOp>()
                    + fields.iter().map(|(_, ops)| size_of::<(Name, Box<[IntBoolOp]>)>() + ops.len() * size_of::<IntBoolOp>()).sum::<usize>()
                    + sorted_order.len()
            }
            ScalarBodyKind::StrTrim { .. } => 0,
            ScalarBodyKind::ForwardPureCall { prefix_ops, arg_ops, .. } => {
                prefix_ops.len() * size_of::<IntBoolOp>()
                    + arg_ops.iter().map(|ops| size_of::<Box<[IntBoolOp]>>() + ops.len() * size_of::<IntBoolOp>()).sum::<usize>()
            }
        }
    }
}

#[derive(Debug)]
pub(in crate::runtime::eval) struct ScalarBodyPlan {
    pub(in crate::runtime::eval) definition_span: Span,
    pub(in crate::runtime::eval) header: Arc<FunctionHeader>,
    pub(in crate::runtime::eval) statement_spans: SmallVec<[Span; 8]>,
    pub(in crate::runtime::eval) needs_frame_for_observation: bool,
    allows_forwarded_coverage: bool,
    param_layouts: SmallVec<[ScalarParamLayout; 8]>,
    record_fields: SmallVec<[RecordFieldSlot; 4]>,
    kind: ScalarBodyKind,
    observed: Option<Box<ObservedBody>>,
}

impl ScalarBodyPlan {
    fn retained_bytes(&self) -> usize {
        self.param_layouts.len() * size_of::<ScalarParamLayout>()
            + self.statement_spans.len() * size_of::<Span>()
            + self.record_fields.len() * size_of::<RecordFieldSlot>()
            + self.kind.retained_bytes()
            + self.observed.as_deref().map_or(0, ObservedBody::retained_bytes)
    }

    fn prepare_ground(program: &FullProgram, index: usize) -> Option<Self> {
        if !matches!(program.store.functions.get(index)?.contract, FullCallableContract::Ground(_)) {
            return None;
        }
        let view = program.function_view_at(index)?;
        if view.callable_kind().ok()? != CallableKind::Pure {
            return None;
        }
        let header = view.header().ok()?;
        if !header_eligible(header, false) {
            return None;
        }
        let param_layouts: SmallVec<[ScalarParamLayout; 8]> = header.param_kinds.iter().map(|kind| match kind {
            LoweredParamKind::Typed(LoweredType::Int) => Some(ScalarParamLayout::Int),
            LoweredParamKind::Typed(LoweredType::Bool) => Some(ScalarParamLayout::Bool),
            LoweredParamKind::Typed(LoweredType::Str) => Some(ScalarParamLayout::Str),
            LoweredParamKind::Typed(LoweredType::Record) => Some(ScalarParamLayout::Record),
            LoweredParamKind::Typed(LoweredType::Function(CallableKind::Pure)) => Some(ScalarParamLayout::PureCallable),
            _ => None,
        }).collect::<Option<SmallVec<_>>>()?;
        let callee = view.execution().ok()?;
        let (body, _) = view.body(&callee).ok()?;
        let compiled = compile_body(
            program,
            &callee,
            body,
            &param_layouts,
            None,
            header.return_kind,
            header.return_check.as_ref(),
            None,
            false,
        )?;
        let (kind, observed) = ObservedBody::split(compiled.kind, compiled.call_sites, compiled.forward_call);
        Some(Self {
            definition_span: view.definition_span().ok()?,
            header: Arc::clone(header),
            statement_spans: compiled.statement_spans,
            needs_frame_for_observation: compiled.needs_frame_for_observation,
            allows_forwarded_coverage: compiled.allows_forwarded_coverage,
            param_layouts,
            record_fields: compiled.record_fields,
            kind,
            observed,
        })
    }

    fn accepts_int_args(&self, count: usize) -> bool {
        matches!(self.kind, ScalarBodyKind::IntBool { .. })
            && self.param_layouts.len() == count
            && self.param_layouts.iter().all(|layout| *layout == ScalarParamLayout::Int)
    }

    #[inline(always)]
    pub(in crate::runtime::eval) fn evaluate_int_args(
        &self,
        args: &[i64],
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        self.evaluate_int_args_observed(args, &mut Unobserved)
    }

    #[inline]
    pub(in crate::runtime::eval) fn evaluate_int_args_observed<O: ScalarCallObserver>(
        &self,
        args: &[i64],
        observer: &mut O,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        if !self.accepts_int_args(args.len()) {
            return Ok(None);
        }
        self.eval_accepted_int_args_observed(args, observer).map(Some)
    }

    #[inline(always)]
    fn eval_accepted_int_args_observed<O: ScalarCallObserver>(
        &self,
        args: &[i64],
        observer: &mut O,
    ) -> Result<LoweredValue, RuntimeError> {
        let view = BodyView::select::<O>(&self.kind, self.observed.as_deref());
        let ScalarBodyKind::IntBool { ops, local_count, return_bool } = view.kind else {
            unreachable!("scalar integer argument plan");
        };
        let count = *local_count as usize;
        let result = if count <= SMALL_LOCALS {
            let mut locals = [0i64; SMALL_LOCALS];
            locals[..args.len()].copy_from_slice(args);
            eval_observed_ops(ops, &mut locals[..count], view.sites, observer)?
        } else {
            let mut locals = [0i64; MAX_LOCALS];
            locals[..args.len()].copy_from_slice(args);
            eval_observed_ops(ops, &mut locals[..count], view.sites, observer)?
        };
        Ok(if *return_bool {
            LoweredValue::Bool(result != 0)
        } else {
            LoweredValue::Int(result)
        })
    }

    #[inline(always)]
    pub(in crate::runtime::eval) fn evaluate_from_values(
        &self,
        program: &FullProgram,
        args: &[LoweredValue],
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        self.evaluate_from_values_observed(program, args, &mut Unobserved)
    }

    pub(in crate::runtime::eval) fn evaluate_from_values_observed<O: ScalarCallObserver>(
        &self,
        program: &FullProgram,
        args: &[LoweredValue],
        observer: &mut O,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        if args.len() != self.param_layouts.len() {
            return Ok(None);
        }
        let view = BodyView::select::<O>(&self.kind, self.observed.as_deref());
        match view.kind {
            ScalarBodyKind::StrTrim { param_slot } => {
                let Some(value) = args.get(*param_slot as usize) else { return Ok(None); };
                let Some(text) = lowered_str_value(value) else { return Ok(None); };
                Ok(Some(view.observe_method(observer, || {
                    let trimmed = text.trim();
                    if trimmed.len() == text.len()
                        && let LoweredValue::Str(arc) = value
                    {
                        return LoweredValue::Str(Arc::clone(arc));
                    }
                    LoweredValue::Str(Arc::from(trimmed))
                })))
            }
            ScalarBodyKind::IntBool { ops, local_count, return_bool } => {
                let mut locals = [0i64; MAX_LOCALS];
                if !load_value_args(&self.param_layouts, &self.record_fields, args, &mut locals) {
                    return Ok(None);
                }
                let result = eval_observed_ops(ops, &mut locals[..*local_count as usize], view.sites, observer)?;
                Ok(Some(if *return_bool {
                    LoweredValue::Bool(result != 0)
                } else {
                    LoweredValue::Int(result)
                }))
            }
            ScalarBodyKind::RecordReturn { prefix_ops, fields, sorted_order, local_count } => {
                let mut locals = [0i64; MAX_LOCALS];
                if !load_value_args(&self.param_layouts, &self.record_fields, args, &mut locals) {
                    return Ok(None);
                }
                eval_record_return(prefix_ops, fields, sorted_order, &mut locals[..*local_count as usize], view.sites, observer).map(Some)
            }
            ScalarBodyKind::ForwardPureCall { callee_param, prefix_ops, arg_ops, local_count } => {
                let Some(LoweredValue::Callable(callable)) = args.get(*callee_param as usize) else {
                    return Ok(None);
                };
                let Some(target) = resolve_same_program_pure_target(program, callable) else {
                    return Ok(None);
                };
                let Some(target_plan) = program.scalar_function_plan(target.index()) else {
                    return Ok(None);
                };
                let mut locals = [0i64; MAX_LOCALS];
                if !target_plan.accepts_int_args(arg_ops.len())
                    || observer.recording_coverage() && !target_plan.allows_forwarded_coverage
                    || !load_value_args(&self.param_layouts, &self.record_fields, args, &mut locals)
                {
                    return Ok(None);
                }
                let local_slice = &mut locals[..*local_count as usize];
                if !prefix_ops.is_empty() {
                    let _ = eval_observed_ops(prefix_ops, local_slice, view.sites, observer)?;
                }
                view.forward_int_args(observer, target, target_plan, arg_ops, local_slice).map(Some)
            }
        }
    }
}

#[derive(Debug)]
enum ScalarArgSource {
    IntSlot(usize),
    BoolSlot(usize),
    IntConst(i64),
    BoolConst(bool),
    IntExpr {
        ops: Box<[IntBoolOp]>,
        slots: Box<[usize]>,
    },
    RecordFieldSlot {
        slot: usize,
        field: Name,
    },
    StrConst(Arc<str>),
    StrSlot(usize),
    StaticPureFunction(ScalarCallTarget),
    CallableSlot(usize),
}

#[derive(Debug)]
struct ArgBinding {
    target_local: Option<u8>,
    source: ScalarArgSource,
}

/// The body a direct call site executes: a ground call reuses the callee's
/// prepared body plan instead of compiling the same body again at every call
/// site, and a scheme call owns the body compiled for its instantiation.
#[derive(Debug)]
enum ScalarCallBody {
    Shared(Arc<ScalarBodyPlan>),
    Owned {
        statement_spans: SmallVec<[Span; 8]>,
        body: ScalarBodyKind,
        observed: Option<Box<ObservedBody>>,
    },
}

impl ScalarCallBody {
    fn body(&self) -> &ScalarBodyKind {
        match self {
            Self::Shared(plan) => &plan.kind,
            Self::Owned { body, .. } => body,
        }
    }

    fn observed(&self) -> Option<&ObservedBody> {
        match self {
            Self::Shared(plan) => plan.observed.as_deref(),
            Self::Owned { observed, .. } => observed.as_deref(),
        }
    }

    fn retained_bytes(&self) -> usize {
        match self {
            Self::Shared(_) => 0,
            Self::Owned { statement_spans, body, observed } => {
                body.retained_bytes()
                    + observed.as_deref().map_or(0, ObservedBody::retained_bytes)
                    + statement_spans.len() * size_of::<Span>()
            }
        }
    }
}

#[derive(Debug)]
pub(in crate::runtime::eval) struct ScalarCall {
    pub(in crate::runtime::eval) function: LoweredFunctionKey,
    pub(in crate::runtime::eval) index: usize,
    pub(in crate::runtime::eval) call_span: Span,
    pub(in crate::runtime::eval) definition_span: Span,
    pub(in crate::runtime::eval) header: Arc<FunctionHeader>,
    pub(in crate::runtime::eval) applications: Option<Box<PreparedInvocationBindings>>,
    pub(in crate::runtime::eval) needs_frame_for_observation: bool,
    arg_sources: SmallVec<[ArgBinding; 4]>,
    reads_slots: bool,
    body: ScalarCallBody,
}

pub(in crate::runtime::eval) enum ScalarCallInput {
    IntLocals {
        locals: [i64; MAX_LOCALS],
        trim_receiver: Option<LoweredValue>,
        forward_target: Option<ScalarCallTarget>,
    },
}

fn plain_int_record_check(
    check: &crate::runtime::eval::LoweredTypeCheck,
) -> Option<&std::collections::BTreeMap<Name, Type>> {
    if check.schema.is_some() {
        return None;
    }
    let Type::Record(fields) = check.ty.as_ref() else {
        return None;
    };
    fields.values().all(|t| *t == Type::Int).then_some(fields)
}

fn plain_pure_callable_check(check: &crate::runtime::eval::LoweredTypeCheck) -> bool {
    check.schema.is_none()
        && matches!(
            check.ty.as_ref(),
            Type::Callable(callable)
                if callable.kind == CallableKind::Pure
                    && callable.sig.params.iter().all(|p| !p.rest && p.ty == Type::Int)
                    && matches!(callable.sig.return_ty.as_ref(), Type::Int | Type::Bool)
        )
}

fn header_eligible(header: &FunctionHeader, is_scheme: bool) -> bool {
    if header.param_kinds.len() > MAX_PARAMETERS
        || header.captures.iter().any(|capture| {
            capture.mutable
                || !capture.runtime_identity.as_ref().is_some_and(|identity| identity.is_script_args())
        })
        || header.param_rest.iter().any(|rest| *rest)
    {
        return false;
    }
    let return_ok = match (&header.return_kind, header.return_check.as_ref()) {
        (LoweredReturnKind::Plain(LoweredType::Int | LoweredType::Bool | LoweredType::Str), None) => true,
        (LoweredReturnKind::Plain(LoweredType::Record), None) => true,
        (LoweredReturnKind::Plain(LoweredType::Record), Some(check)) => plain_int_record_check(check).is_some(),
        (LoweredReturnKind::Erased, None) if is_scheme => true,
        _ => false,
    };
    if !return_ok {
        return false;
    }
    header.param_kinds.iter().zip(header.param_checks.iter()).all(|(kind, check)| match (kind, check) {
        (LoweredParamKind::Typed(LoweredType::Int | LoweredType::Bool | LoweredType::Str), None) => true,
        (LoweredParamKind::Typed(LoweredType::Record), None) => true,
        (LoweredParamKind::Typed(LoweredType::Record), Some(check)) => plain_int_record_check(check).is_some(),
        (LoweredParamKind::Typed(LoweredType::Function(CallableKind::Pure)), None) => true,
        (LoweredParamKind::Typed(LoweredType::Function(CallableKind::Pure)), Some(check)) => plain_pure_callable_check(check),
        (LoweredParamKind::Erased, None) if is_scheme => true,
        _ => false,
    })
}

pub(in crate::runtime::eval) fn resolve_same_program_pure_callable(
    program: &FullProgram,
    callable: &crate::runtime::value::CallableValue,
) -> Option<usize> {
    resolve_same_program_pure_target(program, callable).map(ScalarCallTarget::index)
}

pub(in crate::runtime::eval) fn callable_function(callable: &crate::runtime::value::CallableValue) -> Option<LoweredFunctionKey> {
    let identity = callable.dispatch_identity();
    identity.as_name().map(LoweredFunctionKey::Name)
        .or_else(|| identity.as_qualified().map(LoweredFunctionKey::Qualified))
}

#[inline]
fn resolve_same_program_pure_target(
    program: &FullProgram,
    callable: &crate::runtime::value::CallableValue,
) -> Option<ScalarCallTarget> {
    if callable.kind() != CallableKind::Pure || callable.module_generation().is_some() {
        return None;
    }
    let function = callable_function(callable)?;
    if let Some(prepared) = callable.instance() {
        if !std::ptr::eq(prepared.program.as_ref(), program) {
            return None;
        }
        let crate::runtime::eval::PreparedCallableState::Instance(bindings) = &prepared.state else {
            return None;
        };
        if !bindings.substitution.types.is_empty()
            || !bindings.substitution.rows.is_empty()
            || !bindings.substitution.effects.is_empty()
        {
            return None;
        }
        let index = program.function_view(prepared.function, CallableKind::Pure).ok()??.index();
        return ground_target(program, index, function);
    }
    let index = program.function_view(function, CallableKind::Pure).ok()??.index();
    ground_target(program, index, function)
}

#[inline(always)]
fn ground_target(program: &FullProgram, index: usize, function: LoweredFunctionKey) -> Option<ScalarCallTarget> {
    if !matches!(program.store.functions.get(index)?.contract, FullCallableContract::Ground(_)) {
        return None;
    }
    ScalarCallTarget::new(index, function)
}

fn read_int_field(value: &LoweredValue, field: Name) -> Option<i64> {
    match value {
        LoweredValue::RecordVec(fields) => {
            fields.iter().find(|(name, _)| *name == field).and_then(|(_, v)| match v {
                LoweredValue::Int(n) => Some(*n),
                _ => None,
            })
        }
        LoweredValue::Record(fields) => {
            let text = field.as_str();
            fields.get(text.as_str()).and_then(|v| match v {
                LoweredValue::Int(n) => Some(*n),
                _ => None,
            })
        }
        _ => None,
    }
}

fn load_value_args(
    param_layouts: &[ScalarParamLayout],
    record_fields: &[RecordFieldSlot],
    args: &[LoweredValue],
    locals: &mut [i64; MAX_LOCALS],
) -> bool {
    for (idx, (&layout, arg)) in param_layouts.iter().zip(args.iter()).enumerate() {
        match layout {
            ScalarParamLayout::Int => {
                let LoweredValue::Int(value) = arg else { return false; };
                locals[idx] = *value;
            }
            ScalarParamLayout::Bool => {
                let LoweredValue::Bool(value) = arg else { return false; };
                locals[idx] = i64::from(*value);
            }
            ScalarParamLayout::Record | ScalarParamLayout::PureCallable | ScalarParamLayout::Str => {}
        }
    }
    for rf in record_fields {
        let Some(value) = args.get(rf.param_index as usize).and_then(|arg| read_int_field(arg, rf.field)) else {
            return false;
        };
        locals[rf.local_slot as usize] = value;
    }
    true
}

#[inline(always)]
fn eval_int_bool_ops(ops: &[IntBoolOp], locals: &mut [i64]) -> Result<i64, RuntimeError> {
    eval_observed_ops(ops, locals, &[], &mut Unobserved)
}

#[inline]
fn eval_observed_ops<O: ScalarCallObserver>(
    ops: &[IntBoolOp],
    locals: &mut [i64],
    sites: &[ScalarSite],
    observer: &mut O,
) -> Result<i64, RuntimeError> {
    let mut stack = [0i64; MAX_STEPS + 1];
    let mut sp = 0usize;
    let mut pc = 0usize;
    let len = ops.len();
    while pc < len {
        match ops[pc] {
            IntBoolOp::Const(value) => {
                stack[sp] = value;
                sp += 1;
            }
            IntBoolOp::LoadLocal(slot) => {
                stack[sp] = locals[slot as usize];
                sp += 1;
            }
            IntBoolOp::StoreLocal(slot) => {
                sp -= 1;
                locals[slot as usize] = stack[sp];
            }
            IntBoolOp::Binary { op, span } => {
                sp -= 1;
                let right = stack[sp];
                let left = stack[sp - 1];
                stack[sp - 1] = checked_int_binary(op, left, right, span)?;
            }
            IntBoolOp::Compare(op) => {
                sp -= 1;
                let right = stack[sp];
                let left = stack[sp - 1];
                let result = match op {
                    BinaryOp::Eq => left == right,
                    BinaryOp::Ne => left != right,
                    BinaryOp::Lt => left < right,
                    BinaryOp::Le => left <= right,
                    BinaryOp::Gt => left > right,
                    BinaryOp::Ge => left >= right,
                    _ => unreachable!("verified scalar compare op"),
                };
                stack[sp - 1] = i64::from(result);
            }
            IntBoolOp::BitOp { op, span } => {
                sp -= 1;
                let right = stack[sp];
                let left = stack[sp - 1];
                stack[sp - 1] = op.apply(left, right, span)?;
            }
            IntBoolOp::RemPow2IsZero { mask, negate } => {
                stack[sp - 1] = i64::from(crate::runtime::eval::lowered_ops::eval_rem_pow2_zero(stack[sp - 1], mask, negate));
            }
            IntBoolOp::BoolNot => {
                stack[sp - 1] = i64::from(stack[sp - 1] == 0);
            }
            IntBoolOp::JumpIfFalse(target) => {
                sp -= 1;
                if stack[sp] == 0 {
                    pc = target as usize;
                    continue;
                }
            }
            IntBoolOp::Jump(target) => {
                pc = target as usize;
                continue;
            }
            IntBoolOp::Enter(site) => {
                if O::OBSERVING {
                    observer.enter(sites[site as usize]);
                }
            }
            IntBoolOp::Exit => {
                if O::OBSERVING {
                    observer.exit();
                }
            }
            IntBoolOp::RegisterBool(span) => {
                if O::OBSERVING { observer.bool_coverage(span, None); }
            }
            IntBoolOp::ObserveBool(span) => {
                if O::OBSERVING { observer.bool_coverage(span, Some(stack[sp - 1] != 0)); }
            }
            IntBoolOp::SelectIf { span, branches, selected } => {
                if O::OBSERVING { observer.if_coverage(span, branches, selected); }
            }
            IntBoolOp::HitStatement(span) => {
                if O::OBSERVING { observer.statement_coverage(span); }
            }
        }
        pc += 1;
    }
    Ok(if sp > 0 { stack[sp - 1] } else { 0 })
}

fn eval_record_return<O: ScalarCallObserver>(
    prefix_ops: &[IntBoolOp],
    fields: &[(Name, Box<[IntBoolOp]>)],
    sorted_order: &[u8],
    locals: &mut [i64],
    sites: &[ScalarSite],
    observer: &mut O,
) -> Result<LoweredValue, RuntimeError> {
    if !prefix_ops.is_empty() {
        let _ = eval_observed_ops(prefix_ops, locals, sites, observer)?;
    }
    let mut evaluated = SmallVec::<[i64; 8]>::with_capacity(fields.len());
    for (_, ops) in fields {
        evaluated.push(eval_observed_ops(ops, locals, sites, observer)?);
    }
    let mut record = Vec::with_capacity(fields.len());
    for &idx in sorted_order {
        let idx = idx as usize;
        record.push((fields[idx].0, LoweredValue::Int(evaluated[idx])));
    }
    Ok(LoweredValue::RecordVec(Arc::new(record)))
}

struct CompiledBody {
    record_fields: SmallVec<[RecordFieldSlot; 4]>,
    statement_spans: SmallVec<[Span; 8]>,
    needs_frame_for_observation: bool,
    allows_forwarded_coverage: bool,
    kind: ScalarBodyKind,
    call_sites: SmallVec<[ScalarSite; 4]>,
    forward_call: Option<Span>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ExprKind {
    Int,
    Bool,
}

struct BodyCompiler<'a> {
    program: &'a FullProgram,
    param_layouts: &'a [ScalarParamLayout],
    scheme_param_types: Option<&'a [Type]>,
    record_fields: SmallVec<[RecordFieldSlot; 4]>,
    record_aliases: SmallVec<[(usize, usize); 4]>,
    slot_map: SmallVec<[(usize, u8, ExprKind); 8]>,
    next_local: u8,
    needs_frame_for_observation: bool,
    call_sites: SmallVec<[ScalarSite; 4]>,
    scalar_bool_coverage: bool,
    has_short_circuit: bool,
    has_value_block: bool,
    has_uncovered_value_block: bool,
    has_if_expr: bool,
    is_scheme: bool,
    depth: usize,
}

impl<'a> BodyCompiler<'a> {
    fn new(
        program: &'a FullProgram,
        param_layouts: &'a [ScalarParamLayout],
        scheme_param_types: Option<&'a [Type]>,
        is_scheme: bool,
        scalar_bool_coverage: bool,
    ) -> Self {
        let mut slot_map = SmallVec::new();
        let mut record_aliases = SmallVec::new();
        for (idx, &layout) in param_layouts.iter().enumerate() {
            match layout {
                ScalarParamLayout::Int => slot_map.push((idx, idx as u8, ExprKind::Int)),
                ScalarParamLayout::Bool => slot_map.push((idx, idx as u8, ExprKind::Bool)),
                ScalarParamLayout::Record => record_aliases.push((idx, idx)),
                ScalarParamLayout::Str | ScalarParamLayout::PureCallable => {}
            }
        }
        Self {
            program,
            param_layouts,
            scheme_param_types,
            record_fields: SmallVec::new(),
            record_aliases,
            slot_map,
            next_local: param_layouts.len() as u8,
            needs_frame_for_observation: false,
            call_sites: SmallVec::new(),
            scalar_bool_coverage,
            has_short_circuit: false,
            has_value_block: false,
            has_uncovered_value_block: false,
            has_if_expr: false,
            is_scheme,
            depth: 0,
        }
    }

    fn record_param_for_slot(&self, slot: usize) -> Option<usize> {
        self.record_aliases.iter().rev().find(|(s, _)| *s == slot).map(|&(_, param)| param)
    }

    fn alloc_local(&mut self) -> Option<u8> {
        let slot = self.next_local;
        if slot as usize >= MAX_LOCALS {
            return None;
        }
        self.next_local += 1;
        Some(slot)
    }

    fn lookup_slot(&self, raw_slot: usize) -> Option<(u8, ExprKind)> {
        self.slot_map.iter().rev().find(|(s, _, _)| *s == raw_slot).map(|&(_, local, kind)| (local, kind))
    }

    fn record_field_local(&mut self, slot: usize, field: Name) -> Option<u8> {
        let param_index = self.record_param_for_slot(slot)?;
        if self.param_layouts.get(param_index).copied() != Some(ScalarParamLayout::Record) {
            return None;
        }
        if let Some(types) = self.scheme_param_types {
            let Type::Record(fields) = types.get(param_index)? else { return None; };
            if fields.get(&field) != Some(&Type::Int) {
                return None;
            }
        }
        if let Some(existing) = self.record_fields.iter().find(|rf| rf.param_index as usize == param_index && rf.field == field) {
            return Some(existing.local_slot);
        }
        let local_slot = self.alloc_local()?;
        self.record_fields.push(RecordFieldSlot {
            param_index: param_index as u8,
            field,
            local_slot,
        });
        Some(local_slot)
    }

    // Each admitted ordinary scalar operation emits its own observation
    // markers. Composition is safe only if no branch identity or value
    // block was left unobserved. Nonordinary plans retain their old guard.
    fn complete_scalar_observation(&self) -> bool {
        self.scalar_bool_coverage && !self.needs_frame_for_observation
            && !self.has_uncovered_value_block
            && self.call_sites.iter().all(|site| matches!(site,
                ScalarSite::Call(_) | ScalarSite::Method(ScalarMethodSite { receiver: "Int", .. })))
    }

    fn compile_short_circuit(
        &mut self,
        execution: &FullExecution<'_>,
        left: u32,
        right: u32,
        and: bool,
        ops: &mut Vec<IntBoolOp>,
        remaining: &mut usize,
    ) -> Option<ExprKind> {
        self.has_short_circuit = true;
        self.needs_frame_for_observation |= !self.scalar_bool_coverage;
        let left_span = self.scalar_bool_coverage.then(|| execution.statement_span(left)).flatten();
        let right_span = self.scalar_bool_coverage.then(|| execution.statement_span(right)).flatten();
        // The frame route declares both operand outcomes, even for an operand
        // that is never reached. Record the same registrations transactionally.
        for span in [left_span, right_span].into_iter().flatten() {
            ops.push(IntBoolOp::RegisterBool(span));
        }
        if self.compile_expr(execution, left, ops, remaining)? != ExprKind::Bool { return None; }
        if let Some(span) = left_span { ops.push(IntBoolOp::ObserveBool(span)); }
        // OR uses a negated condition for the jump; coverage must see the
        // original left value, not its negation.
        if !and { ops.push(IntBoolOp::BoolNot); }
        let jf = ops.len();
        ops.push(IntBoolOp::JumpIfFalse(0));
        if self.compile_expr(execution, right, ops, remaining)? != ExprKind::Bool { return None; }
        if let Some(span) = right_span { ops.push(IntBoolOp::ObserveBool(span)); }
        let j_end = ops.len();
        ops.push(IntBoolOp::Jump(0));
        let else_pc = u16::try_from(ops.len()).ok()?;
        ops[jf] = IntBoolOp::JumpIfFalse(else_pc);
        ops.push(IntBoolOp::Const(i64::from(!and)));
        let end_pc = u16::try_from(ops.len()).ok()?;
        ops[j_end] = IntBoolOp::Jump(end_pc);
        Some(ExprKind::Bool)
    }

    fn compile_expr(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        ops: &mut Vec<IntBoolOp>,
        remaining: &mut usize,
    ) -> Option<ExprKind> {
        self.compile_expr_inner(execution, instruction, ops, remaining, false)
    }

    fn compile_expr_inner(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        ops: &mut Vec<IntBoolOp>,
        remaining: &mut usize,
        observe_direct_arm_block: bool,
    ) -> Option<ExprKind> {
        *remaining = remaining.checked_sub(1)?;
        let (tag, payload) = execution.instruction_id(instruction).ok()?;
        match tag {
            FullTag::IntInt | FullTag::IntSlot | FullTag::IntBinary | FullTag::IntFieldSlot => {
                match IntView::decode(execution, tag, payload).ok()? {
                    IntView::Int(value) => {
                        ops.push(IntBoolOp::Const(value));
                        return Some(ExprKind::Int);
                    }
                    IntView::Slot(slot) => {
                        let (local, kind) = self.lookup_slot(slot)?;
                        if kind != ExprKind::Int { return None; }
                        ops.push(IntBoolOp::LoadLocal(local));
                        return Some(ExprKind::Int);
                    }
                    IntView::Binary { op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem), left, right, span } => {
                        if self.compile_expr(execution, left.raw(), ops, remaining)? != ExprKind::Int { return None; }
                        if self.compile_expr(execution, right.raw(), ops, remaining)? != ExprKind::Int { return None; }
                        ops.push(IntBoolOp::Binary { op, span });
                        return Some(ExprKind::Int);
                    }
                    IntView::FieldSlot { slot, field, .. } => {
                        let local = self.record_field_local(slot, field)?;
                        ops.push(IntBoolOp::LoadLocal(local));
                        return Some(ExprKind::Int);
                    }
                    _ => return None,
                }
            }
            FullTag::BoolBool | FullTag::BoolSlot | FullTag::BoolNot | FullTag::BoolAnd | FullTag::BoolOr | FullTag::BoolIntCompare => {
                match BoolView::decode(execution, tag, payload).ok()? {
                    BoolView::Bool(value) => {
                        ops.push(IntBoolOp::Const(i64::from(value)));
                        return Some(ExprKind::Bool);
                    }
                    BoolView::Slot(slot) => {
                        let (local, kind) = self.lookup_slot(slot)?;
                        if kind != ExprKind::Bool { return None; }
                        ops.push(IntBoolOp::LoadLocal(local));
                        return Some(ExprKind::Bool);
                    }
                    BoolView::Not(value) => {
                        if self.compile_expr(execution, value.raw(), ops, remaining)? != ExprKind::Bool { return None; }
                        ops.push(IntBoolOp::BoolNot);
                        return Some(ExprKind::Bool);
                    }
                    BoolView::IntCompare { op, left, right } => {
                        if let Some((inner, mask, negate)) = try_rem_pow2_zero(execution, op, left.raw(), right.raw()) {
                            // Keep the pre-rewrite admission cost for remainder, divisor and zero.
                            *remaining = remaining.checked_sub(3)?;
                            if self.compile_expr(execution, inner, ops, remaining)? != ExprKind::Int { return None; }
                            ops.push(IntBoolOp::RemPow2IsZero { mask, negate });
                            return Some(ExprKind::Bool);
                        }
                        if self.compile_expr(execution, left.raw(), ops, remaining)? != ExprKind::Int { return None; }
                        if self.compile_expr(execution, right.raw(), ops, remaining)? != ExprKind::Int { return None; }
                        ops.push(IntBoolOp::Compare(op));
                        return Some(ExprKind::Bool);
                    }
                    BoolView::And(left, right) => return self.compile_short_circuit(execution, left.raw(), right.raw(), true, ops, remaining),
                    BoolView::Or(left, right) => return self.compile_short_circuit(execution, left.raw(), right.raw(), false, ops, remaining),
                    _ => return None,
                }
            }
            _ => {}
        }
        match ExprView::decode(execution, tag, payload).ok()? {
            ExprView::Int(value) => {
                ops.push(IntBoolOp::Const(value));
                Some(ExprKind::Int)
            }
            ExprView::Bool(value) => {
                ops.push(IntBoolOp::Const(i64::from(value)));
                Some(ExprKind::Bool)
            }
            ExprView::Param(slot) => {
                let (local, kind) = self.lookup_slot(slot)?;
                ops.push(IntBoolOp::LoadLocal(local));
                Some(kind)
            }
            ExprView::Binary { op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem), left, right, span } => {
                if self.compile_expr(execution, left.raw(), ops, remaining)? != ExprKind::Int { return None; }
                if self.compile_expr(execution, right.raw(), ops, remaining)? != ExprKind::Int { return None; }
                ops.push(IntBoolOp::Binary { op, span });
                Some(ExprKind::Int)
            }
            ExprView::Binary { op: op @ (BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge), left, right, .. } => {
                if let Some((inner, mask, negate)) = try_rem_pow2_zero(execution, op, left.raw(), right.raw()) {
                    *remaining = remaining.checked_sub(3)?;
                    if self.compile_expr(execution, inner, ops, remaining)? != ExprKind::Int { return None; }
                    ops.push(IntBoolOp::RemPow2IsZero { mask, negate });
                    return Some(ExprKind::Bool);
                }
                let lk = self.compile_expr(execution, left.raw(), ops, remaining)?;
                let rk = self.compile_expr(execution, right.raw(), ops, remaining)?;
                if lk != rk || (lk == ExprKind::Bool && !matches!(op, BinaryOp::Eq | BinaryOp::Ne)) {
                    return None;
                }
                ops.push(IntBoolOp::Compare(op));
                Some(ExprKind::Bool)
            }
            ExprView::Binary { op: BinaryOp::And, left, right, .. } => self.compile_short_circuit(execution, left.raw(), right.raw(), true, ops, remaining),
            ExprView::Binary { op: BinaryOp::Or, left, right, .. } => self.compile_short_circuit(execution, left.raw(), right.raw(), false, ops, remaining),
            ExprView::Field { base, name, .. } => {
                let (base_tag, base_payload) = execution.instruction_id(base.raw()).ok()?;
                let ExprView::Param(slot) = ExprView::decode(execution, base_tag, base_payload).ok()? else {
                    return None;
                };
                let local = self.record_field_local(slot, name)?;
                ops.push(IntBoolOp::LoadLocal(local));
                Some(ExprKind::Int)
            }
            ExprView::Method { receiver, name, mut args, span } => {
                let (bit_op, name) = BitOp::method(name)?;
                if args.len() != 1 {
                    return None;
                }
                let arg = args.next()?.ok()?.raw();
                if self.compile_expr(execution, receiver.raw(), ops, remaining)? != ExprKind::Int {
                    return None;
                }
                if self.compile_expr(execution, arg, ops, remaining)? != ExprKind::Int {
                    return None;
                }
                let site = u8::try_from(self.call_sites.len()).ok()?;
                self.call_sites.push(ScalarSite::Method(ScalarMethodSite { receiver: "Int", name, span }));
                ops.push(IntBoolOp::Enter(site));
                ops.push(IntBoolOp::BitOp { op: bit_op, span });
                ops.push(IntBoolOp::Exit);
                Some(ExprKind::Int)
            }
            ExprView::ValueBlock { mut body, .. } => {
                self.has_value_block = true;
                if body.len() != 1 {
                    return None;
                }
                let stmt = body.next()?.ok()?.raw();
                if !self.is_scheme && execution.transfers_resource(stmt) {
                    return None;
                }
                let (stag, spayload) = execution.instruction_id(stmt).ok()?;
                let StmtView::Value { value } = StmtView::decode(execution, stag, spayload).ok()? else {
                    return None;
                };
                if observe_direct_arm_block {
                    if let Some(span) = execution.statement_span(stmt) {
                        ops.push(IntBoolOp::HitStatement(span));
                    }
                } else {
                    self.has_uncovered_value_block = true;
                }
                self.compile_expr(execution, value.raw(), ops, remaining)
            }
            ExprView::IfExpr { branches, else_value, span } => {
                self.has_if_expr = true;
                // Frame coverage identifies the chosen expression by its raw
                // instruction ID, rather than its ordinal. Only distinct arms
                // can use the ordinal observer; the ordinary plan is unchanged.
                let branch_count = u8::try_from(branches.len()).ok();
                let observe = self.scalar_bool_coverage && branch_count.is_some() && {
                    let mut arms = SmallVec::<[u32; 4]>::new();
                    arms.push(else_value.raw());
                    let mut distinct = true;
                    for branch in branches.clone() {
                        let (_, value) = branch.ok()?;
                        if arms.contains(&value.raw()) {
                            distinct = false;
                            break;
                        }
                        arms.push(value.raw());
                    }
                    distinct
                };
                self.needs_frame_for_observation |= !observe;
                let mut end_jumps = SmallVec::<[usize; 4]>::new();
                let mut expected_kind = None;
                for (ordinal, branch) in branches.enumerate() {
                    let (cond, then_val) = branch.ok()?;
                    if self.compile_expr(execution, cond.raw(), ops, remaining)? != ExprKind::Bool {
                        return None;
                    }
                    let jf = ops.len();
                    ops.push(IntBoolOp::JumpIfFalse(0));
                    if observe {
                        ops.push(IntBoolOp::SelectIf {
                            span,
                            branches: branch_count.expect("bounded expression coverage"),
                            selected: u8::try_from(ordinal).ok()?,
                        });
                    }
                    let kind = self.compile_expr_inner(execution, then_val.raw(), ops, remaining, observe)?;
                    if let Some(prev) = expected_kind && prev != kind {
                        return None;
                    }
                    expected_kind = Some(kind);
                    end_jumps.push(ops.len());
                    ops.push(IntBoolOp::Jump(0));
                    let next_pc = u16::try_from(ops.len()).ok()?;
                    ops[jf] = IntBoolOp::JumpIfFalse(next_pc);
                }
                if observe {
                    let branches = branch_count.expect("bounded expression coverage");
                    ops.push(IntBoolOp::SelectIf { span, branches, selected: branches });
                }
                let else_kind = self.compile_expr_inner(execution, else_value.raw(), ops, remaining, observe)?;
                if let Some(prev) = expected_kind && prev != else_kind {
                    return None;
                }
                let end_pc = u16::try_from(ops.len()).ok()?;
                for j in end_jumps {
                    ops[j] = IntBoolOp::Jump(end_pc);
                }
                Some(else_kind)
            }
            ExprView::DirectPureCall { function, args, span: call_span } if !self.is_scheme && self.depth < MAX_INLINE_DEPTH => {
                let target_index = function.id.index();
                if self.program.has_invocation(instruction)
                    || !matches!(self.program.store.functions.get(target_index)?.contract, FullCallableContract::Ground(_))
                {
                    return None;
                }
                let (target_key, kind) = function.identity(execution).ok()?;
                let target_view = self.program.function_view(target_key, kind).ok()??;
                if kind != CallableKind::Pure || target_view.index() != target_index {
                    return None;
                }
                let target_header = target_view.header().ok()?;
                if args.len() != target_header.param_kinds.len()
                    || !header_eligible(target_header, false)
                    || !target_header.param_kinds.iter().all(|k| matches!(k, LoweredParamKind::Typed(LoweredType::Int | LoweredType::Bool)))
                    || !matches!(target_header.return_kind, LoweredReturnKind::Plain(LoweredType::Int | LoweredType::Bool))
                {
                    return None;
                }
                // A checked ordinary Int/Bool inline body can emit its own
                // statement hits. Other call layouts keep their old fallback.
                self.needs_frame_for_observation |= !self.scalar_bool_coverage;
                let mut callee_slots = SmallVec::<[(usize, u8, ExprKind); 8]>::new();
                for (arg_idx, (arg, param_kind)) in args.zip(target_header.param_kinds.iter()).enumerate() {
                    let CallArgView::Single(arg_expr) = arg.ok()? else { return None; };
                    let expected = match param_kind {
                        LoweredParamKind::Typed(LoweredType::Int) => ExprKind::Int,
                        LoweredParamKind::Typed(LoweredType::Bool) => ExprKind::Bool,
                        _ => return None,
                    };
                    if self.compile_expr(execution, arg_expr.raw(), ops, remaining)? != expected {
                        return None;
                    }
                    let local = self.alloc_local()?;
                    ops.push(IntBoolOp::StoreLocal(local));
                    callee_slots.push((arg_idx, local, expected));
                }
                let callee_exec = target_view.execution().ok()?;
                let (callee_body, _) = target_view.body(&callee_exec).ok()?;
                let site = u8::try_from(self.call_sites.len()).ok()?;
                self.call_sites.push(ScalarSite::Call(ScalarCallSite { function: target_key, definition_span: target_view.definition_span().ok()?, call_span }));
                ops.push(IntBoolOp::Enter(site));
                let saved_map = std::mem::replace(&mut self.slot_map, callee_slots);
                self.depth += 1;
                let result = self.compile_inline_block_expr(&callee_exec, callee_body, ops, remaining);
                self.depth -= 1;
                self.slot_map = saved_map;
                let ret_kind = result?;
                ops.push(IntBoolOp::Exit);
                let expected_ret = match target_header.return_kind {
                    LoweredReturnKind::Plain(LoweredType::Int) => ExprKind::Int,
                    LoweredReturnKind::Plain(LoweredType::Bool) => ExprKind::Bool,
                    _ => return None,
                };
                (ret_kind == expected_ret).then_some(ret_kind)
            }
            _ => None,
        }
    }

    fn compile_inline_block_expr(
        &mut self,
        execution: &FullExecution<'_>,
        body: IrBlockId,
        ops: &mut Vec<IntBoolOp>,
        remaining: &mut usize,
    ) -> Option<ExprKind> {
        let mut statements = execution.statement_block_view_id(body).ok()?;
        let prefix = statements.len().checked_sub(1)?;
        for _ in 0..prefix {
            let stmt = statements.next()?.ok()?.raw();
            if execution.transfers_resource(stmt) {
                return None;
            }
            let (tag, payload) = execution.instruction_id(stmt).ok()?;
            let (slot, value) = match StmtView::decode(execution, tag, payload).ok()? {
                StmtView::Let { slot, value, annotation } => {
                    if let Some(ty) = annotation && !ty.is_int_or_bool() { return None; }
                    (slot, value.raw())
                }
                StmtView::LetInt { slot, value } => (slot, value.raw()),
                StmtView::LetBool { slot, value } => (slot, value.raw()),
                _ => return None,
            };
            if self.scalar_bool_coverage
                && let Some(span) = execution.statement_span(stmt)
            {
                ops.push(IntBoolOp::HitStatement(span));
            }
            let kind = self.compile_expr(execution, value, ops, remaining)?;
            let local = self.alloc_local()?;
            ops.push(IntBoolOp::StoreLocal(local));
            self.slot_map.push((slot, local, kind));
        }
        let last = statements.next()?.ok()?.raw();
        if execution.transfers_resource(last) {
            return None;
        }
        let (tag, payload) = execution.instruction_id(last).ok()?;
        let value = match StmtView::decode(execution, tag, payload).ok()? {
            StmtView::Return { value } | StmtView::Value { value } => value.raw(),
            _ => return None,
        };
        if self.scalar_bool_coverage
            && let Some(span) = execution.statement_span(last)
        {
            ops.push(IntBoolOp::HitStatement(span));
        }
        self.compile_expr(execution, value, ops, remaining)
    }
}

/// The record literal and, when its type was checked, the names of its
/// integer fields. The names come from the semantic pool, so inspecting a
/// checked record literal does not materialize its record type.
fn unwrap_record_literal_expr(
    execution: &FullExecution<'_>,
    instruction: u32,
) -> Option<(u32, Option<SmallVec<[Name; 8]>>)> {
    let (tag, payload) = execution.instruction_id(instruction).ok()?;
    match ExprView::decode(execution, tag, payload).ok()? {
        ExprView::Record(_) => Some((instruction, None)),
        ExprView::CheckedValue { value, check, .. } => {
            let ValueCheckView::Ground(check) = check else { return None; };
            if check.schema.is_some() {
                return None;
            }
            let names = check.ty.integer_record_names().ok()?;
            let (inner_tag, _) = execution.instruction_id(value.raw()).ok()?;
            (inner_tag == FullTag::ExprRecord).then_some((value.raw(), Some(names)))
        }
        _ => None,
    }
}

fn compile_body(
    program: &FullProgram,
    callee: &FullExecution<'_>,
    body: IrBlockId,
    param_layouts: &[ScalarParamLayout],
    scheme_param_types: Option<&[Type]>,
    return_kind: LoweredReturnKind,
    return_check: Option<&crate::runtime::eval::LoweredTypeCheck>,
    scheme_return_type: Option<&Type>,
    is_scheme: bool,
) -> Option<CompiledBody> {
    let mut statements = callee.statement_block_view_id(body).ok()?;
    let prefix = statements.len().checked_sub(1)?;
    let mut statement_spans = SmallVec::<[Span; 8]>::new();
    let scalar_bool_coverage = !is_scheme
        && matches!(return_kind, LoweredReturnKind::Plain(LoweredType::Int | LoweredType::Bool))
        && param_layouts.iter().all(|kind| matches!(kind, ScalarParamLayout::Int | ScalarParamLayout::Bool));
    let mut compiler = BodyCompiler::new(program, param_layouts, scheme_param_types, is_scheme, scalar_bool_coverage);
    let mut prefix_ops = Vec::new();
    let mut remaining = MAX_STEPS;
    for _ in 0..prefix {
        let stmt = statements.next()?.ok()?.raw();
        if !is_scheme && callee.transfers_resource(stmt) {
            return None;
        }
        if let Some(span) = callee.statement_span(stmt) {
            statement_spans.push(span);
        }
        let (tag, payload) = callee.instruction_id(stmt).ok()?;
        let (slot, value) = match StmtView::decode(callee, tag, payload).ok()? {
            StmtView::Let { slot, value, annotation } => {
                if let Some(ty) = annotation && !ty.is_int_or_bool() { return None; }
                (slot, value.raw())
            }
            StmtView::LetInt { slot, value } => (slot, value.raw()),
            StmtView::LetBool { slot, value } => (slot, value.raw()),
            _ => return None,
        };
        let (vtag, vpayload) = callee.instruction_id(value).ok()?;
        if vtag == FullTag::ExprParam
            && let Ok(ExprView::Param(src_slot)) = ExprView::decode(callee, vtag, vpayload)
            && let Some(param_idx) = compiler.record_param_for_slot(src_slot)
        {
            compiler.record_aliases.push((slot, param_idx));
            continue;
        }
        let kind = compiler.compile_expr(callee, value, &mut prefix_ops, &mut remaining)?;
        let local = compiler.alloc_local()?;
        prefix_ops.push(IntBoolOp::StoreLocal(local));
        compiler.slot_map.push((slot, local, kind));
    }
    let last = statements.next()?.ok()?.raw();
    let last_transfers = callee.transfers_resource(last);
    if !is_scheme
        && last_transfers
        && !matches!(
            return_kind,
            LoweredReturnKind::Plain(LoweredType::Int | LoweredType::Bool | LoweredType::Str | LoweredType::Record)
        )
    {
        return None;
    }
    if let Some(span) = callee.statement_span(last) {
        statement_spans.push(span);
    }
    let (tag, payload) = callee.instruction_id(last).ok()?;
    let decoded_last = StmtView::decode(callee, tag, payload).ok()?;
    if matches!(decoded_last, StmtView::If { else_body: Some(_), .. } | StmtView::IfBool { else_body: Some(_), .. }) {
        let expected_return_bool = match (return_kind, scheme_return_type) {
            (LoweredReturnKind::Plain(LoweredType::Int), _) => false,
            (LoweredReturnKind::Plain(LoweredType::Bool), _) => true,
            (LoweredReturnKind::Erased, Some(Type::Int)) => false,
            (LoweredReturnKind::Erased, Some(Type::Bool)) => true,
            _ => return None,
        };
        // The frame route declares the if's arms only when it has chosen
        // one, then enters just the selected block. Keep that distinction:
        // the outer statement belongs to statement_spans, while its inner
        // statement is a hit only on the selected path.
        let branch_count = match &decoded_last {
            StmtView::If { branches, .. } => u8::try_from(branches.len()).ok(),
            StmtView::IfBool { branches, .. } => u8::try_from(branches.len()).ok(),
            _ => unreachable!(),
        };
        let if_span = callee.statement_span(last);
        let mut terminal_coverage = scalar_bool_coverage && branch_count.is_some();
        let mut covered_blocks = SmallVec::<[u32; 4]>::new();
        let mut compile_block_value = |compiler: &mut BodyCompiler<'_>,
                                       block: super::decode::ListView<'_, crate::runtime::eval::BuildStmtId>,
                                       ordinal: usize,
                                       ops: &mut Vec<IntBoolOp>,
                                       remaining: &mut usize|
         -> Option<ExprKind> {
            let block_id = block.block_id();
            let mut stmts = block;
            if stmts.len() != 1 {
                return None;
            }
            let stmt = stmts.next()?.ok()?.raw();
            if !is_scheme && callee.transfers_resource(stmt) {
                return None;
            }
            let (stag, spayload) = callee.instruction_id(stmt).ok()?;
            let inner_val = match StmtView::decode(callee, stag, spayload).ok()? {
                StmtView::Return { value } | StmtView::Value { value } => value.raw(),
                _ => return None,
            };
            if terminal_coverage {
                // Frame selection compares block identities, not ordinals.
                // A repeated body is still legal for the ordinary plan, but
                // its coverage remains on frames.
                if covered_blocks.contains(&block_id) {
                    terminal_coverage = false;
                } else {
                    covered_blocks.push(block_id);
                    let branches = branch_count.expect("bounded terminal coverage");
                    let selected = u8::try_from(ordinal).ok()?;
                    if let Some(span) = if_span {
                        ops.push(IntBoolOp::SelectIf { span, branches, selected });
                    }
                    if let Some(span) = callee.statement_span(stmt) {
                        ops.push(IntBoolOp::HitStatement(span));
                    }
                }
            }
            compiler.compile_expr(callee, inner_val, ops, remaining)
        };
        let mut end_jumps = SmallVec::<[usize; 4]>::new();
        let else_block = match decoded_last {
            StmtView::If { branches, else_body: Some(else_body) } => {
                for (ordinal, branch) in branches.enumerate() {
                    let (cond, body) = branch.ok()?;
                    if compiler.compile_expr(callee, cond.raw(), &mut prefix_ops, &mut remaining)? != ExprKind::Bool {
                        return None;
                    }
                    let jf = prefix_ops.len();
                    prefix_ops.push(IntBoolOp::JumpIfFalse(0));
                    let kind = compile_block_value(&mut compiler, body, ordinal, &mut prefix_ops, &mut remaining)?;
                    if (kind == ExprKind::Bool) != expected_return_bool {
                        return None;
                    }
                    end_jumps.push(prefix_ops.len());
                    prefix_ops.push(IntBoolOp::Jump(0));
                    let next_pc = u16::try_from(prefix_ops.len()).ok()?;
                    prefix_ops[jf] = IntBoolOp::JumpIfFalse(next_pc);
                }
                else_body
            }
            StmtView::IfBool { branches, else_body: Some(else_body) } => {
                for (ordinal, branch) in branches.enumerate() {
                    let (cond, body) = branch.ok()?;
                    if compiler.compile_expr(callee, cond.raw(), &mut prefix_ops, &mut remaining)? != ExprKind::Bool {
                        return None;
                    }
                    let jf = prefix_ops.len();
                    prefix_ops.push(IntBoolOp::JumpIfFalse(0));
                    let kind = compile_block_value(&mut compiler, body, ordinal, &mut prefix_ops, &mut remaining)?;
                    if (kind == ExprKind::Bool) != expected_return_bool {
                        return None;
                    }
                    end_jumps.push(prefix_ops.len());
                    prefix_ops.push(IntBoolOp::Jump(0));
                    let next_pc = u16::try_from(prefix_ops.len()).ok()?;
                    prefix_ops[jf] = IntBoolOp::JumpIfFalse(next_pc);
                }
                else_body
            }
            _ => unreachable!(),
        };
        let else_ordinal = end_jumps.len();
        let else_kind = compile_block_value(&mut compiler, else_block, else_ordinal, &mut prefix_ops, &mut remaining)?;
        if (else_kind == ExprKind::Bool) != expected_return_bool {
            return None;
        }
        let end_pc = u16::try_from(prefix_ops.len()).ok()?;
        for j in end_jumps {
            prefix_ops[j] = IntBoolOp::Jump(end_pc);
        }
        let needs_frame_for_observation = !terminal_coverage
            || !compiler.complete_scalar_observation();
        return Some(CompiledBody {
            record_fields: compiler.record_fields,
            statement_spans,
            needs_frame_for_observation,
            allows_forwarded_coverage: false,
            kind: ScalarBodyKind::IntBool {
                ops: if needs_frame_for_observation && prefix_ops.iter().copied().any(is_coverage_marker) {
                    without_observation_markers(&prefix_ops, false)
                } else { prefix_ops.into_boxed_slice() },
                local_count: compiler.next_local,
                return_bool: expected_return_bool,
            },
            call_sites: compiler.call_sites,
            forward_call: None,
        });
    }
    let value = match decoded_last {
        StmtView::Return { value } | StmtView::Value { value } => value.raw(),
        _ => return None,
    };

    // Check StrTrim: `pure f(s: Str) -> Str { s.trim() }`
    if !is_scheme
        && prefix == 0
        && return_kind == LoweredReturnKind::Plain(LoweredType::Str)
    {
        let (vtag, vpayload) = callee.instruction_id(value).ok()?;
        if let ExprView::Method { receiver, name: "trim", args, span } = ExprView::decode(callee, vtag, vpayload).ok()?
            && args.len() == 0
        {
            let (rtag, rpayload) = callee.instruction_id(receiver.raw()).ok()?;
            if let ExprView::Param(slot) = ExprView::decode(callee, rtag, rpayload).ok()?
                && param_layouts.get(slot).copied() == Some(ScalarParamLayout::Str)
            {
                return Some(CompiledBody {
                    record_fields: SmallVec::new(),
                    statement_spans,
                    needs_frame_for_observation: false,
                    allows_forwarded_coverage: false,
                    kind: ScalarBodyKind::StrTrim { param_slot: slot as u8 },
                    call_sites: smallvec::smallvec![ScalarSite::Method(ScalarMethodSite { receiver: "Str", name: "trim", span })],
                    forward_call: None,
                });
            }
        }
        return None;
    }

    // Check RecordReturn: `pure f(...) -> Pair { Pair(left: ..., right: ...) }`
    if !is_scheme && return_kind == LoweredReturnKind::Plain(LoweredType::Record) {
        let (record_inst, checked_fields) = unwrap_record_literal_expr(callee, value)?;
        let (rtag, rpayload) = callee.instruction_id(record_inst).ok()?;
        let ExprView::Record(entries) = ExprView::decode(callee, rtag, rpayload).ok()? else {
            return None;
        };
        let mut fields = Vec::with_capacity(entries.len());
        for entry in entries {
            let RecordEntryView::Field(field_name, field_expr) = entry.ok()? else { return None; };
            let mut field_ops = Vec::new();
            if compiler.compile_expr(callee, field_expr.raw(), &mut field_ops, &mut remaining)? != ExprKind::Int {
                return None;
            }
            fields.push((field_name, field_ops.into_boxed_slice()));
        }
        if let Some(expected) = checked_fields
            && (expected.len() != fields.len()
                || !fields.iter().all(|(name, _)| expected.contains(name)))
        {
            return None;
        }
        if let Some(check) = return_check {
            let expected = plain_int_record_check(check)?;
            if expected.len() != fields.len()
                || !fields.iter().all(|(name, _)| expected.get(name) == Some(&Type::Int))
            {
                return None;
            }
        }
        let mut order: Vec<u8> = (0..u8::try_from(fields.len()).ok()?).collect();
        order.sort_unstable_by_key(|&i| fields[i as usize].0);
        // Reject duplicate field names.
        if order.windows(2).any(|w| fields[w[0] as usize].0 == fields[w[1] as usize].0) {
            return None;
        }
        return Some(CompiledBody {
            record_fields: compiler.record_fields,
            statement_spans,
            needs_frame_for_observation: compiler.needs_frame_for_observation,
            allows_forwarded_coverage: false,
            kind: ScalarBodyKind::RecordReturn {
                prefix_ops: prefix_ops.into_boxed_slice(),
                fields: fields.into_boxed_slice(),
                sorted_order: order.into_boxed_slice(),
                local_count: compiler.next_local,
            },
            call_sites: compiler.call_sites,
            forward_call: None,
        });
    }

    // Check ForwardPureCall: `pure apply(f: pure(Int) -> Int, x: Int) -> Int { f(x) }`
    if !is_scheme && matches!(return_kind, LoweredReturnKind::Plain(LoweredType::Int | LoweredType::Bool)) {
        let (vtag, vpayload) = callee.instruction_id(value).ok()?;
        if let ExprView::TypedCall { callee: target_expr, kind: CallableKind::Pure, args, span: forward_call, .. }
            | ExprView::DynamicCall { callee: target_expr, args, span: forward_call } = ExprView::decode(callee, vtag, vpayload).ok()?
        {
            let (ctag, cpayload) = callee.instruction_id(target_expr.raw()).ok()?;
            if let ExprView::Param(callee_slot) = ExprView::decode(callee, ctag, cpayload).ok()?
                && param_layouts.get(callee_slot).copied() == Some(ScalarParamLayout::PureCallable)
                && args.len() <= MAX_PARAMETERS
            {
                let mut arg_ops = Vec::with_capacity(args.len());
                let mut ok = true;
                for arg in args {
                    let Ok(CallArgView::Single(arg_expr)) = arg else { ok = false; break; };
                    let mut ops = Vec::new();
                    if compiler.compile_expr(callee, arg_expr.raw(), &mut ops, &mut remaining) != Some(ExprKind::Int) {
                        ok = false;
                        break;
                    }
                    arg_ops.push(ops.into_boxed_slice());
                }
                if ok {
                    // Under coverage admit only the small, straight-line
                    // direct wrapper. The actual same-program target must
                    // independently qualify before the speculative call.
                    let covered_wrapper = prefix_ops.is_empty()
                        && compiler.next_local as usize <= SMALL_LOCALS
                        && param_layouts.iter().enumerate().all(|(slot, layout)|
                            slot == callee_slot || *layout == ScalarParamLayout::Int)
                        && !compiler.needs_frame_for_observation
                        && !compiler.has_short_circuit && !compiler.has_if_expr && !compiler.has_value_block
                        && compiler.call_sites.is_empty();
                    return Some(CompiledBody {
                        record_fields: compiler.record_fields,
                        statement_spans,
                        needs_frame_for_observation: !covered_wrapper,
                        allows_forwarded_coverage: false,
                        kind: ScalarBodyKind::ForwardPureCall {
                            callee_param: callee_slot as u8,
                            prefix_ops: prefix_ops.into_boxed_slice(),
                            arg_ops: arg_ops.into_boxed_slice(),
                            local_count: compiler.next_local,
                        },
                        call_sites: compiler.call_sites,
                        forward_call: Some(forward_call),
                    });
                }
            }
        }
    }

    // Standard Int / Bool body
    let expected_return_bool = match (return_kind, scheme_return_type) {
        (LoweredReturnKind::Plain(LoweredType::Int), _) => false,
        (LoweredReturnKind::Plain(LoweredType::Bool), _) => true,
        (LoweredReturnKind::Erased, Some(Type::Int)) => false,
        (LoweredReturnKind::Erased, Some(Type::Bool)) => true,
        _ => return None,
    };
    let result_kind = compiler.compile_expr(callee, value, &mut prefix_ops, &mut remaining)?;
    if (result_kind == ExprKind::Bool) != expected_return_bool {
        return None;
    }
    // Ordinary plans compose complete decision, inline call and Int bit
    // method markers. Keep the old conservative fallback for nonordinary
    // plans, including schemes and record parameters.
    let needs_frame_for_observation = if scalar_bool_coverage {
        !compiler.complete_scalar_observation()
    } else {
        compiler.needs_frame_for_observation
            || compiler.call_sites.iter().any(|site| matches!(site, ScalarSite::Call(_)))
            || compiler.has_if_expr
            || compiler.has_short_circuit && (compiler.has_value_block || !compiler.call_sites.is_empty())
    };
    // A forwarded target must have no additional statements or decisions
    // beyond those named in its own statement_spans. In particular an
    // otherwise eligible value block can hide a statement.
    let allows_forwarded_coverage = scalar_bool_coverage && !needs_frame_for_observation
        && !compiler.has_value_block && !compiler.has_short_circuit && !compiler.has_if_expr
        && compiler.call_sites.is_empty();
    Some(CompiledBody {
        record_fields: compiler.record_fields,
        statement_spans,
        needs_frame_for_observation,
        allows_forwarded_coverage,
        kind: ScalarBodyKind::IntBool {
            ops: if needs_frame_for_observation && prefix_ops.iter().copied().any(is_coverage_marker) {
                without_observation_markers(&prefix_ops, false)
            } else { prefix_ops.into_boxed_slice() },
            local_count: compiler.next_local,
            return_bool: expected_return_bool,
        },
        call_sites: compiler.call_sites,
        forward_call: None,
    })
}

fn compile_caller_int_expr(
    execution: &FullExecution<'_>,
    instruction: u32,
) -> Option<ScalarArgSource> {
    let (tag, payload) = execution.instruction_id(instruction).ok()?;
    match tag {
        FullTag::ExprInt => {
            if let ExprView::Int(v) = ExprView::decode(execution, tag, payload).ok()? {
                return Some(ScalarArgSource::IntConst(v));
            }
        }
        FullTag::ExprParam => {
            if let ExprView::Param(slot) = ExprView::decode(execution, tag, payload).ok()? {
                return Some(ScalarArgSource::IntSlot(slot));
            }
        }
        FullTag::IntInt => {
            if let IntView::Int(v) = IntView::decode(execution, tag, payload).ok()? {
                return Some(ScalarArgSource::IntConst(v));
            }
        }
        FullTag::IntSlot => {
            if let IntView::Slot(slot) = IntView::decode(execution, tag, payload).ok()? {
                return Some(ScalarArgSource::IntSlot(slot));
            }
        }
        _ => {}
    }
    if !execution.is_in_place(instruction) {
        return None;
    }
    let mut ops = Vec::new();
    let mut slots = Vec::new();
    let mut remaining = CALLER_EXPR_STEPS;
    compile_caller_int_ops(execution, instruction, &mut ops, &mut slots, &mut remaining)?;
    debug_assert!(slots.len() <= CALLER_EXPR_LOCALS);
    Some(ScalarArgSource::IntExpr {
        ops: ops.into_boxed_slice(),
        slots: slots.into_boxed_slice(),
    })
}

fn compile_caller_int_ops(
    execution: &FullExecution<'_>,
    instruction: u32,
    ops: &mut Vec<IntBoolOp>,
    slots: &mut Vec<usize>,
    remaining: &mut usize,
) -> Option<()> {
    *remaining = remaining.checked_sub(1)?;
    let (tag, payload) = execution.instruction_id(instruction).ok()?;
    match tag {
        FullTag::IntInt | FullTag::IntSlot | FullTag::IntBinary => {
            match IntView::decode(execution, tag, payload).ok()? {
                IntView::Int(v) => ops.push(IntBoolOp::Const(v)),
                IntView::Slot(slot) => {
                    let idx = slots.iter().position(|&s| s == slot).unwrap_or_else(|| {
                        let i = slots.len();
                        slots.push(slot);
                        i
                    });
                    ops.push(IntBoolOp::LoadLocal(u8::try_from(idx).ok()?));
                }
                IntView::Binary { op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem), left, right, span } => {
                    compile_caller_int_ops(execution, left.raw(), ops, slots, remaining)?;
                    compile_caller_int_ops(execution, right.raw(), ops, slots, remaining)?;
                    ops.push(IntBoolOp::Binary { op, span });
                }
                _ => return None,
            }
            return Some(());
        }
        _ => {}
    }
    match ExprView::decode(execution, tag, payload).ok()? {
        ExprView::Int(v) => ops.push(IntBoolOp::Const(v)),
        ExprView::Param(slot) => {
            let idx = slots.iter().position(|&s| s == slot).unwrap_or_else(|| {
                let i = slots.len();
                slots.push(slot);
                i
            });
            ops.push(IntBoolOp::LoadLocal(u8::try_from(idx).ok()?));
        }
        ExprView::Binary { op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem), left, right, span } => {
            compile_caller_int_ops(execution, left.raw(), ops, slots, remaining)?;
            compile_caller_int_ops(execution, right.raw(), ops, slots, remaining)?;
            ops.push(IntBoolOp::Binary { op, span });
        }
        _ => return None,
    }
    Some(())
}

fn body_operand_param(kind: &ScalarBodyKind) -> Option<u8> {
    match kind {
        ScalarBodyKind::StrTrim { param_slot } => Some(*param_slot),
        ScalarBodyKind::ForwardPureCall { callee_param, .. } => Some(*callee_param),
        ScalarBodyKind::IntBool { .. } | ScalarBodyKind::RecordReturn { .. } => None,
    }
}

impl ScalarCall {
    fn prepare(execution: &FullExecution<'_>, instruction: u32) -> Option<Self> {
        let program = execution.program();
        let (tag, payload) = execution.instruction_id(instruction).ok()?;
        let ExprView::DirectPureCall { function, args, span: call_span } = ExprView::decode(execution, tag, payload).ok()? else {
            return None;
        };
        let index = function.id.index();
        let (function, kind) = function.identity(execution).ok()?;
        let view = program.function_view(function, kind).ok()??;
        if kind != CallableKind::Pure || view.index() != index || args.len() > MAX_PARAMETERS {
            return None;
        }
        let scheme = match program.store.functions[index].contract {
            FullCallableContract::Ground(_) if !program.has_invocation(instruction) => None,
            FullCallableContract::Scheme(scheme) if program.has_invocation(instruction) => Some(scheme),
            _ => return None,
        };
        let header = view.header().ok()?;
        if args.len() != header.param_kinds.len() || !header_eligible(header, scheme.is_some()) {
            return None;
        }
        let shared_plan = if scheme.is_none() { Some(program.scalar_body_plan_shared(index)?) } else { None };
        let (applications, scheme_layouts, scheme_param_types, scheme_return_type) = if let Some(scheme) = scheme {
            let (bindings, param_types, return_type) = prepare_scheme_scalar_invocation(execution, instruction, index, scheme)?;
            let layouts: Vec<ScalarParamLayout> = param_types.iter().map(|ty| match ty {
                Type::Int => Some(ScalarParamLayout::Int),
                Type::Bool => Some(ScalarParamLayout::Bool),
                Type::Record(fields) if fields.values().all(|t| *t == Type::Int) => Some(ScalarParamLayout::Record),
                _ => None,
            }).collect::<Option<Vec<_>>>()?;
            (Some(Box::new(bindings)), layouts, Some(param_types), Some(return_type))
        } else {
            (None, Vec::new(), None, None)
        };
        let param_layouts: &[ScalarParamLayout] = match &shared_plan {
            Some(plan) => &plan.param_layouts,
            None => &scheme_layouts,
        };

        let scheme_compiled = if scheme.is_some() {
            let callee = view.execution().ok()?;
            let (body, _) = view.body(&callee).ok()?;
            Some(compile_body(
                program,
                &callee,
                body,
                param_layouts,
                scheme_param_types.as_deref(),
                header.return_kind,
                header.return_check.as_ref(),
                scheme_return_type.as_ref(),
                true,
            )?)
        } else {
            None
        };
        let (operand_param, record_fields, needs_frame_for_observation) = match (&shared_plan, &scheme_compiled) {
            (Some(plan), _) => (body_operand_param(&plan.kind), plan.record_fields.as_slice(), plan.needs_frame_for_observation),
            (None, Some(compiled)) => (
                body_operand_param(&compiled.kind),
                compiled.record_fields.as_slice(),
                compiled.needs_frame_for_observation,
            ),
            (None, None) => return None,
        };
        let mut arg_sources: SmallVec<[ArgBinding; 4]> = SmallVec::new();
        for (param_idx, (argument, &layout)) in args.zip(param_layouts.iter()).enumerate() {
            let CallArgView::Single(argument) = argument.ok()? else { return None; };
            let arg_raw = argument.raw();
            match layout {
                ScalarParamLayout::Int => {
                    let source = compile_caller_int_expr(execution, arg_raw)?;
                    arg_sources.push(ArgBinding { target_local: Some(param_idx as u8), source });
                }
                ScalarParamLayout::Bool => {
                    if !execution.is_in_place(arg_raw) {
                        return None;
                    }
                    let (atag, apayload) = execution.instruction_id(arg_raw).ok()?;
                    let source = match ExprView::decode(execution, atag, apayload).ok()? {
                        ExprView::Bool(value) => ScalarArgSource::BoolConst(value),
                        ExprView::Param(slot) => ScalarArgSource::BoolSlot(slot),
                        _ => return None,
                    };
                    arg_sources.push(ArgBinding { target_local: Some(param_idx as u8), source });
                }
                ScalarParamLayout::Str => {
                    if !execution.is_in_place(arg_raw) {
                        return None;
                    }
                    let (atag, apayload) = execution.instruction_id(arg_raw).ok()?;
                    let source = match ExprView::decode(execution, atag, apayload).ok()? {
                        ExprView::Str(text) => ScalarArgSource::StrConst(Arc::from(text)),
                        ExprView::Param(slot) => ScalarArgSource::StrSlot(slot),
                        _ => return None,
                    };
                    let target_local = operand_param.filter(|&slot| slot as usize == param_idx);
                    arg_sources.push(ArgBinding { target_local, source });
                }
                ScalarParamLayout::PureCallable => {
                    let (atag, apayload) = execution.instruction_id(arg_raw).ok()?;
                    let source = match ExprView::decode(execution, atag, apayload).ok()? {
                        ExprView::FunctionRef { function: func_name, kind: CallableKind::Pure } => {
                            let key = match func_name {
                                FunctionNameView::Name(name) => LoweredFunctionKey::Name(name),
                                FunctionNameView::Qualified(name) => LoweredFunctionKey::Qualified(name),
                            };
                            let target = program.function_view(key, CallableKind::Pure).ok()??;
                            let target_idx = target.index();
                            if !matches!(program.store.functions.get(target_idx)?.contract, FullCallableContract::Ground(_)) {
                                return None;
                            }
                            ScalarArgSource::StaticPureFunction(ScalarCallTarget::new(target_idx, key)?)
                        }
                        ExprView::Param(slot) => ScalarArgSource::CallableSlot(slot),
                        _ => return None,
                    };
                    let target_local = operand_param.filter(|&slot| slot as usize == param_idx);
                    arg_sources.push(ArgBinding { target_local, source });
                }
                ScalarParamLayout::Record => {
                    let needed: SmallVec<[&RecordFieldSlot; 4]> = record_fields.iter()
                        .filter(|rf| rf.param_index as usize == param_idx)
                        .collect();
                    if let Some((rec_inst, checked_fields)) = unwrap_record_literal_expr(execution, arg_raw) {
                        let (rtag, rpayload) = execution.instruction_id(rec_inst).ok()?;
                        let ExprView::Record(entries) = ExprView::decode(execution, rtag, rpayload).ok()? else {
                            return None;
                        };
                        let mut seen_fields = SmallVec::<[Name; 8]>::new();
                        for entry in entries {
                            let RecordEntryView::Field(field_name, field_expr) = entry.ok()? else { return None; };
                            if seen_fields.contains(&field_name) {
                                return None;
                            }
                            seen_fields.push(field_name);
                            let source = compile_caller_int_expr(execution, field_expr.raw())?;
                            let target_local = needed.iter().find(|rf| rf.field == field_name).map(|rf| rf.local_slot);
                            arg_sources.push(ArgBinding { target_local, source });
                        }
                        if let Some(expected) = checked_fields
                            && (expected.len() != seen_fields.len()
                                || !seen_fields.iter().all(|name| expected.contains(name)))
                        {
                            return None;
                        }
                        if let Some(check) = header.param_checks.get(param_idx).and_then(Option::as_ref) {
                            let expected = plain_int_record_check(check)?;
                            if expected.len() != seen_fields.len()
                                || !seen_fields.iter().all(|name| expected.get(name) == Some(&Type::Int))
                            {
                                return None;
                            }
                        }
                        if !needed.iter().all(|rf| seen_fields.contains(&rf.field)) {
                            return None;
                        }
                    } else {
                        if header.param_checks.get(param_idx).is_some_and(Option::is_some) {
                            return None;
                        }
                        let (atag, apayload) = execution.instruction_id(arg_raw).ok()?;
                        let ExprView::Param(slot) = ExprView::decode(execution, atag, apayload).ok()? else {
                            return None;
                        };
                        for rf in needed {
                            arg_sources.push(ArgBinding {
                                target_local: Some(rf.local_slot),
                                source: ScalarArgSource::RecordFieldSlot { slot, field: rf.field },
                            });
                        }
                    }
                }
            }
        }

        let reads_slots = arg_sources.iter().any(|binding| matches!(
            binding.source,
            ScalarArgSource::IntSlot(_)
                | ScalarArgSource::BoolSlot(_)
                | ScalarArgSource::IntExpr { .. }
                | ScalarArgSource::RecordFieldSlot { .. }
                | ScalarArgSource::StrSlot(_)
                | ScalarArgSource::CallableSlot(_)
        ));
        let body = if let Some(plan) = shared_plan {
            ScalarCallBody::Shared(plan)
        } else {
            let compiled = scheme_compiled?;
            let (body, observed) = ObservedBody::split(compiled.kind, compiled.call_sites, compiled.forward_call);
            ScalarCallBody::Owned {
                statement_spans: compiled.statement_spans,
                body,
                observed,
            }
        };
        Some(Self {
            function,
            index,
            call_span,
            definition_span: view.definition_span().ok()?,
            header: Arc::clone(header),
            applications,
            needs_frame_for_observation,
            arg_sources,
            reads_slots,
            body,
        })
    }

    pub(in crate::runtime::eval) fn reads_slots(&self) -> bool {
        self.reads_slots
    }

    pub(in crate::runtime::eval) fn statement_spans(&self) -> &[Span] {
        match &self.body {
            ScalarCallBody::Shared(plan) => plan.statement_spans.as_slice(),
            ScalarCallBody::Owned { statement_spans, .. } => statement_spans.as_slice(),
        }
    }

    fn body_kind(&self) -> &ScalarBodyKind {
        self.body.body()
    }

    fn observed_body(&self) -> Option<&ObservedBody> {
        self.body.observed()
    }

    pub(super) fn inline_script_argument_words(&self) -> Option<u8> {
        if !matches!((self.body_kind(), self.arg_sources.as_slice()),
                (
                    ScalarBodyKind::StrTrim { param_slot },
                    [ArgBinding { target_local: Some(target), source: ScalarArgSource::StrConst(_) }],
                ) if param_slot == target)
        {
            return None;
        }
        if self.header.captures.is_empty() {
            Some(0)
        } else {
            self.header.script_argument_word.map(|word| word as u8)
        }
    }

    #[inline]
    fn eval_int_bool_direct_with_locals<O: ScalarCallObserver>(
        arg_sources: &[ArgBinding],
        ops: &[IntBoolOp],
        return_bool: bool,
        slots: &[LoweredValue],
        locals: &mut [i64],
        sites: &[ScalarSite],
        observer: &mut O,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        for binding in arg_sources.iter() {
            let value = match &binding.source {
                ScalarArgSource::IntConst(v) => *v,
                ScalarArgSource::BoolConst(v) => i64::from(*v),
                ScalarArgSource::IntSlot(slot) => match slots.get(*slot) {
                    Some(LoweredValue::Int(v)) => *v,
                    _ => return Ok(None),
                },
                ScalarArgSource::BoolSlot(slot) => match slots.get(*slot) {
                    Some(LoweredValue::Bool(v)) => i64::from(*v),
                    _ => return Ok(None),
                },
                ScalarArgSource::IntExpr { ops: eops, slots: eslots } => {
                    let mut elocals = [0i64; CALLER_EXPR_LOCALS];
                    if eslots.len() > elocals.len() {
                        return Ok(None);
                    }
                    for (i, &slot) in eslots.iter().enumerate() {
                        let Some(LoweredValue::Int(v)) = slots.get(slot) else { return Ok(None); };
                        elocals[i] = *v;
                    }
                    eval_int_bool_ops(eops, &mut elocals[..eslots.len()])?
                }
                ScalarArgSource::RecordFieldSlot { slot, field } => {
                    let Some(v) = slots.get(*slot).and_then(|v| read_int_field(v, *field)) else {
                        return Ok(None);
                    };
                    v
                }
                _ => return Ok(None),
            };
            if let Some(dst) = binding.target_local {
                locals[dst as usize] = value;
            }
        }
        let result = eval_observed_ops(ops, locals, sites, observer)?;
        Ok(Some(if return_bool {
            LoweredValue::Bool(result != 0)
        } else {
            LoweredValue::Int(result)
        }))
    }

    #[inline(always)]
    pub(in crate::runtime::eval) fn evaluate_direct(
        &self,
        program: &FullProgram,
        slots: &[LoweredValue],
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        self.evaluate_direct_observed(program, slots, &mut Unobserved)
    }

    #[inline]
    pub(in crate::runtime::eval) fn evaluate_direct_observed<O: ScalarCallObserver>(
        &self,
        program: &FullProgram,
        slots: &[LoweredValue],
        observer: &mut O,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        let view = BodyView::select::<O>(self.body_kind(), self.observed_body());
        match view.kind {
            ScalarBodyKind::IntBool { ops, local_count, return_bool } => {
                let count = *local_count as usize;
                if count <= SMALL_LOCALS {
                    let mut locals = [0i64; SMALL_LOCALS];
                    Self::eval_int_bool_direct_with_locals(
                        &self.arg_sources, ops, *return_bool, slots, &mut locals[..count], view.sites, observer,
                    )
                } else {
                    let mut locals = [0i64; MAX_LOCALS];
                    Self::eval_int_bool_direct_with_locals(
                        &self.arg_sources, ops, *return_bool, slots, &mut locals[..count], view.sites, observer,
                    )
                }
            }
            ScalarBodyKind::ForwardPureCall { prefix_ops, arg_ops, local_count, .. }
                if prefix_ops.is_empty() && *local_count as usize <= SMALL_LOCALS && self.arg_sources.len() <= SMALL_LOCALS =>
            {
                let mut locals = [0i64; SMALL_LOCALS];
                let locals = &mut locals[..*local_count as usize];
                let mut forward_target = None;
                for binding in self.arg_sources.iter() {
                    match &binding.source {
                        ScalarArgSource::IntConst(v) => {
                            if let Some(dst) = binding.target_local { locals[dst as usize] = *v; }
                        }
                        ScalarArgSource::IntSlot(slot) => {
                            let Some(LoweredValue::Int(v)) = slots.get(*slot) else { return Ok(None); };
                            if let Some(dst) = binding.target_local { locals[dst as usize] = *v; }
                        }
                        ScalarArgSource::StaticPureFunction(target) => {
                            if binding.target_local.is_some() {
                                forward_target = Some(*target);
                            }
                        }
                        ScalarArgSource::CallableSlot(slot) => {
                            let Some(LoweredValue::Callable(callable)) = slots.get(*slot) else { return Ok(None); };
                            let Some(target) = resolve_same_program_pure_target(program, callable) else { return Ok(None); };
                            if binding.target_local.is_some() {
                                forward_target = Some(target);
                            }
                        }
                        _ => return Ok(None),
                    }
                }
                let Some(target) = forward_target else { return Ok(None); };
                let Some(target_plan) = program.scalar_function_plan(target.index()) else { return Ok(None); };
                if !target_plan.accepts_int_args(arg_ops.len())
                    || observer.recording_coverage() && !target_plan.allows_forwarded_coverage
                {
                    return Ok(None);
                }
                view.forward_int_args(observer, target, target_plan, arg_ops, locals).map(Some)
            }
            _ => {
                // Do not extend the prepared-input or other forwarding
                // fallback under coverage. It is qualified separately.
                if observer.recording_coverage() && matches!(view.kind, ScalarBodyKind::ForwardPureCall { .. }) {
                    return Ok(None);
                }
                let Some(input) = self.prepare_input(program, slots)? else {
                    return Ok(None);
                };
                self.evaluate_input_observed(program, input, observer).map(Some)
            }
        }
    }

    pub(in crate::runtime::eval) fn prepare_input(
        &self,
        program: &FullProgram,
        slots: &[LoweredValue],
    ) -> Result<Option<ScalarCallInput>, RuntimeError> {
        let mut locals = [0i64; MAX_LOCALS];
        let mut trim_receiver = None;
        let mut forward_target = None;
        for binding in self.arg_sources.iter() {
            match &binding.source {
                ScalarArgSource::IntConst(value) => {
                    if let Some(dst) = binding.target_local {
                        locals[dst as usize] = *value;
                    }
                }
                ScalarArgSource::BoolConst(value) => {
                    if let Some(dst) = binding.target_local {
                        locals[dst as usize] = i64::from(*value);
                    }
                }
                ScalarArgSource::IntSlot(slot) => {
                    let Some(LoweredValue::Int(value)) = slots.get(*slot) else { return Ok(None); };
                    if let Some(dst) = binding.target_local {
                        locals[dst as usize] = *value;
                    }
                }
                ScalarArgSource::BoolSlot(slot) => {
                    let Some(LoweredValue::Bool(value)) = slots.get(*slot) else { return Ok(None); };
                    if let Some(dst) = binding.target_local {
                        locals[dst as usize] = i64::from(*value);
                    }
                }
                ScalarArgSource::IntExpr { ops, slots: expr_slots } => {
                    let mut expr_locals = [0i64; CALLER_EXPR_LOCALS];
                    for (i, &slot) in expr_slots.iter().enumerate() {
                        let Some(LoweredValue::Int(value)) = slots.get(slot) else { return Ok(None); };
                        expr_locals[i] = *value;
                    }
                    let value = eval_int_bool_ops(ops, &mut expr_locals[..expr_slots.len()])?;
                    if let Some(dst) = binding.target_local {
                        locals[dst as usize] = value;
                    }
                }
                ScalarArgSource::RecordFieldSlot { slot, field } => {
                    let Some(value) = slots.get(*slot).and_then(|v| read_int_field(v, *field)) else {
                        return Ok(None);
                    };
                    if let Some(dst) = binding.target_local {
                        locals[dst as usize] = value;
                    }
                }
                ScalarArgSource::StrConst(text) => {
                    if binding.target_local.is_some() {
                        trim_receiver = Some(LoweredValue::Str(Arc::clone(text)));
                    }
                }
                ScalarArgSource::StrSlot(slot) => {
                    let Some(value) = slots.get(*slot) else { return Ok(None); };
                    if lowered_str_value(value).is_none() {
                        return Ok(None);
                    }
                    if binding.target_local.is_some() {
                        trim_receiver = Some(value.clone());
                    }
                }
                ScalarArgSource::StaticPureFunction(target) => {
                    if binding.target_local.is_some() {
                        forward_target = Some(*target);
                    }
                }
                ScalarArgSource::CallableSlot(slot) => {
                    let Some(LoweredValue::Callable(callable)) = slots.get(*slot) else { return Ok(None); };
                    let Some(target) = resolve_same_program_pure_target(program, callable) else {
                        return Ok(None);
                    };
                    if binding.target_local.is_some() {
                        forward_target = Some(target);
                    }
                }
            }
        }
        match self.body_kind() {
            ScalarBodyKind::StrTrim { .. } if trim_receiver.is_none() => return Ok(None),
            ScalarBodyKind::ForwardPureCall { arg_ops, .. }
                if !forward_target
                    .and_then(|target| program.scalar_function_plan(target.index()))
                    .is_some_and(|plan| plan.accepts_int_args(arg_ops.len())) =>
            {
                return Ok(None);
            }
            _ => {}
        }
        Ok(Some(ScalarCallInput::IntLocals { locals, trim_receiver, forward_target }))
    }

    #[inline(always)]
    pub(in crate::runtime::eval) fn evaluate_input(
        &self,
        program: &FullProgram,
        input: ScalarCallInput,
    ) -> Result<LoweredValue, RuntimeError> {
        self.evaluate_input_observed(program, input, &mut Unobserved)
    }

    pub(in crate::runtime::eval) fn evaluate_input_observed<O: ScalarCallObserver>(
        &self,
        program: &FullProgram,
        input: ScalarCallInput,
        observer: &mut O,
    ) -> Result<LoweredValue, RuntimeError> {
        let ScalarCallInput::IntLocals { mut locals, trim_receiver, forward_target } = input;
        let view = BodyView::select::<O>(self.body_kind(), self.observed_body());
        match view.kind {
            ScalarBodyKind::IntBool { ops, local_count, return_bool } => {
                let result = eval_observed_ops(ops, &mut locals[..*local_count as usize], view.sites, observer)?;
                Ok(if *return_bool {
                    LoweredValue::Bool(result != 0)
                } else {
                    LoweredValue::Int(result)
                })
            }
            ScalarBodyKind::RecordReturn { prefix_ops, fields, sorted_order, local_count } => {
                eval_record_return(prefix_ops, fields, sorted_order, &mut locals[..*local_count as usize], view.sites, observer)
            }
            ScalarBodyKind::StrTrim { .. } => {
                let value = trim_receiver.expect("prepared scalar string argument");
                Ok(view.observe_method(observer, move || {
                    let text = lowered_str_value(&value).expect("prepared scalar string layout");
                    let trimmed = text.trim();
                    if trimmed.len() == text.len()
                        && let LoweredValue::Str(arc) = value
                    {
                        return LoweredValue::Str(arc);
                    }
                    LoweredValue::Str(Arc::from(trimmed))
                }))
            }
            ScalarBodyKind::ForwardPureCall { prefix_ops, arg_ops, local_count, .. } => {
                let target = forward_target.expect("prepared scalar callable argument");
                let target_plan = program.scalar_function_plan(target.index()).expect("prepared scalar target plan");
                let local_slice = &mut locals[..*local_count as usize];
                if !prefix_ops.is_empty() {
                    let _ = eval_observed_ops(prefix_ops, local_slice, view.sites, observer)?;
                }
                view.forward_int_args(observer, target, target_plan, arg_ops, local_slice)
            }
        }
    }

    #[cfg(test)]
    pub(in crate::runtime::eval) fn evaluate(&self, arguments: &[i64]) -> Result<i64, RuntimeError> {
        let mut locals = [0i64; MAX_LOCALS];
        for (i, &v) in arguments.iter().enumerate() {
            locals[i] = v;
        }
        match self.body_kind() {
            ScalarBodyKind::IntBool { ops, local_count, .. } => {
                eval_int_bool_ops(ops, &mut locals[..*local_count as usize])
            }
            _ => unreachable!("test helper expects IntBool plan"),
        }
    }
}

fn prepare_scheme_scalar_invocation(
    caller: &FullExecution<'_>,
    instruction: u32,
    target: usize,
    id: FullSchemeId,
) -> Option<(PreparedInvocationBindings, Vec<Type>, Type)> {
    let program = caller.program();
    let store = &program.store;
    // A plan is keyed by its verified instruction. A scheme-owned caller
    // can use the same instruction with a different substitution.
    if let ExecutableOwner::Function(function) = ExecutableOwner::from_raw(caller.owner).ok()?
        && matches!(store.functions[function.index()].contract, FullCallableContract::Scheme(_))
    {
        return None;
    }
    if store.scheme_callable_calls.binary_search_by_key(&instruction, |call| call.instruction).is_ok() {
        return None;
    }
    let scheme = store.scheme(id).ok()?;
    if scheme.type_parameters.len as usize > MAX_PARAMETERS
        || scheme.effect_parameters.len != 0
        || scheme.effect_predicates.len != 0
        || scheme.applications.len != 0
        || scheme.wrappers.len != 0
        || scheme.guards.len != 0
        || scheme.guard_calls.len != 0
    {
        return None;
    }
    let bindings = program.invocation_applications(instruction, target, &PreparedInvocationBindings::default()).ok()?;
    let signature = verify_schemes::invocation_callable_signature(store, target, &bindings.substitution).ok()?;
    if signature.parameters.iter().any(Option::is_some) || signature.result.is_some() {
        return None;
    }
    let return_ty = signature.ty.sig.return_ty.as_ref().clone();
    if !matches!(return_ty, Type::Int | Type::Bool) {
        return None;
    }
    let param_types: Vec<Type> = signature.ty.sig.params.into_iter().map(|p| p.ty).collect();
    let all_scalar = param_types.iter().all(|ty| match ty {
        Type::Int | Type::Bool => true,
        Type::Record(fields) => fields.values().all(|t| *t == Type::Int),
        _ => false,
    });
    all_scalar.then_some((bindings, param_types, return_ty))
}

#[derive(Debug)]
pub(in crate::runtime::eval) enum FastRegexSource {
    Prepared(Arc<regex_lite::Regex>),
    Slot(usize),
}

#[derive(Debug)]
pub(in crate::runtime::eval) struct FastPatternIf {
    pub(in crate::runtime::eval) body_block: u32,
    pub(in crate::runtime::eval) captures: Box<[usize]>,
    pub(in crate::runtime::eval) regex: FastRegexSource,
    pub(in crate::runtime::eval) text_slot: usize,
    pub(in crate::runtime::eval) pattern_slots: Box<[Option<usize>]>,
    pub(in crate::runtime::eval) method_span: Span,
}

#[derive(Debug, Default)]
pub(super) struct FastPatternIfSites {
    sites: FxHashMap<u32, OnceLock<Option<Box<FastPatternIf>>>>,
}

impl Clone for FastPatternIfSites {
    fn clone(&self) -> Self {
        Self { sites: self.sites.keys().map(|&id| (id, OnceLock::new())).collect() }
    }
}

impl FastPatternIfSites {
    pub(super) fn from_tags(tags: &[FullTag]) -> Self {
        Self {
            sites: tags.iter().enumerate()
                .filter(|(_, tag)| **tag == FullTag::StmtPatternIf)
                .map(|(id, _)| (id as u32, OnceLock::new()))
                .collect(),
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.sites.capacity() * size_of::<(u32, OnceLock<Option<Box<FastPatternIf>>>)>()
            + self.sites.values().filter_map(OnceLock::get).filter_map(Option::as_deref)
                .map(|site| {
                    size_of::<FastPatternIf>()
                        + std::mem::size_of_val(site.captures.as_ref())
                        + std::mem::size_of_val(site.pattern_slots.as_ref())
                })
                .sum::<usize>()
    }
}

impl FastPatternIf {
    fn prepare(execution: &FullExecution<'_>, instruction: u32) -> Option<Self> {
        let (tag, payload) = execution.instruction_id(instruction).ok()?;
        let StmtView::PatternIf { mut branches, else_body, .. } =
            StmtView::decode(execution, tag, payload).ok()?
        else {
            return None;
        };
        if else_body.is_some() || branches.len() != 1 {
            return None;
        }
        let (condition, body, captures) = branches.next()?.ok()?;
        let (cond_tag, cond_payload) = execution.instruction_id(condition.raw()).ok()?;
        if cond_tag != FullTag::ExprMatch {
            return None;
        }
        let ExprView::MatchExpr { value: subject, mut arms, .. } =
            ExprView::decode(execution, cond_tag, cond_payload).ok()?
        else {
            return None;
        };
        if arms.len() != 2 {
            return None;
        }
        let (pat0, guard0, body0) = arms.next()?.ok()?;
        let (pat1, guard1, body1) = arms.next()?.ok()?;
        if guard0.is_some() || guard1.is_some() {
            return None;
        }
        let (b0_tag, b0_payload) = execution.instruction_id(body0.raw()).ok()?;
        let (b1_tag, b1_payload) = execution.instruction_id(body1.raw()).ok()?;
        if b0_tag != FullTag::ExprBool || b1_tag != FullTag::ExprBool {
            return None;
        }
        if !matches!(ExprView::decode(execution, b0_tag, b0_payload).ok()?, ExprView::Bool(true))
            || !matches!(ExprView::decode(execution, b1_tag, b1_payload).ok()?, ExprView::Bool(false))
        {
            return None;
        }
        let (p1_tag, _) = execution.pattern(pat1.raw()).ok()?;
        if p1_tag != FullPatternTag::Wildcard {
            return None;
        }
        let (p0_tag, p0_payload) = execution.pattern(pat0.raw()).ok()?;
        let PatternView::List { elements, rest: None } =
            PatternView::decode(execution, p0_tag, p0_payload).ok()?
        else {
            return None;
        };
        let mut pattern_slots = Vec::with_capacity(elements.len());
        for element in elements {
            let elem_id = element.ok()?.raw();
            let (etag, epayload) = execution.pattern(elem_id).ok()?;
            match PatternView::decode(execution, etag, epayload).ok()? {
                PatternView::Wildcard => pattern_slots.push(None),
                PatternView::Bind { slot } => pattern_slots.push(Some(slot)),
                _ => return None,
            }
        }
        let (stag, spayload) = execution.instruction_id(subject.raw()).ok()?;
        if stag != FullTag::ExprMethod {
            return None;
        }
        let ExprView::Method { receiver, name, mut args, span: method_span } =
            ExprView::decode(execution, stag, spayload).ok()?
        else {
            return None;
        };
        if name != "captures" || args.len() != 1 {
            return None;
        }
        let arg = args.next()?.ok()?;
        let (atag, apayload) = execution.instruction_id(arg.raw()).ok()?;
        let ExprView::Param(text_slot) = ExprView::decode(execution, atag, apayload).ok()? else {
            return None;
        };
        let (rtag, rpayload) = execution.instruction_id(receiver.raw()).ok()?;
        let regex = match ExprView::decode(execution, rtag, rpayload).ok()? {
            ExprView::PreparedRegex(value) => FastRegexSource::Prepared(Arc::clone(&value.regex)),
            ExprView::PreparedConstant(value) => match &value.0 {
                LoweredValue::Regex(regex) => FastRegexSource::Prepared(Arc::clone(&regex.regex)),
                _ => return None,
            },
            ExprView::Param(slot) => FastRegexSource::Slot(slot),
            _ => return None,
        };
        if matches!(&regex, FastRegexSource::Prepared(regex) if regex.is_backtracking()) {
            return None;
        }
        let captures = captures.collect::<Result<Vec<_>, _>>().ok()?;
        Some(Self {
            body_block: body.block_id(),
            captures: captures.into_boxed_slice(),
            regex,
            text_slot,
            pattern_slots: pattern_slots.into_boxed_slice(),
            method_span,
        })
    }
}

impl FullProgram {
    pub(in crate::runtime::eval) fn scalar_function_plan(&self, function_index: usize) -> Option<&ScalarBodyPlan> {
        let sites = self.store.scalar_calls.get_or_init(|| {
            ScalarCallSites::from_tags(&self.store.tags, self.store.functions.len())
        });
        sites.functions.get(function_index)?
            .get_or_init(|| ScalarBodyPlan::prepare_ground(self, function_index).map(Arc::new))
            .as_deref()
    }

    fn scalar_body_plan_shared(&self, function_index: usize) -> Option<Arc<ScalarBodyPlan>> {
        let sites = self.store.scalar_calls.get_or_init(|| {
            ScalarCallSites::from_tags(&self.store.tags, self.store.functions.len())
        });
        sites.functions.get(function_index)?
            .get_or_init(|| ScalarBodyPlan::prepare_ground(self, function_index).map(Arc::new))
            .clone()
    }
}

impl FullExecution<'_> {
    #[inline]
    pub(in crate::runtime::eval) fn scalar_call(&self, instruction: u32) -> Option<&ScalarCall> {
        let store = self.store();
        let sites = store.scalar_calls.get_or_init(|| {
            ScalarCallSites::from_tags(&store.tags, store.functions.len())
        });
        let idx = sites.sites.binary_search_by_key(&instruction, |&(id, _)| id).ok()?;
        sites.sites[idx].1.get_or_init(|| ScalarCall::prepare(self, instruction).map(Box::new)).as_deref()
    }

    #[inline]
    pub(in crate::runtime::eval) fn fast_callable_site(&self, instruction: u32) -> Option<&FastCallableSite> {
        let store = self.store();
        let sites = store.scalar_calls.get_or_init(|| {
            ScalarCallSites::from_tags(&store.tags, store.functions.len())
        });
        let idx = sites.callable_sites.binary_search_by_key(&instruction, |&(id, _)| id).ok()?;
        sites.callable_sites[idx].1.get_or_init(|| FastCallableSite::prepare(self, instruction).map(Box::new)).as_deref()
    }

    pub(in crate::runtime::eval) fn fast_pattern_if(&self, instruction: u32) -> Option<&FastPatternIf> {
        let store = self.store();
        let sites = store.fast_pattern_ifs.get_or_init(|| FastPatternIfSites::from_tags(&store.tags));
        sites.sites.get(&instruction)?.get_or_init(|| FastPatternIf::prepare(self, instruction).map(Box::new)).as_deref()
    }

    pub(in crate::runtime::eval) fn single_block_fast_pattern_if(&self, block_raw: u32) -> Option<&FastPatternIf> {
        let mut statements = self.statement_block_view(block_raw).ok()?;
        if statements.len() != 1 {
            return None;
        }
        let stmt = statements.next()?.ok()?.raw();
        self.fast_pattern_if(stmt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::eval::Evaluator;
    use crate::runtime::eval::indexed::full::noncompletion_tests::{checked_program, function_index};
    use crate::runtime::eval::indexed::full::tests::run_with_large_stack;
    use std::sync::Arc;

    const HELPERS: &str = r#"pure step(value: Int, offset: Int) -> Int { value * 2 + offset }
pure explicit(left: Int, right: Int) -> Int { return (left - 1) / right }
pure multi(value: Int) -> Int { let result = value * 2; return result }
pure generic(value) { value }
pure invoke(value: Int) -> Int { step(value, 1) }
pure invoke_err(value: Int) -> Int { explicit(value, 0) }
pure other(value: Int) -> Int { multi(value) + generic(value) }
pure bits_or(value: Int, mask: Int) -> Int { value.bit_or(mask) }
pure bits_and(value: Int, mask: Int) -> Int { value.bit_and(mask) }
pure word(value: Int, n: Int) -> Int { value.word_xor(-1).word_shr(n) }
pure forward(value) { generic(value) }
pure nonint(value: Str) -> Str { generic(value) }
"#;

    #[test]
    fn forwarded_scalar_arguments_at_capacity_use_both_evaluators() {
        run_with_large_stack(|| {
            for count in [MAX_PARAMETERS, MAX_PARAMETERS + 1] {
                let params = (0..count).map(|i| format!("p{i}: Int")).collect::<Vec<_>>().join(", ");
                let args = (0..count).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
                let last = count - 1;
                let source = format!(
                    "type F = pure({params}) -> Int\n\
                     pure target({params}) -> Int {{ p{last} }}\n\
                     pure apply(f: F) -> Int {{ f({args}) }}\n\
                     pure caller() -> Int {{ apply(target) }}\n"
                );
                let program = checked_program("forward-capacity.xsh", &source);
                let _symbols = program.symbol_owner().enter();
                let caller = program.function_view_at(function_index(&program, "caller")).unwrap();
                let execution = caller.execution().unwrap();
                let plan = execution.instruction_range.clone().find_map(|id| execution.scalar_call(id as u32));
                if count > MAX_PARAMETERS {
                    assert!(plan.is_none());
                    continue;
                }
                let plan = plan.unwrap();
                let input = plan.prepare_input(&program, &[]).unwrap().unwrap();
                let prepared = plan.evaluate_input(&program, input).unwrap();
                assert!(matches!(prepared, LoweredValue::Int(n) if n == last as i64));
                let direct = plan.evaluate_direct(&program, &[]).unwrap();
                assert!(matches!(direct, Some(LoweredValue::Int(n)) if n == last as i64));
            }
        });
    }

    #[test]
    fn rem_pow2_scalar_plan_keeps_the_source_step_limit() {
        run_with_large_stack(|| {
            // Each chain has n reads and n - 1 adds, plus four nodes for
            // the remainder, literal divisor, zero literal and comparison.
            for (terms, admitted) in [(14, true), (15, false)] {
                let dividend = std::iter::repeat_n("n", terms).collect::<Vec<_>>().join(" + ");
                let source = format!(
                    "pure check(n: Int) -> Bool {{ ({dividend}) % 2 == 0 }}\n\
                     pure caller(n: Int) -> Bool {{ check(n) }}\n"
                );
                let program = checked_program("rem-pow2-budget.xsh", &source);
                let _symbols = program.symbol_owner().enter();
                let caller = program.function_view_at(function_index(&program, "caller")).unwrap();
                let execution = caller.execution().unwrap();
                let plan = execution.instruction_range.clone().find_map(|id| execution.scalar_call(id as u32));
                assert_eq!(plan.is_some(), admitted, "dividend has {terms} terms");
                if let Some(plan) = plan {
                    let ScalarBodyKind::IntBool { ops, .. } = plan.body_kind() else {
                        panic!("expected scalar integer and Boolean operations");
                    };
                    assert!(ops.iter().any(|op| matches!(op, IntBoolOp::RemPow2IsZero { mask: 1, negate: false })));
                }
            }
        });
    }

    #[test]
    fn scalar_call_admits_ordinary_implicit_and_explicit_returns() {
        run_with_large_stack(|| {
            let program = checked_program("scalar-call-plan.xsh", HELPERS);
            let _symbols = program.symbol_owner().enter();
            let plans = |name| {
                let index = function_index(&program, name);
                let view = program.function_view_at(index).unwrap();
                let execution = view.execution().unwrap();
                program.store.function_instruction_range(index).unwrap()
                    .filter_map(|instruction| {
                        let plan = execution.scalar_call(instruction as u32)?;
                        Some(plan.evaluate(&[7, 1]))
                    })
                    .collect::<Vec<_>>()
            };
            let implicit = plans("invoke");
            assert_eq!(implicit.len(), 1);
            assert!(matches!(implicit[0], Ok(15)));
            let explicit = plans("invoke_err");
            assert_eq!(explicit.len(), 1);
            assert!(matches!(explicit[0], Ok(6)));
            let other = plans("other");
            assert_eq!(other.len(), 2);
            assert!(matches!(other[0], Ok(14)));
            assert!(matches!(other[1], Ok(7)));
            assert!(plans("forward").is_empty());
            assert!(plans("nonint").is_empty());
        });
    }

    #[test]
    fn scalar_call_admits_the_ordinary_integer_and_generic_loop_helpers() {
        run_with_large_stack(|| {
            for (source, generic, expected) in [
                (include_str!("../../../../../dev/performance/abstraction/inline-b.xsh"), false, 19),
                (include_str!("../../../../../dev/performance/abstraction/generic-b.xsh"), true, 9),
            ] {
                let program = checked_program("scalar-call-loop.xsh", source);
                let _symbols = program.symbol_owner().enter();
                let mut plans = 0;
                let mut calls = Vec::new();
                for step in 0..program.driver_step_count().unwrap() {
                    let execution = program.driver_step_view(step).unwrap().execution().unwrap();
                    for instruction in execution.instruction_range.clone() {
                        let instruction = instruction as u32;
                        if let Some(plan) = execution.scalar_call(instruction) {
                            assert_eq!(plan.applications.is_some(), generic);
                            assert!(plan.reads_slots());
                            assert!(matches!(plan.evaluate(&[9]), Ok(value) if value == expected));
                            plans += 1;
                        }
                        let (tag, payload) = execution.instruction_id(instruction).unwrap();
                        if matches!(tag, FullTag::ExprCall | FullTag::ExprDirectPureCall) {
                            let (ExprView::Call { function, args, .. } | ExprView::DirectPureCall { function, args, .. }) =
                                ExprView::decode(&execution, tag, payload).unwrap() else { unreachable!() };
                            let index = function.id.index();
                            let view = program.function_view_at(index).unwrap();
                            calls.push((tag, program.has_invocation(instruction), args.len(), view.header().unwrap()));
                            if generic {
                                let FullCallableContract::Scheme(scheme) = program.store.functions[index].contract
                                else { panic!("registered generic helper lost its scheme"); };
                                let callee = view.execution().unwrap();
                                let (body, _) = view.body(&callee).unwrap();
                                let statement = callee.statement_block_view_id(body).unwrap().next().unwrap().unwrap().raw();
                                assert!(callee.transfers_resource(statement), "erased identity has a conservative transfer fact");
                                assert!(prepare_scheme_scalar_invocation(&execution, instruction, index, scheme).is_some(),
                                    "the encoded generic invocation resolves to a closed Int projection");
                            }
                        }
                    }
                }
                assert_eq!(plans, 1, "the loop uses the scalar plan. Generic: {generic}. Calls: {calls:?}");
            }
        });
    }

    #[test]
    fn scalar_call_admits_extended_abstraction_helpers_and_respects_limit() {
        run_with_large_stack(|| {
            for (name, source, expected_plans) in [
                ("local-return", include_str!("../../../../../dev/performance/abstraction/local-return-b.xsh"), 1),
                ("boolean", include_str!("../../../../../dev/performance/abstraction/boolean-b.xsh"), 1),
                ("branch", include_str!("../../../../../dev/performance/abstraction/branch-b.xsh"), 1),
                ("nested", include_str!("../../../../../dev/performance/abstraction/nested-b.xsh"), 2),
                ("record", include_str!("../../../../../dev/performance/abstraction/record-b.xsh"), 1),
                ("record-return", include_str!("../../../../../dev/performance/abstraction/record-return-b.xsh"), 1),
                ("higher-order", include_str!("../../../../../dev/performance/abstraction/higher-order-b.xsh"), 1),
                ("constrained-a", include_str!("../../../../../dev/performance/abstraction/constrained-a.xsh"), 1),
                ("constrained-b", include_str!("../../../../../dev/performance/abstraction/constrained-b.xsh"), 1),
                ("at-limit", include_str!("../../../../../dev/performance/abstraction/at-limit-b.xsh"), 1),
                ("above-limit", include_str!("../../../../../dev/performance/abstraction/above-limit-b.xsh"), 0),
                ("stage", include_str!("../../../../../dev/performance/abstraction/stage-b.xsh"), 1),
            ] {
                let program = checked_program("scalar-call-extended.xsh", source);
                let _symbols = program.symbol_owner().enter();
                let mut plans = 0;
                for step in 0..program.driver_step_count().unwrap() {
                    let execution = program.driver_step_view(step).unwrap().execution().unwrap();
                    for instruction in execution.instruction_range.clone() {
                        if execution.scalar_call(instruction as u32).is_some() {
                            plans += 1;
                        }
                    }
                }
                for fn_idx in 0..program.store.functions.len() {
                    if let Some(view) = program.function_view_at(fn_idx)
                        && let Ok(execution) = view.execution()
                    {
                        for instruction in execution.instruction_range.clone() {
                            if execution.scalar_call(instruction as u32).is_some() {
                                plans += 1;
                            }
                        }
                    }
                }
                if plans != expected_plans {
                    let mut diag = Vec::new();
                    for step in 0..program.driver_step_count().unwrap() {
                        let execution = program.driver_step_view(step).unwrap().execution().unwrap();
                        for instruction in execution.instruction_range.clone() {
                            let instruction = instruction as u32;
                            let (tag, payload) = execution.instruction_id(instruction).unwrap();
                            if matches!(tag, FullTag::ExprDirectPureCall | FullTag::ExprCall) {
                                let (ExprView::DirectPureCall { function, .. } | ExprView::Call { function, .. }) =
                                    ExprView::decode(&execution, tag, payload).unwrap() else { unreachable!() };
                                let idx = function.id.index();
                                let view = program.function_view_at(idx).unwrap();
                                let callee = view.execution().unwrap();
                                let callee_tags: Vec<_> = callee.instruction_range.clone()
                                    .map(|i| callee.instruction_id(i as u32).unwrap().0)
                                    .collect();
                                let scheme_info = match program.store.functions[idx].contract {
                                    FullCallableContract::Scheme(id) => Some(*program.store.scheme(id).unwrap()),
                                    _ => None,
                                };
                                diag.push(format!("tag={tag:?} has_inv={} header={:?} scheme={:?} callee_tags={:?}",
                                    program.has_invocation(instruction), view.header().unwrap(), scheme_info, callee_tags));
                            }
                        }
                    }
                    assert_eq!(plans, expected_plans, "unexpected scalar plan count for {name}: {diag:?}");
                }
            }
        });
    }

    #[test]
    fn scalar_bitsets_reject_negative_operands_without_falling_back() {
        run_with_large_stack(|| {
            let program = checked_program("scalar-bitsets.xsh", HELPERS);
            let _symbols = program.symbol_owner().enter();
            for (name, method, expected) in [("bits_or", "bit_or", 7), ("bits_and", "bit_and", 1)] {
                let plan = program.scalar_function_plan(function_index(&program, name)).expect("scalar bitset plan");
                assert!(matches!(plan.evaluate_int_args(&[5, 3]).unwrap(), Some(LoweredValue::Int(n)) if n == expected));
                assert!(matches!(plan.evaluate_int_args(&[0, 0]).unwrap(), Some(LoweredValue::Int(0))));
                for args in [[-1, 0], [0, -1]] {
                    let err = plan.evaluate_int_args(&args).expect_err("negative operand");
                    assert_eq!(err.kind, "integer-bitset");
                    assert_eq!(err.message, "bitset methods require non-negative Int operands");
                    let span = err.span.expect("method span");
                    assert!(program.sources.span_text(span).unwrap().contains(method));
                }
            }
        });
    }

    #[test]
    fn scalar_call_matches_forced_frames_with_trace_and_coverage() {
        run_with_large_stack(|| {
            for (statement, expected_error) in [
                ("assert invoke(7) == 15", None),
                (r#"assert other(7) == 21
assert nonint("string") == "string"
assert forward(7) == 7
assert forward("string") == "string"
let unsigned: UInt = 42
assert generic(unsigned) == unsigned
let payload: Result[Int, Str] = Err("kept")
assert generic(payload) == payload"#, None),
                ("assert bits_or(0, 0) == 0
assert bits_and(0, 7) == 0
assert bits_or(5, 3) == 7
assert bits_and(5, 3) == 1", None),
                ("let _ = bits_or(-1, 0)", Some("integer-bitset")),
                ("let _ = bits_or(0, -1)", Some("integer-bitset")),
                ("let _ = bits_and(-1, 0)", Some("integer-bitset")),
                ("let _ = bits_and(0, -1)", Some("integer-bitset")),
                ("assert word(0, 1) == 9223372036854775807", None),
                ("let _ = word(-1, 64)", Some("integer-bitset")),
                ("let _ = word(0, -1)", Some("integer-bitset")),
                ("let _ = invoke_err(7)", Some("division-by-zero")),
                ("let _ = invoke_err(-9223372036854775807 - 1)", Some("integer-overflow")),
            ] {
                let source = format!("{HELPERS}{statement}\n");
                let program = Arc::new(checked_program("scalar-call-observation.xsh", &source));
                let run = |force_frames| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                        .with_tracing()
                        .with_coverage();
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let evaluated = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                            .expect("indexed driver step")
                            .map(|_| ())
                    });
                    assert_eq!(evaluated.as_ref().err().map(|error| error.kind.as_str()), expected_error);
                    let error = evaluated.err().map(|error| (error.kind.clone(), error.message.clone(), error.span));
                    let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                        event.timing = Default::default();
                        event
                    }).collect::<Vec<_>>();
                    (error, evaluator.pending_traceback.clone(), trace)
                };
                let normal = run(false);
                assert_eq!(normal, run(true), "{statement}");
                assert!(normal.2.iter().any(|event| event.kind == crate::trace::TraceKind::PureEnter));
                assert!(normal.2.iter().any(|event| event.kind == crate::trace::TraceKind::CoverageStatement));
            }
        });
    }

    #[test]
    fn covered_speculative_short_circuits_keep_the_scalar_route() {
        use crate::runtime::eval::SiteKind;
        run_with_large_stack(|| {
            let helpers = r#"pure both(x: Int) -> Bool { x != 0 and 100 / x > 3 }
pure either(x: Int) -> Bool { x == 0 or 100 / x > 3 }
pure skipped(x: Int) -> Bool { x != 0 and 200 / x > 7 }
pure call_value(f: pure(x: Int) -> Bool, x: Int) -> Bool { f(x) }
pure pick(x: Int) -> Int { if x > 0 { x + 1 } else { x - 1 } }
pure prefix_nested(x: Int) -> Bool {
  let chosen = x != 0 and (x > 10 or 90 / x > 10)
  !chosen
}
pure int_local(x: Int) -> Int {
  let checked = x != 0 and (x > 11 or 90 / x > 10)
  let negated = !checked
  x + 7
}
pure nested_local(x: Int) -> Bool {
  let chosen = x != 0 and (x > 10 or 90 / x > 10)
  chosen
}
pure nested_int_local(x: Int) -> Int {
  let checked = x != 0 and (x > 11 or 90 / x > 10)
  x + 7
}
pure skip_nested(x: Int) -> Bool { x != 0 and (x > 99 or 300 / x > 55) }
pure terminal(x: Int) -> Int { if x != 0 and x > 3 { x + 1 } else { x - 1 } }
pure terminal_local(x: Int) -> Int {
  let gate = x != 0 and x > 3
  if gate { return x + 1 } else { return x - 1 }
}
pure inner(x: Int) -> Bool { x != 0 and 500 / x > 9 }
pure outer(x: Int) -> Bool { inner(x) }
pure positive(x: Int) -> Bool { x > 0 }
pure direct(x: Int) -> Bool { positive(x) and positive(x - 1) }
pure nested_direct(x: Int) -> Bool { positive(x) or inner(x) }
pure never_called(x: Int) -> Bool { 333 / x > 1 }
pure skip_call(x: Int) -> Bool { x == 0 or never_called(x) }
"#;
            let source = format!("{helpers}{}", r#"
for x in [0, 2, 50] {
  assert both(x) == (x == 2)
  assert either(x) == (x != 50)
  assert prefix_nested(x) == (x == 0)
  assert int_local(x) == x + 7
  assert nested_local(x) == (x != 0)
  assert nested_int_local(x) == x + 7
}
assert call_value(both, 2)
assert !skipped(0)
assert !skip_nested(0)
assert pick(2) == 3
assert terminal(0) == -1
assert terminal(50) == 51
assert terminal_local(0) == -1
assert terminal_local(50) == 51
assert !outer(0)
assert outer(2)
assert !direct(0)
assert !direct(1)
assert direct(2)
assert nested_direct(2)
assert !nested_direct(0)
assert skip_call(0)
"#);
            let program = Arc::new(checked_program("covered-short-circuit.xsh", &source));
            let run = |force_frames, coverage| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_profiling();
                if coverage { evaluator = evaluator.with_coverage(); }
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").expect("covered scalar result");
                }
                let mut profile = *evaluator.profile.take().expect("profile state");
                profile.finish();
                let sites = profile.sites.iter().filter(|site| site.key.kind == SiteKind::Pure)
                    .filter_map(|site| {
                        let definition = evaluator.sources.span_text(site.key.definition?)?;
                        Some((definition.to_owned(), site.calls, site.scalar_plan_calls))
                    }).collect::<Vec<_>>();
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                (trace, sites)
            };
            let frames = run(true, true);
            let covered = run(false, true);
            let plain = run(false, false);
            assert_eq!(covered.0, frames.0);
            // Profile-only still receives ordinary call attribution but no
            // coverage records from the retained observed micro-ops.
            assert!(plain.0.iter().all(|event| !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })));
            let route = |sites: &[(String, u64, u64)], name: &str| sites.iter()
                .filter(|(definition, _, _)| definition.starts_with(&format!("pure {name}(")))
                .fold((0, 0), |(calls, scalar), (_, c, s)| (calls + c, scalar + s));
            for (name, minimum) in [("both", 3), ("either", 3), ("skipped", 1), ("nested_local", 3), ("nested_int_local", 3), ("skip_nested", 1), ("inner", 2), ("pick", 1), ("terminal", 2), ("terminal_local", 2)] {
                let (calls, scalar) = route(&covered.1, name);
                assert!(calls >= minimum && scalar == calls, "{name}: {calls}/{scalar}");
                assert_eq!(route(&plain.1, name), (calls, scalar));
                assert_eq!(route(&frames.1, name), (calls, 0));
            }
            // Negating a Bool local lowers to an ordinary IfExpr. Its raw
            // arms now retain their selection coverage on the scalar plan.
            for (name, calls) in [("prefix_nested", 3), ("int_local", 3)] {
                assert_eq!(route(&covered.1, name), (calls, calls), "{name}");
                assert_eq!(route(&frames.1, name), (calls, 0));
                assert_eq!(route(&plain.1, name), (calls, calls));
            }
            for (name, calls) in [("outer", 2), ("direct", 3), ("nested_direct", 2), ("skip_call", 1)] {
                assert_eq!(route(&covered.1, name), (calls, calls), "{name}");
                assert_eq!(route(&frames.1, name), (calls, 0));
                assert_eq!(route(&plain.1, name), (calls, calls));
            }
            for sites in [&plain.1, &covered.1, &frames.1] {
                assert_eq!(route(sites, "never_called"), (0, 0));
            }
            assert_eq!(route(&covered.1, "positive"), (7, 7));
            assert_eq!(route(&frames.1, "positive"), (7, 0));
            assert_eq!(route(&plain.1, "positive"), (7, 7));
            let skipped_call = covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: Some(_) } = &event.payload else { return None; };
                (program.sources.span_text(event.source_span?)? == "never_called(x)").then_some(*count)
            }).collect::<Vec<_>>();
            assert_eq!(skipped_call, [0, 0], "skipped call operand declares both outcomes");
            assert!(!covered.0.iter().any(|event| event.source_span
                .and_then(|span| program.sources.span_text(span)) == Some("333 / x > 1")),
                "a skipped inline callee declares no statements");
            let decisions = covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: Some(outcome) } = &event.payload else { return None; };
                let text = program.sources.span_text(event.source_span?)?;
                (text == "200 / x > 7").then_some((outcome.clone(), *count))
            }).collect::<Vec<_>>();
            assert_eq!(decisions.len(), 2, "skipped right operand must still declare both outcomes");
            assert!(decisions.iter().all(|(_, count)| *count == 0));
            let nested_decisions = covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: Some(_) } = &event.payload else { return None; };
                let text = program.sources.span_text(event.source_span?)?;
                Some((text, *count))
            }).collect::<Vec<_>>();
            let nested_right = nested_decisions.iter().filter(|(text, _)| *text == "x > 99 or 300 / x > 55").collect::<Vec<_>>();
            assert_eq!(nested_right.len(), 2, "outer right operand declares its own outcomes");
            assert!(nested_right.iter().all(|(_, count)| *count == 0));
            assert!(!nested_decisions.iter().any(|(text, _)| matches!(*text, "x > 99" | "300 / x > 55")),
                "an unentered nested branch must not even register its operands");
        });
    }

    #[test]
    fn covered_terminal_if_records_only_selected_statements() {
        use crate::runtime::eval::SiteKind;
        run_with_large_stack(|| {
            let source = r#"pure choose(x: Int) -> Int {
  let y = x + 1
  if y > 2 { return y * 2 } else if y == 1 { return 5 } else { return y - 1 }
}
pure skip_later(x: Int) -> Int {
  if x > 0 { return x + 1 } else if x != 0 and 100 / x > 3 { return 7 } else { return x - 1 }
}
pure never_later(x: Int) -> Int {
  if x > 0 { return 11 } else if x != 0 and 333 / x > 19 { return 29 } else { return 22 }
}
pure bool_const(x: Int) -> Bool {
  if x > 0 { return true } else { return false }
}
pure bool_implicit(x: Int) -> Bool {
  if x > 0 { x == 2 } else { x == 0 }
}
pure equal_locals(x: Int) -> Int {
  let a = x > 0
  let b = x < 5
  if a == b { return x + 17 } else { return x - 17 }
}
pure ineligible_bool(x: Int) -> Bool {
  if x != 0 and 100 / x > 3 { return true } else { return false }
}
pure ineligible_first(x: Int) -> Int {
  if x != 0 and 100 / x > 3 { return x + 1 } else { return x - 1 }
}
pure expression_if(x: Int) -> Int {
  let y = if x > 0 { x + 1 } else { x - 1 }
  y + 7
}
for x in [-1, 0, 2, 50] {
  assert choose(x) == (if x > 1 { (x + 1) * 2 } else if x == 0 { 5 } else { x })
  assert skip_later(x) == (if x > 0 { x + 1 } else { x - 1 })
  assert bool_const(x) == (x > 0)
  assert bool_implicit(x) == (x == 0 or x == 2)
  assert equal_locals(x) == (if x == 2 { x + 17 } else { x - 17 })
  assert ineligible_bool(x) == (x == 2)
  assert ineligible_first(x) == (if x == 2 { x + 1 } else { x - 1 })
  assert expression_if(x) == (if x > 0 { x + 8 } else { x + 6 })
}
assert never_later(1) == 11
"#;
            let program = Arc::new(checked_program("covered-terminal-if.xsh", source));
            let _symbols = program.symbol_owner().enter();
            // Observe only the ordinary checked rows produced by source. Do
            // not synthesize a terminal block or claim an implicit source
            // tail necessarily stays Value after completion lowering.
            for name in ["choose", "bool_const", "bool_implicit", "equal_locals"] {
                let index = function_index(&program, name);
                let view = program.function_view_at(index).unwrap();
                let callee = view.execution().unwrap();
                let (body, _) = view.body(&callee).unwrap();
                let tail = callee.statement_block_view_id(body).unwrap().last().unwrap().unwrap().raw();
                let (tag, payload) = callee.instruction_id(tail).unwrap();
                let block_tag = |block: super::super::decode::ListView<'_, crate::runtime::eval::BuildStmtId>| {
                    assert_eq!(block.len(), 1);
                    let stmt = block.clone().next().unwrap().unwrap().raw();
                    let (tag, payload) = callee.instruction_id(stmt).unwrap();
                    assert!(matches!(StmtView::decode(&callee, tag, payload).unwrap(), StmtView::Return { .. } | StmtView::Value { .. }));
                    tag
                };
                let mut body_tags = Vec::new();
                match StmtView::decode(&callee, tag, payload).unwrap() {
                    StmtView::If { branches, else_body: Some(else_body) } => {
                        for branch in branches { body_tags.push(block_tag(branch.unwrap().1)); }
                        body_tags.push(block_tag(else_body));
                    }
                    StmtView::IfBool { branches, else_body: Some(else_body) } => {
                        for branch in branches { body_tags.push(block_tag(branch.unwrap().1)); }
                        body_tags.push(block_tag(else_body));
                    }
                    _ => panic!("{name} did not lower to an ordinary terminal if"),
                }
                assert!(body_tags.len() >= 2);
                eprintln!("ordinary terminal if {name}: {tag:?}, branches {body_tags:?}");
            }
            let run = |force_frames, coverage| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_profiling();
                if coverage { evaluator = evaluator.with_coverage(); }
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").expect("covered terminal if result");
                }
                let mut profile = *evaluator.profile.take().expect("profile state");
                profile.finish();
                let sites = profile.sites.iter().filter(|site| site.key.kind == SiteKind::Pure)
                    .filter_map(|site| {
                        let definition = evaluator.sources.span_text(site.key.definition?)?;
                        Some((definition.to_owned(), site.calls, site.scalar_plan_calls))
                    }).collect::<Vec<_>>();
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                (trace, sites)
            };
            let frames = run(true, true);
            let covered = run(false, true);
            let plain = run(false, false);
            assert_eq!(covered.0, frames.0);
            assert!(plain.0.iter().all(|event| !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })));
            let route = |sites: &[(String, u64, u64)], name: &str| sites.iter()
                .filter(|(definition, _, _)| definition.starts_with(&format!("pure {name}(")))
                .fold((0, 0), |(calls, scalar), (_, c, s)| (calls + c, scalar + s));
            for (name, calls) in [("choose", 4), ("skip_later", 4), ("never_later", 1), ("bool_const", 4), ("bool_implicit", 4), ("equal_locals", 4)] {
                assert_eq!(route(&covered.1, name), (calls, calls), "{name}");
                assert_eq!(route(&plain.1, name), (calls, calls));
                assert_eq!(route(&frames.1, name), (calls, 0));
            }
            // These fixture shapes have no existing plain scalar plan.
            for name in ["ineligible_bool", "ineligible_first"] {
                assert_eq!(route(&plain.1, name), (4, 0), "{name}");
                assert_eq!(route(&covered.1, name), (4, 0));
                assert_eq!(route(&frames.1, name), (4, 0));
            }
            // The separate generic IfExpr also retains the observed plan.
            assert_eq!(route(&plain.1, "expression_if"), (4, 4));
            assert_eq!(route(&covered.1, "expression_if"), (4, 4));
            assert_eq!(route(&frames.1, "expression_if"), (4, 0));
            let hits = covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome } = &event.payload else { return None; };
                Some((program.sources.span_text(event.source_span?)?, outcome.as_deref(), *count))
            }).collect::<Vec<_>>();
            let select = |text: &str, outcome: &str, count| {
                assert!(hits.iter().any(|(span, arm, hits)| *span == text && *arm == Some(outcome) && *hits == count), "{text}:{outcome}:{count}");
            };
            let multi = "if y > 2 { return y * 2 } else if y == 1 { return 5 } else { return y - 1 }";
            for (arm, count) in [("if:arm:0", 2), ("if:arm:1", 1), ("if:else", 1)] { select(multi, arm, count); }
            let later = "if x > 0 { return x + 1 } else if x != 0 and 100 / x > 3 { return 7 } else { return x - 1 }";
            for (arm, count) in [("if:arm:0", 2), ("if:arm:1", 0), ("if:else", 2)] { select(later, arm, count); }
            let first = "if x > 0 { return 11 } else if x != 0 and 333 / x > 19 { return 29 } else { return 22 }";
            for (arm, count) in [("if:arm:0", 1), ("if:arm:1", 0), ("if:else", 0)] { select(first, arm, count); }
            let bool_const = "if x > 0 { return true } else { return false }";
            for (arm, count) in [("if:arm:0", 2), ("if:else", 2)] { select(bool_const, arm, count); }
            let bool_implicit = "if x > 0 { x == 2 } else { x == 0 }";
            for (arm, count) in [("if:arm:0", 2), ("if:else", 2)] { select(bool_implicit, arm, count); }
            let equal_locals = "if a == b { return x + 17 } else { return x - 17 }";
            for (arm, count) in [("if:arm:0", 1), ("if:else", 3)] { select(equal_locals, arm, count); }
            for (stmt, count) in [("return y * 2", 2), ("return 5", 1), ("return y - 1", 1), ("return 11", 1),
                ("return true", 2), ("return false", 2), ("x == 2", 2), ("x == 0", 2), ("return x + 17", 1), ("return x - 17", 3)] {
                assert!(hits.contains(&(stmt, None, count)), "selected statement {stmt}");
            }
            assert!(!hits.iter().any(|(text, _, _)| matches!(*text, "return 29" | "return 22" | "333 / x > 19")));
            let unentered = "x != 0 and 333 / x > 19";
            let start = source.find(unentered).expect("unentered condition source");
            let end = start + unentered.len();
            assert!(!covered.0.iter().any(|event| {
                matches!(&event.payload, crate::trace::TracePayload::Coverage { outcome: Some(_), .. })
                    && event.source_span.is_some_and(|span| span.start() >= start && span.end() <= end)
            }), "do not even declare either operand of the unentered later condition");
        });
    }

    #[test]
    fn covered_terminal_if_discards_speculative_selection_on_error() {
        run_with_large_stack(|| {
            let cases = [
                ("pure fault(x: Int) -> Int {\n  let y = x + 1\n  if y > 1 { return 5 } else if 100 / x > 1 { return 7 } else { return 8 }\n}\nprint fault(0)\nprint \"unreached\"\n", None),
                ("pure fault(x: Int) -> Int {\n  let y = x + 1\n  if y > 0 { return 100 / x } else { return 8 }\n}\nprint fault(0)\nprint \"unreached\"\n", Some("if:arm:0")),
                ("pure fault(x: Int) -> Int {\n  let y = x + 1\n  if y > 1 { return 5 } else { return 100 / x }\n}\nprint fault(0)\nprint \"unreached\"\n", Some("if:else")),
            ];
            for (source, selected) in cases {
                let program = Arc::new(checked_program("covered-terminal-if-error.xsh", source));
                let _symbols = program.symbol_owner().enter();
                // Prove this checked source really admits the failing
                // speculative plan, and exercise the actual observer
                // transaction before the end-to-end frame-retry comparison.
                let mut attempted = 0;
                for step in 0..program.driver_step_count().unwrap() {
                    let caller = program.driver_step_view(step).unwrap().execution().unwrap();
                    for instruction in caller.instruction_range.clone() {
                        let Some(plan) = caller.scalar_call(instruction as u32) else { continue; };
                        let definition = program.sources.span_text(plan.definition_span).unwrap();
                        if !definition.starts_with("pure fault(") { continue; }
                        assert!(!plan.needs_frame_for_observation, "the failing plan must actually be eligible");
                        let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                            .with_tracing().with_coverage();
                        // The real scalar entry permits an immutable, checked
                        // script-argument capture. The source's empty argument
                        // list must satisfy that same word check; this proof
                        // admits no other capture.
                        assert!(plan.header.captures.is_empty()
                            || plan.header.script_argument_word.is_some_and(|word| evaluator.script_arguments.matches_word(word)),
                            "the actual scalar capture precondition must hold");
                        let site = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: plan.call_span };
                        let result = evaluator.observe_scalar_plan(
                            caller.sources(), site, (plan.statement_spans(), plan.needs_frame_for_observation), |recorder| {
                                attempted += 1;
                                let result = plan.evaluate_direct_observed(caller.program(), &[], recorder);
                                assert_eq!(result.as_ref().expect_err("the speculative plan divides by zero").kind, "division-by-zero");
                                let events = recorder.coverage_events();
                                if let Some(selected) = selected {
                                    let ordinal = if selected == "if:arm:0" { 0 } else { 1 };
                                    let selections = events.iter().filter_map(|event| match event {
                                        crate::runtime::eval::profile::ScalarCoverageEvent::IfSelection { span, branches, selected } =>
                                            Some((program.sources.span_text(*span).unwrap(), *branches, *selected)),
                                        _ => None,
                                    }).collect::<Vec<_>>();
                                    assert_eq!(selections.len(), 1);
                                    assert!(selections[0].0.starts_with("if y"));
                                    assert_eq!((selections[0].1, selections[0].2), (1, ordinal));
                                    assert!(events.iter().any(|event| matches!(event,
                                        crate::runtime::eval::profile::ScalarCoverageEvent::Statement(span)
                                            if program.sources.span_text(*span) == Some("return 100 / x"))));
                                } else {
                                    assert!(events.is_empty(), "the condition failed before selection");
                                }
                                result
                            },
                        );
                        assert_eq!(result.expect_err("observer returns the speculative error").kind, "division-by-zero");
                        assert!(evaluator.take_trace_events().iter().all(|event|
                            !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })
                                && !matches!(event.kind, crate::trace::TraceKind::PureEnter | crate::trace::TraceKind::PureExit)),
                            "failed speculation must not publish any of its events");
                    }
                }
                assert_eq!(attempted, 1, "exercise exactly the failing source call");
                let run = |force_frames| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_tracing().with_coverage();
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let evaluated = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                            .expect("indexed driver step").map(|_| ())
                    });
                    let error = evaluated.expect_err("conditional division fails");
                    assert_eq!(error.kind, "division-by-zero");
                    let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                        event.timing = Default::default();
                        event
                    }).collect::<Vec<_>>();
                    ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
                };
                let frames = run(true);
                assert_eq!(run(false), frames, "{source}");
                let hits = frames.2.iter().filter_map(|event| {
                    let crate::trace::TracePayload::Coverage { count, outcome } = &event.payload else { return None; };
                    Some((program.sources.span_text(event.source_span?)?, outcome.as_deref(), *count))
                }).collect::<Vec<_>>();
                let choices = hits.iter().filter_map(|(text, arm, count)| {
                    arm.filter(|arm| text.starts_with("if y") && arm.starts_with("if:")).map(|arm| (arm, *count))
                }).collect::<Vec<_>>();
                if let Some(selected) = selected {
                    assert_eq!(choices.len(), 2);
                    assert!(choices.contains(&(selected, 1)));
                    assert!(choices.iter().any(|(arm, count)| *arm != selected && *count == 0));
                    assert!(hits.contains(&("return 100 / x", None, 1)));
                } else {
                    assert!(choices.is_empty());
                }
                assert!(!hits.iter().any(|(text, _, _)| matches!(*text, "return 5" | "return 7" | "return 8") || text.contains("print \"unreached\"")));
            }
        });
    }

    #[test]
    fn covered_if_expression_records_selected_value_statements() {
        use crate::runtime::eval::SiteKind;
        run_with_large_stack(|| {
            let source = r#"pure multi(x: Int) -> Int {
  let y = if x > 0 { x + 1 } else if x == 0 { 5 } else { x - 1 }
  y + 7
}
pure bool_value(x: Int) -> Bool {
  let y = if x > 0 { x == 2 } else { x == 0 }
  y
}
pure skip_later(x: Int) -> Int {
  let y = if x > 0 { 11 } else if x != 0 and 100 / x > 3 { 29 } else { 22 }
  y + 7
}
pure masked_arm(x: Int) -> Int {
  let y = if x == 0 { 31 } else { 100 / x }
  y + 1
}
pure nested(x: Int) -> Int {
  let y = if x > 0 { if x > 3 { 17 } else { 18 } } else { 19 }
  y + 1
}
pure inner(x: Int) -> Int { x + 3 }
pure nested_call(x: Int) -> Int {
  let y = if x > 0 { inner(x) } else { 8 }
  y + 1
}
pure method_call(x: Int) -> Int {
  let y = if x > 0 { x.bit_or(4) } else { 8 }
  y + 1
}
pure terminal_mix(x: Int) -> Int {
  let chosen = x > 0
  let negated = !chosen
  if negated { return 11 } else { return 12 }
}
pure terminal_call(x: Int) -> Int {
  if x > 0 { return inner(x) } else { return x - 3 }
}
pure terminal_method(x: Int) -> Int {
  if x > 0 { return inner(x).bit_or(4) } else { return x - 3 }
}
pure extra_value_block(x: Int) -> Int {
  let y = if x > 0 { let a = x + 1; a } else { 5 }
  y + 7
}
for x in [-1, 0, 2, 50] {
  print multi(x)
  print bool_value(x)
  print nested(x)
  print nested_call(x)
  print method_call(x)
  print terminal_mix(x)
  print extra_value_block(x)
}
print skip_later(1)
print masked_arm(0)
assert terminal_call(2) == 5
assert terminal_call(0) == -3
assert terminal_method(2) == 5
assert terminal_method(0) == -3
"#;
            let program = Arc::new(checked_program("covered-if-expression.xsh", source));
            let run = |force_frames, coverage| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_profiling();
                if coverage { evaluator = evaluator.with_coverage(); }
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").expect("covered if expression result");
                }
                let mut profile = *evaluator.profile.take().expect("profile state");
                profile.finish();
                let sites = profile.sites.iter().filter(|site| site.key.kind == SiteKind::Pure)
                    .filter_map(|site| {
                        let definition = evaluator.sources.span_text(site.key.definition?)?;
                        Some((definition.to_owned(), site.calls, site.scalar_plan_calls))
                    }).collect::<Vec<_>>();
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                (trace, sites, evaluator.stdout.clone(), evaluator.stderr.clone())
            };
            let frames = run(true, true);
            let covered = run(false, true);
            let plain = run(false, false);
            assert_eq!(covered.0, frames.0);
            let stdout = b"5\nfalse\n20\n9\n9\n11\n12\n12\ntrue\n20\n9\n9\n11\n12\n10\ntrue\n19\n6\n7\n12\n10\n58\nfalse\n18\n54\n55\n12\n58\n18\n32\n";
            for run in [&plain, &covered, &frames] {
                assert_eq!(run.2.as_slice(), stdout);
                assert!(run.3.is_empty());
            }
            assert!(plain.0.iter().all(|event| !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })));
            let route = |sites: &[(String, u64, u64)], name: &str| sites.iter()
                .filter(|(definition, _, _)| definition.starts_with(&format!("pure {name}(")))
                .fold((0, 0), |(calls, scalar), (_, c, s)| (calls + c, scalar + s));
            for (name, calls) in [("multi", 4), ("bool_value", 4), ("nested", 4), ("skip_later", 1), ("masked_arm", 1)] {
                assert_eq!(route(&plain.1, name), (calls, calls));
                assert_eq!(route(&covered.1, name), (calls, calls), "{name}");
                assert_eq!(route(&frames.1, name), (calls, 0));
            }
            for name in ["terminal_call", "terminal_method"] {
                assert_eq!(route(&plain.1, name), (2, 2));
                assert_eq!(route(&covered.1, name), (2, 2), "{name}");
                assert_eq!(route(&frames.1, name), (2, 0));
            }
            for name in ["nested_call", "method_call", "terminal_mix"] {
                assert_eq!(route(&plain.1, name), (4, 4), "{name}");
                assert_eq!(route(&covered.1, name), (4, 4), "{name}");
                assert_eq!(route(&frames.1, name), (4, 0));
            }
            for sites in [&plain.1, &covered.1, &frames.1] {
                assert_eq!(route(sites, "extra_value_block"), (4, 0));
            }
            let hits = covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome } = &event.payload else { return None; };
                let span = event.source_span?;
                Some((program.sources.span_text(span)?, outcome.as_deref(), *count))
            }).collect::<Vec<_>>();
            let multi = "if x > 0 { x + 1 } else if x == 0 { 5 } else { x - 1 }";
            let bool_value = "if x > 0 { x == 2 } else { x == 0 }";
            let nested = "if x > 0 { if x > 3 { 17 } else { 18 } } else { 19 }";
            let inner = "if x > 3 { 17 } else { 18 }";
            let never = "if x > 0 { 11 } else if x != 0 and 100 / x > 3 { 29 } else { 22 }";
            let masked = "if x == 0 { 31 } else { 100 / x }";
            for (text, arm, count) in [(multi, "if:arm:0", 2), (multi, "if:arm:1", 1), (multi, "if:else", 1),
                (bool_value, "if:arm:0", 2), (bool_value, "if:else", 2), (nested, "if:arm:0", 2), (nested, "if:else", 2),
                (inner, "if:arm:0", 1), (inner, "if:else", 1), (never, "if:arm:0", 1), (never, "if:arm:1", 0), (never, "if:else", 0), (masked, "if:arm:0", 1), (masked, "if:else", 0)] {
                assert!(hits.contains(&(text, Some(arm), count)), "{text}: {arm} {count}");
            }
            for (statement, count) in [("x + 1", 2), ("5", 1), ("x - 1", 1), ("x == 2", 2), ("x == 0", 2),
                (inner, 2), ("17", 1), ("18", 1), ("19", 2), ("11", 1), ("31", 1)] {
                assert!(hits.contains(&(statement, None, count)), "{statement}: {count}");
            }
            assert!(!hits.iter().any(|(text, _, _)| matches!(*text, "29" | "22" | "100 / x > 3" | "100 / x")));
            let condition = "x != 0 and 100 / x > 3";
            let start = source.find(condition).expect("unentered condition source");
            let end = start + condition.len();
            assert!(!covered.0.iter().any(|event| {
                matches!(&event.payload, crate::trace::TracePayload::Coverage { outcome: Some(_), .. })
                    && event.source_span.is_some_and(|span| span.start() >= start && span.end() <= end)
            }));
        });
    }

    #[test]
    fn covered_if_expression_discards_speculative_selection_on_error() {
        run_with_large_stack(|| {
            let cases = [
                ("pure fault(x: Int) -> Int {\n  let y = x + 1\n  let chosen = if y > 1 { 5 } else if 100 / x > 1 { 7 } else { 8 }\n  chosen + 1\n}\nprint fault(0)\nprint \"unreached\"\n", None),
                ("pure fault(x: Int) -> Int {\n  let y = x + 1\n  let chosen = if y > 0 { 100 / x } else { 8 }\n  chosen + 1\n}\nprint fault(0)\nprint \"unreached\"\n", Some("if:arm:0")),
                ("pure fault(x: Int) -> Int {\n  let y = x + 1\n  let chosen = if y > 1 { 5 } else { 100 / x }\n  chosen + 1\n}\nprint fault(0)\nprint \"unreached\"\n", Some("if:else")),
            ];
            for (source, selected) in cases {
                let program = Arc::new(checked_program("covered-if-expression-error.xsh", source));
                let _symbols = program.symbol_owner().enter();
                // Prove this checked source really admits the failing
                // speculative plan, and exercise the actual observer
                // transaction before the end-to-end frame-retry comparison.
                let mut attempted = 0;
                for step in 0..program.driver_step_count().unwrap() {
                    let caller = program.driver_step_view(step).unwrap().execution().unwrap();
                    for instruction in caller.instruction_range.clone() {
                        let Some(plan) = caller.scalar_call(instruction as u32) else { continue; };
                        let definition = program.sources.span_text(plan.definition_span).unwrap();
                        if !definition.starts_with("pure fault(") { continue; }
                        assert!(!plan.needs_frame_for_observation, "the failing plan must actually be eligible");
                        let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                            .with_tracing().with_coverage();
                        // The real scalar entry permits an immutable, checked
                        // script-argument capture. The source's empty argument
                        // list must satisfy that same word check; this proof
                        // admits no other capture.
                        assert!(plan.header.captures.is_empty()
                            || plan.header.script_argument_word.is_some_and(|word| evaluator.script_arguments.matches_word(word)),
                            "the actual scalar capture precondition must hold");
                        let site = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: plan.call_span };
                        let result = evaluator.observe_scalar_plan(
                            caller.sources(), site, (plan.statement_spans(), plan.needs_frame_for_observation), |recorder| {
                                attempted += 1;
                                let result = plan.evaluate_direct_observed(caller.program(), &[], recorder);
                                assert_eq!(result.as_ref().expect_err("the speculative plan divides by zero").kind, "division-by-zero");
                                let events = recorder.coverage_events();
                                if let Some(selected) = selected {
                                    let ordinal = if selected == "if:arm:0" { 0 } else { 1 };
                                    let selections = events.iter().filter_map(|event| match event {
                                        crate::runtime::eval::profile::ScalarCoverageEvent::IfSelection { span, branches, selected } =>
                                            Some((program.sources.span_text(*span).unwrap(), *branches, *selected)),
                                        _ => None,
                                    }).collect::<Vec<_>>();
                                    assert_eq!(selections.len(), 1);
                                    assert!(selections[0].0.starts_with("if y"));
                                    assert_eq!((selections[0].1, selections[0].2), (1, ordinal));
                                    assert!(events.iter().any(|event| matches!(event,
                                        crate::runtime::eval::profile::ScalarCoverageEvent::Statement(span)
                                            if program.sources.span_text(*span) == Some("100 / x"))));
                                } else {
                                    assert!(events.is_empty(), "the condition failed before selection");
                                }
                                result
                            },
                        );
                        assert_eq!(result.expect_err("observer returns the speculative error").kind, "division-by-zero");
                        assert!(evaluator.take_trace_events().iter().all(|event|
                            !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })
                                && !matches!(event.kind, crate::trace::TraceKind::PureEnter | crate::trace::TraceKind::PureExit)),
                            "failed speculation must not publish any of its events");
                    }
                }
                assert_eq!(attempted, 1, "exercise exactly the failing source call");
                let run = |force_frames| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_tracing().with_coverage();
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let evaluated = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                            .expect("indexed driver step").map(|_| ())
                    });
                    let error = evaluated.expect_err("conditional division fails");
                    assert_eq!(error.kind, "division-by-zero");
                    let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                        event.timing = Default::default();
                        event
                    }).collect::<Vec<_>>();
                    ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
                };
                let frames = run(true);
                assert_eq!(run(false), frames, "{source}");
                let hits = frames.2.iter().filter_map(|event| {
                    let crate::trace::TracePayload::Coverage { count, outcome } = &event.payload else { return None; };
                    Some((program.sources.span_text(event.source_span?)?, outcome.as_deref(), *count))
                }).collect::<Vec<_>>();
                let choices = hits.iter().filter_map(|(text, arm, count)| {
                    arm.filter(|arm| text.starts_with("if y") && arm.starts_with("if:")).map(|arm| (arm, *count))
                }).collect::<Vec<_>>();
                if let Some(selected) = selected {
                    assert_eq!(choices.len(), 2);
                    assert!(choices.contains(&(selected, 1)));
                    assert!(choices.iter().any(|(arm, count)| *arm != selected && *count == 0));
                    assert!(hits.contains(&("100 / x", None, 1)));
                } else {
                    assert!(choices.is_empty());
                }
                assert!(!hits.iter().any(|(text, _, _)| matches!(*text, "5" | "7" | "8" | "chosen + 1\n") || text.contains("print \"unreached\"")));
            }
        });
    }

    #[test]
    fn failed_speculative_short_circuit_discards_coverage_before_frames() {
        run_with_large_stack(|| {
            let source = r#"pure fails(x: Int) -> Bool {
  let copied = x + 1
  let check = copied >= 1 and 100 / x > 3
  let never = check or false
  never
}
let _ = fails(0)
print "unreached"
"#;
            let program = Arc::new(checked_program("failed-covered-scalar.xsh", source));
            let run = |force_frames| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_tracing().with_coverage();
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                let evaluated = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").map(|_| ())
                });
                let error = evaluated.expect_err("right operand divides by zero");
                assert_eq!(error.kind, "division-by-zero");
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
            };
            let frames = run(true);
            assert_eq!(run(false), frames);
            let hits = frames.2.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome } = &event.payload else { return None; };
                Some((program.sources.span_text(event.source_span?)?, outcome.as_deref(), *count))
            }).collect::<Vec<_>>();
            assert!(hits.iter().any(|(text, outcome, count)| *text == "copied >= 1" && *outcome == Some("bool:true") && *count == 1));
            assert!(hits.iter().any(|(text, outcome, count)| *text == "100 / x > 3" && *outcome == Some("bool:true") && *count == 0));
            assert!(!hits.iter().any(|(text, _, count)| text.contains("let never") && *count > 0));
        });
    }

    #[test]
    fn speculative_short_circuit_left_overflow_and_negative_right_errors_are_once_only() {
        run_with_large_stack(|| {
            let cases = [
                ("pure left_overflow(x: Int) -> Bool { x - 1 < 0 and 17 / x > 0 }\nlet _ = left_overflow(-9223372036854775807 - 1)\nprint \"unreached\"\n",
                    "integer-overflow", "x - 1 < 0", (0, 0), "17 / x > 0"),
                ("pure negative(x: Int) -> Bool { x >= 0 or 77 / (x + 1) > 2 }\nlet _ = negative(-1)\nprint \"unreached\"\n",
                    "division-by-zero", "x >= 0", (1, 0), "77 / (x + 1) > 2"),
            ];
            for (source, kind, left, expected_left, right) in cases {
                let program = Arc::new(checked_program("scalar-covered-operand-error.xsh", source));
                let run = |force_frames| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_tracing().with_coverage();
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let evaluated = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                            .expect("indexed driver step").map(|_| ())
                    });
                    let error = evaluated.expect_err("operand failure");
                    assert_eq!(error.kind, kind);
                    let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                        event.timing = Default::default();
                        event
                    }).collect::<Vec<_>>();
                    ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
                };
                let frames = run(true);
                assert_eq!(run(false), frames, "{source}");
                let counts = |operand: &str, want: &str| {
                    let hits = frames.2.iter().filter_map(|event| {
                        let crate::trace::TracePayload::Coverage { count, outcome: Some(outcome) } = &event.payload else { return None; };
                        (program.sources.span_text(event.source_span?)? == operand && outcome == want).then_some(*count)
                    }).collect::<Vec<_>>();
                    assert_eq!(hits.len(), 1, "one registration for {operand}/{want}");
                    hits[0]
                };
                assert_eq!((counts(left, "bool:false"), counts(left, "bool:true")), expected_left);
                assert_eq!((counts(right, "bool:false"), counts(right, "bool:true")), (0, 0));
                assert!(!frames.2.iter().any(|event| {
                    matches!(&event.payload, crate::trace::TracePayload::Coverage { count, .. } if *count > 0)
                        && event.source_span.and_then(|span| program.sources.span_text(span)).is_some_and(|text| text.contains("print \"unreached\""))
                }));
            }
        });
    }

    #[test]
    fn covered_straight_line_inline_calls_keep_scalar_route() {
        use crate::runtime::eval::SiteKind;
        run_with_large_stack(|| {
            let source = r#"pure leaf(value: Int) -> Int {
  let bumped = value + 1
  bumped * 2
}
pure middle(value: Int) -> Int {
  let first = leaf(value)
  leaf(first)
}
pure outer_line(value: Int) -> Int {
  let result = middle(value)
  result + 3
}
pure predicate(value: Int) -> Bool { value > 0 }
pure bool_wrapper(value: Int) -> Bool { predicate(value) == true }
pure method_leaf(value: Int) -> Int { value + 1 }
pure mixed(value: Int) -> Int { method_leaf(value).bit_or(0) }
assert outer_line(3) == 21
assert outer_line(4) == 25
assert bool_wrapper(1) == true
assert bool_wrapper(-1) == false
assert mixed(3) == 4
"#;
            let program = Arc::new(checked_program("covered-inline-straight-line.xsh", source));
            let run = |force_frames, coverage| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_profiling();
                if coverage { evaluator = evaluator.with_coverage(); }
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").expect("checked scalar result");
                }
                let mut profile = *evaluator.profile.take().expect("profile state");
                profile.finish();
                let sites = profile.sites.iter().filter(|site| site.key.kind == SiteKind::Pure)
                    .filter_map(|site| {
                        let definition = evaluator.sources.span_text(site.key.definition?)?;
                        Some((definition.to_owned(), site.calls, site.scalar_plan_calls))
                    }).collect::<Vec<_>>();
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                (trace, sites)
            };
            let frames = run(true, true);
            let covered = run(false, true);
            let plain = run(false, false);
            assert_eq!(covered.0, frames.0);
            assert!(plain.0.iter().all(|event| !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })));
            let route = |sites: &[(String, u64, u64)], name: &str| sites.iter()
                .filter(|(definition, _, _)| definition.starts_with(&format!("pure {name}(")))
                .fold((0, 0), |(calls, scalar), (_, c, s)| (calls + c, scalar + s));
            for (name, calls) in [("outer_line", 2), ("middle", 2), ("leaf", 4), ("bool_wrapper", 2), ("predicate", 2)] {
                assert_eq!(route(&covered.1, name), (calls, calls), "{name}");
                assert_eq!(route(&plain.1, name), (calls, calls), "{name}");
                assert_eq!(route(&frames.1, name), (calls, 0), "{name}");
            }
            assert_eq!(route(&covered.1, "mixed"), (1, 1), "mixed call/method retains the observed scalar plan");
            assert_eq!(route(&plain.1, "mixed"), (1, 1));
            assert_eq!(route(&frames.1, "mixed"), (1, 0));
            let hits = |text: &str| covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: None } = &event.payload else { return None; };
                (program.sources.span_text(event.source_span?)?.trim() == text).then_some(*count)
            }).sum::<u64>();
            assert_eq!(hits("let bumped = value + 1"), 4);
            assert_eq!(hits("bumped * 2"), 4);
            assert_eq!(hits("let first = leaf(value)"), 2);
            assert_eq!(hits("leaf(first)"), 2);
        });
    }

    #[test]
    fn failed_covered_inline_call_discards_nested_hits_before_frames() {
        run_with_large_stack(|| {
            let source = r#"pure inner_fault(value: Int) -> Int {
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}
pure outer_fault(value: Int) -> Int {
  let first = value + 1
  let nested = inner_fault(value)
  nested + first
}
let _ = outer_fault(0)
print "unreached"
"#;
            let program = Arc::new(checked_program("covered-inline-call-fault.xsh", source));
            let _symbols = program.symbol_owner().enter();
            let mut attempted = 0;
            for step in 0..program.driver_step_count().unwrap() {
                let caller = program.driver_step_view(step).unwrap().execution().unwrap();
                for instruction in caller.instruction_range.clone() {
                    let Some(plan) = caller.scalar_call(instruction as u32) else { continue; };
                    if !program.sources.span_text(plan.definition_span).unwrap().starts_with("pure outer_fault(") { continue; }
                    assert!(!plan.needs_frame_for_observation);
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                        .with_tracing().with_coverage();
                    assert!(plan.header.captures.is_empty()
                        || plan.header.script_argument_word.is_some_and(|word| evaluator.script_arguments.matches_word(word)));
                    let site = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: plan.call_span };
                    let result = evaluator.observe_scalar_plan(
                        caller.sources(), site, (plan.statement_spans(), plan.needs_frame_for_observation), |recorder| {
                            attempted += 1;
                            let result = plan.evaluate_direct_observed(caller.program(), &[], recorder);
                            assert_eq!(result.as_ref().expect_err("nested divide by zero").kind, "division-by-zero");
                            let hits = recorder.coverage_events().iter().filter_map(|event| match event {
                                crate::runtime::eval::profile::ScalarCoverageEvent::Statement(span) =>
                                    program.sources.span_text(*span).map(str::trim),
                                _ => None,
                            }).collect::<Vec<_>>();
                            assert_eq!(hits, ["let before = value + 1", "let bad = before / value"]);
                            result
                        },
                    );
                    assert_eq!(result.expect_err("observer returns speculative fault").kind, "division-by-zero");
                    assert!(evaluator.take_trace_events().iter().all(|event|
                        !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })
                            && !matches!(event.kind, crate::trace::TraceKind::PureEnter | crate::trace::TraceKind::PureExit)));
                }
            }
            assert_eq!(attempted, 1);
            let run = |force_frames| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_coverage();
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                let result = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").map(|_| ())
                });
                let error = result.expect_err("nested division fails");
                assert_eq!(error.kind, "division-by-zero");
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
            };
            let frames = run(true);
            assert_eq!(run(false), frames);
            let hits = |text: &str| frames.2.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: None } = &event.payload else { return None; };
                (program.sources.span_text(event.source_span?)?.trim() == text).then_some(*count)
            }).sum::<u64>();
            assert_eq!(hits("let before = value + 1"), 1);
            assert_eq!(hits("let bad = before / value"), 1);
            assert_eq!(hits("let after = bad + 3"), 0);
            assert_eq!(hits("print \"unreached\""), 0);
        });
    }

    #[test]
    fn failed_covered_short_circuit_inline_call_discards_nested_hits_before_frames() {
        run_with_large_stack(|| {
            for argument_fails in [false, true] {
                let argument = if argument_fails { "100 / value" } else { "value" };
                let source = format!(r#"pure inner_fault(value: Int) -> Int {{
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}}
pure outer_fault(value: Int) -> Bool {{
  let first = value + 1
  let nested = first > 0 and inner_fault({argument}) > 0
  nested
}}
let _ = outer_fault(0)
print "unreached"
"#);
                let program = Arc::new(checked_program("covered-short-inline-call-fault.xsh", &source));
                let _symbols = program.symbol_owner().enter();
                let mut attempted = 0;
                for step in 0..program.driver_step_count().unwrap() {
                    let caller = program.driver_step_view(step).unwrap().execution().unwrap();
                    for instruction in caller.instruction_range.clone() {
                        let Some(plan) = caller.scalar_call(instruction as u32) else { continue; };
                        if !program.sources.span_text(plan.definition_span).unwrap().starts_with("pure outer_fault(") { continue; }
                        assert!(!plan.needs_frame_for_observation);
                        let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                            .with_tracing().with_coverage();
                        assert!(plan.header.captures.is_empty()
                            || plan.header.script_argument_word.is_some_and(|word| evaluator.script_arguments.matches_word(word)));
                        let site = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: plan.call_span };
                        let result = evaluator.observe_scalar_plan(
                            caller.sources(), site, (plan.statement_spans(), plan.needs_frame_for_observation), |recorder| {
                                attempted += 1;
                                let result = plan.evaluate_direct_observed(caller.program(), &[], recorder);
                                assert_eq!(result.as_ref().expect_err("nested divide by zero").kind, "division-by-zero");
                                let hits = recorder.coverage_events().iter().filter_map(|event| match event {
                                    crate::runtime::eval::profile::ScalarCoverageEvent::Statement(span) =>
                                        program.sources.span_text(*span).map(str::trim),
                                    _ => None,
                                }).collect::<Vec<_>>();
                                assert_eq!(recorder.calls().any(|(site, _)| matches!(site,
                                    Some(ScalarSite::Call(call)) if program.sources.span_text(call.definition_span)
                                        .is_some_and(|text| text.starts_with("pure inner_fault(")))), !argument_fails);
                                if argument_fails {
                                    assert!(hits.is_empty());
                                } else {
                                    assert_eq!(hits, ["let before = value + 1", "let bad = before / value"]);
                                }
                                assert!(recorder.coverage_events().iter().any(|event| matches!(event,
                                    crate::runtime::eval::profile::ScalarCoverageEvent::Bool(span, Some(true))
                                        if program.sources.span_text(*span) == Some("first > 0"))));
                                result
                            },
                        );
                        assert_eq!(result.expect_err("observer returns speculative fault").kind, "division-by-zero");
                        assert!(evaluator.take_trace_events().iter().all(|event|
                            !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })
                                && !matches!(event.kind, crate::trace::TraceKind::PureEnter | crate::trace::TraceKind::PureExit)));
                    }
                }
                assert_eq!(attempted, 1);
                let run = |force_frames| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                        .with_tracing().with_coverage();
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let result = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                            .expect("indexed driver step").map(|_| ())
                    });
                    let error = result.expect_err("nested division fails");
                    assert_eq!(error.kind, "division-by-zero");
                    let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                        event.timing = Default::default();
                        event
                    }).collect::<Vec<_>>();
                    ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
                };
                let frames = run(true);
                assert_eq!(run(false), frames);
                let hits = |text: &str| frames.2.iter().filter_map(|event| {
                    let crate::trace::TracePayload::Coverage { count, outcome: None } = &event.payload else { return None; };
                    (program.sources.span_text(event.source_span?)?.trim() == text).then_some(*count)
                }).sum::<u64>();
                assert_eq!(hits("let before = value + 1"), u64::from(!argument_fails));
                assert_eq!(hits("let bad = before / value"), u64::from(!argument_fails));
                assert_eq!(hits("let after = bad + 3"), 0);
                assert_eq!(hits("print \"unreached\""), 0);
            }
        });
    }

    #[test]
    fn failed_covered_mixed_decisions_discard_nested_events_before_frames() {
        run_with_large_stack(|| {
            for (body, argument_fails, method_fails) in [
                ("let nested = if first > 0 { inner_fault(value) } else { 8 }; nested", false, false),
                ("if first > 0 { return inner_fault(100 / value) } else { return 8 }", true, false),
                ("let nested = if first > 0 { (value - 1).bit_or(4) } else { 8 }; nested", false, true),
            ] {
                let expected_kind = if method_fails { "integer-bitset" } else { "division-by-zero" };
                let source = format!(r#"pure inner_fault(value: Int) -> Int {{
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}}
pure outer_fault(value: Int) -> Int {{
  let first = value + 1
  {body}
}}
let _ = outer_fault(0)
print "unreached"
"#);
                let program = Arc::new(checked_program("covered-mixed-decision-fault.xsh", &source));
                let _symbols = program.symbol_owner().enter();
                let mut attempted = 0;
                for step in 0..program.driver_step_count().unwrap() {
                    let caller = program.driver_step_view(step).unwrap().execution().unwrap();
                    for instruction in caller.instruction_range.clone() {
                        let Some(plan) = caller.scalar_call(instruction as u32) else { continue; };
                        if !program.sources.span_text(plan.definition_span).unwrap().starts_with("pure outer_fault(") { continue; }
                        assert!(!plan.needs_frame_for_observation);
                        let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                            .with_tracing().with_coverage();
                        assert!(plan.header.captures.is_empty()
                            || plan.header.script_argument_word.is_some_and(|word| evaluator.script_arguments.matches_word(word)));
                        let site = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: plan.call_span };
                        let result = evaluator.observe_scalar_plan(
                            caller.sources(), site, (plan.statement_spans(), plan.needs_frame_for_observation), |recorder| {
                                attempted += 1;
                                let result = plan.evaluate_direct_observed(caller.program(), &[], recorder);
                                assert_eq!(result.as_ref().expect_err("nested divide by zero").kind, expected_kind);
                                let hits = recorder.coverage_events().iter().filter_map(|event| match event {
                                    crate::runtime::eval::profile::ScalarCoverageEvent::Statement(span) =>
                                        program.sources.span_text(*span).map(str::trim),
                                    _ => None,
                                }).collect::<Vec<_>>();
                                let entered = !argument_fails && !method_fails;
                                assert_eq!(recorder.calls().any(|(site, _)| matches!(site,
                                    Some(ScalarSite::Call(call)) if program.sources.span_text(call.definition_span)
                                        .is_some_and(|text| text.starts_with("pure inner_fault(")))), entered);
                                assert_eq!(recorder.calls().any(|(site, _)| matches!(site,
                                    Some(ScalarSite::Method(_)))), method_fails);
                                assert_eq!(hits.contains(&"let before = value + 1"), entered);
                                assert_eq!(hits.contains(&"let bad = before / value"), entered);
                                assert!(!hits.contains(&"let after = bad + 3"));
                                assert!(recorder.coverage_events().iter().any(|event| matches!(event,
                                    crate::runtime::eval::profile::ScalarCoverageEvent::IfSelection { branches: 1, selected: 0, .. })));
                                result
                            },
                        );
                        assert_eq!(result.expect_err("observer returns speculative fault").kind, expected_kind);
                        assert!(evaluator.take_trace_events().is_empty(), "failed speculative observations must not publish");
                    }
                }
                assert_eq!(attempted, 1);
                let run = |force_frames| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                        .with_tracing().with_coverage();
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let result = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                            .expect("indexed driver step").map(|_| ())
                    });
                    let error = result.expect_err("nested division fails");
                    assert_eq!(error.kind, expected_kind);
                    let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                        event.timing = Default::default();
                        event
                    }).collect::<Vec<_>>();
                    ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
                };
                let frames = run(true);
                assert_eq!(run(false), frames);
                let hits = |text: &str| frames.2.iter().filter_map(|event| {
                    let crate::trace::TracePayload::Coverage { count, outcome: None } = &event.payload else { return None; };
                    (program.sources.span_text(event.source_span?)?.trim() == text).then_some(*count)
                }).sum::<u64>();
                assert_eq!(hits("let before = value + 1"), u64::from(!argument_fails && !method_fails));
                assert_eq!(hits("let bad = before / value"), u64::from(!argument_fails && !method_fails));
                assert_eq!(hits("let after = bad + 3"), 0);
                assert_eq!(hits("print \"unreached\""), 0);
            }
        });
    }

    #[test]
    fn covered_simple_forwarding_checks_the_actual_target_plan() {
        use crate::runtime::eval::SiteKind;
        run_with_large_stack(|| {
            let source = r#"type F = pure(value: Int) -> Int
pure straight_target(value: Int) -> Int {
  let bumped = value + 1
  bumped * 2
}
pure decision_target(value: Int) -> Int {
  if value > 0 { return value + 1 } else { return value - 1 }
}
pure apply_line(f: F, value: Int) -> Int { f(value) }
pure prefixed(f: F, value: Int) -> Int {
  let next = value + 1
  f(next)
}
assert apply_line(straight_target, 3) == 8
let selected: F = straight_target
assert apply_line(selected, 4) == 10
assert apply_line(decision_target, 3) == 4
assert prefixed(straight_target, 2) == 8
"#;
            let program = Arc::new(checked_program("covered-forwarding.xsh", source));
            let run = |force_frames, coverage| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_profiling();
                if coverage { evaluator = evaluator.with_coverage(); }
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").expect("forwarded scalar result");
                }
                let mut profile = *evaluator.profile.take().expect("profile state");
                profile.finish();
                let sites = profile.sites.iter().filter(|site| site.key.kind == SiteKind::Pure)
                    .filter_map(|site| {
                        let definition = evaluator.sources.span_text(site.key.definition?)?;
                        Some((definition.to_owned(), site.calls, site.scalar_plan_calls))
                    }).collect::<Vec<_>>();
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                (trace, sites)
            };
            let frames = run(true, true);
            let covered = run(false, true);
            let plain = run(false, false);
            assert_eq!(covered.0, frames.0);
            assert!(plain.0.iter().all(|event| !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })));
            let route = |sites: &[(String, u64, u64)], name: &str| sites.iter()
                .filter(|(definition, _, _)| definition.starts_with(&format!("pure {name}(")))
                .fold((0, 0), |(calls, scalar), (_, c, s)| (calls + c, scalar + s));
            // Two straight-line targets are eligible (static and callable
            // slot); the decisionful target must decline this wrapper.
            assert_eq!(route(&covered.1, "apply_line"), (3, 2));
            assert_eq!(route(&plain.1, "apply_line"), (3, 3));
            assert_eq!(route(&frames.1, "apply_line"), (3, 0));
            assert_eq!(route(&covered.1, "prefixed"), (1, 0));
            assert_eq!(route(&plain.1, "prefixed"), (1, 1));
            assert_eq!(route(&frames.1, "prefixed"), (1, 0));
            let hits = |text: &str| covered.0.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: None } = &event.payload else { return None; };
                (program.sources.span_text(event.source_span?)?.trim() == text).then_some(*count)
            }).sum::<u64>();
            assert_eq!(hits("let bumped = value + 1"), 3);
            assert_eq!(hits("bumped * 2"), 3);
        });
    }

    #[test]
    fn failed_covered_forwarding_discards_the_actual_target_call() {
        run_with_large_stack(|| {
            let source = r#"type F = pure(value: Int) -> Int
pure broken_target(value: Int) -> Int {
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}
pure apply_line(f: F, value: Int) -> Int { f(value) }
let _ = apply_line(broken_target, 0)
print "unreached"
"#;
            let program = Arc::new(checked_program("covered-forwarding-fault.xsh", source));
            let _symbols = program.symbol_owner().enter();
            let mut attempted = 0;
            for step in 0..program.driver_step_count().unwrap() {
                let caller = program.driver_step_view(step).unwrap().execution().unwrap();
                for instruction in caller.instruction_range.clone() {
                    let Some(plan) = caller.scalar_call(instruction as u32) else { continue; };
                    if !program.sources.span_text(plan.definition_span).unwrap().starts_with("pure apply_line(") { continue; }
                    assert!(!plan.needs_frame_for_observation);
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                        .with_tracing().with_coverage();
                    assert!(plan.header.captures.is_empty()
                        || plan.header.script_argument_word.is_some_and(|word| evaluator.script_arguments.matches_word(word)));
                    let site = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: plan.call_span };
                    let result = evaluator.observe_scalar_plan(
                        caller.sources(), site, (plan.statement_spans(), plan.needs_frame_for_observation), |recorder| {
                            attempted += 1;
                            let result = plan.evaluate_direct_observed(caller.program(), &[], recorder);
                            assert_eq!(result.as_ref().expect_err("forwarded divide by zero").kind, "division-by-zero");
                            assert!(recorder.calls().any(|(site, _)| matches!(site,
                                Some(ScalarSite::Call(call)) if program.sources.span_text(call.definition_span)
                                    .is_some_and(|text| text.starts_with("pure broken_target(")))));
                            assert!(recorder.coverage_events().is_empty());
                            result
                        },
                    );
                    assert_eq!(result.expect_err("observer returns speculative fault").kind, "division-by-zero");
                    assert!(evaluator.take_trace_events().iter().all(|event|
                        !matches!(&event.payload, crate::trace::TracePayload::Coverage { .. })
                            && !matches!(event.kind, crate::trace::TraceKind::PureEnter | crate::trace::TraceKind::PureExit)));
                }
            }
            assert_eq!(attempted, 1);
            let run = |force_frames| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone())
                    .with_tracing().with_coverage();
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                let result = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step").map(|_| ())
                });
                let error = result.expect_err("forwarded division fails");
                assert_eq!(error.kind, "division-by-zero");
                let trace = evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>();
                ((error.kind.clone(), error.message.clone(), error.span), evaluator.pending_traceback.clone(), trace)
            };
            let frames = run(true);
            assert_eq!(run(false), frames);
            let hits = |text: &str| frames.2.iter().filter_map(|event| {
                let crate::trace::TracePayload::Coverage { count, outcome: None } = &event.payload else { return None; };
                (program.sources.span_text(event.source_span?)?.trim() == text).then_some(*count)
            }).sum::<u64>();
            assert_eq!(hits("let before = value + 1"), 1);
            assert_eq!(hits("let bad = before / value"), 1);
            assert_eq!(hits("let after = bad + 3"), 0);
            assert_eq!(hits("print \"unreached\""), 0);
        });
    }

    #[test]
    fn scalar_plan_coverage_stops_at_the_failing_statement() {
        run_with_large_stack(|| {
            let source = "pure late(value: Int) -> Int {\n  let a = value + 1\n  let b = a / (value - value)\n  let c = b + 1\n  c\n}\n\
pure fine(value: Int) -> Int {\n  let a = value + 1\n  a * 2\n}\n\
var total = 0\nfor i in range(3) { total += fine(i) }\nassert total == 12\nlet _ = late(7)\nprint \"unreached\"\n";
            let program = Arc::new(checked_program("scalar-coverage-failure.xsh", source));
            assert!((0..program.store.functions.len()).any(|function| program.scalar_function_plan(function).is_some()));
            let run = |force_frames| {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_coverage();
                evaluator.force_frames = force_frames;
                evaluator.indexed_program = Some(Arc::clone(&program));
                let evaluated = (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step")
                        .map(|_| ())
                });
                assert_eq!(evaluated.err().map(|error| error.kind.clone()), Some("division-by-zero".to_owned()));
                let events = evaluator.take_trace_events();
                events.into_iter().filter_map(|event| {
                    let crate::trace::TracePayload::Coverage { count, outcome } = event.payload else { return None };
                    let text = evaluator.sources.span_text(event.source_span?)?.to_owned();
                    Some((text, outcome, count))
                }).collect::<Vec<_>>()
            };
            let frames = run(true);
            assert_eq!(run(false), frames);
            let hits = |text: &str| frames.iter().filter(|(span, outcome, _)| span.trim() == text && outcome.is_none()).map(|hit| hit.2).sum::<u64>();
            assert_eq!(hits("let a = value + 1"), 4);
            assert_eq!(hits("let b = a / (value - value)"), 1);
            assert_eq!(hits("let c = b + 1"), 0);
            assert_eq!(hits("a * 2"), 3);
            assert_eq!(hits("print \"unreached\""), 0);
        });
    }

    const OBSERVED_CALLS: &str = r#"pure sq(x: Int) -> Int { x * x }
pure inc(x: Int) -> Int { x + 1 }
pure both(x: Int) -> Int { sq(x) + inc(x) }
pure deep(x: Int) -> Int { both(inc(x)) * 2 }
pure pick(a: Int, b: Int) -> Int { if a > b { a } else { b } }
pure gate(a: Int, b: Int) -> Bool { a > 3 and b < 100 }
pure branchy(x: Int) -> Int { if x % 2 == 0 { sq(x) } else { inc(x) } }
pure apply(f: pure(x: Int) -> Int, x: Int) -> Int { f(x) }
pure scale(x: Int) -> Int { x * 3 }
pure bump(x: Int) -> Int { scale(x) + 1 }
let raw = ["a => b", " c => d "]
var total = 0
let f = sq
let g: pure(x: Int) -> Int = inc
for i in range(20) {
  total += both(i)
  total += deep(i)
  total += pick(i, 10)
  if gate(i, i) { total += 1 }
  total += branchy(i)
  total += apply(sq, i)
  total += apply(g, i)
  total += f(i)
  let parts = raw[i % 2].split("=>")
  let rec = {source: parts[0].trim(), dest: fp"{parts[1].trim()}"}
  total += rec.source.byte_len()
}
let piped = range(5) |> map { |i| bump(i) } |> reduce(0) { |sum, value| sum + value }
assert piped == 35
assert total == 15561
"#;

    #[test]
    fn traced_scalar_calls_keep_the_untraced_route_and_frame_events() {
        run_with_large_stack(|| {
            let program = Arc::new(checked_program("scalar-call-trace.xsh", OBSERVED_CALLS));
            let run = |force_frames: bool| {
                let plain = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_tracing();
                evaluator.force_frames = force_frames;
                assert_eq!(evaluator.scalar_fast_path_ready(), plain.scalar_fast_path_ready() && !force_frames);
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step")
                        .expect("driver step evaluates");
                }
                evaluator.take_trace_events().into_iter().map(|mut event| {
                    event.timing = Default::default();
                    event
                }).collect::<Vec<_>>()
            };
            let frames = run(true);
            let scalar = run(false);
            assert_eq!(scalar, frames);
            let enters = scalar.iter().filter(|event| event.kind == crate::trace::TraceKind::PureEnter).count();
            assert_eq!(enters, 350);
            assert_eq!(scalar.iter().filter(|event| event.kind == crate::trace::TraceKind::PureExit).count(), enters);
        });
    }

    #[test]
    fn profiled_scalar_calls_keep_the_unprofiled_route_and_frame_attribution() {
        use crate::runtime::eval::profile::ProfileState;
        use crate::runtime::eval::SiteKind;
        use rustc_hash::FxHashMap;
        run_with_large_stack(|| {
            let program = Arc::new(checked_program("scalar-call-profile.xsh", OBSERVED_CALLS));
            let run = |force_frames: bool| {
                let mut plain = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
                plain.force_frames = force_frames;
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.sources).clone()).with_profiling();
                evaluator.force_frames = force_frames;
                assert_eq!(evaluator.scalar_fast_path_ready(), plain.scalar_fast_path_ready());
                assert_eq!(evaluator.scalar_fast_path_ready(), !force_frames);
                evaluator.indexed_program = Some(Arc::clone(&program));
                for step in 0..program.driver_step_count().unwrap() {
                    evaluator.eval_indexed_driver_step(step, Span::at(program.store.source_id, 0))
                        .expect("indexed driver step")
                        .expect("driver step evaluates");
                }
                let mut profile = *evaluator.profile.take().expect("profile state");
                profile.finish();
                profile
            };
            let attribution = |profile: &ProfileState| {
                let key = |site: u32| profile.sites[site as usize].key.clone();
                let sites = profile.sites.iter().map(|site| {
                    let children = site.children.iter().map(|(&callee, &calls)| (key(callee), calls)).collect::<FxHashMap<_, _>>();
                    (site.key.clone(), (site.calls, children))
                }).collect::<FxHashMap<_, _>>();
                let paths = profile.paths.iter().map(|path| {
                    let mut stack = vec![key(path.site)];
                    let mut parent = path.parent;
                    while let Some(id) = parent {
                        stack.push(key(profile.paths[id as usize].site));
                        parent = profile.paths[id as usize].parent;
                    }
                    ((stack, path.worker), path.calls)
                }).collect::<FxHashMap<_, _>>();
                (sites, paths, profile.dropped)
            };
            let frames = run(true);
            let scalar = run(false);
            assert_eq!(attribution(&scalar), attribution(&frames));
            let pure = scalar.sites.iter().filter(|site| site.key.kind == SiteKind::Pure).collect::<Vec<_>>();
            assert_eq!(pure.len(), 18);
            assert_eq!(pure.iter().map(|site| site.calls).sum::<u64>(), 350);
            assert!(frames.sites.iter().all(|site| site.scalar_plan_calls == 0));
            let methods = scalar.sites.iter()
                .filter(|site| matches!(site.key.kind, SiteKind::Method | SiteKind::NamedMethod(_) | SiteKind::RegisteredMethod(_)))
                .map(|site| site.calls)
                .sum::<u64>();
            assert_eq!(methods, 60, "each record field must count its method calls exactly once");
            for site in pure {
                assert_eq!(site.scalar_plan_calls, site.calls, "{:?}", site.key);
            }
        });
    }
}
