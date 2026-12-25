//! The runtime operations that code compiled from XSH calls.
//!
//! This is a child of `runtime::eval` behind the `native-lex` feature, so it reaches the
//! evaluator's own values and operations without widening the visibility of any of them.

pub mod read;

use super::indexed::full::PreparedInvocationBindings;
use super::lower;
use super::lowered_ops;
use super::lowered_run;
use super::require;
use super::type_view::ValueView;
use super::{Evaluator, FullProgram, LoweredFunctionKey, LoweredTypeCheck, LoweredValue};
use crate::map_key::{MapKey, MapKeyRef};
use crate::modules::text::split_text;
pub use crate::runtime::value::RuntimeError;
use crate::runtime::value::{RecordMap, Value, error_constructor, identified_structured_error_constructor};
use crate::source::{SourceId, SourceMap, Span};
use crate::symbol::Name;
use crate::syntax::node::BinaryOp;
use crate::syntax::parser::Parser;
use crate::trace::{TracebackFrame, TracebackRenderer};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// An owned XSH value, in the evaluator's own representation.
#[derive(Clone, Debug)]
pub struct V(LoweredValue);

/// A borrowed XSH value.
#[derive(Clone, Copy, Debug)]
pub struct R<'a>(&'a LoweredValue);

/// A byte range of the compiled module, named only when an operation fails.
#[derive(Clone, Copy, Debug)]
pub struct At(pub u32, pub u32);

/// Why compiled code left a function before its end.
#[derive(Debug)]
pub enum Exit {
    /// A checked `Err` that the enclosing function returns.
    Raised(Box<Raised>),
    /// A runtime fault, which no `Result` catches.
    Fault(RuntimeError),
}

/// An error on its way out of compiled code.
#[derive(Debug)]
pub struct Raised {
    error: Value,
    /// Where a `?` first propagated the error, and the calls it has left since, innermost first.
    path: Option<(Span, Vec<TracebackFrame>)>,
}

impl Exit {
    #[cold]
    fn raised(error: Value) -> Self { Self::Raised(Box::new(Raised { error, path: None })) }
}

/// The type that a `require` checks.
#[derive(Debug)]
pub struct Requirement(LoweredTypeCheck);

/// Compiled code that takes an `Int` and a `Str`, with the constants `I` of its module.
pub struct Case<I> {
    pub name: &'static str,
    /// Whether the function returns a `Result`.
    pub fallible: bool,
    pub run: fn(&mut Runtime<'_>, &I, i64, &str) -> Result<V, Exit>,
}

/// Record fields in the order the evaluator stores them.
#[derive(Debug)]
pub struct Shape<const N: usize> {
    names: [Name; N],
    stored: [usize; N],
}

impl<const N: usize> Shape<N> {
    fn new(fields: [&str; N]) -> Self {
        let names = fields.map(Name::intern);
        let mut order: [usize; N] = std::array::from_fn(|field| field);
        order.sort_unstable_by_key(|field| names[*field]);
        let mut stored = [0; N];
        for (position, field) in order.into_iter().enumerate() {
            stored[field] = position;
        }
        Self { names, stored }
    }

    #[inline]
    pub fn record(&self, values: [V; N]) -> V {
        let mut fields: [(Name, LoweredValue); N] = std::array::from_fn(|_| (self.names[0], LoweredValue::Null));
        for ((value, name), stored) in values.into_iter().zip(self.names).zip(self.stored) {
            fields[stored] = (name, lowered_run::lowered_held_value(value.0));
        }
        V(LoweredValue::RecordVec(Arc::new(Vec::from(fields))))
    }

    #[inline]
    pub fn field<'a>(&self, record: R<'a>, field: usize, at: At, runtime: &Runtime<'_>) -> Result<R<'a>, Exit> {
        if let LoweredValue::RecordVec(fields) = record.0
            && let Some((name, value)) = fields.get(self.stored[field])
            && *name == self.names[field]
        {
            return Ok(R(value));
        }
        lower::lowered_record_field(record.0, self.names[field]).map(R).ok_or_else(|| {
            Exit::Fault(RuntimeError::new("missing-field", self.names[field].to_string()).with_span(runtime.span(at)))
        })
    }
}

/// The evaluator state that compiled code runs against.
pub struct Runtime<'e> {
    evaluator: &'e mut Evaluator,
    program: &'e FullProgram,
    source: SourceId,
}

impl Runtime<'_> {
    #[cold]
    fn span(&self, at: At) -> Span {
        Span::new(self.source, at.0 as usize, at.1 as usize)
    }

    #[cold]
    fn fault(&self, kind: &str, message: &str, at: At) -> Exit {
        Exit::Fault(RuntimeError::new(kind, message).with_span(self.span(at)))
    }

    /// Records that the `?` or the statement at `at` propagates the error, unless an earlier one did.
    #[cold]
    pub fn propagated(&self, mut exit: Exit, at: At) -> Exit {
        if let Exit::Raised(raised) = &mut exit {
            raised.path.get_or_insert_with(|| (self.span(at), Vec::new()));
        }
        exit
    }

    /// Records that a propagated error leaves the call of `function` at `at`.
    #[cold]
    pub fn left(&self, mut exit: Exit, function: &str, at: At) -> Exit {
        if let Exit::Raised(raised) = &mut exit && let Some((_, frames)) = &mut raised.path {
            frames.push(read::frame(self.program, function, self.span(at)));
        }
        exit
    }

    /// Answers signals, deadlines and cancellation at a loop's back edge.
    #[inline]
    pub fn poll(&mut self, at: At) -> Result<(), Exit> {
        let span = Span::new(self.source, at.0 as usize, at.1 as usize);
        self.evaluator.service_pending_signal(span).map_err(Exit::Fault)?;
        self.evaluator.shutdown_abort(span).map_err(Exit::Fault)
    }

    pub fn shape<const N: usize>(&self, fields: [&str; N]) -> Shape<N> { Shape::new(fields) }

    pub fn requirement(&self, function: &str, id: u32) -> Result<Requirement, String> {
        read::requirement(self.program, function, id).map(Requirement)
    }

    /// `value.require(Type)`
    pub fn require(&self, value: V, requirement: &Requirement, at: At) -> Result<V, Exit> {
        let span = Span::new(self.source, at.0 as usize, at.1 as usize);
        unwrap(V(require::require_value(self.evaluator, value.0, &requirement.0, span)))
    }

    /// The value of a `UInt`, or the fault that `place` reports for a negative one.
    #[inline]
    pub fn unsigned(&self, value: i64, place: &str, name: &str, at: At) -> Result<i64, Exit> {
        if value >= 0 { return Ok(value); }
        Err(self.fault("type-error", &format!("{place} violates UInt constraint in {name}"), at))
    }

    /// `needle in list`
    pub fn member(&self, needle: R<'_>, list: R<'_>, at: At) -> Result<bool, Exit> {
        let span = Span::new(self.source, at.0 as usize, at.1 as usize);
        lowered_ops::lowered_membership_value(needle.0, list.0, span).map_err(Exit::Fault)
    }

    /// Appends what an interpolation of the value shows.
    pub fn show(&self, text: &mut String, value: &V, at: At) -> Result<(), Exit> {
        ValueView::Lowered(&value.0).push_display(text, self.span(at)).map_err(Exit::Fault)
    }

    #[cold]
    fn arithmetic(&self, op: BinaryOp, left: i64, right: i64, at: At) -> Exit {
        match lowered_ops::checked_int_binary(op, left, right, self.span(at)) {
            Err(error) => Exit::Fault(error),
            Ok(_) => unreachable!("the inline operation overflowed"),
        }
    }

    #[inline]
    pub fn add(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_add(right).ok_or_else(|| self.arithmetic(BinaryOp::Add, left, right, at))
    }

    #[inline]
    pub fn sub(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_sub(right).ok_or_else(|| self.arithmetic(BinaryOp::Sub, left, right, at))
    }

    #[inline]
    pub fn mul(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_mul(right).ok_or_else(|| self.arithmetic(BinaryOp::Mul, left, right, at))
    }

    pub fn split(&self, text: &str, separator: &str) -> V {
        let parts = split_text(text, separator, None, |part| LoweredValue::Str(part.into()));
        V(lowered_run::lowered_held_value(LoweredValue::List(parts)))
    }

    #[inline]
    pub fn byte_slice(&self, text: &str, offset: i64, length: i64, at: At) -> Result<V, Exit> {
        let span = Span::new(self.source, at.0 as usize, at.1 as usize);
        lowered_ops::lowered_byte_slice_text(text, offset, Some(length), span)
            .map(|text| V(LoweredValue::Str(text)))
            .map_err(Exit::Fault)
    }

    pub fn lower(&self, text: &str, at: At) -> Result<V, Exit> {
        lowered_ops::lowered_method_value(LoweredValue::Str(text.into()), "lower", Vec::new(), self.span(at))
            .map(V)
            .map_err(Exit::Fault)
    }

    /// `list[index]`
    #[inline]
    pub fn list_at<'a>(&self, list: R<'a>, index: i64, at: At) -> Result<R<'a>, Exit> {
        list.items().get(index as usize).map(R).ok_or_else(|| self.fault("index-out-of-range", "list index", at))
    }

    /// `list[index] = value`
    #[inline]
    pub fn list_store(&self, list: &mut V, index: i64, value: V, at: At) -> Result<(), Exit> {
        if index as usize >= list.borrow().items().len() {
            return Err(self.fault("index-out-of-range", "list index", at));
        }
        match &mut list.0 {
            LoweredValue::List(items) => items[index as usize] = lowered_run::lowered_held_value(value.0),
            LoweredValue::SharedList(items) => lowered_run::store_list_item(items, index as usize, value.0),
            other => unreachable!("a checked list, not {}", other.type_name()),
        }
        Ok(())
    }

    /// `list += [value]`
    #[inline]
    pub fn list_push(&self, list: &mut V, value: V) {
        let value = lowered_run::lowered_held_value(value.0);
        match &mut list.0 {
            LoweredValue::SharedList(items) => Arc::make_mut(items).push(value),
            LoweredValue::List(items) => {
                items.push(value);
                let items = std::mem::replace(&mut list.0, LoweredValue::Unit);
                list.0 = lowered_run::lowered_held_value(items);
            }
            other => unreachable!("a checked list, not {}", other.type_name()),
        }
    }

    /// `map[key] = value` for a map whose keys are `Int`.
    #[inline]
    pub fn int_map_store(&self, map: &mut V, key: i64, value: V) {
        match &mut map.0 {
            LoweredValue::Map(entries) => lowered_run::store_map_entry(entries, MapKeyRef::Int(key), value.0),
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
    }

}

impl V {
    pub fn int(value: i64) -> Self { Self(LoweredValue::Int(value)) }
    pub fn bool(value: bool) -> Self { Self(LoweredValue::Bool(value)) }
    pub fn str(text: &str) -> Self { Self(LoweredValue::Str(text.into())) }
    pub fn empty_list() -> Self { Self(LoweredValue::List(Vec::new())) }
    pub fn empty_map() -> Self { Self(LoweredValue::Map(Arc::new(BTreeMap::new()))) }
    pub fn null() -> Self { Self(LoweredValue::Null) }
    pub fn string(text: String) -> Self { Self(LoweredValue::Str(text.into())) }

    pub fn list(items: Vec<Self>) -> Self {
        let items = items.into_iter().map(|item| lowered_run::lowered_held_value(item.0)).collect();
        Self(lowered_run::lowered_held_value(LoweredValue::List(items)))
    }

    /// The `Any` that decoding a JSON document gives.
    pub fn json(text: &str) -> Result<Self, String> {
        let span = Span::new(SourceId::new(0), 0, 0);
        crate::modules::codec::decode_json_into(text, span).map(Self).map_err(|error| error.message.clone())
    }

    fn ok(value: Self) -> Self { Self(LoweredValue::ResultOk(Box::new(value.0))) }

    #[inline]
    pub fn text(&self) -> &str { R(&self.0).text() }

    #[inline]
    pub fn borrow(&self) -> R<'_> { R(&self.0) }
}

impl<'a> R<'a> {
    #[inline]
    fn items(self) -> &'a [LoweredValue] {
        match self.0 {
            LoweredValue::SharedList(items) => items,
            LoweredValue::List(items) => items,
            other => unreachable!("a checked list, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn count(self) -> i64 { self.items().len() as i64 }

    /// `list.get(index)` whose `Err` a following `??` discards.
    #[inline]
    pub fn get(self, index: i64) -> Option<R<'a>> {
        usize::try_from(index).ok().and_then(|index| self.items().get(index)).map(R)
    }

    /// `map.get(key)` for a `Str` key.
    #[inline]
    pub fn text_entry(self, key: &str) -> Option<R<'a>> { MapKeyRef::Str(key).get(self.entries()).map(R) }

    /// `map.get(key)` for an `Int` key.
    #[inline]
    pub fn int_entry(self, key: i64) -> Option<R<'a>> { MapKeyRef::Int(key).get(self.entries()).map(R) }

    #[inline]
    fn entries(self) -> &'a BTreeMap<MapKey, LoweredValue> {
        match self.0 {
            LoweredValue::Map(entries) => entries,
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn is_null(self) -> bool { matches!(self.0, LoweredValue::Null) }

    #[inline]
    pub fn text(self) -> &'a str {
        match self.0 {
            LoweredValue::Str(text) => text,
            LoweredValue::StrView(view) => view.as_str(),
            other => unreachable!("a checked Str, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn int(self) -> i64 {
        match self.0 {
            LoweredValue::Int(value) => *value,
            other => unreachable!("a checked Int, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn bool(self) -> bool {
        match self.0 {
            LoweredValue::Bool(value) => *value,
            other => unreachable!("a checked Bool, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn to_owned(self) -> V { V(self.0.clone()) }
}

/// `Err(Family.Variant(field: value, ..))`
#[cold]
pub fn raise(family: &str, identity: &str, variant: &str, fields: Vec<(&str, V)>) -> Exit {
    let mut payload = RecordMap::new();
    for (name, value) in fields {
        payload.insert(Arc::from(name), value.0.into_value());
    }
    let message = match payload.get("message") {
        Some(Value::Str(message)) => message.to_string(),
        _ => format!("{family}.{variant}"),
    };
    Exit::raised(identified_structured_error_constructor(family, identity, variant, payload, Vec::new(), message))
}

/// `Err(error)` of `fail message`.
#[cold]
pub fn failure(message: &str) -> Exit { Exit::raised(error_constructor("validation", message)) }

/// What a `Result` value holds.
pub fn unwrap(result: V) -> Result<V, Exit> {
    match result.0 {
        LoweredValue::ResultOk(value) => Ok(V(*value)),
        LoweredValue::ResultErr(error) => Err(Exit::raised(*error)),
        other => unreachable!("a checked Result, not {}", other.type_name()),
    }
}

/// A `Result` as a value. A fault still leaves the function.
pub fn settle(result: Result<V, Exit>) -> Result<V, Exit> {
    match result {
        Ok(value) => Ok(V::ok(value)),
        Err(Exit::Raised(raised)) => Ok(V(LoweredValue::ResultErr(Box::new(raised.error)))),
        Err(fault) => Err(fault),
    }
}

/// The value that `??` keeps.
pub fn present(value: V) -> Option<V> {
    match value.0 {
        LoweredValue::Null | LoweredValue::ResultErr(_) => None,
        LoweredValue::ResultOk(value) => Some(V(*value)),
        value => Some(V(value)),
    }
}

/// `needle in text`
#[inline]
pub fn text_in(needle: &str, text: &str) -> bool {
    crate::runtime::text_bytes::contains_bytes(text.as_bytes(), needle.as_bytes())
}

/// `text.find(needle)`
#[inline]
pub fn find(text: &str, needle: &str) -> Option<i64> {
    let position = lowered_ops::lowered_find_text_bytes(text, needle, 0);
    (position >= 0).then_some(position)
}

/// What stops a running program from outside.
#[derive(Clone, Copy, Debug)]
pub enum Interruption { Deadline, Signal }

/// An interruption that is on its way. A signal is taken back when this is dropped.
pub struct Interrupted(Option<std::thread::JoinHandle<()>>);

impl Drop for Interrupted {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.join();
            crate::runtime::process::clear_cancellation_request();
        }
    }
}

/// A checked and verified module, with the evaluator that interprets it.
pub struct Program {
    evaluator: Evaluator,
    program: Arc<FullProgram>,
    source: SourceId,
}

impl Program {
    pub fn load(path: &str, text: &str) -> Result<Self, String> {
        let mut sources = SourceMap::new();
        let source = sources.add_file(path, text);
        let parsed = Parser::parse_source_arena_only(source, text);
        if !parsed.diagnostics.is_empty() {
            return Err(format!("{:?}", parsed.diagnostics));
        }
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        evaluator.prepare_compact_indexed_only(&parsed.arena, source).ok_or("the program was not lowered")?;
        let program = Arc::clone(evaluator.indexed_program.as_ref().ok_or("no indexed program")?);
        Ok(Self { evaluator, program, source })
    }

    /// The verified code of the functions and of every function they call.
    pub fn read(&self, roots: &[String]) -> Result<Vec<read::Function>, String> { read::functions(&self.program, roots) }

    /// Stops what the program runs next `after` a time, as a deadline block or the signal handler does.
    /// A deadline stays open for the life of the program.
    pub fn interrupt(&mut self, by: Interruption, after: Duration) -> Interrupted {
        match by {
            Interruption::Deadline => {
                self.evaluator.open_within_deadline(after, Span::new(self.source, 0, 0));
                Interrupted(None)
            }
            Interruption::Signal => Interrupted(Some(std::thread::spawn(move || {
                std::thread::sleep(after);
                crate::runtime::process::record_signal(libc::SIGTERM);
            }))),
        }
    }

    pub fn interpret(&mut self, function: &str, arguments: Vec<V>) -> Result<V, RuntimeError> {
        let key = LoweredFunctionKey::Name(self.program.symbol_owner().with_current(|| Name::intern(function)));
        self.evaluator.eval_indexed_with_invocation(
            &self.program,
            key,
            read::kind(&self.program, key),
            arguments.into_iter().map(|value| value.0).collect(),
            PreparedInvocationBindings::default(),
            Span::new(self.source, 0, 0),
        ).map(V)
    }

    /// Whether the last run failed, and all of its result as text, with the traceback that a script
    /// whose `main` it was would print. How a list is shared does not show.
    pub fn shown(&mut self, outcome: &Result<V, RuntimeError>) -> (bool, String) {
        let _symbols = self.program.symbol_owner().enter();
        let shown = match outcome {
            Ok(value) => format!("{:?}", value.0.clone().into_value()),
            Err(error) => format!("{error:?}"),
        };
        let start = Span::new(self.source, 0, 0);
        let evaluator = &mut self.evaluator;
        let traceback = match outcome {
            Ok(V(LoweredValue::ResultErr(error))) => evaluator.pending_traceback.take()
                .unwrap_or_else(|| evaluator.traceback_for_value(start, "main", error)),
            Ok(_) => return (false, shown),
            Err(error) if error.abort.is_some() => return (true, shown),
            Err(error) => evaluator.take_traceback_for_runtime_error(error).unwrap_or_else(|| {
                let value = Value::Error(Box::new(error.clone()));
                evaluator.traceback_for_value(error.span.unwrap_or(start), "runtime.error", &value)
            }),
        };
        let text = TracebackRenderer::new().render(&traceback, &evaluator.sources);
        (true, format!("{shown}\n{text}{traceback:?}"))
    }

    /// Lends the runtime that compiled code and its constants need.
    pub fn with_runtime<T>(&mut self, body: impl FnOnce(&mut Runtime<'_>) -> T) -> T {
        let _symbols = self.program.symbol_owner().enter();
        body(&mut Runtime { evaluator: &mut self.evaluator, program: &self.program, source: self.source })
    }

    /// Runs compiled code as the body of `function`, which returns a `Result` if it is `fallible`.
    pub fn native(
        &mut self,
        function: &str,
        fallible: bool,
        body: impl FnOnce(&mut Runtime<'_>) -> Result<V, Exit>,
    ) -> Result<V, RuntimeError> {
        self.evaluator.pending_traceback = None;
        let raised = match self.with_runtime(|runtime| body(runtime).map_err(|exit| runtime.left(exit, function, At(0, 0)))) {
            Ok(value) => return Ok(if fallible { V::ok(value) } else { value }),
            Err(Exit::Raised(raised)) => raised,
            Err(Exit::Fault(error)) => return Err(error),
        };
        if let Some((span, mut frames)) = raised.path {
            frames.reverse();
            self.evaluator.record_returned_failure(&raised.error, span, frames);
        }
        Ok(V(LoweredValue::ResultErr(Box::new(raised.error))))
    }
}
