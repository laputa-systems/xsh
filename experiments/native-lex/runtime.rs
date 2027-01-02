//! The runtime operations that code compiled from XSH calls.
//!
//! This is a child of `runtime::eval` behind the `native-lex` feature, so it reaches the
//! evaluator's own values and operations without widening the visibility of any of them.

pub mod read;
pub use super::native_profile::FunctionFrame;
pub use xsh_registry::RuntimeOp;

use super::indexed::full::PreparedInvocationBindings;
use super::native_profile;
use super::lower;
use super::lowered_ops;
use super::lowered_run;
use super::require;
use super::type_view::ValueView;
use super::prepared_image::PreparedImageSelection;
use super::{CompactIndexedRunPlan, Evaluator, FullProgram, LoweredFunctionKey, LoweredTagValue, LoweredType, LoweredTypeCheck, LoweredValue, RuntimeBindingIdentity};
use crate::map_key::{MapKey, MapKeyRef};
use crate::modules::text::split_text;
pub use crate::runtime::value::RuntimeError;
use crate::runtime::value::{PathValue, RecordMap, Value, error_constructor, identified_structured_error_constructor};
use crate::source::{SourceId, SourceMap, Span};
use crate::sema::types::CallableKind;
use crate::symbol::Name;
use crate::syntax::node::{BinaryOp, Effect};
use crate::syntax::parser::Parser;
use crate::trace::{TraceError, Traceback, TracebackFrame, TracebackRenderer};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Calls that entered compiled code from the interpreter, and the wall nanoseconds they took:
/// argument and result passing included.
static NATIVE_BOUNDARY_CALLS: AtomicU64 = AtomicU64::new(0);
static NATIVE_BOUNDARY_NS: AtomicU64 = AtomicU64::new(0);

/// Calls that left compiled code for an interpreted function, and the wall nanoseconds they took.
static INTERPRETED_BOUNDARY_CALLS: AtomicU64 = AtomicU64::new(0);
static INTERPRETED_BOUNDARY_NS: AtomicU64 = AtomicU64::new(0);

/// The boundary calls made so far, and the wall time spent in them.
pub fn native_boundary_stats() -> (u64, u64) {
    (NATIVE_BOUNDARY_CALLS.load(Ordering::Relaxed), NATIVE_BOUNDARY_NS.load(Ordering::Relaxed))
}

/// The native-to-interpreted boundary calls made so far, and the wall time spent in them.
pub fn interpreted_boundary_stats() -> (u64, u64) {
    (INTERPRETED_BOUNDARY_CALLS.load(Ordering::Relaxed), INTERPRETED_BOUNDARY_NS.load(Ordering::Relaxed))
}

/// Compiled recursion may descend this far below the outermost compiled frame of the thread.
/// Direct recursive calls past it fall back to interpreted execution, which runs on the
/// evaluator's own frames, so compiled recursion never exhausts the machine stack.
const NATIVE_STACK_BUDGET: usize = 1024 * 1024;

#[derive(Clone, Copy)]
struct NativeStack {
    /// How many compiled runs are open on this thread.
    open: usize,
    /// The stack address of the outermost open compiled run, captured when `open` was 0.
    base: usize,
}

thread_local! {
    static NATIVE_STACK: Cell<NativeStack> = const { Cell::new(NativeStack { open: 0, base: 0 }) };
}

/// Anchors this thread's compiled stack budget at the calling frame and returns the anchor.
///
/// A compiled run keeps the anchor in its `Runtime`; only entering compiled code from
/// interpreted code touches the thread-local state, not every compiled call.
#[inline]
fn open_native_stack() -> usize {
    NATIVE_STACK.with(|stack| {
        let mut state = stack.get();
        if state.open == 0 { state.base = stack_probe(); }
        state.open += 1;
        stack.set(state);
        state.base
    })
}

#[inline]
fn close_native_stack() {
    NATIVE_STACK.with(|stack| {
        let mut state = stack.get();
        state.open -= 1;
        if state.open == 0 { state.base = 0; }
        stack.set(state);
    });
}

/// The address of a local of the calling frame, close to the current stack depth.
#[inline(always)]
fn stack_probe() -> usize {
    let probe = 0u8;
    std::ptr::addr_of!(probe) as usize
}

/// Whether entering another compiled function would descend past the compiled stack budget.
pub fn native_stack_exhausted() -> bool {
    NATIVE_STACK.with(|stack| {
        let state = stack.get();
        if state.open == 0 { return false; }
        state.base.checked_sub(stack_probe()).unwrap_or(0) >= NATIVE_STACK_BUDGET
    })
}

/// The shape of the value a boundary call expects from its interpreted callee.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoundaryReturn {
    /// A plain value.
    Plain,
    /// A `Result`: an `Ok` payload, or an `Err` raised to the caller.
    Result,
    /// A `Unit`-returning function.
    Unit,
}

/// One native-to-interpreted call site, as the compiled module declares it.
#[derive(Clone, Copy, Debug)]
pub struct Boundary {
    /// The interpreted function, at its index in the program's function table.
    pub target: usize,
    /// The fixed number of arguments the call passes.
    pub arity: usize,
    /// The return shape the compiled call site expects.
    pub returns: BoundaryReturn,
    /// Bits of the effects the calling function permits at this boundary.
    pub effects: u8,
}

/// Whether the evaluator has a native route for a module call operation.
pub fn module_call_supported(op: RuntimeOp) -> bool { Evaluator::lowered_module_op_supported(op) }

/// The bit of one effect in a boundary's effect mask, in `Effect::ALL` order.
pub fn effect_bits(effects: &[Effect]) -> u8 {
    let mut bits = 0u8;
    for effect in effects {
        if let Some(index) = Effect::ALL.iter().position(|known| known == effect) {
            bits |= 1 << index;
        }
    }
    bits
}

fn all_effect_bits() -> u8 { effect_bits(&Effect::ALL) }

fn effect_names(bits: u8) -> String {
    Effect::ALL.iter().enumerate()
        .filter(|(index, _)| bits & (1 << index) != 0)
        .map(|(_, effect)| effect.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// An owned XSH value, in the evaluator's own representation.
#[derive(Clone, Debug)]
pub struct V(LoweredValue);

/// A record literal under construction, preserving its actual base fields.
pub struct RecordSpread {
    base: LoweredValue,
    overrides: super::RecordFieldBuffer,
    span: Option<Span>,
}

impl RecordSpread {
    pub fn field(&mut self, name: &str, value: V) {
        lowered_run::indexed_run::put_record_override(&mut self.overrides, Name::intern(name), value.0);
    }

    pub fn finish(self) -> Result<V, Exit> {
        lowered_run::indexed_run::finish_leading_spread(self.base, self.overrides, self.span, None)
            .map(V)
            .map_err(Exit::fault)
    }
}

/// A list literal built from runtime values, with the evaluator's held-list rules.
pub struct ListBuilder(lowered_run::LoweredListBuilder);

impl std::fmt::Debug for ListBuilder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ListBuilder")
    }
}

impl ListBuilder {
    /// Appends one item.
    #[inline]
    pub fn push(&mut self, value: V, at: At) -> Result<(), Exit> {
        self.0.append_held(value.0, false, at.span()).map_err(Exit::fault)
    }

    /// Splices the items of a list.
    #[inline]
    pub fn splice(&mut self, value: V, at: At) -> Result<(), Exit> {
        self.0.append_held(value.0, true, at.span()).map_err(Exit::fault)
    }

    /// Finishes the list with the evaluator's held-list rules.
    #[inline]
    pub fn finish(self) -> V { V(self.0.finish()) }
}

/// A borrowed XSH value.
#[derive(Clone, Copy, Debug)]
pub struct R<'a>(ReadValue<'a>);

#[derive(Clone, Copy, Debug)]
enum ReadValue<'a> {
    Borrowed(&'a LoweredValue),
    Int(i64),
    Bool(bool),
    Null,
}

/// A `List[Int]` value whose representation was matched once.
#[derive(Clone, Copy, Debug)]
pub struct IntList<'a>(IntListRepr<'a>);

#[derive(Clone, Copy, Debug)]
enum IntListRepr<'a> {
    Dense(&'a [i64]),
    Items(&'a [LoweredValue]),
    Other(R<'a>),
}

impl IntList<'_> {
    #[inline(always)]
    pub fn len(self) -> i64 {
        match self.0 {
            IntListRepr::Dense(values) => values.len() as i64,
            IntListRepr::Items(items) => items.len() as i64,
            IntListRepr::Other(r) => int_list_other_len(r),
        }
    }

    #[inline(always)]
    pub fn get(self, index: i64) -> Option<i64> {
        match self.0 {
            IntListRepr::Dense(values) => usize::try_from(index).ok().and_then(|index| values.get(index)).copied(),
            IntListRepr::Items(items) => match usize::try_from(index).ok().and_then(|index| items.get(index)) {
                Some(LoweredValue::Int(value)) => Some(*value),
                Some(other) => unreachable!("a checked List[Int], not {}", other.type_name()),
                None => None,
            },
            IntListRepr::Other(r) => int_list_other_get(r, index),
        }
    }
}

#[cold]
#[inline(never)]
fn int_list_other_len(r: R<'_>) -> i64 { r.list_int_count() }

#[cold]
#[inline(never)]
fn int_list_other_get(r: R<'_>, index: i64) -> Option<i64> { r.get_int(index) }

/// The logical call site whose span a compiled function's while loops report.
#[derive(Clone, Copy, Debug)]
pub struct CallSite(Option<Span>);

impl CallSite {
    /// A call site at a source location.
    #[inline(always)]
    pub fn at(file: u32, start: u32, end: u32) -> Self {
        Self(Some(Span::new(SourceId::new(file as usize), start as usize, end as usize)))
    }

    /// The call site a callee reports: the calling location when the function was entered
    /// with a call site, and none when it was entered without one.
    #[inline(always)]
    pub fn called_at(self, file: u32, start: u32, end: u32) -> Self {
        if self.0.is_some() { Self::at(file, start, end) } else { Self(None) }
    }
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
pub struct Exit(Box<ExitKind>);

/// The outcome of a compiled block that may leave its enclosing function or loop.
#[derive(Debug)]
pub enum Flow<T, Ret> {
    /// The block completed normally with its value.
    Normal(T),
    /// A `return` of the enclosing function, already shaped as its Rust result.
    Return(Result<Ret, Exit>),
    /// A loop's `break` left the block.
    Break,
    /// A loop's `continue` left the block.
    Continue,
}

#[derive(Debug)]
enum ExitKind {
    /// A checked `Err` that a function returning `Result` hands to its caller.
    Raised(Raised),
    /// A checked error that left a plain-returning function. It unwinds through callers
    /// without becoming a `Result` until a `try` captures it or the program boundary reports it.
    Unwound(Unwound),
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

/// A checked error that left a plain-returning function and is unwinding fatally.
#[derive(Debug)]
struct Unwound {
    raised: Raised,
    /// The call site of the plain function whose boundary the error left.
    span: Span,
}

impl Exit {
    #[cold]
    fn raised(error: Value) -> Self { Self(Box::new(ExitKind::Raised(Raised { error, path: None }))) }

    #[cold]
    fn fault(error: RuntimeError) -> Self { Self(Box::new(ExitKind::Fault(error))) }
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
    /// The interpreted callees this function may call through a verified boundary.
    pub boundaries: &'static [Boundary],
    /// The interpreted fallbacks of guarded recursive calls. They are verified against the
    /// program when the guard first falls back, not when the program is loaded.
    pub fallbacks: &'static [Boundary],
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
        }
        verify_program_boundaries(runtime.program, natives)?;
        native_profile::install_functions(runtime.program, natives);
        for native in natives {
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
    pub(super) fn fits(&self, open: usize, limit: usize) -> bool { open + self.depth <= limit && !native_stack_exhausted() }

    #[cold]
    fn witness(&self) {
        if !self.witnessed.swap(true, Ordering::Relaxed) {
            eprintln!("xsh-native-dispatch\t{}\t{}", self.index, self.name);
        }
    }

    /// Runs the call whose frame is the innermost of the evaluator's call stack.
    pub(super) fn run(&self, evaluator: &mut Evaluator, program: &FullProgram, slots: &[LoweredValue], call_span: Span) -> Ran {
        let started = std::time::Instant::now();
        // The compiled body's own profile guard counts the call; this frame only carries the
        // attribution across the setup before it runs.
        let _frame = native_profile::enter_frame_only(self.index as u32);
        let ran = self.run_inner(evaluator, program, slots, call_span);
        let ns = started.elapsed().as_nanos().try_into().unwrap_or(u64::MAX);
        NATIVE_BOUNDARY_CALLS.fetch_add(1, Ordering::Relaxed);
        NATIVE_BOUNDARY_NS.fetch_add(ns, Ordering::Relaxed);
        native_profile::record_boundary(
            "native",
            self.index as u32,
            call_span.source_id.raw() as u32,
            call_span.start() as u32,
            call_span.end() as u32,
            ns,
        );
        ran
    }

    fn run_inner(&self, evaluator: &mut Evaluator, program: &FullProgram, slots: &[LoweredValue], call_span: Span) -> Ran {
        let mut runtime = Runtime::new(evaluator, program);
        runtime.call_span = Some(call_span);
        if runtime.witness { self.witness(); }
        let result = (self.run)(&mut runtime, Args(slots));
        let (raised, escaped) = match result {
            // A checkpoint may already have delivered a signal or deadline.
            // Replaying after a fault can swallow that interruption (and
            // discard its original source attribution).
            Err(exit) => match *exit.0 {
                ExitKind::Fault(error) => return Ran::Failed(error),
                // Replaying assumes compiled code performed no effect; a boundary that
                // admitted an effectful callee cannot be run a second time.
                ExitKind::Unwound(unwound) => {
                    if runtime.caught.get() && !runtime.effectful.get() { return Ran::Handled; }
                    (unwound.raised, Some(unwound.span))
                }
                ExitKind::Raised(raised) => {
                    if runtime.caught.get() && !runtime.effectful.get() { return Ran::Handled; }
                    // A plain-returning function's propagated error leaves this call as a failure.
                    (raised, (!self.fallible).then_some(call_span))
                }
            },
            Ok(_) if runtime.caught.get() && !runtime.effectful.get() => return Ran::Handled,
            Ok(value) => return Ran::Returned(if self.fallible { V::ok(value).0 } else { value.0 }),
        };
        drop(runtime);
        if let Some((span, path)) = raised.path {
            let mut frames = evaluator.call_stack.clone();
            frames.extend(path.into_iter().rev());
            record_returned_failure(evaluator, &raised.error, span, frames);
        }
        if let Some(span) = escaped {
            return Ran::Failed(lowered_ops::lowered_propagated_runtime_error(raised.error, span));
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
        V(LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_iter(fields)))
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
            Exit::fault(RuntimeError::new("missing-field", self.names[field].to_string()).with_span(at.span()))
        })
    }

    #[inline]
    fn field_mut<'a>(&self, record: &'a mut V, field: usize, at: At) -> Result<&'a mut LoweredValue, Exit> {
        let stored = matches!(&record.0, LoweredValue::RecordVec(fields)
            if fields.get(self.stored[field]).is_some_and(|(name, _)| *name == self.names[field]));
        match &mut record.0 {
            LoweredValue::RecordVec(fields) if stored => Ok(&mut Arc::make_mut(fields)[self.stored[field]].1),
            record => lowered_ops::lowered_record_field_mut(record, self.names[field], at.span()).map_err(Exit::fault),
        }
    }

    /// `record.field = value`
    #[inline]
    pub fn store(&self, record: &mut V, field: usize, value: V, at: At) -> Result<(), Exit> {
        *self.field_mut(record, field, at)? = lowered_run::lowered_held_value(value.0);
        Ok(())
    }

    /// `record.field[index] = value`: a sole owner writes in place and a shared list copies.
    ///
    /// The field's list changes through the record, so no temporary copy of
    /// the list shares its storage while the store runs.
    #[inline]
    pub fn field_list_store(&self, record: &mut V, field: usize, index: i64, value: V, at: At) -> Result<(), Exit> {
        store_list_slot(self.field_mut(record, field, at)?, index, value.0, at)
    }

    /// `record.field[key] = value` for a map field: the record's field is changed in
    /// place, so the map is not copied on every write by a temporary clone of it.
    pub fn field_text_map_store(&self, record: &mut V, field: usize, key: &str, value: V, at: At) -> Result<(), Exit> {
        match self.field_mut(record, field, at)? {
            LoweredValue::Map(entries) => lowered_run::store_map_entry(entries, MapKeyRef::Str(key), value.0),
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
        Ok(())
    }

    /// `record.field[key] = value` for a map field with integer keys.
    pub fn field_int_map_store(&self, record: &mut V, field: usize, key: i64, value: V, at: At) -> Result<(), Exit> {
        match self.field_mut(record, field, at)? {
            LoweredValue::Map(entries) => lowered_run::store_map_entry(entries, MapKeyRef::Int(key), value.0),
            other => unreachable!("a checked map, not {}", other.type_name()),
        }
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
            return Err(Exit::fault(RuntimeError::new("index-out-of-range", "list index").with_span(at.span())));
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
    if let LoweredValue::SharedList(items) = list
        && (Arc::strong_count(items) > 1 || Arc::weak_count(items) > 0)
    {
        let shared = Arc::strong_count(items) > 1;
        let appended: Vec<LoweredValue> = (0..source.len())
            .map(|index| lowered_run::lowered_held_value(source.at(index).expect("index in list").to_owned().0))
            .collect();
        let list = unique_shared(items, appended.len());
        list.extend(appended);
        if shared {
            native_profile::record_cow(
                native_profile::CowKind::ListAppendCopyOnWrite,
                list.len(),
                list.len() * std::mem::size_of::<LoweredValue>(),
            );
        }
        return;
    }
    for index in 0..source.len() {
        push(list, source.at(index).expect("index in list").to_owned());
    }
}

/// Makes a shared list unique and returns it for mutation. A sole strong owner keeps
/// its buffer: `Arc::make_mut` moves the vector into a new `Arc` when a cache weak entry
/// still names the list, which invalidates that entry without copying the elements. A
/// list another holder shares is copied into one allocation with room for `extra` more.
#[inline]
fn unique_shared(items: &mut Arc<Vec<LoweredValue>>, extra: usize) -> &mut Vec<LoweredValue> {
    if Arc::strong_count(items) == 1 {
        return Arc::make_mut(items);
    }
    let mut copy = Vec::with_capacity(items.len() + extra);
    copy.extend_from_slice(items);
    *items = Arc::new(copy);
    Arc::get_mut(items).expect("the new list has one owner")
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
        LoweredValue::SharedList(items) => {
            let shared = Arc::strong_count(items) > 1;
            let list = unique_shared(items, 1);
            list.push(item);
            if shared {
                native_profile::record_cow(
                    native_profile::CowKind::ListAppendCopyOnWrite,
                    list.len(),
                    list.len() * std::mem::size_of::<LoweredValue>(),
                );
            }
        }
        LoweredValue::List(items) => {
            items.push(item);
            let items = std::mem::replace(list, LoweredValue::Unit);
            *list = lowered_run::lowered_held_value(items);
        }
        other => unreachable!("a checked list, not {}", other.type_name()),
    }
}

/// Runs `change` on the row `list[outer]` of a nested store. A row another value
/// shares is copied once, and the outer list's caches are restored from what the
/// changed row still supports afterwards.
fn with_row_mut<T>(list: &mut V, outer: i64, at: At, change: impl FnOnce(&mut LoweredValue) -> T) -> Result<T, Exit> {
    let len = R::borrow(&list.0).len();
    if outer < 0 || outer as usize >= len {
        return Err(Exit::fault(RuntimeError::new("index-out-of-range", "list index").with_span(at.span())));
    }
    let outer = outer as usize;
    match &mut list.0 {
        LoweredValue::List(items) => Ok(change(&mut items[outer])),
        LoweredValue::SharedList(items) => {
            let (row, evidence) = lowered_run::shared_list_item_mut(items, outer);
            let result = change(row);
            lowered_run::restore_shared_list_item_evidence(items, evidence, outer);
            Ok(result)
        }
        other => unreachable!("a checked list, not {}", other.type_name()),
    }
}

/// `list[index] = value`: a shared list copies on write, and an owned one
/// changes in place.
#[inline]
fn store_list_slot(list: &mut LoweredValue, index: i64, value: LoweredValue, at: At) -> Result<(), Exit> {
    if index as usize >= R::borrow(list).len() {
        return Err(Exit::fault(RuntimeError::new("index-out-of-range", "list index").with_span(at.span())));
    }
    let index = index as usize;
    match list {
        LoweredValue::DenseList(items) => {
            if items.assign(index, &value).is_err() {
                let mut values = items.to_values();
                values[index] = lowered_run::lowered_held_value(value);
                *list = lowered_run::lowered_held_value(LoweredValue::List(values));
            }
        }
        LoweredValue::List(items) => items[index] = lowered_run::lowered_held_value(value),
        LoweredValue::SharedList(items) => lowered_run::store_list_item(items, index, value),
        other => unreachable!("a checked list, not {}", other.type_name()),
    }
    Ok(())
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
    /// Whether a boundary call permitted effects beyond error propagation.
    effectful: Cell<bool>,
    /// The call site that compiled code entered with; the function entry passes it on.
    call_span: Option<Span>,
    /// Test-only real entry witnesses, shared across all calls of a program.
    witness: bool,
    /// Whether the evaluator's local checkpoint state is known quiet: 0 unknown,
    /// 1 quiet, 2 not quiet. Any call that can run interpreted code clears it.
    checkpoint: u8,
    /// The traceback path of a deferred action's failure that became primary.
    defer_path: Option<(Span, Vec<TracebackFrame>)>,
    /// The stack address this compiled run anchored its recursion budget at.
    native_base: usize,
}

impl Drop for Runtime<'_> {
    fn drop(&mut self) { close_native_stack(); }
}

impl<'e> Runtime<'e> {
    fn new(evaluator: &'e mut Evaluator, program: &'e FullProgram) -> Self {
        let witness = program.native.get().is_some_and(|table| table.1);
        Self {
            evaluator, program, caught: Cell::new(false), effectful: Cell::new(false), call_span: None, witness,
            checkpoint: 0, defer_path: None, native_base: open_native_stack(),
        }
    }

    /// Whether a recursive direct call still fits in the compiled stack budget. When it does
    /// not, the call falls back to the interpreted implementation.
    #[inline]
    pub fn native_room(&self) -> bool {
        self.native_base.checked_sub(stack_probe()).unwrap_or(0) < NATIVE_STACK_BUDGET
    }

    /// Records that a compiled function entered the function at an index.
    #[inline(always)]
    pub fn enter_call(&mut self, function: usize) {
        if self.witness && let Some(entry) = self.program.native.get().and_then(|table| table.get(function)) {
            entry.witness();
        }
    }

    /// Attributes samples, allocations and collection copies made while the compiled function runs to it.
    #[inline(always)]
    pub fn profile_frame(&self, function: usize) -> FunctionFrame {
        native_profile::enter_function(function as u32)
    }

    /// The call site the function entry passes to its while loops.
    #[inline(always)]
    pub fn entry_call_site(&self) -> CallSite { CallSite(self.call_span) }

    /// Drops a checked error that the program handles. A fault or a plain function's
    /// fatal unwind still leaves the function.
    pub fn caught(&self, exit: Exit) -> Result<(), Exit> {
        if let ExitKind::Raised(raised) = &*exit.0 {
            if raised.path.is_some() { self.caught.set(true); }
            return Ok(());
        }
        Err(exit)
    }

    /// A `Result` as a value. A fault or a plain function's fatal unwind still leaves the function.
    pub fn settle(&self, result: Result<V, Exit>) -> Result<V, Exit> {
        match result {
            Ok(value) => Ok(V::ok(value)),
            Err(exit) => match *exit.0 {
                ExitKind::Raised(raised) => {
                    if raised.path.is_some() { self.caught.set(true); }
                    Ok(V(LoweredValue::ResultErr(Box::new(raised.error))))
                }
                ExitKind::Unwound(unwound) => Err(Exit(Box::new(ExitKind::Unwound(unwound)))),
                ExitKind::Fault(fault) => Err(Exit(Box::new(ExitKind::Fault(fault)))),
            },
        }
    }

    /// Runs the evaluator's implementation of one module call on already-evaluated arguments.
    ///
    /// `effects` are the operation's required host effect bits; an effect beyond error
    /// propagation marks the compiled call as effectful, so a caught error never replays it.
    pub fn module_call(&mut self, op: RuntimeOp, args: Vec<Option<V>>, at: At, effects: u8) -> Result<V, Exit> {
        if effects & !effect_bits(&[Effect::Error]) != 0 {
            self.effectful.set(true);
        }
        self.checkpoint = 0;
        let values: Vec<Option<LoweredValue>> = args.into_iter().map(|arg| arg.map(|value| value.0)).collect();
        let result = self.evaluator.eval_native_module_call(op, values, at.span()).map_err(Exit::fault);
        self.checkpoint = 0;
        result.map(V)
    }

    /// Calls the interpreted function that `boundary` names with already-evaluated arguments.
    ///
    /// The callee runs on the evaluator's own call path, on the same state: its frames, defers,
    /// deadline and signal checkpoints and depth limit are the interpreter's. A `Result`-returning
    /// callee yields its `Ok` payload, or raises its `Err` to the caller with the traceback that the
    /// interpreter recorded; a plain callee yields its value; a fault stays a fault.
    pub fn call_interpreted(&mut self, boundary: Boundary, args: Vec<V>, at: At) -> Result<V, Exit> {
        let started = Instant::now();
        // Work inside the interpreted callee is attributed to it for this profile.
        let _frame = native_profile::enter_function(boundary.target as u32);
        let result = self.call_interpreted_inner(boundary, args, at);
        // The callee ran interpreted code, so any cached local checkpoint state is stale.
        self.checkpoint = 0;
        let ns = started.elapsed().as_nanos().try_into().unwrap_or(u64::MAX);
        INTERPRETED_BOUNDARY_CALLS.fetch_add(1, Ordering::Relaxed);
        INTERPRETED_BOUNDARY_NS.fetch_add(ns, Ordering::Relaxed);
        native_profile::record_boundary("interpreted", boundary.target as u32, at.0, at.1, at.2, ns);
        result
    }

    /// Calls an interpreted function through a recursive fallback boundary the program did not
    /// admit at install, admitting it first: the guard falls back only after compiled recursion
    /// has spent the stack budget, so this path is cold.
    pub fn call_interpreted_deferred(&mut self, caller: usize, boundary: Boundary, args: Vec<V>, at: At) -> Result<V, Exit> {
        if let Err(error) = verify_deferred_boundary(self.program, caller, &boundary) {
            return Err(Exit::fault(RuntimeError::new("native-boundary", error).with_span(at.span())));
        }
        self.call_interpreted(boundary, args, at)
    }

    fn call_interpreted_inner(&mut self, boundary: Boundary, args: Vec<V>, at: At) -> Result<V, Exit> {
        if args.len() != boundary.arity {
            return Err(Exit::fault(RuntimeError::new(
                "native-boundary",
                format!("function {} takes {} arguments through its boundary, but {} were passed", boundary.target, boundary.arity, args.len()),
            ).with_span(at.span())));
        }
        let error_bit = effect_bits(&[Effect::Error]);
        if boundary.effects & !error_bit != 0 {
            self.effectful.set(true);
        }
        let outer_frames = self.evaluator.call_stack.len();
        let values: Vec<LoweredValue> = args.into_iter().map(|value| value.0).collect();
        let result = self.evaluator.eval_indexed_boundary(self.program, boundary.target, values, at.span());
        match result {
            Err(error) => Err(Exit::fault(error)),
            Ok(LoweredValue::ResultErr(error)) if boundary.returns == BoundaryReturn::Result => {
                let pending = self.evaluator.pending_traceback.take();
                let path = pending.and_then(|traceback| {
                    let expected = crate::trace::TraceError::from_propagated_value(&error);
                    if traceback.operation_kind != "result.propagate" || traceback.error != expected {
                        return None;
                    }
                    let frames = traceback.frames.get(outer_frames..).unwrap_or(&[]);
                    let mut path: Vec<TracebackFrame> = frames.to_vec();
                    path.reverse();
                    Some((traceback.failing_span.unwrap_or_else(|| at.span()), path))
                });
                Err(Exit(Box::new(ExitKind::Raised(Raised { error: *error, path }))))
            }
            Ok(LoweredValue::ResultOk(value)) if boundary.returns == BoundaryReturn::Result => Ok(V(*value)),
            Ok(LoweredValue::Unit) if boundary.returns == BoundaryReturn::Unit => Ok(V::unit()),
            Ok(value)
                if boundary.returns == BoundaryReturn::Plain
                    && !matches!(value, LoweredValue::ResultOk(_) | LoweredValue::ResultErr(_)) =>
            {
                Ok(V(value))
            }
            Ok(value) => Err(Exit::fault(RuntimeError::new(
                "native-boundary",
                format!(
                    "function {} returned {}, but its boundary expects {:?}",
                    boundary.target,
                    value.type_name(),
                    boundary.returns,
                ),
            ).with_span(at.span()))),
        }
    }

    #[cold]
    fn fault(&self, kind: &str, message: &str, file: u32, start: u32, end: u32) -> Exit {
        Exit::fault(RuntimeError::new(kind, message).with_span(At(file, start, end).span()))
    }

    /// Records that the `?` or the statement at `at` propagates the error, unless an earlier one did.
    /// A plain function's fatal unwind keeps the location where it left that function. An error
    /// payload that is not a runtime error reports the outermost `?`, as the interpreter's
    /// question propagation replaces its pending traceback at each one.
    #[cold]
    pub fn propagated(&self, mut exit: Exit, at: At) -> Exit {
        if let ExitKind::Raised(raised) = &mut *exit.0 {
            if matches!(raised.error, Value::Error(_) | Value::RunError(_)) {
                raised.path.get_or_insert_with(|| (at.span(), Vec::new()));
            } else {
                raised.path = Some((at.span(), Vec::new()));
            }
        }
        exit
    }

    /// Records that a propagated error leaves the call at `at` of the function at an index.
    #[cold]
    pub fn left(&self, mut exit: Exit, function: usize, at: At) -> Exit {
        let path = match &mut *exit.0 {
            ExitKind::Raised(raised) => Some(&mut raised.path),
            ExitKind::Unwound(unwound) => Some(&mut unwound.raised.path),
            ExitKind::Fault(_) => None,
        };
        if let Some(Some((_, frames))) = path {
            frames.push(read::frame(self.program, function, at.span()));
        }
        exit
    }

    /// Records that a checked error left a plain-returning function.
    ///
    /// The first plain boundary at `function`, called at `at`, fixes the runtime error's
    /// location; later boundaries only add call frames.
    #[cold]
    pub fn escaped(&self, exit: Exit, function: usize, at: At) -> Exit {
        match *exit.0 {
            ExitKind::Raised(mut raised) => {
                if let Some((_, frames)) = &mut raised.path {
                    frames.push(read::frame(self.program, function, at.span()));
                }
                Exit(Box::new(ExitKind::Unwound(Unwound { raised, span: at.span() })))
            }
            ExitKind::Unwound(mut unwound) => {
                if let Some((_, frames)) = &mut unwound.raised.path {
                    frames.push(read::frame(self.program, function, at.span()));
                }
                Exit(Box::new(ExitKind::Unwound(unwound)))
            }
            ExitKind::Fault(error) => Exit(Box::new(ExitKind::Fault(error))),
        }
    }

    /// Captures an error at a `try` boundary as a fresh checked `Err`.
    ///
    /// A handled error's traceback starts at its next `?`, so the propagation record is
    /// cleared and a fatal unwind carries the plain boundary's span as its error data.
    pub fn captured(&self, exit: Exit) -> Exit {
        match *exit.0 {
            ExitKind::Raised(raised) => Exit::raised(raised.error),
            ExitKind::Unwound(unwound) => {
                // The runtime error that the plain boundary built becomes Result error data.
                let mut error = lowered_ops::lowered_propagated_runtime_error(unwound.raised.error, unwound.span);
                error.propagated = false;
                error.enclosing_result = false;
                let value = if let Some(mut original) = error.propagated_run_error.take() {
                    original.contexts = error.contexts.clone();
                    original.cause = error.cause.clone();
                    Value::RunError(original)
                } else {
                    Value::Error(Box::new(error))
                };
                Exit::raised(value)
            }
            ExitKind::Fault(error) => Exit(Box::new(ExitKind::Fault(error))),
        }
    }

    /// Answers signals, deadlines and cancellation at a loop's back edge.
    #[inline(always)]
    pub fn poll(&mut self, at: At) -> Result<(), Exit> {
        if crate::runtime::process::primary_signal_recorded() { return self.poll_slow(at.0, at.1, at.2); }
        if self.checkpoint == 1 { return Ok(()); }
        if self.checkpoint == 0 && self.cache_checkpoint_quiet() { return Ok(()); }
        self.poll_slow(at.0, at.1, at.2)
    }

    /// A while loop in the ordinary frame machine uses its function's
    /// logical call site, unlike a for/comprehension's explicit value span.
    #[inline(always)]
    pub fn poll_while(&mut self, call_site: CallSite, at: At) -> Result<(), Exit> {
        if crate::runtime::process::primary_signal_recorded() { return self.poll_while_slow(call_site, at.0, at.1, at.2); }
        if self.checkpoint == 1 { return Ok(()); }
        if self.checkpoint == 0 && self.cache_checkpoint_quiet() { return Ok(()); }
        self.poll_while_slow(call_site, at.0, at.1, at.2)
    }

    #[inline(always)]
    fn cache_checkpoint_quiet(&mut self) -> bool {
        let quiet = self.evaluator.checkpoint_local_quiet();
        self.checkpoint = if quiet { 1 } else { 2 };
        quiet
    }

    #[cold]
    #[inline(never)]
    fn poll_slow(&mut self, file: u32, start: u32, end: u32) -> Result<(), Exit> {
        let result = self.evaluator.service_interruption_at(file, start, end).map_err(Exit::fault);
        self.checkpoint = 0;
        result
    }

    #[cold]
    #[inline(never)]
    fn poll_while_slow(&mut self, call_site: CallSite, file: u32, start: u32, end: u32) -> Result<(), Exit> {
        let result = self
            .evaluator
            .service_interruption_while(&call_site.0, file, start, end)
            .map_err(Exit::fault);
        self.checkpoint = 0;
        result
    }

    pub fn shape<const N: usize>(&self, fields: [&str; N]) -> Shape<N> { Shape::new(fields) }

    pub fn record_spread(&self, base: V) -> Result<RecordSpread, Exit> {
        if !lowered_run::indexed_run::spread_record_supported(&base.0) {
            let error = lowered_run::indexed_run::spread_record_error_unlocated(&base.0);
            return Err(Exit::fault(match self.call_span {
                Some(span) => error.with_span(span),
                None => error,
            }));
        }
        Ok(RecordSpread { base: base.0, overrides: super::RecordFieldBuffer::new(), span: self.call_span })
    }

    pub fn requirement(&self, function: usize, id: u32) -> Result<Requirement, String> {
        read::requirement(self.program, function, id).map(Requirement)
    }

    /// The constant that instruction `id` of the function at an index holds.
    pub fn prepared(&self, function: usize, id: u32) -> Result<V, String> { read::prepared(self.program, function, id).map(V) }

    /// The default of parameter `slot` in the header of the function at `index`.
    pub fn default_value(&self, function: usize, slot: usize) -> Result<V, String> {
        let view = self.program.function_view_at(function).ok_or_else(|| format!("no function {function}"))?;
        let header = view.header().map_err(|error| error.message.to_string())?;
        let value = header.param_defaults.get(slot).cloned().flatten()
            .ok_or_else(|| format!("function {function} has no default for parameter {slot}"))?;
        Ok(V(value))
    }

    /// The evaluator revision that counts writes to shared bindings.
    #[inline(always)]
    pub fn capture_stamp(&self) -> u64 { self.evaluator.scope_write_revision }

    fn capture_span(&self) -> Span {
        self.call_span.unwrap_or_else(|| Span::new(SourceId::new(0), 0, 0))
    }

    fn capture_fault(&self, kind: &str, message: impl Into<String>) -> Exit {
        Exit::fault(RuntimeError::new(kind, message).with_span(self.capture_span()))
    }

    /// The binding identity, lowered kind, name and mutability of a function's captured slot.
    fn capture_info(&self, function: usize, slot: usize) -> Result<(Arc<RuntimeBindingIdentity>, LoweredType, String, bool), Exit> {
        let program = self.program;
        let view = program.function_view_at(function)
            .ok_or_else(|| self.capture_fault("native-capture", format!("no function {function}")))?;
        let header = view.header().map_err(|error| self.capture_fault("indexed-ir", error.message.to_string()))?;
        let capture = header.captures.iter().find(|capture| capture.slot == slot)
            .ok_or_else(|| self.capture_fault("native-capture", format!("function {function} has no capture in slot {slot}")))?;
        let identity = capture.runtime_identity.as_ref()
            .ok_or_else(|| self.capture_fault("indexed-ir", "capture has no lexical binding identity"))?.clone();
        Ok((identity, capture.kind, capture.name.to_string(), capture.mutable))
    }

    /// The current value of a captured top-level binding, checked against its lowered kind.
    fn capture_current(&mut self, function: usize, slot: usize) -> Result<LoweredValue, Exit> {
        let (identity, kind, name, _) = self.capture_info(function, slot)?;
        let span = self.capture_span();
        let Some(binding) = self.evaluator.binding_by_identity(&identity) else {
            return Err(Exit::fault(RuntimeError::new("unknown-name", format!("unknown captured name `{name}`")).with_span(span)));
        };
        let Some(value) = lowered_ops::lowered_binding_for_kind(&binding.value, kind) else {
            let found = binding.value.clone().into_value().type_name();
            let detail = if kind == LoweredType::Module {
                format!(" (found runtime value of type `{found}`; the module namespace may have been overwritten by a same-named export or top-level binding)")
            } else {
                format!(" (found runtime value of type `{found}`)")
            };
            return Err(Exit::fault(RuntimeError::new("type-error",
                format!("captured name `{name}` no longer matches lowered type {kind:?}{detail}")).with_span(span)));
        };
        Ok(value)
    }

    /// A captured `Int` binding's current value.
    pub fn capture_int(&mut self, function: usize, slot: usize) -> Result<i64, Exit> {
        match self.capture_current(function, slot)? {
            LoweredValue::Int(value) => Ok(value),
            other => Err(self.capture_fault("type-error", format!("a captured Int binding holds {}", other.type_name()))),
        }
    }

    /// A captured `Bool` binding's current value.
    pub fn capture_bool(&mut self, function: usize, slot: usize) -> Result<bool, Exit> {
        match self.capture_current(function, slot)? {
            LoweredValue::Bool(value) => Ok(value),
            other => Err(self.capture_fault("type-error", format!("a captured Bool binding holds {}", other.type_name()))),
        }
    }

    /// A captured binding's current value.
    pub fn capture_value(&mut self, function: usize, slot: usize) -> Result<V, Exit> {
        self.capture_current(function, slot).map(V)
    }

    fn publish_capture(&mut self, function: usize, slot: usize, value: LoweredValue) -> Result<u64, Exit> {
        let (identity, _, _, mutable) = self.capture_info(function, slot)?;
        let span = self.capture_span();
        if !mutable {
            return Err(Exit::fault(RuntimeError::new("immutable-binding", "cannot assign to immutable binding").with_span(span)));
        }
        let value = lowered_ops::stored_binding_value(value);
        self.evaluator.assign_binding_identity(&identity, value, span).map_err(Exit::fault)?;
        Ok(self.evaluator.scope_write_revision)
    }

    /// Stores a compiled function's `Int` capture into its shared binding and returns the new stamp.
    pub fn publish_capture_int(&mut self, function: usize, slot: usize, value: i64) -> Result<u64, Exit> {
        self.publish_capture(function, slot, LoweredValue::Int(value))
    }

    /// Stores a compiled function's `Bool` capture into its shared binding and returns the new stamp.
    pub fn publish_capture_bool(&mut self, function: usize, slot: usize, value: bool) -> Result<u64, Exit> {
        self.publish_capture(function, slot, LoweredValue::Bool(value))
    }

    /// Stores a compiled function's value capture into its shared binding and returns the new stamp.
    pub fn publish_capture_value(&mut self, function: usize, slot: usize, value: V) -> Result<u64, Exit> {
        self.publish_capture(function, slot, value.0)
    }

    /// A sqlite operation on a handle: its `Ok` value, or its `Err` raised to the caller.
    pub fn sqlite_call(&mut self, op: read::SqliteOp, arguments: Vec<Option<V>>, at: At) -> Result<V, Exit> {
        self.effectful.set(true);
        let values = arguments.into_iter().map(|argument| argument.map(|value| value.0)).collect();
        let result = self.evaluator.native_sqlite_call(op.runtime_op(), values, at.span()).map_err(Exit::fault)?;
        self.checkpoint = 0;
        match result {
            LoweredValue::ResultOk(value) => Ok(V(*value)),
            LoweredValue::ResultErr(error) => Err(Exit::raised(*error)),
            other => Err(Exit::fault(RuntimeError::new(
                "native-sqlite",
                format!("a sqlite operation returned {}", other.type_name()),
            ).with_span(at.span()))),
        }
    }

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

    /// `map[key] = value` on a map the compiled code owns.
    pub fn map_insert(&self, map: &mut V, key: &V, value: V, at: At) -> Result<(), Exit> {
        let LoweredValue::Map(entries) = &mut map.0 else {
            return Err(Exit::fault(RuntimeError::new("type-error", format!("a map of {}", map.0.type_name())).with_span(at.span())));
        };
        match &key.0 {
            LoweredValue::Str(text) => lowered_run::store_map_entry(entries, MapKeyRef::Str(text), value.0),
            LoweredValue::Int(number) => lowered_run::store_map_entry(entries, MapKeyRef::Int(*number), value.0),
            LoweredValue::Bool(flag) => lowered_run::store_map_entry(entries, MapKeyRef::Bool(*flag), value.0),
            LoweredValue::Bytes(bytes) => lowered_run::store_map_entry(entries, MapKeyRef::Bytes(bytes.as_ref()), value.0),
            LoweredValue::Path(path) => lowered_run::store_map_entry(entries, MapKeyRef::Path(&path.bytes), value.0),
            other => {
                return Err(Exit::fault(RuntimeError::new("type-error", format!("a map key of {}", other.type_name())).with_span(at.span())));
            }
        }
        Ok(())
    }

    /// `data.compare(other)`: the interpreter's comparison record.
    pub fn bytes_compare(&self, left: R<'_>, right: R<'_>) -> V {
        let value = crate::modules::bytes::compare_record(left.bytes(), right.bytes());
        V(lowered_ops::lowered_value_from_runtime_any(&value).expect("a comparison record"))
    }

    /// `regex.matches(text)`
    pub fn matches(&mut self, regex: R<'_>, text: &str, at: At) -> Result<bool, Exit> {
        let LoweredValue::Regex(regex) = regex.borrowed() else { unreachable!("a checked Regex, not {}", regex.borrowed().type_name()) };
        let result = self.evaluator.interruptible_search(at.span(), |interrupt| regex.regex.try_is_match(text, interrupt));
        self.checkpoint = 0;
        result.map_err(Exit::fault)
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
        lowered_ops::lowered_membership_value(&needle.value(), list.borrowed(), span).map_err(Exit::fault)
    }

    /// `set.add(item)`: the set with the item, updated in place when this handle is its
    /// only holder.
    pub fn set_add(&self, set: V, item: V, at: At) -> Result<V, Exit> {
        self.set_method(set, "add", Some(item), at)
    }

    /// `set.remove(item)`: the set without the item.
    pub fn set_remove(&self, set: V, item: V, at: At) -> Result<V, Exit> {
        self.set_method(set, "remove", Some(item), at)
    }

    /// `set.to_list()`: the set's elements in order.
    pub fn set_to_list(&self, set: V, at: At) -> Result<V, Exit> {
        self.set_method(set, "to_list", None, at)
    }

    /// `list.to_set()`: the set of the list's elements.
    pub fn list_to_set(&self, list: V, at: At) -> Result<V, Exit> {
        lowered_ops::lowered_method_value(list.0, "to_set", super::MethodArgs::new(), at.span()).map(V).map_err(Exit::fault)
    }

    /// A binary operation on two runtime values: `Float` arithmetic, set union and the like.
    pub fn value_binary(&self, op: BinaryOp, left: V, right: V, at: At) -> Result<V, Exit> {
        lowered_ops::lowered_binary_value(op, left.0, right.0, at.span()).map(V).map_err(Exit::fault)
    }

    /// `value.float()`: an `Int` as a `Float`.
    #[inline]
    pub fn int_float(&self, value: i64) -> V { V::float(value as f64) }

    /// `left | right`, `left & right` and `left - right` on two sets.
    pub fn set_binary(&self, op: BinaryOp, left: V, right: V, at: At) -> Result<V, Exit> {
        self.value_binary(op, left, right, at)
    }

    fn set_method(&self, set: V, name: &str, argument: Option<V>, at: At) -> Result<V, Exit> {
        let mut args: super::MethodArgs = super::MethodArgs::new();
        if let Some(argument) = argument { args.push(argument.0); }
        lowered_ops::lowered_method_value(set.0, name, args, at.span()).map(V).map_err(Exit::fault)
    }

    /// Appends what an interpolation of the value shows.
    pub fn show(&self, text: &mut String, value: &V, at: At) -> Result<(), Exit> {
        ValueView::Lowered(&value.0).push_display(text, at.span()).map_err(Exit::fault)
    }

    /// A list literal builder over runtime values.
    #[inline]
    pub fn list_builder(&self, capacity: usize) -> ListBuilder {
        ListBuilder(lowered_run::LoweredListBuilder::with_capacity(capacity))
    }

    /// A `Path` format string: literal text.
    #[inline]
    pub fn path_text(&self, path: &mut Vec<u8>, text: &str) {
        path.extend_from_slice(text.as_bytes());
    }

    /// A `Path` format string: an interpolated value, keeping a `Path` fragment's bytes.
    pub fn path_value(&self, path: &mut Vec<u8>, value: R<'_>, at: At) -> Result<(), Exit> {
        let value = value.value();
        if let LoweredValue::Path(path_value) = value.as_ref() {
            path.extend_from_slice(&path_value.bytes);
            return Ok(());
        }
        let mut text = String::new();
        ValueView::Lowered(value.as_ref()).push_display(&mut text, at.span()).map_err(Exit::fault)?;
        path.extend_from_slice(text.as_bytes());
        Ok(())
    }

    /// The `Path` that a path format string built from `path`.
    pub fn path_finish(&self, path: Vec<u8>, at: At) -> Result<V, Exit> {
        PathValue::new(path).map(|value| V(LoweredValue::Path(value))).map_err(|error| Exit::fault(error.with_span(at.span())))
    }

    /// Writes one buffered stdout line.
    pub fn print_stdout(&mut self, line: &str) { self.evaluator.write_stdout_line(line); }

    /// Writes one flushed stdout line.
    pub fn print_stdout_flush(&mut self, line: &str) { self.evaluator.flush_stdout_line(line); }

    /// Writes one buffered stderr line.
    pub fn print_stderr(&mut self, line: &str) { self.evaluator.write_stderr_line(line); }

    /// Writes one flushed stderr line.
    pub fn print_stderr_flush(&mut self, line: &str) { self.evaluator.flush_stderr_line(line); }

    /// `exit status`: the fault that ends the script.
    #[cold]
    pub fn abort(&self, status: i64, at: At) -> Exit {
        match super::exit_status(status, at.span()) {
            Ok(status) => Exit::fault(RuntimeError::abort(status, false).with_span(at.span())),
            Err(error) => Exit::fault(error),
        }
    }

    /// The failure a deferred action's `Exit` stands for.
    pub fn defer_failure(&mut self, exit: Exit, at: At) -> RuntimeError {
        let span = self.call_span.unwrap_or_else(|| at.span());
        match *exit.0 {
            ExitKind::Raised(mut raised) => {
                self.defer_path = raised.path.take();
                lowered_ops::lowered_propagated_runtime_error(raised.error, span)
            }
            ExitKind::Unwound(unwound) => {
                let mut raised = unwound.raised;
                self.defer_path = raised.path.take();
                lowered_ops::lowered_propagated_runtime_error(raised.error, unwound.span)
            }
            ExitKind::Fault(error) => error,
        }
    }

    /// The `Exit` of a primary cleanup failure that faults.
    #[cold]
    pub fn cleanup_exit(&mut self, error: RuntimeError) -> Exit {
        self.defer_path = None;
        Exit::fault(error)
    }

    /// The `Exit` of a primary cleanup failure that a Result function returns as its `Err`.
    #[cold]
    pub fn cleanup_exit_result(&mut self, mut error: RuntimeError) -> Exit {
        if error.abort.is_none() && error.propagated {
            error.propagated = false;
            error.enclosing_result = false;
            let value = if let Some(mut original) = error.propagated_run_error.take() {
                original.contexts = error.contexts.clone();
                original.cause = error.cause.clone();
                Value::RunError(original)
            } else {
                Value::Error(Box::new(error))
            };
            let path = self.defer_path.take();
            Exit(Box::new(ExitKind::Raised(Raised { error: value, path })))
        } else {
            self.defer_path = None;
            Exit::fault(error)
        }
    }

    /// A pure method of a runtime value: `Path.display()`, `Float.sqrt()`, ...
    pub fn value_method(&self, receiver: R<'_>, name: &str, args: Vec<V>, at: At) -> Result<V, Exit> {
        let args = args.into_iter().map(|arg| arg.0).collect();
        lowered_ops::lowered_method_value(receiver.to_owned().0, name, args, at.span()).map(V).map_err(Exit::fault)
    }

    /// A `Result`-returning method of a runtime value, raising its `Err`.
    pub fn value_method_result(&self, receiver: R<'_>, name: &str, args: Vec<V>, at: At) -> Result<V, Exit> {
        match self.value_method(receiver, name, args, at)?.0 {
            LoweredValue::ResultOk(inner) => Ok(V(*inner)),
            LoweredValue::ResultErr(error) => Err(Exit::raised(*error)),
            other => Ok(V(other)),
        }
    }

    /// A pure method of a `Path` value.
    pub fn path_method(&self, receiver: R<'_>, name: &str, args: Vec<V>, at: At) -> Result<V, Exit> {
        self.value_method(receiver, name, args, at)
    }

    /// A `Result`-returning method of a `Path` value, raising its `Err`.
    pub fn path_method_result(&self, receiver: R<'_>, name: &str, args: Vec<V>, at: At) -> Result<V, Exit> {
        self.value_method_result(receiver, name, args, at)
    }

    /// Whether leaving with this `Exit` makes a block leave with an error.
    pub fn exit_leaves_with_error(&self, exit: &Exit) -> bool {
        match &*exit.0 {
            ExitKind::Raised(_) | ExitKind::Unwound(_) => true,
            ExitKind::Fault(error) => !error.abort.as_ref().is_some_and(|signal| signal.status == 0),
        }
    }

    /// Reports a cleanup failure that is secondary to a primary error.
    pub fn report_cleanup_error(&mut self, error: &RuntimeError, at: At) {
        let span = self.call_span.unwrap_or_else(|| at.span());
        self.evaluator.report_cleanup_error(error, span);
    }

    /// A deferred action's evaluated value, checked as `Unit` or a `Result`.
    pub fn defer_value(&self, value: V, at: At) -> Result<(), Exit> {
        match value.0 {
            LoweredValue::ResultErr(error) => Err(Exit::raised(*error)),
            LoweredValue::ResultOk(_) | LoweredValue::Unit | LoweredValue::Status(_) => Ok(()),
            _ => Err(Exit::fault(RuntimeError::new("defer-type", "deferred cleanup must produce Unit").with_span(at.span()))),
        }
    }

    #[cold]
    fn arithmetic(&self, op: BinaryOp, left: i64, right: i64, file: u32, start: u32, end: u32) -> Exit {
        match lowered_ops::checked_int_binary(op, left, right, At(file, start, end).span()) {
            Err(error) => Exit::fault(error),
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
        crate::modules::bytes::pack_int_le(value, width, at.span()).map(|bytes| V(LoweredValue::Bytes(bytes.into()))).map_err(Self::result_error)
    }

    /// `bytes.pack_be(value, width)`
    pub fn bytes_pack_be(&self, value: i64, width: i64, at: At) -> Result<V, Exit> {
        crate::modules::bytes::pack_int_be(value, width, at.span()).map(|bytes| V(LoweredValue::Bytes(bytes.into()))).map_err(Self::result_error)
    }

    /// `bytes.pack_signed(value, width, endian)`
    pub fn bytes_pack_signed(&self, value: i64, width: i64, endian: &str, at: At) -> Result<V, Exit> {
        crate::modules::bytes::pack_signed(value, width, endian, at.span()).map(|bytes| V(LoweredValue::Bytes(bytes.into()))).map_err(Self::result_error)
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
        Err(Exit::fault(RuntimeError::new("missing-field", name.to_string()).with_span(at.span())))
    }

    /// `error.field` on an error value: its virtual `kind`, `message` or `errno`.
    pub fn error_value_field(&self, error: R<'_>, name: &str, at: At) -> Result<V, Exit> {
        let LoweredValue::Error(value) = error.borrowed() else {
            return Err(Exit::fault(RuntimeError::new("missing-field", name.to_string()).with_span(at.span())));
        };
        let errno = match value.as_ref() {
            Value::Error(error) => error.errno(),
            Value::RunError(error) => error.errno.map(i64::from),
            _ => None,
        };
        let (kind, message) = value.error_kind().zip(value.error_message())
            .ok_or_else(|| Exit::fault(RuntimeError::new("type-error", "field access expected Error").with_span(at.span())))?;
        match name {
            "kind" => Ok(V::str(kind)),
            "message" => Ok(V::str(message)),
            "errno" => Ok(V::optional(errno)),
            _ => Err(Exit::fault(RuntimeError::new("missing-field", name.to_string()).with_span(at.span()))),
        }
    }

    /// `Family.Variant(a, b)`: a variant of an enum with fields.
    pub fn tag(&self, family: &str, variant: &str, fields: Vec<V>) -> V {
        let fields: crate::runtime::eval::LoweredTagFields =
            fields.into_iter().map(|field| lowered_run::lowered_held_value(field.0)).collect();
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
            .map_err(Exit::fault)
    }

    /// `bytes.zero(length)`
    pub fn bytes_zero(&self, length: i64, at: At) -> Result<V, Exit> {
        crate::modules::bytes::zero_arc(length, at.span()).map(|bytes| V(LoweredValue::Bytes(bytes))).map_err(Self::result_error)
    }

    /// `bytes.from_ints(values)`: every value must be 0 to 255.
    pub fn bytes_from_ints(&self, values: R<'_>, at: At) -> Result<V, Exit> {
        let items = values.int_items().ok_or_else(|| self.fault("type-error", "bytes.from_ints expected List[Int]", at.0, at.1, at.2))?;
        crate::modules::bytes::from_ints(items.into_iter(), at.span()).map(|bytes| V(LoweredValue::Bytes(bytes.into()))).map_err(Self::result_error)
    }

    /// `bytes.concat(chunks)`
    pub fn bytes_concat(&self, chunks: R<'_>, at: At) -> Result<V, Exit> {
        let mut parts = Vec::new();
        for index in 0..chunks.count() {
            let chunk = chunks.get(index).ok_or_else(|| self.fault("type-error", "bytes.concat expected List[Bytes]", at.0, at.1, at.2))?;
            parts.push(chunk.bytes());
        }
        Ok(V(LoweredValue::Bytes(crate::modules::bytes::concat(&parts).into())))
    }

    /// `bytes.with_bytes(data, offset, patch)`: the patched data, or nothing when the range does not fit.
    pub fn bytes_with(&self, data: R<'_>, offset: i64, patch: R<'_>, _at: At) -> Option<V> {
        match crate::modules::bytes::with_bytes_arc(data.bytes().into(), offset, patch.bytes()) {
            Ok(bytes) => Some(V(LoweredValue::Bytes(bytes))),
            Err(_) => None,
        }
    }

    /// `slot = bytes.with_bytes(slot, offset, patch) ?? slot`: a sole owner patches in place.
    ///
    /// The slot hands over its bytes, which the patch changes in place when no
    /// other value shares them; a range that does not fit puts the original back.
    pub fn bytes_with_handover(&self, data: &mut V, offset: i64, patch: R<'_>, _at: At) -> Option<V> {
        let value = std::mem::replace(&mut data.0, LoweredValue::Null);
        match value {
            LoweredValue::Bytes(bytes) => match crate::modules::bytes::with_bytes_arc(bytes, offset, patch.bytes()) {
                Ok(bytes) => Some(V(LoweredValue::Bytes(bytes))),
                Err(bytes) => {
                    data.0 = LoweredValue::Bytes(bytes);
                    None
                }
            },
            LoweredValue::BytesView(view) => {
                let owned = view.as_slice().into();
                match crate::modules::bytes::with_bytes_arc(owned, offset, patch.bytes()) {
                    Ok(bytes) => Some(V(LoweredValue::Bytes(bytes))),
                    Err(_) => {
                        data.0 = LoweredValue::BytesView(view);
                        None
                    }
                }
            }
            other => {
                let name = other.type_name();
                data.0 = other;
                unreachable!("a checked Bytes, not {name}")
            }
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
            .map_err(Exit::fault)
    }

    #[inline]
    pub fn byte_slice_to_end(&self, text: &str, offset: i64, at: At) -> Result<V, Exit> {
        let span = at.span();
        lowered_ops::lowered_byte_slice_text(text, offset, None, span)
            .map(|text| V(LoweredValue::Str(text)))
            .map_err(Exit::fault)
    }

    /// `data.slice(offset)`, `data.slice(offset, length)`
    pub fn bytes_slice(&self, data: R<'_>, offset: i64, length: Option<i64>, at: At) -> Result<V, Exit> {
        let span = at.span();
        let (backing, start, end) = lowered_ops::lowered_bytes_parts(&data.borrowed()).expect("a checked Bytes");
        let range = crate::modules::bytes::slice_range(end - start, offset, length, span).map_err(Exit::fault)?;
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
            .map_err(Exit::fault)
    }

    /// `list[index]`
    #[inline(always)]
    pub fn list_at<'a>(&self, list: R<'a>, index: i64, at: At) -> Result<R<'a>, Exit> {
        list.get(index).ok_or_else(|| self.fault("index-out-of-range", "list index", at.0, at.1, at.2))
    }

    /// `list[index]` read as an `Int` from a view matched once at function entry.
    #[inline(always)]
    pub fn int_list_at(&self, list: IntList<'_>, index: i64, at: At) -> Result<i64, Exit> {
        if let Some(value) = list.get(index) {
            return Ok(value);
        }
        Err(self.fault("index-out-of-range", "list index", at.0, at.1, at.2))
    }

    /// `list[index]` read as an `Int`, matching a dense `List[Int]` directly.
    #[inline(always)]
    pub fn list_int_at(&self, list: R<'_>, index: i64, at: At) -> Result<i64, Exit> {
        if let ReadValue::Borrowed(LoweredValue::DenseList(super::DenseList::Ints(values))) = list.0
            && let Some(value) = usize::try_from(index).ok().and_then(|index| values.get(index))
        {
            return Ok(*value);
        }
        self.list_int_at_slow(list, index, at.0, at.1, at.2)
    }

    #[cold]
    #[inline(never)]
    fn list_int_at_slow(&self, list: R<'_>, index: i64, file: u32, start: u32, end: u32) -> Result<i64, Exit> {
        match list.get(index) {
            Some(value) => Ok(value.int()),
            None => Err(self.fault("index-out-of-range", "list index", file, start, end)),
        }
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
            Err(error) => Exit::fault(error),
            Ok(_) => unreachable!("a missing key"),
        }
    }

    /// `map[key]` for a `Str` key.
    #[inline]
    pub fn text_at<'a>(&self, map: R<'a>, key: &str, at: At) -> Result<R<'a>, Exit> {
        map.text_entry(key).ok_or_else(|| self.missing_text(map, key, at))
    }

    #[cold]
    fn missing_text(&self, map: R<'_>, key: &str, at: At) -> Exit {
        match lowered_ops::lowered_index_ref(map.borrowed(), &LoweredValue::Str(key.into()), at.span()) {
            Err(error) => Exit::fault(error),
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
        lowered_ops::lowered_join_list(items, std::slice::from_ref(separator.borrowed()), at.span()).map(V).map_err(Exit::fault)
    }

    /// `range(start, end)`
    #[inline]
    pub fn range(&self, start: i64, end: i64, at: At) -> Result<Range, Exit> {
        lowered_run::indexed_run::indexed_range_bounds(&LoweredValue::Int(start), &LoweredValue::Int(end), at.span())
            .map(|(start, end)| Range { next: start, remaining: start.abs_diff(end), descending: start > end })
            .map_err(Exit::fault)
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
        store_list_slot(&mut list.0, index, value.0, at)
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

    /// A `List[Int]` comprehension's numbers in the storage the evaluator uses: dense at
    /// the shared-list threshold, an owned list below it.
    pub fn int_list(&self, values: Vec<i64>) -> V {
        if values.len() >= lowered_run::LOWERED_SHARED_LIST_THRESHOLD {
            V(LoweredValue::DenseList(super::DenseList::Ints(Arc::new(values))))
        } else {
            V(LoweredValue::List(values.into_iter().map(LoweredValue::Int).collect()))
        }
    }

    /// `list += other`
    pub fn list_extend(&self, list: &mut V, other: &V) { extend(&mut list.0, other); }

    /// `list[outer][inner] = value`: a row the outer list owns is updated in place, and a
    /// row another holder shares copies once, instead of the read-clone-and-store pattern
    /// that copied the row on every write.
    #[inline]
    pub fn list_row_store(&self, list: &mut V, outer: i64, inner: i64, value: V, at: At) -> Result<(), Exit> {
        with_row_mut(list, outer, at, |row| store_list_slot(row, inner, value.0, at))?
    }

    /// `list[outer][inner] = value` for a list of maps with integer keys.
    #[inline]
    pub fn list_row_map_store(&self, list: &mut V, outer: i64, inner: i64, value: V, at: At) -> Result<(), Exit> {
        with_row_mut(list, outer, at, |row| match row {
            LoweredValue::Map(entries) => lowered_run::store_map_entry(entries, MapKeyRef::Int(inner), value.0),
            other => unreachable!("a checked map, not {}", other.type_name()),
        })
    }

    /// `list[outer] += [item]`: the row is extended in place unless another value shares it.
    #[inline]
    pub fn list_row_push(&self, list: &mut V, outer: i64, item: V, at: At) -> Result<(), Exit> {
        with_row_mut(list, outer, at, |row| push(row, item))
    }

    /// `list[outer] += other`: the row is extended in place unless another value shares it.
    #[inline]
    pub fn list_row_extend(&self, list: &mut V, outer: i64, other: &V, at: At) -> Result<(), Exit> {
        with_row_mut(list, outer, at, |row| extend(row, other))
    }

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
    pub fn float(value: f64) -> Self { Self(LoweredValue::Float(crate::runtime::value::FloatValue::new(value))) }
    #[inline]
    pub fn bool(value: bool) -> Self { Self(LoweredValue::Bool(value)) }
    #[inline]
    pub fn str(text: &str) -> Self { Self(LoweredValue::Str(text.into())) }
    #[inline]
    pub fn bytes(data: &[u8]) -> Self { Self(LoweredValue::Bytes(data.into())) }
    #[inline]
    pub fn empty_list() -> Self { Self(LoweredValue::List(Vec::new())) }
    #[inline]
    pub fn empty_map() -> Self { Self(LoweredValue::Map(Arc::new(BTreeMap::new()))) }
    #[inline]
    pub fn null() -> Self { Self(LoweredValue::Null) }

    /// An argument left to a computed parameter default, which the callee evaluates.
    #[inline]
    pub fn omitted() -> Self { Self(LoweredValue::OmittedArgument) }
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

    /// A prepared `Path` literal, whose bytes were verified.
    #[inline]
    pub fn path(bytes: &[u8]) -> Self {
        Self(LoweredValue::Path(PathValue { bytes: bytes.to_vec() }))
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

    /// Whether the value is the omitted argument of a parameter with a computed default.
    #[inline]
    pub fn is_omitted(self) -> bool { matches!(self.0, ReadValue::Borrowed(LoweredValue::OmittedArgument)) }

    #[inline]
    fn value(self) -> std::borrow::Cow<'a, LoweredValue> {
        use std::borrow::Cow;
        match self.0 {
            ReadValue::Borrowed(value) => Cow::Borrowed(value),
            ReadValue::Int(value) => Cow::Owned(LoweredValue::Int(value)),
            ReadValue::Bool(value) => Cow::Owned(LoweredValue::Bool(value)),
            ReadValue::Null => Cow::Owned(LoweredValue::Null),
        }
    }

    #[inline]
    fn len(self) -> usize {
        match self.borrowed() {
            LoweredValue::DenseList(values) => values.len(),
            LoweredValue::Bytes(bytes) => bytes.len(),
            LoweredValue::BytesView(view) => view.as_slice().len(),
            LoweredValue::Str(text) => text.len(),
            LoweredValue::Map(entries) => entries.len(),
            LoweredValue::Set(elements) => elements.len(),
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
                LoweredValue::Bool(value) => ReadValue::Bool(value),
                LoweredValue::Null => ReadValue::Null,
                _ => unreachable!("dense lists hold scalars"),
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

    /// `list.len()` for a checked list, matching the list representations first.
    #[inline(always)]
    pub fn list_count(self) -> i64 {
        match self.0 {
            ReadValue::Borrowed(LoweredValue::DenseList(super::DenseList::Ints(values))) => values.len() as i64,
            ReadValue::Borrowed(LoweredValue::DenseList(values)) => values.len() as i64,
            ReadValue::Borrowed(LoweredValue::SharedList(items)) => items.len() as i64,
            ReadValue::Borrowed(LoweredValue::List(items)) => items.len() as i64,
            _ => self.count_slow(),
        }
    }

    /// `list.len()` for a `List[Int]`, matching the dense integer representation first.
    #[inline(always)]
    pub fn list_int_count(self) -> i64 {
        if let ReadValue::Borrowed(LoweredValue::DenseList(super::DenseList::Ints(values))) = self.0 {
            return values.len() as i64;
        }
        self.list_int_count_slow()
    }

    #[cold]
    #[inline(never)]
    fn list_int_count_slow(self) -> i64 { self.list_count() }

    /// `data.len()` for a checked `Bytes` value, matching the byte representations first.
    #[inline(always)]
    pub fn bytes_count(self) -> i64 {
        match self.0 {
            ReadValue::Borrowed(LoweredValue::Bytes(bytes)) => bytes.len() as i64,
            ReadValue::Borrowed(LoweredValue::BytesView(view)) => view.as_slice().len() as i64,
            _ => self.bytes_count_slow(),
        }
    }

    #[cold]
    #[inline(never)]
    fn count_slow(self) -> i64 { self.count() }

    #[cold]
    #[inline(never)]
    fn bytes_count_slow(self) -> i64 { self.count() }

    /// The `List[Int]` this value holds, with its representation matched once.
    #[inline(always)]
    pub fn int_list(self) -> IntList<'a> {
        match self.0 {
            ReadValue::Borrowed(LoweredValue::DenseList(super::DenseList::Ints(values))) => {
                IntList(IntListRepr::Dense(values.as_slice()))
            }
            ReadValue::Borrowed(LoweredValue::List(items)) => IntList(IntListRepr::Items(items.as_slice())),
            ReadValue::Borrowed(LoweredValue::SharedList(items)) => IntList(IntListRepr::Items(items.as_slice())),
            _ => IntList(IntListRepr::Other(self)),
        }
    }

    /// `list[index]` read as an `Int`, matching a dense `List[Int]` directly.
    #[inline(always)]
    pub fn get_int(self, index: i64) -> Option<i64> {
        match self.0 {
            ReadValue::Borrowed(LoweredValue::DenseList(super::DenseList::Ints(values))) => {
                usize::try_from(index).ok().and_then(|index| values.get(index)).copied()
            }
            _ => self.get_int_slow(index),
        }
    }

    #[cold]
    #[inline(never)]
    fn get_int_slow(self, index: i64) -> Option<i64> { self.get(index).map(R::int) }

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
                    Err(Exit::fault(RuntimeError::new("type-error", &message).with_span(at.span())))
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
        match self.0 {
            ReadValue::Bool(value) => value,
            ReadValue::Borrowed(LoweredValue::Bool(value)) => *value,
            _ => unreachable!("expected a Bool"),
        }
    }

    #[inline]
    pub fn float(self) -> f64 {
        match self.borrowed() {
            LoweredValue::Float(value) => value.0,
            other => unreachable!("a checked Float, not {}", other.type_name()),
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
pub fn raise_value(value: V) -> Exit { Exit::raised(value.0.into_value()) }

/// Records the traceback of a compiled call's returned failure the way the interpreter does:
/// a runtime error payload keeps its propagation traceback, and any other error payload is
/// reported as that value's error face.
fn record_returned_failure(evaluator: &mut Evaluator, error: &Value, span: Span, frames: Vec<TracebackFrame>) {
    if matches!(error, Value::Error(_) | Value::RunError(_)) {
        evaluator.record_returned_failure(error, span, frames);
    } else {
        evaluator.pending_traceback = Some(Traceback {
            failing_span: Some(span),
            exe_path: evaluator.exe_path_for_traceback(),
            operation_kind: "result.propagate".to_string(),
            error: TraceError::from_value(error),
            frames,
        });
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
fn default_value_reads_a_record_parameter_default() {
    let source = "type P = {x: Int, name: Str}\npure f(p: P = {x: 1, name: \"a\"}) -> Int { p.x }";
    let mut program = Program::load("default.xsh", source).unwrap();
    let index = {
        let _symbols = program.program.symbol_owner().enter();
        program.program.function_identities().unwrap().iter()
            .position(|(key, _)| key.display_name() == "f")
            .unwrap()
    };
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let value = runtime.default_value(index, 0).unwrap();
        let shape = runtime.shape(["name", "x"]);
        assert_eq!(shape.field(value.borrow(), 1, at).unwrap().int(), 1);
        assert_eq!(shape.field(value.borrow(), 0, at).unwrap().text(), "a");
    });
}

#[test]
fn float_values_compute_compare_and_round_with_the_evaluator() {
    let mut program = Program::load("float.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let sum = runtime.value_binary(BinaryOp::Add, V::float(1.5), V::float(2.25), at).unwrap();
        assert_eq!(sum.borrow().float(), 3.75);
        let less = runtime.value_binary(BinaryOp::Lt, V::float(1.0), V::float(2.0), at).unwrap();
        assert!(less.borrow().bool());
        let sqrt = runtime.value_method(V::float(9.0).borrow(), "sqrt", Vec::new(), at).unwrap();
        assert_eq!(sqrt.borrow().float(), 3.0);
        let rounded = runtime.value_method_result(V::float(2.6).borrow(), "round", Vec::new(), at).unwrap();
        assert_eq!(rounded.borrow().int(), 3);
        assert_eq!(runtime.int_float(-2).borrow().float(), -2.0);
        let negative_zero = V::float(f64::from_bits(0x8000_0000_0000_0000));
        assert_eq!(negative_zero.borrow().float().to_bits(), 0x8000_0000_0000_0000);
    });
}

#[test]
fn text_map_index_reads_and_matches_the_integer_key_fault() {
    let mut program = Program::load("index-text.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let mut map = V::empty_map();
        runtime.text_map_store(&mut map, "a", V::int(7));
        assert_eq!(runtime.text_at(map.borrow(), "a", at).unwrap().int(), 7);
        let expected = lowered_ops::lowered_index_ref(map.borrow().borrowed(), &LoweredValue::Str("away".into()), at.span()).unwrap_err();
        let exit = runtime.text_at(map.borrow(), "away", at).unwrap_err();
        let ExitKind::Fault(found) = *exit.0 else { panic!("a missing key is a fault") };
        assert_eq!(found.kind, expected.kind);
        assert_eq!(found.message, expected.message);
    });
}

#[test]
fn int_list_storage_matches_the_shared_list_threshold() {
    let mut program = Program::load("ints.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    program.with_runtime(|runtime| {
        let small = runtime.int_list((0..15).collect());
        assert!(matches!(small.0, LoweredValue::List(ref items) if items.len() == 15));
        let dense = runtime.int_list((0..16).collect());
        assert!(matches!(dense.0, LoweredValue::DenseList(super::DenseList::Ints(ref values)) if values.len() == 16));
        let empty = runtime.int_list(Vec::new());
        assert!(matches!(empty.0, LoweredValue::List(ref items) if items.is_empty()));
    });
}

#[test]
fn list_push_on_a_sole_owner_keeps_the_buffer_when_a_cache_weak_pins_the_list() {
    let mut program = Program::load("append.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    program.with_runtime(|runtime| {
        let mut data = Vec::with_capacity(20);
        data.extend((0..16_i64).map(LoweredValue::Int));
        let mut values = V(LoweredValue::SharedList(Arc::new(data)));
        let (pinned, buffer) = match &values.0 {
            LoweredValue::SharedList(items) => (Arc::downgrade(items), items.as_ptr()),
            other => panic!("a checked list, not {}", other.type_name()),
        };
        runtime.list_push(&mut values, V::int(2));
        match &values.0 {
            LoweredValue::SharedList(items) => {
                assert_ne!(Arc::as_ptr(items), pinned.as_ptr(), "the append moves the list off the pinned address");
                assert!(pinned.upgrade().is_none(), "the stale weak entry can no longer reach the list");
                assert_eq!(items.as_ptr(), buffer, "a sole strong owner keeps the buffer");
                assert_eq!(items.len(), 17);
                assert_eq!(items[16], LoweredValue::Int(2));
            }
            other => panic!("a checked list, not {}", other.type_name()),
        }

        let snapshot = values.clone();
        runtime.list_push(&mut values, V::int(3));
        match (&values.0, &snapshot.0) {
            (LoweredValue::SharedList(items), LoweredValue::SharedList(kept)) => {
                assert_ne!(items.as_ptr(), buffer, "another strong holder makes the append copy the buffer");
                assert_eq!(items.len(), 18);
                assert_eq!(kept.len(), 17);
            }
            _ => panic!("checked lists"),
        }
    });
}

#[test]
fn nested_row_store_copies_only_a_shared_row() {
    let mut program = Program::load("rows.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let mut grid = V::empty_list();
        for _ in 0..4 {
            runtime.list_push(&mut grid, V::list(vec![V::bool(false); 16]));
        }
        let row_at = |grid: &V, outer: usize, inner: usize| {
            runtime.list_at(runtime.list_at(grid.borrow(), outer as i64, at).unwrap(), inner as i64, at).unwrap().bool()
        };
        let row_ptr = |grid: &V, outer: usize| -> usize {
            match &grid.0 {
                LoweredValue::List(rows) => match &rows[outer] {
                    LoweredValue::List(row) => row.as_ptr() as usize,
                    LoweredValue::SharedList(row) => row.as_ptr() as usize,
                    LoweredValue::DenseList(super::DenseList::Bools(row)) => row.bits.as_ptr() as usize,
                    other => panic!("a checked list row, not {}", other.type_name()),
                },
                other => panic!("a checked list, not {}", other.type_name()),
            }
        };
        let before = row_ptr(&grid, 0);
        runtime.list_row_store(&mut grid, 0, 1, V::bool(true), at).unwrap();
        assert_eq!(row_ptr(&grid, 0), before, "a row the outer list owns is stored in place");
        assert!(row_at(&grid, 0, 1));
        assert!(!row_at(&grid, 0, 0));
        assert!(!row_at(&grid, 1, 1), "the store reached only the addressed row");
        let snapshot = grid.clone();
        runtime.list_row_store(&mut grid, 0, 1, V::bool(false), at).unwrap();
        assert!(row_at(&snapshot, 0, 1), "a shared row keeps the snapshot's value");
        assert!(!row_at(&grid, 0, 1));
        assert!(runtime.list_row_store(&mut grid, 9, 0, V::bool(true), at).is_err());
        assert!(runtime.list_row_store(&mut grid, 0, 16, V::bool(true), at).is_err());
        let mut rows_of_maps = V::empty_list();
        runtime.list_push(&mut rows_of_maps, V::empty_map());
        runtime.list_row_map_store(&mut rows_of_maps, 0, 3, V::int(9), at).unwrap();
        assert_eq!(runtime.list_at(rows_of_maps.borrow(), 0, at).unwrap().int_entry(3).unwrap().int(), 9);
    });
}

#[test]
fn dense_bool_reads_and_writes_preserve_native_semantics() {
    let mut program = Program::load("bool-lists.xsh", "pure identity(n: Int) -> Int { n }").unwrap();
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let mut values = V::list((0..65).map(|index| V::bool(index % 2 == 0)).collect());
        assert!(matches!(values.0, LoweredValue::DenseList(super::DenseList::Bools(_))));
        let read = values.borrow();
        assert_eq!(read.count(), 65);
        assert_eq!(read.list_count(), 65);
        for index in 0..65 {
            let item = runtime.list_at(read, index, at).unwrap();
            assert_eq!(item.bool(), index % 2 == 0);
            assert!(!item.is_null());
            assert!(!item.is_omitted());
            assert!(same(item, V::bool(index % 2 == 0).borrow()));
            assert_eq!(item.to_owned().borrow().bool(), index % 2 == 0);
        }
        assert!(runtime.member(read.get(1).unwrap(), read, at).unwrap());
        assert!(runtime.from_end(read, 1, at).unwrap().bool());
        assert!(read.get(-1).is_none());
        assert!(read.get(65).is_none());
        assert!(runtime.list_at(read, 65, at).is_err());
        let mut path = Vec::new();
        runtime.path_value(&mut path, read.get(0).unwrap(), at).unwrap();
        let mut expected = Vec::new();
        runtime.path_value(&mut expected, V::bool(true).borrow(), at).unwrap();
        assert_eq!(path, expected);
        let snapshot = values.clone();
        runtime.list_store(&mut values, 0, V::bool(false), at).unwrap();
        assert!(snapshot.borrow().get(0).unwrap().bool());
        assert!(!values.borrow().get(0).unwrap().bool());
        runtime.list_extend(&mut values, &snapshot);
        assert_eq!(values.borrow().list_count(), 130);
        assert!(values.borrow().get(65).unwrap().bool());
        assert!(values.borrow().get(129).unwrap().bool());
        runtime.list_push(&mut values, V::str("end"));
        assert_eq!(values.borrow().get(130).unwrap().text(), "end");
        assert_eq!(snapshot.borrow().list_count(), 65);
    });
}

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

/// Verifies every boundary of the compiled functions against the verified functions of the program.
///
/// A boundary is admitted only when its target exists in the function table, takes the declared
/// number of fixed arguments, has the declared return shape, and requires only effects the
/// boundary declares within the caller's own effect contract. Recursive fallbacks are not
/// admitted here: `call_interpreted_deferred` admits one when the guard first falls back.
pub fn verify_boundaries(functions: &[read::Function], groups: &[(usize, &[Boundary])]) -> Result<(), String> {
    let mut cache: BTreeMap<usize, read::Facts> = BTreeMap::new();
    for (caller, boundaries) in groups {
        if boundaries.is_empty() { continue; }
        let caller_facts = read::facts_at(functions, *caller)?;
        for boundary in *boundaries {
            let target_facts = cached_facts(&mut cache, boundary.target, |index| read::facts_at(functions, index))?;
            verify_boundary(*caller, &caller_facts, boundary, &target_facts)?;
        }
    }
    Ok(())
}

fn verify_program_boundaries<I>(program: &FullProgram, natives: &[Native<I>]) -> Result<(), String> {
    let mut cache: BTreeMap<usize, read::Facts> = BTreeMap::new();
    for native in natives {
        if native.boundaries.is_empty() { continue; }
        let caller_facts = read::facts(program, native.index)?;
        for boundary in native.boundaries {
            let target_facts = cached_facts(&mut cache, boundary.target, |index| read::facts(program, index))?;
            verify_boundary(native.index, &caller_facts, boundary, &target_facts)?;
        }
    }
    Ok(())
}

fn cached_facts(
    cache: &mut BTreeMap<usize, read::Facts>,
    index: usize,
    read: impl FnOnce(usize) -> Result<read::Facts, String>,
) -> Result<read::Facts, String> {
    if let Some(facts) = cache.get(&index) {
        return Ok(facts.clone());
    }
    let facts = read(index)?;
    cache.insert(index, facts.clone());
    Ok(facts)
}

fn verify_boundary(caller: usize, caller_facts: &read::Facts, boundary: &Boundary, target: &read::Facts) -> Result<(), String> {
    let from = format!("boundary from {} ({caller}) to {} ({})", caller_facts.name, target.name, boundary.target);
    if boundary.effects & !all_effect_bits() != 0 {
        return Err(format!("{from} declares unknown effect bits {:#x}", boundary.effects));
    }
    if let Some(slot) = target.rest {
        return Err(format!("{from}: target parameter {slot} is a rest parameter"));
    }
    if target.arity != boundary.arity {
        return Err(format!("{from} passes {} arguments, but {} takes {}", boundary.arity, target.name, target.arity));
    }
    if let Some((position, name)) = target.params.iter().enumerate()
        .find_map(|(position, ty)| ty.missing_abi().map(|name| (position, name)))
    {
        return Err(format!("{from}: target parameter {position} is {name}, which has no boundary ABI"));
    }
    if let read::Returns::Plain(ty) | read::Returns::Result(ty) = &target.returns
        && let Some(name) = ty.missing_abi()
    {
        return Err(format!("{from}: target result {name} has no boundary ABI"));
    }
    let shape = match &target.returns {
        read::Returns::Plain(read::Ty::Unit) => BoundaryReturn::Unit,
        read::Returns::Plain(_) => BoundaryReturn::Plain,
        read::Returns::Result(_) => BoundaryReturn::Result,
        read::Returns::Other(kind) => return Err(format!("{from}: target returns {kind}, which has no boundary shape")),
    };
    if shape != boundary.returns {
        return Err(format!("{from} expects {:?}, but {} returns {:?}", boundary.returns, target.name, shape));
    }
    let Some(caller_effects) = caller_facts.effects.as_ref() else {
        return Err(format!("{from}: caller {} has no finite effect contract", caller_facts.name));
    };
    let caller_bits = effect_bits(caller_effects);
    if boundary.effects & !caller_bits != 0 {
        return Err(format!(
            "{from} declares effects [{}], outside {}'s [{}]",
            effect_names(boundary.effects), caller_facts.name, effect_names(caller_bits),
        ));
    }
    let Some(target_effects) = target.effects.as_ref() else {
        return Err(format!("{from}: target {} has no finite effect contract", target.name));
    };
    let target_bits = effect_bits(target_effects);
    if target_bits & !boundary.effects != 0 {
        return Err(format!(
            "{from} declares effects [{}], but {} requires [{}]",
            effect_names(boundary.effects), target.name, effect_names(target_bits),
        ));
    }
    Ok(())
}

/// Admits a recursive fallback boundary for the compiled function at `caller` against the
/// program's verified functions.
fn verify_deferred_boundary(program: &FullProgram, caller: usize, boundary: &Boundary) -> Result<(), String> {
    let caller_facts = read::facts(program, caller)?;
    let target_facts = read::facts(program, boundary.target)?;
    verify_boundary(caller, &caller_facts, boundary, &target_facts)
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
        let lowered = parsed.arena.symbol_owner().with_current(|| {
            evaluator.prepare_compact_indexed_only_or_diagnostic(&parsed.arena, source, false)
        });
        if let Err(diagnostic) = lowered {
            return Err(format!("the program was not lowered: {} at {:?}", diagnostic.message, diagnostic.span));
        }
        let program = Arc::clone(evaluator.indexed_program.as_ref().ok_or("no indexed program")?);
        Ok(Self { evaluator, program, source })
    }

    /// The verified code of every function, each at its own index.
    pub fn read(&self) -> Result<Vec<read::Function>, String> { read::functions(&self.program) }

    /// Runs the program's top-level statements, which define the script's top-level bindings.
    pub fn run_top_level(&mut self) -> Result<(), String> {
        let span = Span::new(self.source, 0, 0);
        let steps = self.program.driver_step_count().map_err(|error| error.message.to_string())?;
        for step in 0..steps {
            if let Some(result) = self.evaluator.eval_indexed_driver_step(step, span) {
                result.map_err(|error| error.message.clone())?;
            }
        }
        Ok(())
    }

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
        let stdout = String::from_utf8_lossy(&std::mem::take(&mut self.evaluator.stdout)).into_owned();
        let stderr = String::from_utf8_lossy(&std::mem::take(&mut self.evaluator.stderr)).into_owned();
        let output = |mut text: String| {
            if !stdout.is_empty() || !stderr.is_empty() {
                text.push_str(&format!("\nstdout: {stdout:?}\nstderr: {stderr:?}"));
            }
            text
        };
        let start = Span::new(self.source, 0, 0);
        let evaluator = &mut self.evaluator;
        let traceback = match outcome {
            Ok(V(LoweredValue::ResultErr(error))) => evaluator.pending_traceback.take()
                .unwrap_or_else(|| evaluator.traceback_for_value(start, "main", error)),
            Ok(_) => return (false, output(shown)),
            Err(error) if error.abort.is_some() => return (true, output(shown)),
            Err(error) => evaluator.take_traceback_for_runtime_error(error).unwrap_or_else(|| {
                let value = Value::Error(Box::new(error.clone()));
                evaluator.traceback_for_value(error.span.unwrap_or(start), "runtime.error", &value)
            }),
        };
        let text = TracebackRenderer::new().render(&traceback, &evaluator.sources);
        (true, output(format!("{shown}\n{text}{traceback:?}")))
    }

    /// Lends the runtime that compiled code and its constants need.
    pub fn with_runtime<T>(&mut self, body: impl FnOnce(&mut Runtime<'_>) -> T) -> T {
        let _symbols = self.program.symbol_owner().enter();
        body(&mut Runtime::new(&mut self.evaluator, &self.program))
    }

    /// Calls a compiled function in place of the interpreted one.
    pub fn native<I>(&mut self, native: &Native<I>, image: &I, arguments: &[V]) -> Result<V, RuntimeError> {
        let start = At(self.source.raw() as u32, 0, 0);
        let source = self.source;
        let arguments: Vec<LoweredValue> = arguments.iter().map(|value| value.0.clone()).collect();
        self.evaluator.pending_traceback = None;
        let (raised, escaped) = match self.with_runtime(|runtime| {
            runtime.call_span = Some(Span::new(source, 0, 0));
            (native.run)(runtime, image, Args(&arguments)).map_err(|exit| {
                if native.fallible {
                    runtime.left(exit, native.index, start)
                } else {
                    runtime.escaped(exit, native.index, start)
                }
            })
        }) {
            Ok(value) => return Ok(if native.fallible { V::ok(value) } else { value }),
            Err(exit) => match *exit.0 {
                ExitKind::Raised(raised) => (raised, None),
                ExitKind::Unwound(unwound) => (unwound.raised, Some(unwound.span)),
                ExitKind::Fault(error) => return Err(error),
            },
        };
        if let Some((span, mut frames)) = raised.path {
            frames.reverse();
            record_returned_failure(&mut self.evaluator, &raised.error, span, frames);
        }
        if let Some(span) = escaped {
            return Err(lowered_ops::lowered_propagated_runtime_error(raised.error, span));
        }
        Ok(V(LoweredValue::ResultErr(Box::new(raised.error))))
    }
}

#[test]
fn a_field_list_store_keeps_a_sole_owner_in_place_and_copies_a_shared_record() {
    fn addresses(shape: &Shape<2>, record: &V) -> (usize, usize) {
        let LoweredValue::RecordVec(fields) = &record.0 else { panic!("a record") };
        let codes = match &fields[shape.stored[0]].1 {
            LoweredValue::DenseList(super::DenseList::Ints(values)) => Arc::as_ptr(values) as usize,
            other => panic!("dense ints, got {other:?}"),
        };
        let flags = match &fields[shape.stored[1]].1 {
            LoweredValue::SharedList(items) => Arc::as_ptr(items) as usize,
            other => panic!("shared list, got {other:?}"),
        };
        (codes, flags)
    }
    fn field(shape: &Shape<2>, record: &V, field: usize, index: usize) -> LoweredValue {
        let LoweredValue::RecordVec(fields) = &record.0 else { panic!("a record") };
        match &fields[shape.stored[field]].1 {
            LoweredValue::DenseList(super::DenseList::Ints(values)) => LoweredValue::Int(values[index]),
            LoweredValue::SharedList(items) => items[index].clone(),
            other => panic!("a list, got {other:?}"),
        }
    }
    let mut program = Program::load("field-list-store.xsh", "pure identity(n: Int) -> Int { n }").expect("program");
    program.with_runtime(|_runtime| {
        let shape = Shape::new(["codes", "flags"]);
        let at = At(0, 4, 8);
        let codes = V::list((0..70).map(V::int).collect());
        let flags = V::list((0..70).map(|index| V::bool(index % 2 == 0)).collect());
        let mut record = shape.record([codes, flags]);
        let owned = addresses(&shape, &record);
        shape.field_list_store(&mut record, 0, 0, V::int(77), at).expect("an in-range code");
        shape.field_list_store(&mut record, 1, 0, V::bool(false), at).expect("an in-range flag");
        assert_eq!(addresses(&shape, &record), owned, "a sole owner changes its lists in place");
        assert!(matches!(field(&shape, &record, 0, 0), LoweredValue::Int(77)));
        assert!(matches!(field(&shape, &record, 1, 0), LoweredValue::Bool(false)));

        let snapshot = record.clone();
        shape.field_list_store(&mut record, 0, 0, V::int(5), at).expect("an in-range code");
        shape.field_list_store(&mut record, 1, 0, V::bool(true), at).expect("an in-range flag");
        let copied = addresses(&shape, &record);
        assert_ne!(copied.0, owned.0, "a shared list copies on write");
        assert_ne!(copied.1, owned.1, "a shared list copies on write");
        assert!(matches!(field(&shape, &snapshot, 0, 0), LoweredValue::Int(77)));
        assert!(matches!(field(&shape, &snapshot, 1, 0), LoweredValue::Bool(false)));
        assert!(matches!(field(&shape, &record, 0, 0), LoweredValue::Int(5)));
        assert!(matches!(field(&shape, &record, 1, 0), LoweredValue::Bool(true)));

        let error = shape.field_list_store(&mut record, 0, 70, V::int(1), at).expect_err("out of range");
        match *error.0 {
            ExitKind::Fault(error) => assert_eq!(error.kind, "index-out-of-range"),
            ExitKind::Raised(_) | ExitKind::Unwound(_) => panic!("a fault"),
        }
        assert_eq!(addresses(&shape, &record), copied, "a failed store changes nothing");
    });
}

#[test]
fn bytes_with_handover_patches_a_sole_value_in_place_and_copies_a_shared_one() {
    let mut program = Program::load("bytes-handover.xsh", "pure identity(n: Int) -> Int { n }").expect("program");
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let address = |value: &V| match &value.0 {
            LoweredValue::Bytes(bytes) => bytes.as_ptr() as usize,
            other => panic!("bytes, got {other:?}"),
        };
        let patch = V::bytes(b"XY");
        let mut value = V::bytes(b"abcdef");
        let owned = address(&value);
        let patched = runtime.bytes_with_handover(&mut value, 1, patch.borrow(), at).expect("a fitting range");
        assert!(matches!(value.0, LoweredValue::Null), "the slot is left for the result");
        assert_eq!(patched.borrow().bytes(), b"aXYdef");
        assert_eq!(address(&patched), owned, "a sole owner is patched in place");
        value = patched;
        assert_eq!(value.borrow().bytes(), b"aXYdef");

        let shared = V::bytes(b"abcdef");
        let snapshot = shared.clone();
        let mut shared_slot = shared;
        let shared_address = address(&shared_slot);
        let copied = runtime.bytes_with_handover(&mut shared_slot, 1, patch.borrow(), at).expect("a fitting range");
        assert_ne!(address(&copied), shared_address, "a shared value is copied");
        assert_eq!(copied.borrow().bytes(), b"aXYdef");
        assert_eq!(snapshot.borrow().bytes(), b"abcdef");

        let mut kept = V::bytes(b"abc");
        let kept_address = address(&kept);
        assert!(runtime.bytes_with_handover(&mut kept, 4, patch.borrow(), at).is_none(), "past the end");
        assert_eq!(kept.borrow().bytes(), b"abc");
        assert_eq!(address(&kept), kept_address, "a failed patch puts the original back");
    });
}

#[test]
fn compiled_bytes_zero_and_concat_return_shared_bytes() {
    let mut program = Program::load("bytes-zero.xsh", "pure identity(n: Int) -> Int { n }").expect("program");
    let at = At(program.source.raw() as u32, 0, 0);
    program.with_runtime(|runtime| {
        let length = 1usize << 20;
        let zeroed = runtime.bytes_zero(length as i64, at).expect("bytes.zero");
        assert_eq!(zeroed.borrow().bytes().len(), length);
        assert!(zeroed.borrow().bytes().iter().all(|byte| *byte == 0));
        assert!(runtime.bytes_zero(-1, at).is_err(), "negative length fails");
        assert!(runtime.bytes_zero(i64::MAX, at).is_err(), "unaddressable length fails");

        let first = V::bytes(&[b'a'; 4096]);
        let second = V::bytes(&[b'b'; 8192]);
        let joined = runtime.bytes_concat(V::list(vec![first, second]).borrow(), at).expect("bytes.concat");
        let bytes = joined.borrow().bytes();
        assert_eq!(bytes.len(), 4096 + 8192);
        assert!(bytes[..4096].iter().all(|byte| *byte == b'a'));
        assert!(bytes[4096..].iter().all(|byte| *byte == b'b'));
        let ints = runtime.bytes_from_ints(V::list(vec![V::int(65), V::int(66)]).borrow(), at).expect("bytes.from_ints");
        assert_eq!(ints.borrow().bytes(), b"AB");
    });
}

#[cfg(test)]
mod boundary_tests {
    use super::super::lowered_run::indexed_run::explicit_run::MAX_CALL_DEPTH;
    use crate::runtime::value::{FsRootValue, NetEndpoint, NetSocketValue};
    use super::*;

    fn index_of(program: &FullProgram, name: &str) -> usize {
        let _symbols = program.symbol_owner().enter();
        program.function_identities().expect("function identities").iter()
            .position(|(key, _)| key.display_name() == name)
            .unwrap_or_else(|| panic!("no function {name}"))
    }

    fn runtime_index(rt: &Runtime<'_>, name: &str) -> usize { index_of(rt.program, name) }

    fn constants(_: &Runtime<'_>) -> Result<(), String> { Ok(()) }

    fn install(
        program: &mut Program,
        caller: &str,
        depth: usize,
        fallible: bool,
        run: fn(&mut Runtime<'_>, &(), Args<'_>) -> Result<V, Exit>,
        boundary: Boundary,
    ) -> Result<(), String> {
        let index = index_of(&program.program, caller);
        let name: &'static str = Box::leak(caller.to_string().into_boxed_str());
        let boundaries: &'static [Boundary] = Box::leak(vec![boundary].into_boxed_slice());
        let natives: &'static [Native<()>] = Box::leak(vec![Native { index, name, depth, fallible, run, boundaries, fallbacks: &[] }].into_boxed_slice());
        program.evaluator.install_native(natives, constants)
    }

    fn boundary_for(program: &FullProgram, target: &str, arity: usize, returns: BoundaryReturn) -> Boundary {
        Boundary { target: index_of(program, target), arity, returns, effects: 0 }
    }

    fn call(rt: &mut Runtime<'_>, target: &str, arity: usize, returns: BoundaryReturn, args: Vec<V>, at: At) -> Result<V, Exit> {
        let boundary = Boundary { target: runtime_index(rt, target), arity, returns, effects: 0 };
        rt.call_interpreted(boundary, args, at)
    }

    fn install_simple(
        program: &mut Program,
        caller: &str,
        target: &str,
        arity: usize,
        returns: BoundaryReturn,
        depth: usize,
        fallible: bool,
        run: fn(&mut Runtime<'_>, &(), Args<'_>) -> Result<V, Exit>,
    ) -> Result<(), String> {
        let boundary = boundary_for(&program.program, target, arity, returns);
        install(program, caller, depth, fallible, run, boundary)
    }

    fn run_deep(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
        call(rt, "deep", 1, BoundaryReturn::Plain, vec![args.at(0).to_owned()], At(0, 0, 0))
    }

    fn run_spin(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
        call(rt, "spin", 1, BoundaryReturn::Plain, vec![args.at(0).to_owned()], At(0, 0, 0))
    }

    fn run_outer(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
        let sources = rt.program.shared_sources();
        let file = sources.files().first().expect("source");
        let text = file.text();
        let start = text.find("inner(n)").expect("inner call site");
        let at = At(file.id().raw() as u32, start as u32, (start + "inner(n)".len()) as u32);
        call(rt, "inner", 1, BoundaryReturn::Result, vec![args.at(0).to_owned()], at)
    }

    fn run_mid(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
        let at = At(0, 0, 0);
        match call(rt, "leaf", 1, BoundaryReturn::Result, vec![args.at(0).to_owned()], at) {
            Ok(value) => Ok(value),
            Err(exit) => Err(rt.propagated(exit, at)),
        }
    }

    fn error_key(error: &RuntimeError) -> String {
        format!("{}: {} {:?}", error.kind, error.message, error.abort)
    }

    #[test]
    fn boundary_verifier_refuses_malformed_declarations() {
        let source = "\
error Case = Failed(message: Str, code: Int)
pure callee(n: Int) -> Result[Int] { Ok(n) }
proc effectful(n: Int) [fs] -> Int { n }
pure takes_rest(...items: List[Int]) -> Int { 0 }
pure unit_fn() -> Unit { () }
pure takes_file(file: FsFile) -> Int { 0 }
";
        let program = Program::load("verify.xsh", source).expect("program");
        let functions = program.read().expect("functions");
        let caller = index_of(&program.program, "callee");
        let good = Boundary { target: index_of(&program.program, "callee"), arity: 1, returns: BoundaryReturn::Result, effects: 0 };
        verify_boundaries(&functions, &[(caller, std::slice::from_ref(&good))]).expect("good boundary");

        let missing = Boundary { target: functions.len() + 5, ..good };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&missing))]).unwrap_err();
        assert!(error.contains("absent"), "{error}");

        let wrong_arity = Boundary { arity: 2, ..good };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&wrong_arity))]).unwrap_err();
        assert!(error.contains("passes 2 arguments") && error.contains("takes 1"), "{error}");

        let wrong_shape = Boundary { returns: BoundaryReturn::Plain, ..good };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&wrong_shape))]).unwrap_err();
        assert!(error.contains("expects Plain") && error.contains("returns Result"), "{error}");

        let effectful = index_of(&program.program, "effectful");
        let denied = Boundary { target: effectful, arity: 1, returns: BoundaryReturn::Plain, effects: 0 };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&denied))]).unwrap_err();
        assert!(error.contains("requires [fs]"), "{error}");
        let outside = Boundary { target: effectful, arity: 1, returns: BoundaryReturn::Plain, effects: effect_bits(&[Effect::Fs]) };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&outside))]).unwrap_err();
        assert!(error.contains("outside") && error.contains("declares effects [fs]"), "{error}");
        let unknown = Boundary { target: effectful, arity: 1, returns: BoundaryReturn::Plain, effects: 0xff };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&unknown))]).unwrap_err();
        assert!(error.contains("unknown effect bits"), "{error}");

        let rest = index_of(&program.program, "takes_rest");
        let rest_boundary = Boundary { target: rest, arity: 1, returns: BoundaryReturn::Plain, effects: 0 };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&rest_boundary))]).unwrap_err();
        assert!(error.contains("rest parameter"), "{error}");

        let unit = index_of(&program.program, "unit_fn");
        let unit_boundary = Boundary { target: unit, arity: 0, returns: BoundaryReturn::Unit, effects: 0 };
        verify_boundaries(&functions, &[(caller, std::slice::from_ref(&unit_boundary))]).expect("unit boundary");
        let unit_shape = Boundary { returns: BoundaryReturn::Plain, ..unit_boundary };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&unit_shape))]).unwrap_err();
        assert!(error.contains("expects Plain") && error.contains("returns Unit"), "{error}");

        let takes_file = index_of(&program.program, "takes_file");
        let file_boundary = Boundary { target: takes_file, arity: 1, returns: BoundaryReturn::Plain, effects: 0 };
        let error = verify_boundaries(&functions, &[(caller, std::slice::from_ref(&file_boundary))]).unwrap_err();
        assert!(error.contains("no boundary ABI") && error.contains("FsFile"), "{error}");
    }

    #[test]
    fn native_install_refuses_forged_boundaries() {
        let source = "\
pure callee(n: Int) -> Result[Int] { Ok(n) }
pure caller(n: Int) -> Result[Int] { callee(n) }
";
        let mut program = Program::load("forged.xsh", source).expect("program");
        let wrong = Boundary { target: index_of(&program.program, "callee"), arity: 2, returns: BoundaryReturn::Result, effects: 0 };
        let error = install(&mut program, "caller", 2, true, run_mid, wrong).unwrap_err();
        assert!(error.contains("passes 2 arguments"), "{error}");
        let mut program = Program::load("installed.xsh", source).expect("program");
        let good = boundary_for(&program.program, "callee", 1, BoundaryReturn::Result);
        install(&mut program, "caller", 2, true, run_mid, good).expect("verified boundary installs");
    }

    #[test]
    fn boundary_call_rejects_a_mismatched_record_argument() {
        let source = "\
type Row = {a: Int, b: Str}
pure callee(row: Row) -> Int { row.a }
pure caller(row: Row) -> Int { callee(row) }
";
        let mut program = Program::load("record-boundary.xsh", source).expect("program");
        let error = program.with_runtime(|rt| {
            let record = |b: LoweredValue| {
                let mut fields = vec![
                    (Name::intern("a"), LoweredValue::Int(4)),
                    (Name::intern("b"), b),
                ];
                fields.sort_by_key(|(name, _)| *name);
                V(LoweredValue::RecordVec(super::super::record_fields_from_vec(fields)))
            };
            let good = record(LoweredValue::Str(Arc::from("two")));
            let value = call(rt, "callee", 1, BoundaryReturn::Plain, vec![good], At(0, 0, 0))
                .expect("a matching record crosses the boundary");
            assert_eq!(value.borrow().int(), 4);
            let bad = record(LoweredValue::Int(9));
            let exit = call(rt, "callee", 1, BoundaryReturn::Plain, vec![bad], At(0, 0, 0))
                .expect_err("a mismatched record is rejected at the boundary");
            match *exit.0 {
                ExitKind::Fault(error) => error,
                other => panic!("expected a fault for the mismatched record, got {other:?}"),
            }
        });
        assert_eq!(error.kind, "type-error");
        assert!(error.message.contains("lowered call expected Row, found Record"), "{}", error.message);
    }

    #[test]
    fn native_recursion_falls_back_to_the_interpreter_within_its_stack_budget() {
        use std::sync::atomic::AtomicU64;
        static FALLBACKS: AtomicU64 = AtomicU64::new(0);
        let source = "pure deep(n: Int) -> Int { if n < 1 { 0 } else { deep(n - 1) + 1 } }\n";
        fn bounded(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
            let n = args.at(0).int();
            if n < 1 { return Ok(V::int(0)); }
            let next = rt.sub(n, 1, At(0, 0, 0))?;
            let value = if rt.native_room() {
                let slots = [V::int(next).0];
                bounded(rt, &(), Args(&slots))?
            } else {
                FALLBACKS.fetch_add(1, Ordering::Relaxed);
                let target = runtime_index(rt, "deep");
                let boundary = Boundary { target, arity: 1, returns: BoundaryReturn::Plain, effects: 0 };
                rt.call_interpreted_deferred(target, boundary, vec![V::int(next)], At(0, 0, 0))?
            };
            Ok(V::int(value.borrow().int() + 1))
        }
        let mut program = Program::load("deep.xsh", source).expect("program");
        install_simple(&mut program, "deep", "deep", 1, BoundaryReturn::Plain, 2, false, bounded).expect("install");
        let value = program.interpret("deep", vec![V::int(12000)]).expect("deep").borrow().int();
        assert_eq!(value, 12000);
        assert!(FALLBACKS.load(Ordering::Relaxed) > 0, "compiled recursion used its stack budget without falling back");
    }

    #[test]
    fn boundary_depth_limit_reports_stack_overflow() {
        let source = "\
pure deep(n: Int) -> Int { if n < 1 { 0 } else { deep(n - 1) } }
pure caller(n: Int) -> Int { deep(n) }
";
        let mut program = Program::load("depth.xsh", source).expect("program");
        install_simple(&mut program, "caller", "deep", 1, BoundaryReturn::Plain, 2, false, run_deep).expect("install");
        let marker = {
            let _symbols = program.program.symbol_owner().enter();
            TracebackFrame {
                kind: crate::trace::TracebackFrameKind::Pure,
                name: LoweredFunctionKey::Name(Name::intern("older")).traceback_name(),
                definition_span: None,
                call_span: None,
            }
        };
        program.evaluator.call_stack.resize(MAX_CALL_DEPTH - 1, marker);
        let native = Native { index: index_of(&program.program, "caller"), name: "caller", depth: 2, fallible: false, run: run_deep, boundaries: &[], fallbacks: &[] };
        let error = program.native(&native, &(), &[V::int(2)]).unwrap_err();
        assert_eq!(error.kind, "stack-overflow", "{error:?}");
        assert!(error.message.contains("more than") && error.message.contains("deep"), "{}", error.message);
    }

    #[test]
    fn boundary_deadline_and_signal_fault_through_interpreted_callee() {
        let source = "\
pure spin(text: Str) -> Int {
  var turn = 0
  while text == \"spin\" or (turn < 3 and turn < 1000) { turn = if turn < 1000 { turn + 1 } else { 0 } }
  turn
}
pure caller(text: Str) -> Int { spin(text) }
";
        for by in [Interruption::Deadline, Interruption::Signal] {
            let expected = {
                let mut program = Program::load("interrupt.xsh", source).expect("program");
                let stop = program.interrupt(by, Duration::from_millis(50));
                let outcome = program.interpret("spin", vec![V::str("spin")]);
                drop(stop);
                outcome.expect_err("the interpreter stopped")
            };
            let mut program = Program::load("interrupt.xsh", source).expect("program");
            install_simple(&mut program, "caller", "spin", 1, BoundaryReturn::Plain, 2, false, run_spin).expect("install");
            let stop = program.interrupt(by, Duration::from_millis(50));
            let outcome = program.with_runtime(|rt| {
                call(rt, "spin", 1, BoundaryReturn::Plain, vec![V::str("spin")], At(0, 0, 0))
            });
            drop(stop);
            let error = match outcome {
                Err(exit) => match *exit.0 {
                    ExitKind::Fault(error) => error,
                    ExitKind::Raised(raised) | ExitKind::Unwound(Unwound { raised, .. }) => {
                        panic!("expected a fault for {by:?}, got {raised:?}")
                    }
                },
                other => panic!("expected a fault for {by:?}, got {other:?}"),
            };
            assert_eq!(error_key(&error), error_key(&expected), "{by:?}");
        }
    }

    #[test]
    fn boundary_traceback_names_interpreted_callee_and_native_caller() {
        let source = "\
error Case = Failed(message: Str, code: Int)
pure leaf(n: Int) -> Result[Int] {
  return Err(Case.Failed(message: \"bad\", code: n)) when n < 0
  Ok(n)
}
pure inner(n: Int) -> Result[Int] { Ok(leaf(n)? + 1) }
pure outer(n: Int) -> Result[Int] { inner(n) }
pure drive(n: Int) -> Result[Int] { Ok(outer(n)? + 3) }
";
        let names = |program: &Program| -> Vec<String> {
            program.evaluator.pending_traceback.as_ref().expect("recorded failure")
                .frames.iter().map(|frame| frame.name.text()).collect()
        };
        let mut interpreted = Program::load("traceback.xsh", source).expect("program");
        let expected = interpreted.interpret("drive", vec![V::int(-5)]);
        assert!(matches!(expected, Ok(V(LoweredValue::ResultErr(_)))), "{expected:?}");
        let expected_names = names(&interpreted);
        let expected_shown = interpreted.shown(&expected);
        assert_eq!(expected_names, ["drive", "outer", "inner"]);
        assert!(expected_shown.1.contains("inner") && expected_shown.1.contains("outer"), "{}", expected_shown.1);

        let mut hybrid = Program::load("traceback.xsh", source).expect("program");
        install_simple(&mut hybrid, "outer", "inner", 1, BoundaryReturn::Result, 2, true, run_outer).expect("install");
        let outcome = hybrid.interpret("drive", vec![V::int(-5)]);
        assert!(matches!(outcome, Ok(V(LoweredValue::ResultErr(_)))), "{outcome:?}");
        let hybrid_names = names(&hybrid);
        let hybrid_shown = hybrid.shown(&outcome);
        assert_eq!(hybrid_names, ["drive", "outer", "inner"]);
        assert!(hybrid_shown.1.contains("inner") && hybrid_shown.1.contains("outer"), "{}", hybrid_shown.1);
        assert_eq!(hybrid_shown, expected_shown);
    }

    #[test]
    fn boundary_defer_in_caller_runs_on_propagated_error() {
        let source = "\
error Case = Failed(message: Str, code: Int)
pure leaf(n: Int) -> Result[Int] {
  return Err(Case.Failed(message: \"bad\", code: n)) when n < 0
  Ok(n)
}
pure mid(n: Int) -> Result[Int] { Ok(leaf(n)?) }
proc drive(n: Int) [error] -> List[Int] {
  var marks = []
  let captured = try {
    defer { marks += [1] }
    let value = mid(n)?
    value
  }
  match captured {
    Ok(value) => { marks += [value]; marks }
    Err(_) => marks
  }
}
";
        let marks = |program: &mut Program, n: i64| -> Vec<i64> {
            let value = program.interpret("drive", vec![V::int(n)]).expect("drive result");
            value.borrow().int_items().expect("list of ints")
        };
        let mut interpreted = Program::load("defer.xsh", source).expect("program");
        assert_eq!(marks(&mut interpreted, -1), [1]);
        assert_eq!(marks(&mut interpreted, 3), [1, 3]);
        let mut hybrid = Program::load("defer.xsh", source).expect("program");
        install_simple(&mut hybrid, "mid", "leaf", 1, BoundaryReturn::Result, 2, true, run_mid).expect("install");
        assert_eq!(marks(&mut hybrid, -1), [1]);
        assert_eq!(marks(&mut hybrid, 3), [1, 3]);
    }

    #[test]
    fn handle_boundaries_reject_forged_and_foreign_values() {
        let source = "\
proc read_root(root: FsRoot) [fs, error] -> Result[Int, Error] {
  Ok(root.host_path()?.bytes().len())
}
proc caller(root: FsRoot) [fs, error] -> Result[Int, Error] { read_root(root) }
";
        fn run_root(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
            let at = At(0, 0, 0);
            match call(rt, "read_root", 1, BoundaryReturn::Result, vec![args.at(0).to_owned()], at) {
                Ok(value) => Ok(value),
                Err(exit) => Err(rt.propagated(exit, at)),
            }
        }
        let mut program = Program::load("handles.xsh", source).expect("program");
        let boundary = Boundary {
            target: index_of(&program.program, "read_root"),
            arity: 1,
            returns: BoundaryReturn::Result,
            effects: effect_bits(&[Effect::Fs, Effect::Error]),
        };
        install(&mut program, "caller", 2, true, run_root, boundary).expect("verified boundary installs");
        // A value of another type cannot enter the interpreted callee through the boundary.
        let forged = program.interpret("caller", vec![V::int(0)]).unwrap_err();
        assert_eq!(forged.kind, "type-error", "{forged:?}");
        assert!(
            forged.message.contains("lowered call expected FsRoot, found Int"),
            "{}",
            forged.message
        );
        // A UdpSocket where an FsRoot is expected is refused by the same boundary check.
        let socket = V(LoweredValue::NetSocket(Box::new(NetSocketValue {
            id: 1,
            owner: Arc::new(()),
            endpoint: NetEndpoint::UdpSocket { local: "127.0.0.1:0".parse().expect("address") },
        })));
        let wrong_kind = program.interpret("caller", vec![socket]).unwrap_err();
        assert_eq!(wrong_kind.kind, "type-error", "{wrong_kind:?}");
        assert!(wrong_kind.message.contains("found UdpSocket"), "{}", wrong_kind.message);
        // A forged handle with a foreign owner passes the type check and is refused by
        // the evaluator's existing ownership check inside the interpreted callee.
        let forged_root = V(LoweredValue::FsRoot(FsRootValue { id: 1, owner: Arc::new(()) }));
        let outcome = program.interpret("caller", vec![forged_root]);
        let (failed, shown) = program.shown(&outcome);
        assert!(failed && shown.contains("root handle is not active"), "{shown}");
        // A handle another evaluator opened is refused the same way.
        let mut foreign = Program::load(
            "foreign-handle.xsh",
            "proc make() [fs, error] -> Result[FsRoot, Error] { fs.tempdir() }",
        )
        .expect("foreign program");
        let handle = unwrap(foreign.interpret("make", Vec::new()).expect("fixture")).expect("root handle");
        let outcome = program.interpret("caller", vec![handle]);
        let (failed, shown) = program.shown(&outcome);
        assert!(failed && shown.contains("root handle is not active"), "{shown}");
    }

    #[test]
    fn plain_return_propagated_error_unwinds_like_the_interpreter() {
        let source = "\
error Case = Failed(message: Str, code: Int)
proc mid(n: Int) [] -> List[Int] {
  var items = []
  var index = 0
  while index < 1 {
    items += [n]
    index += 1
  }
  items
}
proc catches(n: Int) [error] -> List[Int] {
  let caught = try { mid(n) }
  match caught {
    Ok(value) => value
    Err(problem) => [n + 40]
  }
}
proc fails(n: Int) [error] -> Result[List[Int]] {
  let items = mid(n)
  Ok(items)
}
";
        fn run_mid(rt: &mut Runtime<'_>, _: &(), args: Args<'_>) -> Result<V, Exit> {
            let _ = args.at(0);
            Err(rt.propagated(failure("bad"), At(0, 0, 0)))
        }
        let mut program = Program::load("plain.xsh", source).expect("program");
        install_simple(&mut program, "mid", "mid", 1, BoundaryReturn::Plain, 2, false, run_mid).expect("install");
        // `try` in the caller captures the plain function's escaped error as data.
        let caught = program.interpret("catches", vec![V::int(2)]).expect("catches");
        assert_eq!(caught.borrow().int_items().expect("items"), [42]);
        // A Result-returning caller does not capture it: the call fails with the plain error.
        let outcome = program.interpret("fails", vec![V::int(2)]);
        let error = outcome.as_ref().expect_err("the plain function's error is fatal");
        assert_eq!(error_key(error), "validation: bad None", "{error:?}");
        assert!(error.propagated && !error.enclosing_result, "{error:?}");
        let start = source.rfind("mid(n)").expect("mid call");
        assert_eq!(error.span, Some(Span::new(program.source, start, start + "mid(n)".len())), "{error:?}");
        let traceback = program.evaluator.pending_traceback.as_ref().expect("recorded traceback");
        assert_eq!(traceback.operation_kind, "result.propagate");
        assert_eq!(traceback.frames.len(), 2);
        let (failed, shown) = program.shown(&outcome);
        assert!(failed, "{shown}");
        // The direct compiled boundary reports the same fatal error, not a Result value.
        let index = index_of(&program.program, "mid");
        let native = Native { index, name: "mid", depth: 2, fallible: false, run: run_mid, boundaries: &[], fallbacks: &[] };
        let direct = program.native(&native, &(), &[V::int(2)]).expect_err("direct plain failure");
        assert_eq!(error_key(&direct), "validation: bad None", "{direct:?}");
        assert!(direct.propagated, "{direct:?}");
        assert_eq!(direct.span, Some(Span::new(program.source, 0, 0)), "{direct:?}");
    }
}
