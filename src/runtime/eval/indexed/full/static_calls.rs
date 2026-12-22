//! Call sites that name their target, resolved and decoded once per program.

use super::decode::CallArgView;
use super::schema::ExprView;
use super::{FullExecution, FullTag, FxHashMap, IrVerifyError, LinkedFunction, LoweredFunctionKey, ProgramOwner, Span};
use crate::runtime::eval::LoweredValue;
use crate::sema::types::{CallableKind, Type};
use crate::symbol::QualifiedName;
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub(in crate::runtime::eval) struct StaticCall {
    pub(in crate::runtime::eval) target: StaticCallTarget,
    pub(in crate::runtime::eval) function: LoweredFunctionKey,
    /// The target's kind, except for a target only the evaluator can find.
    pub(in crate::runtime::eval) kind: CallableKind,
    pub(in crate::runtime::eval) arguments: Box<[StaticArgument]>,
    pub(in crate::runtime::eval) slot_count: usize,
    pub(in crate::runtime::eval) generic: bool,
    pub(in crate::runtime::eval) script_main: Option<Vec<Type>>,
    pub(in crate::runtime::eval) span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime::eval) enum StaticCallTarget {
    /// A function of the calling program.
    Program(usize),
    /// An installed link of the calling program.
    Linked(QualifiedName),
    /// A name the evaluator's dynamic functions may answer differently each call.
    Dynamic,
    DynamicExternal(QualifiedName),
}

#[derive(Debug)]
pub(in crate::runtime::eval) enum StaticArgument {
    Default(LoweredValue),
    DynamicDefault(usize),
    Expression { instruction: u32, splice: bool },
}

/// The static call sites of a program, each prepared when it first runs.
#[derive(Debug, Default)]
pub(super) struct StaticCallSites(OnceLock<FxHashMap<u32, OnceLock<Box<StaticCall>>>>);

impl Clone for StaticCallSites {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl StaticCallSites {
    fn site(&self, tags: &[FullTag], instruction: u32) -> Result<&OnceLock<Box<StaticCall>>, IrVerifyError> {
        self.0.get_or_init(|| tags.iter().enumerate()
            .filter(|(_, tag)| tag.is_static_call())
            .map(|(id, _)| (id as u32, OnceLock::new()))
            .collect())
            .get(&instruction)
            .ok_or_else(|| IrVerifyError::new("instruction is not a static call"))
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.0.get().map_or(0, |sites| {
            sites.capacity() * size_of::<(u32, OnceLock<Box<StaticCall>>)>()
                + sites.values().filter_map(OnceLock::get)
                    .map(|call| size_of::<StaticCall>() + size_of_val(call.arguments.as_ref()))
                    .sum::<usize>()
        })
    }
}

impl FullTag {
    pub(in crate::runtime::eval) fn is_static_call(self) -> bool {
        matches!(self, Self::ExprCall | Self::ExprSelfCall | Self::ExprDirectPureCall | Self::ExprExternalCall)
    }
}

impl<'p> ProgramOwner<'p> {
    /// The installed target of a link of this program, with an owner for the
    /// linked program that lasts as long as this one.
    pub(in crate::runtime::eval) fn linked_function(&self, name: QualifiedName) -> Result<Option<(ProgramOwner<'p>, LinkedTarget)>, IrVerifyError> {
        let target = |linked: &LinkedFunction| LinkedTarget { function: linked.function, kind: linked.kind, index: linked.index };
        Ok(match self {
            Self::Root(program) => {
                let program: &'p super::FullProgram = program;
                program.linked_function(name)?.map(|linked| (ProgramOwner::Root(&linked.program), target(linked)))
            }
            owner => owner.program().linked_function(name)?.map(|linked| (ProgramOwner::Shared(Arc::clone(&linked.program)), target(linked))),
        })
    }
}

pub(in crate::runtime::eval) struct LinkedTarget {
    pub(in crate::runtime::eval) function: LoweredFunctionKey,
    pub(in crate::runtime::eval) kind: CallableKind,
    pub(in crate::runtime::eval) index: usize,
}

impl FullExecution<'_> {
    #[inline]
    pub(in crate::runtime::eval) fn static_call(&self, instruction: u32) -> Result<&StaticCall, IrVerifyError> {
        let store = self.store();
        let site = store.static_calls.site(&store.tags, instruction)?;
        if let Some(call) = site.get() { return Ok(call); }
        let call = Box::new(self.program().symbols.with_current(|| self.prepare_static_call(instruction))?);
        Ok(site.get_or_init(|| call))
    }

    /// Whether `instruction` is a call, perhaps under `?`, that nothing but
    /// frames can run.
    #[inline]
    pub(in crate::runtime::eval) fn call_runs_on_frames(&self, instruction: u32) -> bool {
        let store = self.store();
        let call = match store.tags.get(instruction as usize) {
            Some(FullTag::ExprTry) => match store.payload(store.data[instruction as usize].range()).ok().and_then(|words| words.first()) {
                Some(operand) => *operand,
                None => return false,
            },
            _ => instruction,
        };
        store.tags.get(call as usize).is_some_and(|tag| tag.is_static_call()
            && (*tag != FullTag::ExprDirectPureCall || self.scalar_call(call).is_none())
            && !self.inline_expr(call).is_available())
    }

    #[cold]
    fn prepare_static_call(&self, instruction: u32) -> Result<StaticCall, IrVerifyError> {
        let (tag, payload) = self.instruction_id(instruction)?;
        let program = self.program();
        let own = |function, kind| Ok::<_, IrVerifyError>(program.function_view(function, kind)?.map(|view| view.index()));
        let (target, function, kind, mut args, span) = match ExprView::decode(self, tag, payload)? {
            ExprView::Call { function, args, span } | ExprView::DirectPureCall { function, args, span } => {
                let (function, kind) = function.identity(self)?;
                (own(function, kind)?.map_or(StaticCallTarget::Dynamic, StaticCallTarget::Program), function, kind, args, span)
            }
            ExprView::SelfCall { args, span } => {
                let (function, kind) = self.function_identity()?;
                (own(function, kind)?.map_or(StaticCallTarget::Dynamic, StaticCallTarget::Program), function, kind, args, span)
            }
            ExprView::ExternalCall { function: name, args, span } => {
                let function = LoweredFunctionKey::Qualified(name);
                if let Some(linked) = program.linked_function(name)? {
                    (StaticCallTarget::Linked(name), function, linked.kind, args, span)
                } else {
                    let mut found = None;
                    for kind in [CallableKind::Pure, CallableKind::Proc] {
                        if found.is_none() { found = own(function, kind)?.map(|index| (index, kind)); }
                    }
                    let (target, kind) = found.map_or((StaticCallTarget::DynamicExternal(name), CallableKind::Pure),
                        |(index, kind)| (StaticCallTarget::Program(index), kind));
                    (target, function, kind, args, span)
                }
            }
            _ => return Err(IrVerifyError::new("instruction is not a static call")),
        };
        let callee = match target {
            StaticCallTarget::Program(index) => program.function_view_at(index),
            StaticCallTarget::Linked(name) => program.linked_function(name)?.and_then(|linked| linked.program.function_view_at(linked.index)),
            StaticCallTarget::Dynamic | StaticCallTarget::DynamicExternal(_) => None,
        };
        let header = callee.map(|view| view.header()).transpose()?;
        args.preflight()?;
        let arguments = args.map(|argument| Ok(match argument? {
            CallArgView::Default(slot) => match &header {
                Some(header) => StaticArgument::Default(header.param_defaults.get(slot).and_then(Clone::clone)
                    .ok_or_else(|| IrVerifyError::new("checked omitted argument has no prepared default"))?),
                None => StaticArgument::DynamicDefault(slot),
            },
            CallArgView::Single(value) => StaticArgument::Expression { instruction: value.raw(), splice: false },
            CallArgView::Splice(value) => StaticArgument::Expression { instruction: value.raw(), splice: true },
        })).collect::<Result<_, IrVerifyError>>()?;
        Ok(StaticCall {
            target,
            function,
            kind,
            arguments,
            slot_count: header.map_or(0, |header| header.slot_count),
            generic: tag != FullTag::ExprExternalCall && program.has_invocation(instruction),
            script_main: self.script_main_splice_parameters(instruction)?,
            span,
        })
    }
}
