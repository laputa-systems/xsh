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
use super::prepared_image::PreparedImageSelection;
use super::{CompactIndexedRunPlan, Evaluator, FullProgram, LoweredFunctionKey, LoweredTagValue, LoweredTypeCheck, LoweredValue};
use crate::map_key::{MapKey, MapKeyRef};
use crate::modules::text::split_text;
pub use crate::runtime::value::RuntimeError;
use crate::runtime::value::{RecordMap, Value, error_constructor, identified_structured_error_constructor};
use crate::source::{SourceId, SourceMap, Span};
use crate::sema::types::CallableKind;
use crate::symbol::Name;
use crate::syntax::node::BinaryOp;
use crate::syntax::parser::Parser;
use crate::trace::{TracebackFrame, TracebackRenderer};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Calls that entered compiled code from the interpreter, and the wall nanoseconds they took:
/// argument and result passing included.
static NATIVE_BOUNDARY_CALLS: AtomicU64 = AtomicU64::new(0);
static NATIVE_BOUNDARY_NS: AtomicU64 = AtomicU64::new(0);

/// The boundary calls made so far, and the wall time spent in them.
pub fn native_boundary_stats() -> (u64, u64) {
    (NATIVE_BOUNDARY_CALLS.load(Ordering::Relaxed), NATIVE_BOUNDARY_NS.load(Ordering::Relaxed))
}

/// An owned XSH value, in the evaluator's own representation.
#[derive(Clone, Debug)]
pub struct V(LoweredValue);

/// A borrowed XSH value.
#[derive(Clone, Copy, Debug)]
pub struct R<'a>(ReadValue<'a>);

#[derive(Clone, Copy, Debug)]
enum ReadValue<'a> {
    Borrowed(&'a LoweredValue),
    Int(i64),
    Null,
}

/// A byte range of a source of the program, named only when an operation fails.
#[derive(Clone, Copy, Debug)]
pub struct At(pub u32, pub u32, pub u32);

impl At {
    #[inline]
    fn span(self) -> Span { Span::new(SourceId::new(self.0 as usize), self.1 as usize, self.2 as usize) }
}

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

/// A compiled function, with the constants `I` of its module.
#[derive(Debug)]
pub struct Native<I> {
    /// The place of the function in the program it was compiled from.
    pub index: usize,
    pub name: &'static str,
    /// The most calls that are open while the function runs, its own included.
    pub depth: usize,
    /// Whether the function returns a `Result`.
    pub fallible: bool,
    pub run: fn(&mut Runtime<'_>, &I, Args<'_>) -> Result<V, Exit>,
}

/// The checked arguments of a call.
#[derive(Clone, Copy, Debug)]
pub struct Args<'a>(&'a [LoweredValue]);

impl<'a> Args<'a> {
    #[inline]
    pub fn at(self, index: usize) -> R<'a> { R::borrow(&self.0[index]) }

    /// An argument, or the default of its parameter when the call omits it.
    #[inline]
    pub fn or(self, index: usize, default: &'a V) -> R<'a> {
        if matches!(self.0[index], LoweredValue::OmittedArgument) { default.borrow() } else { self.at(index) }
    }
}

type Run = dyn Fn(&mut Runtime<'_>, Args<'_>) -> Result<V, Exit> + Send + Sync;

/// A compiled function as the interpreter calls it.
pub(super) struct Entry {
    depth: usize,
    fallible: bool,
    run: Box<Run>,
    index: usize,
    name: &'static str,
    witnessed: AtomicBool,
}

/// The compiled functions of a program, each at the index of its function.
#[derive(Default)]
pub(super) struct Table(Vec<Option<Entry>>, bool);

impl std::fmt::Debug for Table {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} compiled functions", self.0.iter().flatten().count())
    }
}

/// What a compiled function made of its call.
pub(super) enum Ran {
    Returned(LoweredValue),
    Failed(RuntimeError),
    /// The function handled an error whose traceback the interpreter would keep until the next call.
    /// Compiled code performs no effect, so the interpreter can run the call again and keep it.
    Handled,
}

impl Table {
    /// Installs compiled functions, with their constants, in the program they were compiled from.
    fn install<I: Send + Sync + 'static>(
        runtime: &Runtime<'_>, natives: &'static [Native<I>], image: fn(&Runtime<'_>) -> Result<I, String>,
    ) -> Result<(), String> {
        let identities = runtime.program.function_identities().map_err(|error| error.message.to_string())?;
        let image = Arc::new(image(runtime)?);
        let witness = std::env::var_os("XSH_NATIVE_TEST_DISPATCH").is_some_and(|value| value == "1");
        let mut table = Self((0..identities.len()).map(|_| None).collect(), witness);
        for native in natives {
            if identities.get(native.index).is_none_or(|(key, _)| key.display_name() != native.name) {
                return Err(format!("function {} of the program is not {}", native.index, native.name));
            }
            let (image, run) = (Arc::clone(&image), native.run);
            table.0[native.index] = Some(Entry {
                depth: native.depth,
                fallible: native.fallible,
                index: native.index,
                name: native.name,
                witnessed: AtomicBool::new(false),
                run: Box::new(move |runtime, args| run(runtime, &image, args)),
            });
        }
        runtime.program.native.set(Arc::new(table)).map_err(|_| "the program already has compiled functions".into())
    }

    /// The compiled code of the function at an index.
    #[inline]
    pub(super) fn get(&self, index: usize) -> Option<&Entry> { self.0.get(index)?.as_ref() }
}

impl Entry {
    /// Whether the call may open as many calls as the function and those below it do, and `limit` may be open.
    pub(super) fn fits(&self, open: usize, limit: usize) -> bool { open + self.depth <= limit }

    // A signal hook can observe the ordinary stack. Until nested native frames
    // are available to hooks, only a native leaf can enter with an armed hook.
    pub(super) fn fits_hook(&self, hooks_armed: bool) -> bool { !hooks_armed || self.depth == 1 }

    #[cold]
    fn witness(&self) {
        if !self.witnessed.swap(true, Ordering::Relaxed) {
            eprintln!("xsh-native-dispatch\t{}\t{}", self.index, self.name);
        }
    }

    /// Runs the call whose frame is the innermost of the evaluator's call stack.
    pub(super) fn run(&self, evaluator: &mut Evaluator, program: &FullProgram, slots: &[LoweredValue], call_span: Span) -> Ran {
        let started = std::time::Instant::now();
        let ran = self.run_inner(evaluator, program, slots, call_span);
        NATIVE_BOUNDARY_CALLS.fetch_add(1, Ordering::Relaxed);
        NATIVE_BOUNDARY_NS.fetch_add(started.elapsed().as_nanos().try_into().unwrap_or(u64::MAX), Ordering::Relaxed);
        ran
    }

    fn run_inner(&self, evaluator: &mut Evaluator, program: &FullProgram, slots: &[LoweredValue], call_span: Span) -> Ran {
        let mut runtime = Runtime::new(evaluator, program);
        runtime.call_span = Some(call_span);
        if runtime.witness { self.witness(); }
        let result = (self.run)(&mut runtime, Args(slots));
        let raised = match result {
            // A checkpoint may already have delivered a signal or deadline.
            // Replaying after a fault can swallow that interruption (and
            // discard its original source attribution).
            Err(Exit::Fault(error)) => return Ran::Failed(error),
            _ if runtime.caught.get() => return Ran::Handled,
            Ok(value) => return Ran::Returned(if self.fallible { V::ok(value).0 } else { value.0 }),
            Err(Exit::Raised(raised)) => raised,
        };
        if let Some((span, path)) = raised.path {
            let mut frames = evaluator.call_stack.clone();
            frames.extend(path.into_iter().rev());
            evaluator.record_returned_failure(&raised.error, span, frames);
        }
        Ran::Returned(LoweredValue::ResultErr(Box::new(raised.error)))
    }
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
    pub fn field<'a>(&self, record: R<'a>, field: usize, at: At) -> Result<R<'a>, Exit> {
        if let LoweredValue::RecordVec(fields) = record.borrowed()
            && let Some((name, value)) = fields.get(self.stored[field])
            && *name == self.names[field]
        {
            return Ok(R::borrow(value));
        }
        lower::lowered_record_field(record.borrowed(), self.names[field]).map(R::borrow).ok_or_else(|| {
            Exit::Fault(RuntimeError::new("missing-field", self.names[field].to_string()).with_span(at.span()))
        })
    }

    #[inline]
    fn field_mut<'a>(&self, record: &'a mut V, field: usize, at: At) -> Result<&'a mut LoweredValue, Exit> {
        let stored = matches!(&record.0, LoweredValue::RecordVec(fields)
            if fields.get(self.stored[field]).is_some_and(|(name, _)| *name == self.names[field]));
        match &mut record.0 {
            LoweredValue::RecordVec(fields) if stored => Ok(&mut Arc::make_mut(fields)[self.stored[field]].1),
            record => lowered_ops::lowered_record_field_mut(record, self.names[field], at.span()).map_err(Exit::Fault),
        }
    }

    /// `record.field = value`
    #[inline]
    pub fn store(&self, record: &mut V, field: usize, value: V, at: At) -> Result<(), Exit> {
        *self.field_mut(record, field, at)? = lowered_run::lowered_held_value(value.0);
        Ok(())
    }

    /// `record.field += list`
    #[inline]
    pub fn extend(&self, record: &mut V, field: usize, list: &V, at: At) -> Result<(), Exit> {
        extend(self.field_mut(record, field, at)?, list);
        Ok(())
    }

    /// `record.field += [item]`
    #[inline]
    pub fn push(&self, record: &mut V, field: usize, item: V, at: At) -> Result<(), Exit> {
        push(self.field_mut(record, field, at)?, item);
        Ok(())
    }

    /// Takes the record at `index` out of a list of records, copying the list
    /// when another value shares it, so its fields can be changed in place.
    fn element_take(&self, list: &mut V, index: i64, at: At) -> Result<V, Exit> {
        if index < 0 || index as usize >= list.borrow().len() {
            return Err(Exit::Fault(RuntimeError::new("index-out-of-range", "list index").with_span(at.span())));
        }
        let index = index as usize;
        match &mut list.0 {
            LoweredValue::List(items) => Ok(V(std::mem::replace(&mut items[index], LoweredValue::Null))),
            LoweredValue::SharedList(items) => Ok(V(std::mem::replace(&mut Arc::make_mut(items)[index], LoweredValue::Null))),
            other => unreachable!("a checked list of records, not {}", other.type_name()),
        }
    }

    /// Puts back the record that `element_take` took from `list`.
    fn element_put(&self, list: &mut V, index: i64, record: V) {
        let index = index as usize;
        match &mut list.0 {
            LoweredValue::List(items) => items[index] = record.0,
            LoweredValue::SharedList(items) => Arc::make_mut(items)[index] = record.0,
            _ => unreachable!("a checked list of records"),
        }
    }

    /// `list[index].field = value`
    pub fn element_store(&self, list: &mut V, index: i64, field: usize, value: V, at: At) -> Result<(), Exit> {
        let mut record = self.element_take(list, index, at)?;
        let stored = self.field_mut(&mut record, field, at).map(|place| {
            *place = lowered_run::lowered_held_value(value.0);
        });
        self.element_put(list, index, record);
        stored
    }

    /// `list[index].field += [item]`
    pub fn element_push(&self, list: &mut V, index: i64, field: usize, item: V, at: At) -> Result<(), Exit> {
        let mut record = self.element_take(list, index, at)?;
        let pushed = self.field_mut(&mut record, field, at).map(|place| push(place, item));
        self.element_put(list, index, record);
        pushed
    }

    /// `list[index].field += other`
    pub fn element_extend(&self, list: &mut V, index: i64, field: usize, other: &V, at: At) -> Result<(), Exit> {
        let mut record = self.element_take(list, index, at)?;
        let extended = self.field_mut(&mut record, field, at).map(|place| extend(place, other));
        self.element_put(list, index, record);
        extended
    }
}

fn extend(list: &mut LoweredValue, other: &V) {
    let source = other.borrow();
    for index in 0..source.len() {
        push(list, source.at(index).expect("index in list").to_owned());
    }
}

/// Appends to a list, which is copied only when another value shares it.
#[inline]
fn push(list: &mut LoweredValue, item: V) {
    let item = lowered_run::lowered_held_value(item.0);
    match list {
        LoweredValue::DenseList(items) => {
            if let Err(item) = items.push_scalar(item) {
                let mut values = items.to_values();
                values.push(item);
                *list = lowered_run::lowered_held_value(LoweredValue::List(values));
            }
        }
        LoweredValue::SharedList(items) => Arc::make_mut(items).push(item),
        LoweredValue::List(items) => {
            items.push(item);
            let items = std::mem::replace(list, LoweredValue::Unit);
            *list = lowered_run::lowered_held_value(items);
        }
        other => unreachable!("a checked list, not {}", other.type_name()),
    }
}

/// The numbers of `range(start, end)`, which counts down when it starts above its end.
pub struct Range { next: i64, remaining: u64, descending: bool }

impl Iterator for Range {
    type Item = i64;

    #[inline]
    fn next(&mut self) -> Option<i64> {
        self.remaining = self.remaining.checked_sub(1)?;
        let value = self.next;
        self.next = if self.descending { value.wrapping_sub(1) } else { value.wrapping_add(1) };
        Some(value)
    }
}

/// The evaluator state that compiled code runs against.
pub struct Runtime<'e> {
    evaluator: &'e mut Evaluator,
    program: &'e FullProgram,
    /// Whether the code handled an error that a `?` had propagated.
    caught: Cell<bool>,
    /// Ordinary while checkpoints use the logical function call's span.
    call_span: Option<Span>,
    /// Test-only real entry witnesses, shared across all calls of a program.
    witness: bool,
}

impl<'e> Runtime<'e> {
    fn new(evaluator: &'e mut Evaluator, program: &'e FullProgram) -> Self {
        let witness = program.native.get().is_some_and(|table| table.1);
        Self { evaluator, program, caught: Cell::new(false), call_span: None, witness }
    }

    /// Change the checkpoint location only after the arguments have been evaluated.
    #[inline(always)]
    pub fn enter_call(&mut self, function: usize, at: At) -> Option<Span> {
        if self.witness && let Some(entry) = self.program.native.get().and_then(|table| table.get(function)) {
            entry.witness();
        }
        let prior = self.call_span;
        if prior.is_some() { self.call_span = Some(at.span()); }
        prior
    }

    #[inline(always)]
    pub fn leave_call(&mut self, prior: Option<Span>) { self.call_span = prior; }

    /// Drops an error that the program handles. A fault still leaves the function.
    pub fn caught(&self, exit: Exit) -> Result<(), Exit> {
        match exit {
            Exit::Raised(raised) => {
                if raised.path.is_some() { self.caught.set(true); }
                Ok(())
            }
            fault @ Exit::Fault(_) => Err(fault),
        }
    }

    /// A `Result` as a value. A fault still leaves the function.
    pub fn settle(&self, result: Result<V, Exit>) -> Result<V, Exit> {
        match result {
            Ok(value) => Ok(V::ok(value)),
            Err(Exit::Raised(raised)) => {
                if raised.path.is_some() { self.caught.set(true); }
                Ok(V(LoweredValue::ResultErr(Box::new(raised.error))))
            }
            Err(fault) => Err(fault),
        }
    }

    #[cold]
    fn fault(&self, kind: &str, message: &str, file: u32, start: u32, end: u32) -> Exit {
        Exit::Fault(RuntimeError::new(kind, message).with_span(At(file, start, end).span()))
    }

    /// Records that the `?` or the statement at `at` propagates the error, unless an earlier one did.
    #[cold]
    pub fn propagated(&self, mut exit: Exit, at: At) -> Exit {
        if let Exit::Raised(raised) = &mut exit {
            raised.path.get_or_insert_with(|| (at.span(), Vec::new()));
        }
        exit
    }

    /// Records that a propagated error leaves the call at `at` of the function at an index.
    #[cold]
    pub fn left(&self, mut exit: Exit, function: usize, at: At) -> Exit {
        if let Exit::Raised(raised) = &mut exit && let Some((_, frames)) = &mut raised.path {
            frames.push(read::frame(self.program, function, at.span()));
        }
        exit
    }

    /// Answers signals, deadlines and cancellation at a loop's back edge.
    #[inline(always)]
    pub fn poll(&mut self, at: At) -> Result<(), Exit> {
        self.evaluator.service_pending_signal_at(|| at.span()).map_err(Exit::Fault)?;
        self.evaluator.shutdown_abort_at(|| at.span()).map_err(Exit::Fault)
    }

    /// A while loop in the ordinary frame machine uses its function's
    /// logical call site, unlike a for/comprehension's explicit value span.
    #[inline(always)]
    pub fn poll_while(&mut self, at: At) -> Result<(), Exit> {
        let Runtime { evaluator, call_span, .. } = self;
        let call_span: &Option<Span> = call_span;
        evaluator.service_pending_signal_at(|| call_span.unwrap_or_else(|| at.span())).map_err(Exit::Fault)?;
        evaluator.shutdown_abort_at(|| call_span.unwrap_or_else(|| at.span())).map_err(Exit::Fault)
    }

    pub fn shape<const N: usize>(&self, fields: [&str; N]) -> Shape<N> { Shape::new(fields) }

    pub fn requirement(&self, function: usize, id: u32) -> Result<Requirement, String> {
        read::requirement(self.program, function, id).map(Requirement)
    }

    /// The constant that instruction `id` of the function at an index holds.
    pub fn prepared(&self, function: usize, id: u32) -> Result<V, String> { read::prepared(self.program, function, id).map(V) }

    /// `json.decode(text)`
    pub fn decode(&self, text: &str, at: At) -> Result<V, Exit> {
        crate::modules::codec::decode_json_into(text, at.span()).map(V).map_err(|error| Exit::raised(Value::Error(Box::new(error))))
    }

    /// `text.parse_int()` as the `Result` the interpreter produces.
    pub fn parse_int_result(&self, text: &str, at: At) -> V {
        match crate::modules::text::parse_int_text(text, at.span()) {
            Ok(value) => V(LoweredValue::ResultOk(Box::new(LoweredValue::Int(value)))),
            Err(error) => V(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(error))))),
        }
    }

    /// `text.parse_int_decimal()` as the `Result` the interpreter produces.
    pub fn parse_int_decimal_result(&self, text: &str, at: At) -> V {
        match crate::modules::text::parse_int_decimal_text(text, at.span()) {
            Ok(value) => V(LoweredValue::ResultOk(Box::new(LoweredValue::Int(value)))),
            Err(error) => V(LoweredValue::ResultErr(Box::new(Value::Error(Box::new(error))))),
        }
    }

    /// `text.parse_int_decimal()` whose error leaves the function.
    pub fn parse_int_decimal_exit(&self, text: &str, at: At) -> Result<V, Exit> {
        match crate::modules::text::parse_int_decimal_text(text, at.span()) {
            Ok(value) => Ok(V::int(value)),
            Err(error) => Err(Self::result_error(error)),
        }
    }

    /// `text.repeat(count)` as the `Result` the interpreter produces.
    pub fn text_repeat(&self, text: &str, count: i64) -> V { repeat_value(text.as_bytes(), count, true) }

    /// `text.repeat(count)` whose error leaves the function.
    pub fn text_repeat_exit(&self, text: &str, count: i64) -> Result<V, Exit> {
        repeat_exit(text.as_bytes(), count, true)
    }

    /// `data.repeat(count)` as the `Result` the interpreter produces.
    pub fn bytes_repeat(&self, data: R<'_>, count: i64) -> V { repeat_value(data.bytes(), count, false) }

    /// `data.repeat(count)` whose error leaves the function.
    pub fn bytes_repeat_exit(&self, data: R<'_>, count: i64) -> Result<V, Exit> {
        repeat_exit(data.bytes(), count, false)
    }

    /// `text.upper()`
    pub fn text_upper(&self, text: &str) -> V {
        V::string(if text.is_ascii() { text.to_ascii_uppercase() } else { crate::modules::text::upper_text(text) })
    }

    /// `text.trim()`
    pub fn text_trim(&self, text: &str) -> V { V::str(text.trim()) }

    /// `text.trim_end()`
    pub fn text_trim_end(&self, text: &str) -> V { V::str(text.trim_end()) }

    /// `text.translate(from, to)`
    pub fn text_translate(&self, text: &str, from: &str, to: &str) -> V {
        V::string(crate::modules::text::translate_text(text, from, to))
    }

    /// `text.fields(delimiter)`: whitespace fields for an empty delimiter.
    pub fn text_fields(&self, text: &str, delimiter: &str) -> V {
        V::list(crate::modules::text::fields_text(text, delimiter, V::str))
    }

    /// `map.keys()`
    pub fn map_keys(&self, map: R<'_>) -> V {
        V::list(map.entries().keys().map(|key| V(lowered_ops::lowered_map_key_value(key))).collect())
    }

    /// `data.compare(other)`: the interpreter's comparison record.
    pub fn bytes_compare(&self, left: R<'_>, right: R<'_>) -> V {
        let value = crate::modules::bytes::compare_record(left.bytes(), right.bytes());
        V(lowered_ops::lowered_value_from_runtime_any(&value).expect("a comparison record"))
    }

    /// `regex.matches(text)`
    pub fn matches(&mut self, regex: R<'_>, text: &str, at: At) -> Result<bool, Exit> {
        let LoweredValue::Regex(regex) = regex.borrowed() else { unreachable!("a checked Regex, not {}", regex.borrowed().type_name()) };
        self.evaluator.interruptible_search(at.span(), |interrupt| regex.regex.try_is_match(text, interrupt)).map_err(Exit::Fault)
    }

    /// `value.require(Type)`
    pub fn require(&self, value: V, requirement: &Requirement, at: At) -> Result<V, Exit> {
        let span = at.span();
        unwrap(V(require::require_value(self.evaluator, value.0, &requirement.0, span)))
    }

    /// The value of a `UInt`, or the fault that `place` reports for a negative one.
    #[inline]
    pub fn unsigned(&self, value: i64, place: &str, name: &str, at: At) -> Result<i64, Exit> {
        if value >= 0 { return Ok(value); }
        Err(self.fault("type-error", &format!("{place} violates UInt constraint in {name}"), at.0, at.1, at.2))
    }

    /// `needle in list`
    pub fn member(&self, needle: R<'_>, list: R<'_>, at: At) -> Result<bool, Exit> {
        let span = at.span();
        lowered_ops::lowered_membership_value(&needle.value(), list.borrowed(), span).map_err(Exit::Fault)
    }

    /// Appends what an interpolation of the value shows.
    pub fn show(&self, text: &mut String, value: &V, at: At) -> Result<(), Exit> {
        ValueView::Lowered(&value.0).push_display(text, at.span()).map_err(Exit::Fault)
    }

    #[cold]
    fn arithmetic(&self, op: BinaryOp, left: i64, right: i64, file: u32, start: u32, end: u32) -> Exit {
        match lowered_ops::checked_int_binary(op, left, right, At(file, start, end).span()) {
            Err(error) => Exit::Fault(error),
            Ok(_) => unreachable!("the inline operation overflowed"),
        }
    }

    #[inline(always)]
    pub fn add(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_add(right).ok_or_else(|| self.arithmetic(BinaryOp::Add, left, right, at.0, at.1, at.2))
    }

    #[inline(always)]
    pub fn sub(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_sub(right).ok_or_else(|| self.arithmetic(BinaryOp::Sub, left, right, at.0, at.1, at.2))
    }

    #[inline(always)]
    pub fn mul(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_mul(right).ok_or_else(|| self.arithmetic(BinaryOp::Mul, left, right, at.0, at.1, at.2))
    }

    #[inline(always)]
    pub fn div(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_div(right).ok_or_else(|| self.arithmetic(BinaryOp::Div, left, right, at.0, at.1, at.2))
    }

    #[inline(always)]
    pub fn rem(&self, left: i64, right: i64, at: At) -> Result<i64, Exit> {
        left.checked_rem(right).ok_or_else(|| self.arithmetic(BinaryOp::Rem, left, right, at.0, at.1, at.2))
    }

    /// `data.byte_at(index)`: the byte at an index, or nothing past either end.
    #[inline(always)]
    pub fn byte_at(&self, data: R<'_>, index: i64) -> Option<i64> { data.byte_at(index) }

    /// `bytes.read_le(data, width, offset)`: a field, or nothing outside it.
    #[inline(always)]
    pub fn bytes_read_le(&self, data: R<'_>, width: i64, offset: i64) -> Option<i64> {
        let bytes = data.bytes();
        let offset = usize::try_from(offset).ok()?;
        match width {
            1 => Some(i64::from(*bytes.get(offset)?)),
            2 => Some(i64::from(u16::from_le_bytes(bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?))),
            4 => Some(i64::from(u32::from_le_bytes(bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?))),
            8 => Some(u64::from_le_bytes(bytes.get(offset..offset.checked_add(8)?)?.try_into().ok()?) as i64),
            _ => None,
        }
    }

    /// `bytes.read_be(data, width, offset)`: a field, or nothing outside it.
    #[inline(always)]
    pub fn bytes_read_be(&self, data: R<'_>, width: i64, offset: i64) -> Option<i64> {
        let bytes = data.bytes();
        let offset = usize::try_from(offset).ok()?;
        match width {
            1 => Some(i64::from(*bytes.get(offset)?)),
            2 => Some(i64::from(u16::from_be_bytes(bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?))),
            4 => Some(i64::from(u32::from_be_bytes(bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?))),
            8 => Some(u64::from_be_bytes(bytes.get(offset..offset.checked_add(8)?)?.try_into().ok()?) as i64),
            _ => None,
        }
    }

    #[cold]
    fn result_error(error: RuntimeError) -> Exit { Exit::raised(Value::Error(Box::new(error))) }

    /// `bytes.pack_le(value, width)`
    pub fn bytes_pack_le(&self, value: i64, width: i64, at: At) -> Result<V, Exit> {
        crate::modules::bytes::pack_int_le(value, width, at.span()).map(|bytes| V::bytes(&bytes)).map_err(Self::result_error)
    }

    /// `bytes.pack_be(value, width)`
    pub fn bytes_pack_be(&self, value: i64, width: i64, at: At) -> Result<V, Exit> {
        crate::modules::bytes::pack_int_be(value, width, at.span()).map(|bytes| V::bytes(&bytes)).map_err(Self::result_error)
    }

    /// `bytes.pack_signed(value, width, endian)`
    pub fn bytes_pack_signed(&self, value: i64, width: i64, endian: &str, at: At) -> Result<V, Exit> {
        crate::modules::bytes::pack_signed(value, width, endian, at.span()).map(|bytes| V::bytes(&bytes)).map_err(Self::result_error)
    }

    /// The `(key, value)` pairs of a map, in key order, for `for {key, value} in map`.
    pub fn map_entries(&self, map: R<'_>) -> Vec<(V, V)> {
        map.entries().iter().map(|(key, value)| (V(lowered_ops::lowered_map_key_value(key)), V(value.clone()))).collect()
    }

    /// `error.field` for a named payload field of an error value.
    pub fn error_field(&self, error: R<'_>, name: &str, at: At) -> Result<V, Exit> {
        if let LoweredValue::Error(value) = error.borrowed()
            && let Value::Error(error) = value.as_ref()
            && let Some(field) = error.payload.get(name).and_then(lowered_ops::lowered_value_from_runtime_any)
        {
            return Ok(V(field));
        }
        Err(Exit::Fault(RuntimeError::new("missing-field", name.to_string()).with_span(at.span())))
    }

    /// `Family.Variant(a, b)`: a variant of an enum with fields.
    pub fn tag(&self, family: &str, variant: &str, fields: Vec<V>) -> V {
        let fields = fields.into_iter().map(|field| lowered_run::lowered_held_value(field.0)).collect();
        V(LoweredValue::Tag(Arc::new(LoweredTagValue {
            type_name: Name::intern(family),
            name: Arc::from(variant),
            fields,
            wire: None,
        })))
    }

    /// `base[start..end]` over a List, Str or Bytes; negative bounds count from the end.
    pub fn slice_value(&self, base: R<'_>, start: Option<i64>, end: Option<i64>, at: At) -> Result<V, Exit> {
        let base = base.value().into_owned();
        lowered_ops::lowered_slice_value(base, start.map(LoweredValue::Int), end.map(LoweredValue::Int), at.span())
            .map(V)
            .map_err(Exit::Fault)
    }

    /// `bytes.zero(length)`
    pub fn bytes_zero(&self, length: i64, at: At) -> Result<V, Exit> {
        crate::modules::bytes::zero(length, at.span()).map(|bytes| V::bytes(&bytes)).map_err(Self::result_error)
    }

    /// `bytes.from_ints(values)`: every value must be 0 to 255.
    pub fn bytes_from_ints(&self, values: R<'_>, at: At) -> Result<V, Exit> {
        let items = values.int_items().ok_or_else(|| self.fault("type-error", "bytes.from_ints expected List[Int]", at.0, at.1, at.2))?;
        crate::modules::bytes::from_ints(items.into_iter(), at.span()).map(|bytes| V::bytes(&bytes)).map_err(Self::result_error)
    }

    /// `bytes.concat(chunks)`
    pub fn bytes_concat(&self, chunks: R<'_>, at: At) -> Result<V, Exit> {
        let mut joined: Vec<u8> = Vec::new();
        for index in 0..chunks.count() {
            let chunk = chunks.get(index).ok_or_else(|| self.fault("type-error", "bytes.concat expected List[Bytes]", at.0, at.1, at.2))?;
            joined.extend_from_slice(chunk.bytes());
        }
        Ok(V::bytes(&joined))
    }

    /// `bytes.with_bytes(data, offset, patch)`: the patched data, or nothing when the range does not fit.
    pub fn bytes_with(&self, data: R<'_>, offset: i64, patch: R<'_>, _at: At) -> Option<V> {
        match crate::modules::bytes::with_bytes_arc(Arc::from(data.bytes()), offset, patch.bytes()) {
            Ok(bytes) => Some(V(LoweredValue::Bytes(bytes))),
            Err(_) => None,
        }
    }

    #[inline(always)]
    fn word_shift(&self, count: i64, at: At) -> Result<u32, Exit> {
        u32::try_from(count).ok().filter(|count| *count < 64).ok_or_else(|| self.fault("integer-bitset", "word shift count must be between 0 and 63", at.0, at.1, at.2))
    }

    /// `value.word_shl(count)`
    #[inline(always)]
    pub fn word_shl(&self, value: i64, count: i64, at: At) -> Result<i64, Exit> {
        Ok(value << self.word_shift(count, at)?)
    }

    /// `value.word_shr(count)`
    #[inline(always)]
    pub fn word_shr(&self, value: i64, count: i64, at: At) -> Result<i64, Exit> {
        Ok(((value as u64) >> self.word_shift(count, at)?) as i64)
    }

    /// `value.word_sar(count)`
    #[inline(always)]
    pub fn word_sar(&self, value: i64, count: i64, at: At) -> Result<i64, Exit> {
        Ok(value >> self.word_shift(count, at)?)
    }

    pub fn split(&self, text: &str, separator: &str) -> V {
        let parts = split_text(text, separator, None, |part| LoweredValue::Str(part.into()));
        V(lowered_run::lowered_held_value(LoweredValue::List(parts)))
    }

    #[inline]
    pub fn byte_slice(&self, text: &str, offset: i64, length: i64, at: At) -> Result<V, Exit> {
        let span = at.span();
        lowered_ops::lowered_byte_slice_text(text, offset, Some(length), span)
            .map(|text| V(LoweredValue::Str(text)))
            .map_err(Exit::Fault)
    }

    #[inline]
    pub fn byte_slice_to_end(&self, text: &str, offset: i64, at: At) -> Result<V, Exit> {
        let span = at.span();
        lowered_ops::lowered_byte_slice_text(text, offset, None, span)
            .map(|text| V(LoweredValue::Str(text)))
            .map_err(Exit::Fault)
    }

    /// `data.slice(offset)`, `data.slice(offset, length)`
    pub fn bytes_slice(&self, data: R<'_>, offset: i64, length: Option<i64>, at: At) -> Result<V, Exit> {
        let span = at.span();
        let (backing, start, end) = lowered_ops::lowered_bytes_parts(&data.borrowed()).expect("a checked Bytes");
        let range = crate::modules::bytes::slice_range(end - start, offset, length, span).map_err(Exit::Fault)?;
        Ok(V(super::lowered_bytes_view_value(backing, start + range.start, start + range.end)))
    }

    /// `data.starts_with(prefix)`
    #[inline]
    pub fn bytes_starts_with(&self, data: R<'_>, prefix: R<'_>) -> bool {
        data.bytes().starts_with(prefix.bytes())
    }

    /// `data.ends_with(suffix)`
    #[inline]
    pub fn bytes_ends_with(&self, data: R<'_>, suffix: R<'_>) -> bool {
        data.bytes().ends_with(suffix.bytes())
    }

    /// `data.find(needle, start)`: the byte offset of `needle`, or nothing.
    #[inline]
    pub fn bytes_find(&self, data: R<'_>, needle: R<'_>, start: i64) -> Option<i64> {
        let position = lowered_ops::lowered_find_bytes(data.bytes(), needle.bytes(), start);
        (position >= 0).then_some(position)
    }

    /// `text.find(needle, start)`: the byte offset of `needle`, or nothing.
    #[inline]
    pub fn text_find(&self, text: &str, needle: &str, start: i64) -> Option<i64> {
        let position = lowered_ops::lowered_find_text_bytes(text, needle, start);
        (position >= 0).then_some(position)
    }

    /// `data.hex()`
    pub fn bytes_hex(&self, data: R<'_>) -> V { V::string(crate::modules::bytes::hex_encode(data.bytes())) }

    /// `data.utf8()` as the `Result` value the interpreter produces.
    pub fn bytes_utf8(&self, data: R<'_>) -> V {
        match std::str::from_utf8(data.bytes()) {
            Ok(text) => V(LoweredValue::ResultOk(Box::new(LoweredValue::Str(text.into())))),
            Err(error) => V(LoweredValue::ResultErr(Box::new(error_constructor(
                "invalid-utf8",
                format!("byte data is not valid UTF-8 at byte {}", error.valid_up_to()),
            )))),
        }
    }

    /// `data.utf8()` whose error leaves the function as an `Exit`.
    pub fn bytes_utf8_result(&self, data: R<'_>) -> Result<V, Exit> {
        match std::str::from_utf8(data.bytes()) {
            Ok(text) => Ok(V::str(text)),
            Err(error) => Err(Self::result_error(RuntimeError::new(
                "invalid-utf8",
                format!("byte data is not valid UTF-8 at byte {}", error.valid_up_to()),
            ))),
        }
    }

    /// `data.decode_lossy()`
    pub fn bytes_decode_lossy(&self, data: R<'_>) -> V { V::string(String::from_utf8_lossy(data.bytes()).into_owned()) }

    /// `text.replace(from, to)`
    pub fn text_replace(&self, text: &str, from: &str, to: &str) -> V { V::string(text.replace(from, to)) }

    /// Stable sort of `(key, item)` pairs by the interpreter's sort key order.
    pub fn sort_pairs(&self, pairs: &mut Vec<(V, V)>, descending: bool, at: At) -> Result<V, Exit> {
        for (key, _) in pairs.iter() {
            if !lowered_ops::lowered_sort_key_orderable(&key.0) {
                let message = format!(
                    "sort-by keys must be Int, Str, Bool, Path, or Records of supported keys; found {}",
                    key.0.type_name()
                );
                return Err(self.fault("stream-sort-key", &message, at.0, at.1, at.2));
            }
        }
        pairs.sort_by(|(left, _), (right, _)| {
            let ordering = lowered_ops::compare_lowered_sort_keys(&left.0, &right.0);
            if descending { ordering.reverse() } else { ordering }
        });
        Ok(V::list(std::mem::take(pairs).into_iter().map(|(_, item)| item).collect()))
    }

    pub fn lower(&self, text: &str, at: At) -> Result<V, Exit> {
        lowered_ops::lowered_method_value(LoweredValue::Str(text.into()), "lower", super::MethodArgs::new(), at.span())
            .map(V)
            .map_err(Exit::Fault)
    }

    /// `list[index]`
    #[inline(always)]
    pub fn list_at<'a>(&self, list: R<'a>, index: i64, at: At) -> Result<R<'a>, Exit> {
        list.get(index).ok_or_else(|| self.fault("index-out-of-range", "list index", at.0, at.1, at.2))
    }

    /// `list.get(index)` as a `Result` value: `Ok(item)` or `Err(index-out-of-bounds)`.
    #[inline]
    pub fn list_get(&self, list: R<'_>, index: i64) -> Result<V, Exit> {
        match list.get(index) {
            Some(value) => Ok(value.to_owned()),
            None => Err(Self::result_error(RuntimeError::new(
                "index-out-of-bounds",
                format!("list index {index} is out of bounds"),
            ))),
        }
    }

    /// `map.get(key)` for a `Str` key, as a `Result` value: `Ok(value)` or `Err(map-missing)`.
    #[inline]
    pub fn text_map_get(&self, map: R<'_>, key: &str) -> Result<V, Exit> {
        match map.text_entry(key) {
            Some(value) => Ok(value.to_owned()),
            None => Err(Self::result_error(RuntimeError::new(
                "map-missing",
                format!("map has no key Str({key:?})"),
            ))),
        }
    }

    /// `map.get(key)` for an `Int` key, as a `Result` value: `Ok(value)` or `Err(map-missing)`.
    #[inline]
    pub fn int_map_get(&self, map: R<'_>, key: i64) -> Result<V, Exit> {
        match map.int_entry(key) {
            Some(value) => Ok(value.to_owned()),
            None => Err(Self::result_error(RuntimeError::new(
                "map-missing",
                format!("map has no key Int({key})"),
            ))),
        }
    }

    /// `map[key]` for an `Int` key.
    #[inline]
    pub fn int_at<'a>(&self, map: R<'a>, key: i64, at: At) -> Result<R<'a>, Exit> {
        map.int_entry(key).ok_or_else(|| self.missing(map, key, at))
    }

    #[cold]
    fn missing(&self, map: R<'_>, key: i64, at: At) -> Exit {
        match lowered_ops::lowered_index_ref(map.borrowed(), &LoweredValue::Int(key), at.span()) {
            Err(error) => Exit::Fault(error),
            Ok(_) => unreachable!("a missing key"),
        }
    }

    /// `list.join(separator)`
    pub fn join(&self, list: R<'_>, separator: R<'_>, at: At) -> Result<V, Exit> {
        let dense;
        let items = match list.borrowed() {
            LoweredValue::DenseList(values) => {
                dense = values.to_values();
                dense.as_slice()
            }
            _ => list.items(),
        };
        lowered_ops::lowered_join_list(items, std::slice::from_ref(separator.borrowed()), at.span()).map(V).map_err(Exit::Fault)
    }

    /// `range(start, end)`
    #[inline]
    pub fn range(&self, start: i64, end: i64, at: At) -> Result<Range, Exit> {
        lowered_run::indexed_run::indexed_range_bounds(&LoweredValue::Int(start), &LoweredValue::Int(end), at.span())
            .map(|(start, end)| Range { next: start, remaining: start.abs_diff(end), descending: start > end })
            .map_err(Exit::Fault)
    }

    /// `list[-distance]`
    #[inline]
    pub fn from_end<'a>(&self, list: R<'a>, distance: usize, at: At) -> Result<R<'a>, Exit> {
        list.len().checked_sub(distance).and_then(|index| list.at(index))
            .ok_or_else(|| self.fault("index-out-of-range", "list index", at.0, at.1, at.2))
    }

    /// `list[index] = value`
    #[inline]
    pub fn list_store(&self, list: &mut V, index: i64, value: V, at: At) -> Result<(), Exit> {
        if index as usize >= list.borrow().len() {
            return Err(self.fault("index-out-of-range", "list index", at.0, at.1, at.2));
        }
        match &mut list.0 {
            LoweredValue::DenseList(items) => {
                if items.assign(index as usize, &value.0).is_err() {
                    let mut values = items.to_values();
                    values[index as usize] = lowered_run::lowered_held_value(value.0);
                    list.0 = lowered_run::lowered_held_value(LoweredValue::List(values));
                }
            }
            LoweredValue::List(items) => items[index as usize] = lowered_run::lowered_held_value(value.0),
            LoweredValue::SharedList(items) => lowered_run::store_list_item(items, index as usize, value.0),
            other => unreachable!("a checked list, not {}", other.type_name()),
        }
        Ok(())
    }

    /// `left + right` for lists: the items of `left` followed by the items of `right`.
    pub fn list_concat(&self, left: V, right: R<'_>) -> V {
        let mut left = left;
        extend(&mut left.0, &right.to_owned());
        left
    }

    /// `list += [value]`
    #[inline]
    pub fn list_push(&self, list: &mut V, value: V) { push(&mut list.0, value); }

    /// `list += other`
    pub fn list_extend(&self, list: &mut V, other: &V) { extend(&mut list.0, other); }

    /// `map[key] = value` for a map whose keys are `Int`.
    #[inline]
    pub fn int_map_store(&self, map: &mut V, key: i64, value: V) {
        match &mut map.0 {
            LoweredValue::Map(entries) => lowered_run::store_map_entry(entries, MapKeyRef::Int(key), value.0),
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
    }

    /// `map[key] = value` for a map whose keys are `Str`.
    #[inline]
    pub fn text_map_store(&self, map: &mut V, key: &str, value: V) {
        match &mut map.0 {
            LoweredValue::Map(entries) => lowered_run::store_map_entry(entries, MapKeyRef::Str(key), value.0),
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
    }

}

impl V {
    #[inline]
    pub fn int(value: i64) -> Self { Self(LoweredValue::Int(value)) }
    #[inline]
    pub fn bool(value: bool) -> Self { Self(LoweredValue::Bool(value)) }
    #[inline]
    pub fn str(text: &str) -> Self { Self(LoweredValue::Str(text.into())) }
    #[inline]
    pub fn bytes(data: &[u8]) -> Self { Self(LoweredValue::Bytes(Arc::from(data))) }
    #[inline]
    pub fn empty_list() -> Self { Self(LoweredValue::List(Vec::new())) }
    #[inline]
    pub fn empty_map() -> Self { Self(LoweredValue::Map(Arc::new(BTreeMap::new()))) }
    #[inline]
    pub fn null() -> Self { Self(LoweredValue::Null) }
    #[inline]
    pub fn unit() -> Self { Self(LoweredValue::Unit) }
    #[inline]
    pub fn string(text: String) -> Self { Self(LoweredValue::Str(text.into())) }
    /// The texts one after the other.
    pub fn concat(parts: &[&str]) -> Self { Self(LoweredValue::Str(lowered_ops::arc_str_concat(parts.iter().copied()))) }
    #[inline]
    pub fn optional(value: Option<i64>) -> Self { value.map_or_else(Self::null, Self::int) }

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
    pub fn text(&self) -> &str { self.borrow().text() }

    #[inline]
    pub fn borrow(&self) -> R<'_> { R::borrow(&self.0) }
}

impl<'a> R<'a> {
    #[inline]
    fn borrow(value: &'a LoweredValue) -> Self { Self(ReadValue::Borrowed(value)) }

    #[inline]
    fn borrowed(self) -> &'a LoweredValue {
        let ReadValue::Borrowed(value) = self.0 else { unreachable!("expected a non-scalar") };
        value
    }

    #[inline]
    fn value(self) -> std::borrow::Cow<'a, LoweredValue> {
        use std::borrow::Cow;
        match self.0 {
            ReadValue::Borrowed(value) => Cow::Borrowed(value),
            ReadValue::Int(value) => Cow::Owned(LoweredValue::Int(value)),
            ReadValue::Null => Cow::Owned(LoweredValue::Null),
        }
    }

    #[inline]
    fn len(self) -> usize {
        match self.borrowed() {
            LoweredValue::DenseList(super::DenseList::Ints(values)) => values.len(),
            LoweredValue::DenseList(super::DenseList::OptInts(values)) => values.values.len(),
            LoweredValue::Bytes(bytes) => bytes.len(),
            LoweredValue::BytesView(view) => view.as_slice().len(),
            LoweredValue::Str(text) => text.len(),
            LoweredValue::Map(entries) => entries.len(),
            _ => self.items().len(),
        }
    }

    #[inline]
    fn at(self, index: usize) -> Option<Self> {
        match self.borrowed() {
            LoweredValue::DenseList(super::DenseList::Ints(values)) => {
                values.get(index).map(|value| Self(ReadValue::Int(*value)))
            }
            LoweredValue::DenseList(items) => Some(Self(match items.get(index)? {
                LoweredValue::Int(value) => ReadValue::Int(value),
                LoweredValue::Null => ReadValue::Null,
                _ => unreachable!("dense lists hold optional integers"),
            })),
            _ => self.items().get(index).map(Self::borrow),
        }
    }

    #[inline]
    fn items(self) -> &'a [LoweredValue] {
        match self.borrowed() {
            LoweredValue::SharedList(items) => items,
            LoweredValue::List(items) => items,
            other => unreachable!("a checked list, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn count(self) -> i64 { self.len() as i64 }

    /// The bytes of a `Bytes` or `BytesView` value.
    #[inline]
    pub fn bytes(self) -> &'a [u8] {
        match self.borrowed() {
            LoweredValue::Bytes(bytes) => bytes,
            LoweredValue::BytesView(view) => view.as_slice(),
            other => unreachable!("a checked Bytes, not {}", other.type_name()),
        }
    }

    /// `data.byte_at(index)`: the byte at an index, or nothing past either end.
    #[inline]
    pub fn byte_at(self, index: i64) -> Option<i64> {
        self.bytes().get(usize::try_from(index).ok()?).copied().map(i64::from)
    }

    /// The integers of a `List[Int]` in order, or nothing when it holds another value.
    pub fn int_items(self) -> Option<Vec<i64>> {
        match self.borrowed() {
            LoweredValue::DenseList(crate::runtime::eval::DenseList::Ints(values)) => Some(values.as_ref().clone()),
            LoweredValue::DenseList(_) => None,
            LoweredValue::List(_) | LoweredValue::SharedList(_) => {
                let mut ints = Vec::with_capacity(self.items().len());
                for item in self.items() {
                    let LoweredValue::Int(value) = item else { return None };
                    ints.push(*value);
                }
                Some(ints)
            }
            _ => None,
        }
    }

    /// `list.get(index)` whose `Err` a following `??` discards.
    #[inline]
    pub fn get(self, index: i64) -> Option<R<'a>> {
        usize::try_from(index).ok().and_then(|index| self.at(index))
    }

    /// `map.get(key)` for a `Str` key.
    #[inline]
    pub fn text_entry(self, key: &str) -> Option<R<'a>> { MapKeyRef::Str(key).get(self.entries()).map(R::borrow) }

    /// A field of a record or a `Str`-keyed entry of a map, as a decoded JSON object holds.
    pub fn field_entry(self, key: &str) -> Option<R<'a>> {
        match self.borrowed() {
            LoweredValue::Record(fields) => fields.get(key).map(R::borrow),
            LoweredValue::RecordVec(fields) => fields.iter().find(|(name, _)| name.as_str().as_str() == key).map(|(_, value)| R::borrow(value)),
            LoweredValue::Map(_) => MapKeyRef::Str(key).get(self.entries()).map(R::borrow),
            _ => None,
        }
    }

    /// `map.get(key)` for an `Int` key.
    #[inline]
    pub fn int_entry(self, key: i64) -> Option<R<'a>> { MapKeyRef::Int(key).get(self.entries()).map(R::borrow) }

    #[inline]
    fn entries(self) -> &'a BTreeMap<MapKey, LoweredValue> {
        match self.borrowed() {
            LoweredValue::Map(entries) => entries,
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
    }

    /// The value inside `Ok(value)`, or nothing for an `Err`; `unit_only` matches only `Ok(())`.
    #[inline]
    pub fn result_ok(self, unit_only: bool) -> Option<V> {
        match self.borrowed() {
            LoweredValue::ResultOk(inner) => {
                if unit_only && !matches!(inner.as_ref(), LoweredValue::Unit) {
                    None
                } else {
                    Some(V((**inner).clone()))
                }
            }
            LoweredValue::ResultErr(_) => None,
            other => unreachable!("a checked Result, not {}", other.type_name()),
        }
    }

    /// The error inside `Err(error)`, or nothing for an `Ok`; `unit_only` matches only `Err(())`.
    #[inline]
    pub fn result_err(self, unit_only: bool) -> Option<V> {
        match self.borrowed() {
            LoweredValue::ResultErr(inner) => {
                if unit_only && !matches!(inner.as_ref(), Value::Unit) {
                    return None;
                }
                lowered_ops::lowered_value_from_runtime_any(inner).map(V)
            }
            LoweredValue::ResultOk(_) => None,
            other => unreachable!("a checked Result, not {}", other.type_name()),
        }
    }

    /// Whether the value is an error of that family identity and variant.
    #[inline]
    pub fn error_is(self, family: &str, variant: &str) -> bool {
        match self.borrowed() {
            LoweredValue::Error(error) => match error.as_ref() {
                Value::Error(error) => {
                    error.family_identity() == Name::intern(family)
                        && error.variant_name() == Name::intern(variant)
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// One payload field of a checked error value, as an owned value.
    pub fn error_field(self, name: &str) -> Option<V> {
        match self.borrowed() {
            LoweredValue::Error(error) => match error.as_ref() {
                Value::Error(error) => error
                    .payload
                    .get(name)
                    .and_then(lowered_ops::lowered_value_from_runtime_any)
                    .map(V),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the value is the variant of its enum with that name.
    #[inline]
    pub fn is(self, variant: &str) -> bool {
        match self.borrowed() {
            LoweredValue::Tag(tag) => &*tag.name == variant,
            other => unreachable!("a checked enum, not {}", other.type_name()),
        }
    }

    /// How many fields a checked variant value carries.
    #[inline]
    pub fn tag_arity(self) -> usize {
        match self.borrowed() {
            LoweredValue::Tag(tag) => tag.fields.len(),
            other => unreachable!("a checked enum, not {}", other.type_name()),
        }
    }

    /// Field `index` of a checked variant value, borrowed in place.
    pub fn tag_field(self, index: usize, at: At) -> Result<R<'a>, Exit> {
        match self.borrowed() {
            LoweredValue::Tag(tag) => match tag.fields.get(index) {
                Some(field) => Ok(R::borrow(field)),
                None => {
                    let message = format!("variant {} has no field {index}", tag.name);
                    Err(Exit::Fault(RuntimeError::new("type-error", &message).with_span(at.span())))
                }
            },
            other => unreachable!("a checked enum, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn is_null(self) -> bool { matches!(self.0, ReadValue::Null | ReadValue::Borrowed(LoweredValue::Null)) }

    #[inline]
    pub fn text(self) -> &'a str {
        match self.borrowed() {
            LoweredValue::Str(text) => text,
            LoweredValue::StrView(view) => view.as_str(),
            other => unreachable!("a checked Str, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn int(self) -> i64 {
        match self.0 {
            ReadValue::Int(value) => value,
            ReadValue::Borrowed(LoweredValue::Int(value)) => *value,
            _ => unreachable!("expected an Int"),
        }
    }

    #[inline]
    pub fn bool(self) -> bool {
        match self.borrowed() {
            LoweredValue::Bool(value) => *value,
            other => unreachable!("a checked Bool, not {}", other.type_name()),
        }
    }

    #[inline]
    pub fn to_owned(self) -> V { V(self.value().into_owned()) }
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

/// A value of an error family: `Family.Variant(field: value, ..)`.
pub fn error_value(family: &str, identity: &str, variant: &str, fields: Vec<(&str, V)>) -> V {
    let mut payload = RecordMap::new();
    for (name, value) in fields {
        payload.insert(Arc::from(name), value.0.into_value());
    }
    let message = match payload.get("message") {
        Some(Value::Str(message)) => message.to_string(),
        _ => format!("{family}.{variant}"),
    };
    V(LoweredValue::Error(Box::new(identified_structured_error_constructor(family, identity, variant, payload, Vec::new(), message))))
}

/// `Err(error)` of an error value that a call returned.
#[cold]
pub fn raise_value(value: V) -> Exit {
    match value.0 {
        LoweredValue::Error(error) => Exit::raised(*error),
        other => unreachable!("a checked error value, not {}", other.type_name()),
    }
}

/// What a `Result` value holds.
pub fn unwrap(result: V) -> Result<V, Exit> {
    match result.0 {
        LoweredValue::ResultOk(value) => Ok(V(*value)),
        LoweredValue::ResultErr(error) => Err(Exit::raised(*error)),
        other => unreachable!("a checked Result, not {}", other.type_name()),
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

/// `left == right`
pub fn same(left: R<'_>, right: R<'_>) -> bool { super::lowered_values_semantically_equal(&left.value(), &right.value()) }

#[test]
fn dense_list_reads_and_writes_preserve_snapshots() {
    let mut program = Program::load("lists.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let mut values = V::empty_list();
        for n in 0..16 { runtime.list_push(&mut values, V::int(n)); }
        assert!(matches!(values.0, LoweredValue::DenseList(_)));
        let original = values.clone();
        runtime.list_push(&mut values, V::null());
        runtime.list_store(&mut values, 0, V::int(42), at).unwrap();
        assert_eq!(original.borrow().count(), 16);
        assert_eq!(original.borrow().get(0).unwrap().int(), 0);
        assert_eq!(runtime.list_at(values.borrow(), 0, at).unwrap().int(), 42);
        let last = runtime.from_end(values.borrow(), 1, at).unwrap();
        assert!(last.is_null() && same(last, V::null().borrow()));
        assert!(runtime.member(last, values.borrow(), at).unwrap());
        assert!(runtime.list_at(values.borrow(), -1, at).is_err());
        assert!(runtime.list_store(&mut values, 17, V::int(0), at).is_err());
        runtime.list_extend(&mut values, &original);
        assert_eq!(values.borrow().count(), 33);
        assert_eq!(values.borrow().get(32).unwrap().to_owned().borrow().int(), 15);
        let mut mixed = original.clone();
        runtime.list_store(&mut mixed, 1, V::str("one"), at).unwrap();
        assert_eq!(mixed.borrow().get(1).unwrap().text(), "one");
        assert_eq!(original.borrow().get(1).unwrap().int(), 1);
        let mut extended = original.clone();
        runtime.list_push(&mut extended, V::str("end"));
        assert_eq!(extended.borrow().get(16).unwrap().text(), "end");
    });
}

fn repeat_value(bytes: &[u8], count: i64, as_text: bool) -> V {
    let kind = if as_text { "str-repeat" } else { "bytes-repeat" };
    let Some(repeated) = crate::runtime::text_bytes::repeat_bytes(bytes, count) else {
        return V(LoweredValue::ResultErr(Box::new(error_constructor(kind, "repeated value exceeds available capacity"))));
    };
    let value = if as_text {
        LoweredValue::Str(String::from_utf8(repeated).expect("whole UTF-8 repetitions remain UTF-8").into())
    } else {
        LoweredValue::Bytes(repeated.into())
    };
    V(LoweredValue::ResultOk(Box::new(value)))
}

fn repeat_exit(bytes: &[u8], count: i64, as_text: bool) -> Result<V, Exit> {
    let kind = if as_text { "str-repeat" } else { "bytes-repeat" };
    let Some(repeated) = crate::runtime::text_bytes::repeat_bytes(bytes, count) else {
        return Err(Runtime::result_error(RuntimeError::new(kind, "repeated value exceeds available capacity")));
    };
    let value = if as_text {
        LoweredValue::Str(String::from_utf8(repeated).expect("whole UTF-8 repetitions remain UTF-8").into())
    } else {
        LoweredValue::Bytes(repeated.into())
    };
    Ok(V(value))
}

/// `text.byte_at(index)`
#[inline]
pub fn byte_at(text: &str, index: i64) -> Option<i64> {
    usize::try_from(index).ok().and_then(|index| text.as_bytes().get(index)).copied().map(i64::from)
}

/// `text.count_chars()`
#[inline]
pub fn count_chars(text: &str) -> i64 { text.chars().count() as i64 }

/// `text.ord()`
#[inline]
pub fn ord(text: &str) -> Option<i64> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(scalar), None) => Some(i64::from(u32::from(scalar))),
        _ => None,
    }
}

/// `text.parse_int()` whose error nothing reads.
#[inline]
pub fn parse_int(text: &str) -> Option<i64> { crate::modules::text::parse_int_text(text, Span::new(SourceId::new(0), 0, 0)).ok() }

/// `text.find(needle)`
#[inline]
pub fn find(text: &str, needle: &str) -> Option<i64> {
    let position = lowered_ops::lowered_find_text_bytes(text, needle, 0);
    (position >= 0).then_some(position)
}

impl Evaluator {
    /// The image of a prepared program, and its verified functions, each at its own index.
    pub(crate) fn native_parts(&self, plan: &CompactIndexedRunPlan) -> Result<(Vec<u8>, Vec<read::Function>), String> {
        let program = self.indexed_program.as_ref().ok_or("the program was not lowered")?;
        let prepared = self.prepared_image(plan, program.verified_byte_arguments()).ok_or("the program has no image")?;
        if prepared.selection != PreparedImageSelection::WholeEntry { return Err("the image holds only a part of the program".into()); }
        Ok((prepared.image, read::functions(program)?))
    }

    pub(crate) fn install_native<I: Send + Sync + 'static>(
        &mut self, natives: &'static [Native<I>], constants: fn(&Runtime<'_>) -> Result<I, String>,
    ) -> Result<(), String> {
        let program = Arc::clone(self.indexed_program.as_ref().ok_or("no program")?);
        let _symbols = program.symbol_owner().enter();
        Table::install(&Runtime::new(self, &program), natives, constants)
    }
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

    /// The verified code of every function, each at its own index.
    pub fn read(&self) -> Result<Vec<read::Function>, String> { read::functions(&self.program) }

    /// The function that a name of the program's own module declares.
    fn index(&self, function: &str) -> usize {
        let key = LoweredFunctionKey::Name(self.program.symbol_owner().with_current(|| Name::intern(function)));
        let view = [CallableKind::Pure, CallableKind::Proc].into_iter()
            .find_map(|kind| self.program.function_view(key, kind).ok().flatten());
        view.unwrap_or_else(|| panic!("the program has no function {function}")).index()
    }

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
        let index = self.index(function);
        let (key, kind) = self.program.symbol_owner().with_current(|| self.program.function_identity(index))
            .expect("a verified function has a declaration");
        self.evaluator.eval_indexed_with_invocation(
            &self.program,
            key,
            kind,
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
        body(&mut Runtime::new(&mut self.evaluator, &self.program))
    }

    /// Calls a compiled function in place of the interpreted one.
    pub fn native<I>(&mut self, native: &Native<I>, image: &I, arguments: &[V]) -> Result<V, RuntimeError> {
        let start = At(self.source.raw() as u32, 0, 0);
        let arguments: Vec<LoweredValue> = arguments.iter().map(|value| value.0.clone()).collect();
        self.evaluator.pending_traceback = None;
        let raised = match self.with_runtime(|runtime| {
            (native.run)(runtime, image, Args(&arguments)).map_err(|exit| runtime.left(exit, native.index, start))
        }) {
            Ok(value) => return Ok(if native.fallible { V::ok(value) } else { value }),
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
