//! A scalar execution plan derived from a verified same-program call.
//!
//! The checked parameter and return contracts keep each intermediate in Int.
//! Only single, fully supplied scalar arguments and one value/return statement
//! are eligible. The explicit frame machine owns the call observations and
//! statement checkpoint, and checked integer operations retain their spans.

use super::decode::CallArgView;
use super::schema::{ExprView, FullPatternTag, PatternView, StmtView};
use super::schemes::{FullCallableContract, FullSchemeId};
use super::{
    BinaryOp, ExecutableOwner, FullExecution, FullTag, FxHashMap, LoweredFunctionKey,
    PreparedInvocationBindings, PreparedInvocationLayouts, Span, verify_schemes,
};
use crate::runtime::eval::lowered_ops::checked_int_binary;
use crate::runtime::eval::{
    FunctionHeader, LoweredParamKind, LoweredReturnKind, LoweredType, LoweredValue, RuntimeError,
};
use crate::sema::types::{CallableKind, Type};
use smallvec::SmallVec;
use std::mem::size_of;
use std::sync::{Arc, OnceLock};

const MAX_STEPS: usize = 31;
const MAX_PARAMETERS: usize = 16;

#[derive(Debug, Default)]
pub(super) struct ScalarCallSites {
    sites: FxHashMap<u32, OnceLock<Option<Box<ScalarCall>>>>,
}

impl Clone for ScalarCallSites {
    fn clone(&self) -> Self {
        Self { sites: self.sites.keys().map(|&id| (id, OnceLock::new())).collect() }
    }
}

impl ScalarCallSites {
    fn from_tags(tags: &[FullTag]) -> Self {
        Self {
            sites: tags.iter().enumerate()
                .filter(|(_, tag)| **tag == FullTag::ExprDirectPureCall)
                .map(|(id, _)| (id as u32, OnceLock::new()))
                .collect(),
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.sites.capacity() * size_of::<(u32, OnceLock<Option<Box<ScalarCall>>>)>()
            + self.sites.values().filter_map(OnceLock::get).filter_map(Option::as_deref)
                .map(|call| size_of::<ScalarCall>() + std::mem::size_of_val(call.steps.as_ref())
                    + if call.arguments.spilled() { call.arguments.capacity() * size_of::<ScalarOperand>() } else { 0 }
                    + call.applications.as_ref().map_or(0, |bindings| {
                        size_of::<PreparedInvocationBindings>()
                            + size_of::<verify_schemes::CallSubstitution>()
                            + size_of::<PreparedInvocationLayouts>()
                            + bindings.substitution.types.capacity() * size_of::<Type>()
                    }))
                .sum::<usize>()
    }
}

#[derive(Clone, Copy, Debug)]
enum ScalarOperand {
    Slot(usize),
    Constant(i64),
}

#[derive(Clone, Copy, Debug)]
enum ScalarStep {
    Operand(ScalarOperand),
    Binary { op: BinaryOp, span: Span },
}

#[derive(Debug)]
pub(in crate::runtime::eval) struct ScalarCall {
    pub(in crate::runtime::eval) function: LoweredFunctionKey,
    pub(in crate::runtime::eval) index: usize,
    pub(in crate::runtime::eval) call_span: Span,
    pub(in crate::runtime::eval) definition_span: Span,
    pub(in crate::runtime::eval) return_span: Option<Span>,
    pub(in crate::runtime::eval) header: Arc<FunctionHeader>,
    pub(in crate::runtime::eval) applications: Option<Box<PreparedInvocationBindings>>,
    arguments: SmallVec<[ScalarOperand; 4]>,
    steps: Box<[ScalarStep]>,
}

pub(in crate::runtime::eval) type ScalarArguments = SmallVec<[i64; MAX_PARAMETERS]>;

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
        // Ground script functions can carry an implicit `args` capture even
        // when the body uses only parameters. Its binding is checked at call
        // entry. The reduced body never reads its slot or writes it back.
        if args.len() != header.param_kinds.len()
            || header.captures.iter().any(|capture| {
                capture.mutable
                    || !capture.runtime_identity.as_ref().is_some_and(|identity| identity.is_script_args())
            })
            || !(header.return_kind == LoweredReturnKind::Plain(LoweredType::Int)
                || scheme.is_some() && header.return_kind == LoweredReturnKind::Erased)
            || header.return_check.is_some()
            || header.param_kinds.iter().any(|kind| {
                *kind != LoweredParamKind::Typed(LoweredType::Int)
                    && !(scheme.is_some() && *kind == LoweredParamKind::Erased)
            })
            || header.param_rest.iter().any(|rest| *rest)
            || header.param_checks.iter().any(Option::is_some)
        {
            return None;
        }
        let mut arguments = SmallVec::new();
        for argument in args {
            let CallArgView::Single(argument) = argument.ok()? else { return None; };
            if !execution.is_in_place(argument.raw()) {
                return None;
            }
            let (tag, payload) = execution.instruction_id(argument.raw()).ok()?;
            arguments.push(match ExprView::decode(execution, tag, payload).ok()? {
                ExprView::Param(slot) => ScalarOperand::Slot(slot),
                ExprView::Int(value) => ScalarOperand::Constant(value),
                _ => return None,
            });
        }
        let callee = view.execution().ok()?;
        let (body, _) = view.body(&callee).ok()?;
        let mut statements = callee.statement_block_view_id(body).ok()?;
        if statements.len() != 1 {
            return None;
        }
        let statement = statements.next()?.ok()?.raw();
        // An uninstantiated projection may return an owned resource. Its
        // verified transfer marking stays intact for general invocations.
        // Below, a closed Int projection cannot carry any such resource.
        if scheme.is_none() && callee.transfers_resource(statement) {
            return None;
        }
        let (tag, payload) = callee.instruction_id(statement).ok()?;
        let value = match StmtView::decode(&callee, tag, payload).ok()? {
            StmtView::Return { value } | StmtView::Value { value } => value,
            _ => return None,
        };
        let mut steps = Vec::new();
        let mut remaining = MAX_STEPS;
        compile_expression(&callee, value.raw(), arguments.len(), &mut steps, &mut remaining)?;
        let applications = if let Some(scheme) = scheme {
            // A closed projection has no operation whose implementation,
            // validation, or wrapper can depend on a substituted requirement.
            if !matches!(steps.as_slice(), [ScalarStep::Operand(_)]) {
                return None;
            }
            Some(Box::new(prepare_closed_projection(execution, instruction, index, scheme)?))
        } else {
            None
        };
        Some(Self {
            function,
            index,
            call_span,
            definition_span: view.definition_span().ok()?,
            return_span: callee.statement_span(statement),
            header,
            applications,
            arguments,
            steps: steps.into_boxed_slice(),
        })
    }

    pub(in crate::runtime::eval) fn reads_slots(&self) -> bool {
        self.arguments.iter().any(|operand| matches!(operand, ScalarOperand::Slot(_)))
    }

    pub(in crate::runtime::eval) fn arguments(&self, slots: &[LoweredValue]) -> Option<ScalarArguments> {
        self.arguments.iter().map(|operand| match operand {
            ScalarOperand::Constant(value) => Some(*value),
            ScalarOperand::Slot(slot) => match slots.get(*slot)? {
                LoweredValue::Int(value) => Some(*value),
                _ => None,
            },
        }).collect()
    }

    pub(in crate::runtime::eval) fn evaluate(&self, arguments: &[i64]) -> Result<i64, RuntimeError> {
        let mut values = SmallVec::<[i64; MAX_PARAMETERS]>::new();
        for step in self.steps.iter().copied() {
            match step {
                ScalarStep::Operand(ScalarOperand::Slot(slot)) => values.push(arguments[slot]),
                ScalarStep::Operand(ScalarOperand::Constant(value)) => values.push(value),
                ScalarStep::Binary { op, span } => {
                    let right = values.pop().expect("verified scalar expression has a right operand");
                    let left = values.pop().expect("verified scalar expression has a left operand");
                    values.push(checked_int_binary(op, left, right, span)?);
                }
            }
        }
        Ok(values.pop().expect("verified scalar expression produces a value"))
    }
}

fn prepare_closed_projection(
    caller: &FullExecution<'_>,
    instruction: u32,
    target: usize,
    id: FullSchemeId,
) -> Option<PreparedInvocationBindings> {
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
        || scheme.row_parameters.len != 0
        || scheme.effect_parameters.len != 0
        || scheme.effect_predicates.len != 0
        || scheme.applications.len != 0
        || scheme.operations.len != 0
        || scheme.methods.len != 0
        || scheme.wrappers.len != 0
        || scheme.guards.len != 0
        || scheme.guard_calls.len != 0
    {
        return None;
    }
    let bindings = program.invocation_applications(instruction, target, &PreparedInvocationBindings::default()).ok()?;
    if bindings.substitution.types.iter().any(|ty| *ty != Type::Int) {
        return None;
    }
    let signature = verify_schemes::invocation_callable_signature(store, target, &bindings.substitution).ok()?;
    (signature.ty.sig.return_ty.as_ref() == &Type::Int
        && signature.ty.sig.params.iter().all(|parameter| parameter.ty == Type::Int)
        && signature.parameters.iter().all(Option::is_none)
        && signature.result.is_none()).then_some(bindings)
}

fn compile_expression(
    execution: &FullExecution<'_>,
    instruction: u32,
    parameters: usize,
    steps: &mut Vec<ScalarStep>,
    remaining: &mut usize,
) -> Option<()> {
    *remaining = remaining.checked_sub(1)?;
    if !execution.is_in_place(instruction) {
        return None;
    }
    let (tag, payload) = execution.instruction_id(instruction).ok()?;
    let step = match ExprView::decode(execution, tag, payload).ok()? {
        ExprView::Int(value) => ScalarStep::Operand(ScalarOperand::Constant(value)),
        ExprView::Param(slot) if slot < parameters => ScalarStep::Operand(ScalarOperand::Slot(slot)),
        ExprView::Binary { op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem), left, right, span } => {
            compile_expression(execution, left.raw(), parameters, steps, remaining)?;
            compile_expression(execution, right.raw(), parameters, steps, remaining)?;
            ScalarStep::Binary { op, span }
        }
        _ => return None,
    };
    steps.push(step);
    Some(())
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
    fn from_tags(tags: &[FullTag]) -> Self {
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
        let ExprView::Method { receiver, name, mut args, .. } =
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
        let captures = captures.collect::<Result<Vec<_>, _>>().ok()?;
        Some(Self {
            body_block: body.block_id(),
            captures: captures.into_boxed_slice(),
            regex,
            text_slot,
            pattern_slots: pattern_slots.into_boxed_slice(),
        })
    }
}

impl FullExecution<'_> {
    pub(in crate::runtime::eval) fn scalar_call(&self, instruction: u32) -> Option<&ScalarCall> {
        let store = self.store();
        let sites = store.scalar_calls.get_or_init(|| ScalarCallSites::from_tags(&store.tags));
        sites.sites.get(&instruction)?.get_or_init(|| ScalarCall::prepare(self, instruction).map(Box::new)).as_deref()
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
pure forward(value) { generic(value) }
pure nonint(value: Str) -> Str { generic(value) }
"#;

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
            assert_eq!(other.len(), 1);
            assert!(matches!(other[0], Ok(7)));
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
                                assert!(prepare_closed_projection(&execution, instruction, index, scheme).is_some(),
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
}
