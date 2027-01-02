//! Reads the verified instructions of a function into a tree that a translator can walk.
//!
//! Whatever the reader does not cover becomes a `Refused` node that names the construct.

use super::super::indexed::IrVerifyError;
use super::super::indexed::full::{FullExecution, StageView};
use super::super::indexed::full::decode::{
    AssignStepView, CallArgView, CompQualifierView, CompTargetView, ErrorExprView, FmtPartView, RecordEntryView, TypeRef,
    TypeCheckView, ValueCheckView,
};
use super::super::indexed::full::schema::{BoolView, ExprView, IntView, PatternView, StmtView};
use super::super::{
    FullProgram, IndexOperand, LoweredCompTarget, LoweredReturnKind, LoweredStrPredicate, LoweredType, LoweredTypeCheck, LoweredValue,
    RuntimeOp,
};
use super::At;
use crate::map_key::MapKey;
use crate::sema::types::{CallableKind, Type};
use crate::source::Span;
use crate::trace::{TracebackFrame, TracebackFrameKind};
pub use crate::syntax::node::{AssignOp, BinaryOp, Effect};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ty {
    /// No instruction has given the type yet.
    Unknown,
    Any,
    Null,
    Unit,
    Int,
    /// An `Int` that a check keeps from being negative.
    UInt,
    Bool,
    Str,
    Bytes,
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Set(Box<Ty>),
    Record(Vec<(String, Ty)>),
    Optional(Box<Ty>),
    Result(Box<Ty>),
    /// The enum of that name.
    Tag(String),
    /// A union of value types: a value is one of the members.
    Union(Vec<Ty>),
    /// A value of the error family of that name.
    Error(String),
    Regex,
    Other(String),
}

/// Whether a leaf `Other` type is a module handle: an fd or identity-carrying capability.
fn module_handle(name: &str) -> bool {
    matches!(name,
        "FsRoot" | "FsLock" | "FsFile" | "SqliteDb" | "TcpListener" | "TcpConnection" | "UdpSocket"
        | "HttpStream" | "Http2Connection" | "ProcessHandle" | "NetJob" | "SshSession" | "SharedMap"
        | "Tensor")
}

/// Whether a handle type has a defined lowered ABI for parameters, results and boundaries.
fn adopted_handle(name: &str) -> bool {
    matches!(name, "FsRoot" | "SqliteDb" | "TcpListener" | "TcpConnection" | "UdpSocket" | "Tensor")
}

/// Whether a leaf `Other` type is a value with a lowered ABI across compiled code.
/// `Float` is a plain lowered value; handles are checked separately by `missing_handle_abi`.
fn opaque_value(name: &str) -> bool { matches!(name, "Path" | "Float") || adopted_handle(name) }

fn missing_leaf<'a>(ty: &'a Ty, missing: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    match ty {
        Ty::Other(name) if missing(name) => Some(name.as_str()),
        Ty::List(item) | Ty::Optional(item) | Ty::Result(item) | Ty::Set(item) => missing_leaf(item, missing),
        Ty::Map(key, value) => missing_leaf(key, missing).or_else(|| missing_leaf(value, missing)),
        Ty::Record(fields) => fields.iter().find_map(|(_, field)| missing_leaf(field, missing)),
        Ty::Union(members) => members.iter().find_map(|member| missing_leaf(member, missing)),
        _ => None,
    }
}

impl Ty {
    /// The first leaf type whose lowered runtime value has no ABI across a compiled boundary.
    pub fn missing_abi(&self) -> Option<&str> { missing_leaf(self, &|name| !opaque_value(name)) }

    /// Whether every leaf value type has a lowered ABI across a compiled boundary.
    pub fn value_abi(&self) -> bool { self.missing_abi().is_none() }

    /// The first handle type without a defined lowered ABI, if any. Handles are the
    /// fd/identity-carrying records that compiled code must not forge or pass without
    /// the evaluator's own ownership check.
    pub fn missing_handle_abi(&self) -> Option<&str> {
        missing_leaf(self, &|name| module_handle(name) && !adopted_handle(name))
    }
}

#[derive(Clone, Debug)]
pub enum Expr {
    Null,
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Bytes(Vec<u8>),
    List(Vec<Expr>),
    EmptyMap,
    Slot(usize),
    Binary { op: BinaryOp, left: Box<Expr>, right: Box<Expr>, at: At },
    If { branches: Vec<(Expr, Expr)>, otherwise: Box<Expr> },
    /// `left ?? right`
    Fallback { left: Box<Expr>, right: Box<Expr> },
    Record(Vec<(String, Expr)>),
    /// `{...base, name: value, ...}`: the base's fields, then the named fields over them.
    RecordSpread { base: Box<Expr>, fields: Vec<(String, Expr)> },
    Index { base: Box<Expr>, index: Box<Expr>, at: At },
    Field { base: Box<Expr>, name: String, at: At, error_ty: Option<Ty> },
    Method { receiver: Box<Expr>, name: String, args: Vec<Expr>, at: At },
    /// A call of the function at an index of the program.
    Call { function: usize, args: Vec<Expr>, at: At },
    Ok(Box<Expr>),
    Err(Box<Expr>),
    /// `value?`
    Try { value: Box<Expr>, at: At },
    /// `error.failure(message)`
    Failure(Box<Expr>),
    /// The variant of an enum, without fields, that instruction `id` of a function names.
    Tag { family: String, variant: String, function: usize, id: u32 },
    /// A variant of an enum with fields: `Family.Variant(a, b)`.
    Variant { family: String, variant: String, fields: Vec<Expr> },
    /// The constant that instruction `id` of a function holds.
    Prepared { ty: Ty, function: usize, id: u32 },
    /// The default that parameter `slot` holds in the function's header.
    PreparedDefault { ty: Ty, function: usize, slot: usize },
    /// The argument that a call leaves to the default of a parameter.
    Omitted(usize),
    /// `base[-distance]`
    FromEnd { base: Box<Expr>, distance: usize, at: At },
    /// `json.decode(text)`
    Decode { text: Box<Expr>, at: At },
    /// `value.require(T)`, whose check belongs to the instruction `id` of the program.
    Require { value: Box<Expr>, id: u32, ty: Ty, at: At },
    /// `bytes.read_le(data, width, offset)` or its big-endian sibling.
    ReadBytes { data: Box<Expr>, width: Box<Expr>, offset: Option<Box<Expr>>, big: bool, at: At },
    /// `base[start..end]`, with either end left out.
    Slice { base: Box<Expr>, start: Option<Box<Expr>>, end: Option<Box<Expr>>, at: At },
    /// `bytes.pack_le(value, width)`, `bytes.pack_be`, or `bytes.pack_signed(value, width, endian)`.
    PackBytes { value: Box<Expr>, width: Box<Expr>, endian: PackEndian, at: At },
    /// `data |> enumerate()`, the iterable of `for index, item in data`
    Enumerate { input: Box<Expr> },
    /// `input |> where … |> sort-by … |> sort`: list stages applied in order.
    Pipeline { input: Box<Expr>, stages: Vec<Stage>, at: At },
    /// `bytes.zero(length)`
    ZeroBytes { length: Box<Expr>, at: At },
    /// `bytes.from_ints(values)`
    BytesFromInts { values: Box<Expr>, at: At },
    /// `bytes.from_text(text)`
    BytesFromText { text: Box<Expr> },
    /// `bytes.concat(chunks)`
    BytesConcat { chunks: Box<Expr>, at: At },
    /// `bytes.with_bytes(data, offset, patch)`
    BytesWith { data: Box<Expr>, offset: Box<Expr>, patch: Box<Expr>, at: At },
    Format(Vec<Part>),
    Comprehension { value: Box<Expr>, clauses: Vec<Clause> },
    /// `{key: value for ...}` with the clauses of its comprehension.
    MapComprehension { key: Box<Expr>, value: Box<Expr>, clauses: Vec<Clause>, at: At },
    /// `range(start, end)`, which only a loop reads.
    Range { start: Box<Expr>, end: Box<Expr>, at: At },
    Error { family: String, identity: String, variant: String, fields: Vec<(String, Expr)> },
    Match { value: Box<Expr>, arms: Vec<(Pattern, Expr)> },
    /// `match text { "arm" => value ... else => fallback }` over a Str.
    StrMatch { value: Box<Expr>, arms: Vec<(String, Expr)>, fallback: Option<Box<Expr>>, at: At },
    /// `if let slot = value { then } else { otherwise }` for a value that may be null.
    IfLet { slot: usize, value: Box<Expr>, then: Box<Expr>, otherwise: Box<Expr> },
    /// `if let Ok(slot) = value { then } else { otherwise }`, and the same for `Err`.
    IfLetResult { ok: bool, slot: Option<usize>, unit_only: bool, value: Box<Expr>, then: Box<Expr>, otherwise: Box<Expr> },
    Checked { value: Box<Expr>, check: Check, at: At },
    Block(Vec<Stmt>),
    /// A list literal with runtime values: whether each item splices, its value, and its span.
    ListBuild { items: Vec<(bool, Expr, At)> },
    /// `p"..."` with interpolated values.
    PathFormat { parts: Vec<Part>, at: At },
    /// A `Path` literal, as its raw bytes.
    Path(Vec<u8>),
    /// A sqlite operation on an open database handle.
    SqliteCall { op: SqliteOp, args: Vec<Option<Expr>>, at: At },
    /// `exit status`
    Abort { status: Box<Expr>, at: At },
    /// `try { ... }`
    Capture { body: Vec<Stmt> },
    /// A native module or method call, with the registry overloads that share its operation.
    ModuleCall { op: RuntimeOp, sigs: Vec<ModuleCallSig>, args: Vec<Option<Expr>>, at: At },
    Refused(String),
}

/// One parameter of a module call overload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleCallParam {
    pub ty: Ty,
    pub defaulted: bool,
    /// Why an argument for this parameter cannot be lowered, when it cannot.
    pub unsupported: Option<String>,
}

/// One native overload of a module call operation, as the registry declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleCallSig {
    pub label: String,
    pub params: Vec<ModuleCallParam>,
    pub returns: Ty,
    pub pure: bool,
    pub effects: Vec<Effect>,
    /// Why this overload cannot be lowered, when a required parameter or its result type is
    /// outside the translator's values. A defaulted parameter only refuses an argument supplied for it.
    pub unsupported: Option<String>,
}

/// When a deferred action runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeferKind { Always, OnError, ManagedRelease }

#[derive(Clone, Debug)]
pub enum Part { Text(String), Value(Expr, At) }

/// The byte order a packed integer has.
#[derive(Clone, Debug)]
pub enum PackEndian { Little, Big, Signed(Box<Expr>) }

/// `for slot in iter` or `if condition` in a comprehension.
#[derive(Clone, Debug)]
pub enum Clause {
    For { slot: usize, iter: Expr, at: At },
    /// `for _ in iter` in a comprehension, which binds nothing.
    ForDiscard { iter: Expr, at: At },
    /// `for {key, value} in map` in a map comprehension.
    ForMap { key: Option<usize>, value: Option<usize>, iter: Expr, at: At },
    If(Expr),
}

/// The type a value must have, and the name a failure gives it.
#[derive(Clone, Debug)]
pub struct Check { pub ty: Ty, pub name: String }

#[derive(Clone, Debug)]
pub enum Pattern {
    Any,
    Bind(usize),
    Is(Expr),
    Tag(String),
    /// `ErrorFamily.Variant {field: pattern, ..}`: named field patterns and their declared types.
    ErrorTest { family: String, variant: String, fields: Vec<(String, Pattern, Option<Ty>)> },
    /// `Ok(pattern)` or `Err(pattern)` over a Result subject.
    ResultTest { ok: bool, inner: Box<Pattern> },
    /// `Enum.Variant(a, b)`: the field patterns in order, each with the declared field type.
    TagFields { variant: String, fields: Vec<Pattern>, types: Vec<Option<Ty>> },
    /// `[a, b]`: every element pattern, for a list of that exact length.
    List { items: Vec<Pattern> },
    /// `a | b`: any of the alternative patterns.
    Alternation(Vec<Pattern>),
    /// `Ok(value)` or `Ok`: the slot of the bound value, and whether the value must be unit.
    ResultOk(Option<usize>, bool),
    /// `Err(value)` or `Err`: the slot of the bound error, and whether the error must be unit.
    ResultErr(Option<usize>, bool),
    Refused(String),
}

/// One list pipeline stage.
#[derive(Clone, Debug)]
pub enum Stage {
    /// `|> where <predicate>`
    Where { slot: usize, predicate: Expr },
    /// `|> sort-by <key>` (`descending` is the optional Bool argument)
    SortBy { slot: usize, key: Expr, descending: Option<Expr> },
    /// `|> sort()`
    Sort { descending: Option<Expr> },
}

/// A sqlite operation on an open database handle that compiled code may call.
///
/// The operations that create a connection (`sqlite.open`, `sqlite.memory`) or release a
/// `with` resource are not admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SqliteOp { Execute, Query, Begin, Commit, Rollback, InTransaction, Close }

impl SqliteOp {
    pub(crate) fn runtime_op(self) -> RuntimeOp {
        match self {
            Self::Execute => RuntimeOp::SqliteExecute,
            Self::Query => RuntimeOp::SqliteQuery,
            Self::Begin => RuntimeOp::SqliteBegin,
            Self::Commit => RuntimeOp::SqliteCommit,
            Self::Rollback => RuntimeOp::SqliteRollback,
            Self::InTransaction => RuntimeOp::SqliteInTransaction,
            Self::Close => RuntimeOp::SqliteClose,
        }
    }
}

fn sqlite_op(op: RuntimeOp) -> Option<SqliteOp> {
    Some(match op {
        RuntimeOp::SqliteExecute => SqliteOp::Execute,
        RuntimeOp::SqliteQuery => SqliteOp::Query,
        RuntimeOp::SqliteBegin => SqliteOp::Begin,
        RuntimeOp::SqliteCommit => SqliteOp::Commit,
        RuntimeOp::SqliteRollback => SqliteOp::Rollback,
        RuntimeOp::SqliteInTransaction => SqliteOp::InTransaction,
        RuntimeOp::SqliteClose => SqliteOp::Close,
        _ => return None,
    })
}

/// What a call hands back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Returns {
    Plain(Ty),
    Result(Ty),
    Other(String),
}

#[derive(Clone, Debug)]
pub enum Step { Index(Expr), Field(String) }

#[derive(Clone, Debug)]
pub enum Stmt {
    Let { slot: usize, value: Expr, ty: Ty },
    /// `guard let slot = value else { otherwise }`
    Guard { slot: usize, value: Expr, otherwise: Vec<Stmt> },
    /// `if let slot = value { body } else { otherwise }` for a value that may be null.
    IfLet { slot: usize, value: Expr, body: Vec<Stmt>, otherwise: Vec<Stmt> },
    /// `if let Ok(slot) = value { body } else { otherwise }`, and the same for `Err`.
    IfLetResult { ok: bool, slot: Option<usize>, unit_only: bool, value: Expr, body: Vec<Stmt>, otherwise: Vec<Stmt> },
    /// `let {a, b: {c, ..}, ..} = source`: the field path of each bound slot, in source order.
    LetRecord { source: Expr, bindings: Vec<(Vec<String>, usize)>, at: At },
    /// The default of a parameter, for a call that omits it.
    Default { slot: usize, value: Expr },
    Assign { slot: usize, op: AssignOp, value: Expr, check: Option<Check>, at: At },
    Store { slot: usize, path: Vec<Step>, op: AssignOp, value: Expr, check: Option<Check>, at: At },
    /// `let _ = value`, which evaluates the value and drops it.
    Discard { value: Expr },
    Expr { value: Expr, at: At },
    Value(Expr),
    If { branches: Vec<(Expr, Vec<Stmt>)>, otherwise: Vec<Stmt> },
    /// `match value { pattern => body ... }`; a guard is refused.
    Match { value: Expr, arms: Vec<(Pattern, Vec<Stmt>)>, at: At },
    /// `match text { "arm" => body ... else => body }` over a Str.
    StrMatch { value: Expr, arms: Vec<(String, Vec<Stmt>)>, fallback: Option<Vec<Stmt>>, at: At },
    While { condition: Expr, body: Vec<Stmt>, at: At },
    Loop { body: Vec<Stmt>, at: At },
    For { slot: usize, iter: Expr, body: Vec<Stmt>, at: At },
    /// `for index, item in data`: `index` and `item` are slots, `None` for a discard.
    ForEnumerate { index: Option<usize>, value: Option<usize>, iter: Expr, body: Vec<Stmt>, at: At },
    /// `for {key, value} in map`: `key` and `value` are slots, `None` for a discard.
    ForMap { key: Option<usize>, value: Option<usize>, iter: Expr, body: Vec<Stmt>, at: At },
    Return(Expr),
    Break,
    Continue,
    /// `print ...` or `eprint ...`
    Print { args: Vec<Expr>, stderr: bool, flush: bool, propagate_result: bool, at: At },
    /// `defer ...` or `errdefer ...`
    Defer { value: Expr, kind: DeferKind, at: At },
    Refused(String),
}

#[derive(Clone, Debug)]
pub struct Capture {
    /// The slot that holds the captured binding's value.
    pub slot: usize,
    pub name: String,
    /// The lowered type the translator gives the slot.
    pub ty: Ty,
    pub mutable: bool,
    /// Why the translator cannot use this capture, when it cannot.
    pub refused: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Function {
    /// The place of the function in its program.
    pub index: usize,
    pub name: String,
    /// The source file and byte range of the function's definition, when it has one.
    pub definition: Option<(String, usize, usize)>,
    /// The functions that the body calls, in the order in which it names them.
    pub calls: Vec<usize>,
    /// The slots that hold values from outside the function.
    pub captured: Vec<Capture>,
    pub params: Vec<Ty>,
    /// What a call that omits a parameter passes for it.
    pub defaults: Vec<Option<Expr>>,
    pub returns: Returns,
    /// The slot of the rest parameter, when the function has one.
    pub rest: Option<usize>,
    /// The effects the verified signature permits, or `None` when unknown or unresolved.
    pub effects: Option<Vec<Effect>>,
    pub slots: usize,
    pub body: Vec<Stmt>,
}

/// What a boundary declaration is verified against, without reading the body.
#[derive(Clone, Debug)]
pub(super) struct Facts {
    pub name: String,
    pub arity: usize,
    pub rest: Option<usize>,
    pub params: Vec<Ty>,
    pub returns: Returns,
    pub effects: Option<Vec<Effect>>,
}

impl Function {
    pub(super) fn facts(&self) -> Facts {
        Facts {
            name: self.name.clone(),
            arity: self.params.len(),
            rest: self.rest,
            params: self.params.clone(),
            returns: self.returns.clone(),
            effects: self.effects.clone(),
        }
    }
}

pub(super) fn facts_at(functions: &[Function], index: usize) -> Result<Facts, String> {
    functions.get(index)
        .filter(|function| function.index == index)
        .map(Function::facts)
        .ok_or_else(|| format!("function {index} is absent from the function table"))
}

/// The verified facts of a function of the program, without reading its body.
pub(super) fn facts(program: &FullProgram, index: usize) -> Result<Facts, String> {
    let _symbols = program.symbol_owner().enter();
    let (key, kind) = program.function_identity(index).map_err(|error| error.message.to_string())?;
    let view = program.function_view_at(index).ok_or_else(|| format!("function {index} is absent"))?;
    let header = view.header().map_err(|error| error.message.to_string())?;
    let mut facts = Facts {
        name: key.display_name(),
        arity: header.params.len(),
        rest: header.param_rest.iter().position(|rest| *rest),
        params: Vec::new(),
        returns: Returns::Other("a stream".into()),
        effects: None,
    };
    let signature = match program.verified_callable_type(key, kind) {
        Some(signature) if kind != CallableKind::Stream => signature,
        _ => {
            facts.returns = Returns::Other(if kind == CallableKind::Stream { "a stream".into() } else { "a generic function".into() });
            return Ok(facts);
        }
    };
    facts.arity = signature.params.len();
    facts.rest = signature.params.iter().position(|param| param.rest);
    facts.params = signature.params.iter().map(|param| match param.rest {
        true => Ty::Other("rest parameter".into()),
        false => ty(&param.ty),
    }).collect();
    facts.effects = signature.effects.concrete().ok().flatten();
    facts.returns = match (header.return_kind, ty(&signature.return_ty)) {
        (LoweredReturnKind::Plain(_), returned) => Returns::Plain(returned),
        (LoweredReturnKind::Result(_), Ty::Result(returned)) => Returns::Result(*returned),
        (kind, _) => Returns::Other(format!("{kind:?}")),
    };
    Ok(facts)
}

type Read<T> = Result<T, IrVerifyError>;

/// The place of an operation that cannot fail.
const NOWHERE: At = At(0, 0, 0);

fn at(span: Span) -> At { At(span.source_id.raw() as u32, span.start() as u32, span.end() as u32) }

fn ty(ty: &Type) -> Ty {
    match ty {
        Type::Unknown => Ty::Unknown,
        Type::Any => Ty::Any,
        Type::Null => Ty::Null,
        Type::Unit => Ty::Unit,
        Type::Int => Ty::Int,
        Type::UInt => Ty::UInt,
        Type::Float => Ty::Other("Float".into()),
        Type::Bool => Ty::Bool,
        Type::Str => Ty::Str,
        Type::Bytes => Ty::Bytes,
        Type::List(item) => Ty::List(Box::new(self::ty(item))),
        Type::Map(key, value) => Ty::Map(Box::new(self::ty(key)), Box::new(self::ty(value))),
        Type::Set(item) => Ty::Set(Box::new(self::ty(item))),
        Type::Optional(value) => Ty::Optional(Box::new(self::ty(value))),
        Type::Union(members) => Ty::Union(members.iter().map(self::ty).collect()),
        Type::Result(ok, _) => Ty::Result(Box::new(self::ty(ok))),
        Type::Record(fields) => {
            Ty::Record(fields.iter().map(|(name, field)| (name.to_string(), self::ty(field))).collect())
        }
        Type::Tag(name) => Ty::Tag(name.to_string()),
        Type::Error => Ty::Error(String::new()),
        Type::ErrorFamily(name) => Ty::Error(name.to_string()),
        Type::ErrorVariant { family, .. } => Ty::Error(family.to_string()),
        Type::Regex => Ty::Regex,
        Type::Validated(validated) => self::ty(validated.base()),
        other => Ty::Other(format!("{other:?}")),
    }
}

fn module_ty(value: &Type) -> Ty {
    match value {
        Type::UInt => Ty::Int,
        Type::List(item) => Ty::List(Box::new(module_ty(item))),
        Type::Map(key, item) => Ty::Map(Box::new(module_ty(key)), Box::new(module_ty(item))),
        Type::Set(item) => Ty::Set(Box::new(module_ty(item))),
        Type::BuiltinParameter(_) => Ty::Unknown,
        Type::Optional(item) => Ty::Optional(Box::new(module_ty(item))),
        Type::Result(ok, _) => Ty::Result(Box::new(module_ty(ok))),
        Type::Record(fields) => Ty::Record(fields.iter().map(|(name, field)| (name.to_string(), module_ty(field))).collect()),
        other => ty(other),
    }
}

/// The name of a type that a native module call cannot carry, if it is one.
fn unsupported_module_type(ty: &Type) -> Option<String> {
    match ty {
        Type::List(item) | Type::Optional(item) => unsupported_module_type(item),
        Type::Map(key, value) => unsupported_module_type(key).or_else(|| unsupported_module_type(value)),
        Type::Result(ok, _) => unsupported_module_type(ok),
        Type::Record(fields) => fields.iter().find_map(|(_, field)| unsupported_module_type(field)),
        Type::Any | Type::Null | Type::Bool | Type::Int | Type::UInt | Type::Float | Type::Str | Type::Bytes | Type::Digest
        | Type::Duration | Type::Regex | Type::Path | Type::Error | Type::ErrorFamily(_) | Type::ErrorVariant { .. }
        | Type::ErrorFacet(_) | Type::ProcessError | Type::Unit | Type::Tag(_) => None,
        Type::Stream(_) => Some("Stream".into()),
        Type::Set(_) => Some("Set".into()),
        Type::FsTree => Some("FsTree".into()),
        Type::EnvPathList => Some("EnvPathList".into()),
        Type::Command => Some("Command".into()),
        Type::ProcessHandle => Some("ProcessHandle".into()),
        Type::NetJob => Some("NetJob".into()),
        Type::FsRoot | Type::TcpListener | Type::TcpConnection | Type::UdpSocket => None,
        Type::FsLock => Some("FsLock".into()),
        Type::FsFile => Some("FsFile".into()),
        Type::SharedMap => Some("SharedMap".into()),
        Type::SshSession => Some("SshSession".into()),
        Type::SqliteDb => Some("SqliteDb".into()),
        Type::HttpStream => Some("HttpStream".into()),
        Type::Http2Connection => Some("Http2Connection".into()),
        Type::Status => Some("Status".into()),
        Type::Union(_) => Some("Union".into()),
        Type::Validated(validated) => unsupported_module_type(validated.base()),
        Type::ErasedRecord => Some("ErasedRecord".into()),
        Type::Module(_) | Type::DynamicModule => Some("a module".into()),
        Type::Function(_) | Type::Callable(_) | Type::SchemeCallable(_) => Some("a callable".into()),
        Type::Unknown | Type::Invalid | Type::Inference(_) | Type::BuiltinParameter(_) => Some("an unknown type".into()),
        // A type this tree does not name, such as one a host module adds, crosses a module
        // call only when its spelling is an adopted opaque handle; any other type fails closed
        // under its own name, so an unlisted type never silently becomes a plain value.
        #[allow(unreachable_patterns)]
        other => {
            let name = other.annotation_source().unwrap_or_else(|| format!("{other:?}"));
            if adopted_handle(&name) { None } else { Some(name) }
        }
    }
}

/// The public spelling of an operation, for refusal messages.
fn module_call_label(op: RuntimeOp) -> String {
    let spec = crate::modules::api_spec();
    if let Some(name) = spec.op_trace_name(op) { return name.to_string(); }
    for (receiver, methods) in spec.method_entries() {
        for method in methods {
            if method.overloads.iter().any(|overload| overload.sig.op == op) {
                let owner = if matches!(receiver, crate::modules::MethodReceiver::Path | crate::modules::MethodReceiver::PathConstructor) {
                    "Path".to_string()
                } else { format!("{receiver:?}") };
                return format!("{owner}.{}", method.name);
            }
        }
    }
    format!("{op:?}")
}

/// Why a native module call cannot carry an argument for the parameter, if it cannot.
fn unsupported_module_param(ty: &Type) -> Option<String> {
    if matches!(ty, Type::Unit) {
        Some("a parameter of Unit".to_string())
    } else {
        unsupported_module_type(ty).map(|kind| format!("a parameter of {kind}"))
    }
}

fn module_call_candidates(op: RuntimeOp) -> Vec<ModuleCallSig> {
    let label = module_call_label(op);
    // `set.empty` and `set.from` are polymorphic over the element type, which the runtime
    // checks against the set's first element; the translator carries it as unknown and learns
    // the slot's element type from context.
    let set_op = matches!(op, RuntimeOp::SetEmpty | RuntimeOp::SetFrom);
    crate::modules::signature::native_static_operation_signatures(op)
        .filter(|sig| sig.binding == crate::modules::signature::ImplBinding::Native)
        .map(|sig| {
            // A defaulted parameter that the call omits never crosses from compiled code.
            let unknown = if set_op {
                None
            } else {
                sig.params.iter().filter(|param| !param.defaulted)
                    .find_map(|param| unsupported_module_param(&param.ty))
                    .or_else(|| unsupported_module_type(&sig.return_ty).map(|kind| format!("a result of {kind}")))
            };
            ModuleCallSig {
                label: label.clone(),
                params: sig.params.iter().map(|param| ModuleCallParam {
                    ty: module_ty(&param.ty),
                    defaulted: param.defaulted,
                    unsupported: if set_op { None } else { unsupported_module_param(&param.ty) },
                }).collect(),
                returns: module_ty(&sig.return_ty),
                pure: sig.pure,
                effects: sig.effects.to_vec(),
                unsupported: unknown,
            }
        })
        .collect()
}

fn type_ref(reference: TypeRef<'_>) -> Read<Ty> { Ok(ty(&reference.materialize()?)) }

fn check(check: TypeCheckView<'_>) -> Read<Check> { Ok(Check { ty: type_ref(check.ty)?, name: check.name.to_string() }) }

fn constant(value: &LoweredValue) -> Expr {
    match value {
        LoweredValue::Null => Expr::Null,
        LoweredValue::Int(value) => Expr::Int(*value),
        LoweredValue::Float(value) => Expr::Float(value.0),
        LoweredValue::Bool(value) => Expr::Bool(*value),
        LoweredValue::Str(value) => Expr::Str(value.to_string()),
        LoweredValue::List(items) => Expr::List(items.iter().map(constant).collect()),
        LoweredValue::SharedList(items) => Expr::List(items.iter().map(constant).collect()),
        LoweredValue::DenseList(items) => Expr::List(items.to_values().iter().map(constant).collect()),
        LoweredValue::Bytes(value) => Expr::Bytes(value.to_vec()),
        LoweredValue::Path(value) => Expr::Path(value.bytes.clone()),
        LoweredValue::Map(entries) if entries.is_empty() => Expr::EmptyMap,
        other => Expr::Refused(format!("constant {}", other.type_name())),
    }
}

fn refused(constant: &Expr) -> bool {
    match constant {
        Expr::List(items) => items.iter().any(refused),
        constant => matches!(constant, Expr::Refused(_)),
    }
}

/// The type of a constant, if all its parts are covered.
fn constant_ty(value: &LoweredValue) -> Option<Ty> {
    fn shared<'v>(values: impl Iterator<Item = &'v LoweredValue>) -> Option<Ty> {
        values.map(constant_ty).try_fold(Ty::Unknown, |known, ty| match (known, ty?) {
            (Ty::Unknown, ty) | (ty, Ty::Unknown) => Some(ty),
            (known, ty) => (known == ty).then_some(ty),
        })
    }
    Some(match value {
        LoweredValue::Null => Ty::Null,
        LoweredValue::Int(_) => Ty::Int,
        LoweredValue::Float(_) => Ty::Other("Float".into()),
        LoweredValue::Bool(_) => Ty::Bool,
        LoweredValue::Str(_) => Ty::Str,
        LoweredValue::Bytes(_) => Ty::Bytes,
        LoweredValue::Path(_) => Ty::Other("Path".into()),
        LoweredValue::Tag(tag) => Ty::Tag(tag.type_name.to_string()),
        LoweredValue::List(items) => Ty::List(Box::new(shared(items.iter())?)),
        LoweredValue::SharedList(items) => Ty::List(Box::new(shared(items.iter())?)),
        LoweredValue::DenseList(items) => Ty::List(Box::new(shared(items.to_values().iter())?)),
        LoweredValue::Map(entries) if entries.is_empty() => Ty::Map(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
        LoweredValue::Map(entries) if entries.keys().all(|key| matches!(key, MapKey::Str(_))) => {
            Ty::Map(Box::new(Ty::Str), Box::new(shared(entries.values())?))
        }
        LoweredValue::Record(fields) => {
            Ty::Record(fields.iter().map(|(name, value)| Some((name.to_string(), constant_ty(value)?))).collect::<Option<Vec<_>>>()?)
        }
        LoweredValue::RecordVec(fields) => {
            let mut fields = fields.iter().map(|(name, value)| Some((name.to_string(), constant_ty(value)?))).collect::<Option<Vec<_>>>()?;
            fields.sort_by(|left, right| left.0.cmp(&right.0));
            Ty::Record(fields)
        }
        _ => return None,
    })
}

/// The slot that the condition of an `if let` binds to a value that is not null.
fn optional_binding(arms: &[(Pattern, Expr)]) -> Option<usize> {
    match arms {
        [(Pattern::Is(Expr::Null), Expr::Bool(false)), (Pattern::Bind(slot), Expr::Bool(true)), (Pattern::Any, Expr::Bool(false))] => Some(*slot),
        _ => None,
    }
}

/// The Result pattern that the condition of an `if let` tests: whether it is `Ok`, and its slot.
fn result_binding(arms: &[(Pattern, Expr)]) -> Option<(bool, Option<usize>, bool)> {
    match arms {
        [(Pattern::ResultOk(slot, unit_only), Expr::Bool(true)), (Pattern::Any, Expr::Bool(false))] => Some((true, *slot, *unit_only)),
        [(Pattern::ResultErr(slot, unit_only), Expr::Bool(true)), (Pattern::Any, Expr::Bool(false))] => Some((false, *slot, *unit_only)),
        _ => None,
    }
}

/// The pattern that the condition of an `if let` tests, when its arms are `pattern -> true`
/// followed by a wildcard returning false.
fn pattern_binding(arms: &[(Pattern, Expr)]) -> Option<&Pattern> {
    match arms {
        [(pattern, Expr::Bool(true)), (Pattern::Any, Expr::Bool(false))] => Some(pattern),
        _ => None,
    }
}

/// The field path and slot of every binding in a record destructuring target.
fn record_bindings(target: &LoweredCompTarget, path: &mut Vec<String>, bindings: &mut Vec<(Vec<String>, usize)>) -> bool {
    match target {
        LoweredCompTarget::Discard => true,
        LoweredCompTarget::Slot(slot) => {
            bindings.push((path.clone(), *slot));
            true
        }
        LoweredCompTarget::Record { fields } => fields.iter().all(|(name, field, _)| {
            path.push(name.to_string());
            let ok = record_bindings(field, path, bindings);
            path.pop();
            ok
        }),
    }
}

struct Reader<'e, 'p> {
    /// The index of the function that is read.
    function: usize,
    execution: &'e FullExecution<'p>,
    calls: Vec<usize>,
}

impl Reader<'_, '_> {
    fn arguments<'a>(&mut self, args: impl Iterator<Item = Read<CallArgView<'a>>>) -> Read<Vec<Expr>> {
        args.map(|arg| match arg? {
            CallArgView::Single(value) => self.expr(value.raw()),
            CallArgView::Splice(_) => Ok(Expr::Refused("spliced argument".into())),
            CallArgView::Default(slot) => Ok(Expr::Omitted(slot)),
        }).collect()
    }

    fn binary(&mut self, op: BinaryOp, left: u32, right: u32, at: At) -> Read<Expr> {
        Ok(Expr::Binary { op, left: Box::new(self.expr(left)?), right: Box::new(self.expr(right)?), at })
    }

    fn method(&mut self, receiver: Expr, name: &str, args: Vec<Expr>, span: Span) -> Expr {
        Expr::Method { receiver: Box::new(receiver), name: name.into(), args, at: at(span) }
    }

    /// Reads an instruction of any of the three value categories.
    fn expr(&mut self, raw: u32) -> Read<Expr> {
        let (tag, payload) = self.execution.instruction_id(raw)?;
        let name = format!("{tag:?}");
        if name.starts_with("Int") {
            return self.int(IntView::decode(self.execution, tag, payload)?, &name);
        }
        if name.starts_with("Bool") {
            return self.bool(BoolView::decode(self.execution, tag, payload)?, &name);
        }
        Ok(match ExprView::decode(self.execution, tag, payload)? {
            ExprView::Null => Expr::Null,
            ExprView::Unit => Expr::Unit,
            ExprView::Int(value) => Expr::Int(value),
            ExprView::Float(value) => Expr::Float(value.0),
            ExprView::Bool(value) => Expr::Bool(value),
            ExprView::Str(value) => Expr::Str(value.to_string()),
            ExprView::Bytes(value) => Expr::Bytes(value.to_vec()),
            ExprView::PreparedConstant(value) => match (constant(&value.0), constant_ty(&value.0)) {
                (written, Some(ty)) if refused(&written) => Expr::Prepared { ty, function: self.function, id: raw },
                (written, _) => written,
            },
            ExprView::PreparedRegex(_) => Expr::Prepared { ty: Ty::Regex, function: self.function, id: raw },
            ExprView::Tag { type_name, name, fields, .. } if fields.len() == 0 => {
                Expr::Tag { family: type_name.to_string(), variant: name.to_string(), function: self.function, id: raw }
            }
            ExprView::Tag { type_name, name, fields, .. } => {
                let mut read = Vec::new();
                for field in fields { read.push(self.expr(field?.raw())?); }
                Expr::Variant { family: type_name.to_string(), variant: name.to_string(), fields: read }
            }
            ExprView::Slice { base, start, end, span } => Expr::Slice {
                base: Box::new(self.expr(base.raw())?),
                start: start.map(|start| self.expr(start.raw()).map(Box::new)).transpose()?,
                end: end.map(|end| self.expr(end.raw()).map(Box::new)).transpose()?,
                at: at(span),
            },
            ExprView::IndexFromEnd { base, distance, span } => {
                Expr::FromEnd { base: Box::new(self.expr(base.raw())?), distance: distance.get(), at: at(span) }
            }
            ExprView::StrByteAt { receiver, index, span } => {
                let (receiver, index) = (self.expr(receiver.raw())?, self.expr(index.raw())?);
                self.method(receiver, "byte_at", vec![index], span)
            }
            ExprView::Range { start, end, span } => {
                Expr::Range { start: Box::new(self.expr(start.raw())?), end: Box::new(self.expr(end.raw())?), at: at(span) }
            }
            ExprView::Param(slot) => Expr::Slot(slot),
            ExprView::Binary { op, left, right, span } => self.binary(op, left.raw(), right.raw(), at(span))?,
            ExprView::IfExpr { branches, else_value, .. } => {
                let branches = branches.map(|branch| {
                    let (condition, value) = branch?;
                    Ok((self.expr(condition.raw())?, self.expr(value.raw())?))
                }).collect::<Read<_>>()?;
                Expr::If { branches, otherwise: Box::new(self.expr(else_value.raw())?) }
            }
            ExprView::ResultFallback { left, right } => Expr::Fallback {
                left: Box::new(self.expr(left.raw())?),
                right: Box::new(self.expr(right.raw())?),
            },
            ExprView::Record(entries) => {
                let mut fields = Vec::new();
                let mut base: Option<Expr> = None;
                for entry in entries {
                    match entry? {
                        RecordEntryView::Field(name, value) => fields.push((name.to_string(), self.expr(value.raw())?)),
                        RecordEntryView::Spread(value) => {
                            if base.is_some() { return Ok(Expr::Refused("a second record spread".into())); }
                            if !fields.is_empty() { return Ok(Expr::Refused("a record spread after a field".into())); }
                            base = Some(self.expr(value.raw())?);
                        }
                    }
                }
                match base {
                    Some(base) => Expr::RecordSpread { base: Box::new(base), fields },
                    None => Expr::Record(fields),
                }
            }
            ExprView::MapLiteral(entries) if entries.len() == 0 => Expr::EmptyMap,
            ExprView::EmptyMap => Expr::EmptyMap,
            ExprView::List(values) => {
                let mut items = Vec::new();
                for value in values { items.push(self.expr(value?.raw())?); }
                Expr::List(items)
            }
            ExprView::ListBuild(values) => {
                let mut items = Vec::new();
                for value in values {
                    let (splice, value, span) = value?;
                    items.push((splice, self.expr(value.raw())?, at(span)));
                }
                Expr::ListBuild { items }
            }
            ExprView::Path(value) => Expr::Path(value.to_vec()),
            ExprView::Abort { status, span } => {
                Expr::Abort { status: Box::new(self.expr(status.raw())?), at: at(span) }
            }
            ExprView::Capture { body, .. } => Expr::Capture { body: self.block(body)? },
            ExprView::Field { base, name, span } => {
                let name = name.to_string();
                let error_ty = self.execution.error_field_type("", &name).map(|declared| ty(&declared)).or_else(|| match name.as_str() {
                    "kind" | "message" => Some(Ty::Str),
                    "errno" => Some(Ty::Optional(Box::new(Ty::Int))),
                    _ => None,
                });
                Expr::Field { base: Box::new(self.expr(base.raw())?), name, at: at(span), error_ty }
            }
            ExprView::Index { base, index: IndexOperand::Ordinary(index), span, .. } => Expr::Index {
                base: Box::new(self.expr(base.raw())?),
                index: Box::new(self.expr(index.raw())?),
                at: at(span),
            },
            ExprView::Method { receiver, name, args, span } => {
                let receiver = self.expr(receiver.raw())?;
                let mut values = Vec::new();
                for arg in args { values.push(self.expr(arg?.raw())?); }
                self.method(receiver, name, values, span)
            }
            ExprView::StrByteLen { receiver, span } => {
                let receiver = self.expr(receiver.raw())?;
                self.method(receiver, "byte_len", Vec::new(), span)
            }
            ExprView::StrPredicate { receiver, predicate, needle, span } => {
                let receiver = self.expr(receiver.raw())?;
                let needle = self.expr(needle.raw())?;
                self.method(receiver, predicate_name(predicate), vec![needle], span)
            }
            ExprView::Call { function, args, span } | ExprView::DirectPureCall { function, args, span } => {
                let (key, kind) = function.identity(self.execution)?;
                let Some(callee) = self.execution.program().function_view(key, kind)? else {
                    return Ok(Expr::Refused(format!("a call to {}", key.display_name())));
                };
                self.calls.push(callee.index());
                Expr::Call { function: callee.index(), args: self.arguments(args)?, at: at(span) }
            }
            ExprView::SelfCall { args, span } => {
                let function = self.function;
                self.calls.push(function);
                Expr::Call { function, args: self.arguments(args)?, at: at(span) }
            }
            ExprView::ModuleCall { op, call_plan: None, args, span, .. } if let Some(kind) = sqlite_op(op) => {
                let mut read = Vec::new();
                for arg in args {
                    read.push(match arg? {
                        Some(value) => Some(self.expr(value.raw())?),
                        None => None,
                    });
                }
                Expr::SqliteCall { op: kind, args: read, at: at(span) }
            }
            ExprView::ModuleCall { op: RuntimeOp::SqliteOpen | RuntimeOp::SqliteMemory, call_plan: None, .. } => {
                Expr::Refused("a sqlite connection opened in compiled code".into())
            }
            ExprView::ModuleCall { op: RuntimeOp::SqliteCloseIfOpen, call_plan: None, .. } => {
                Expr::Refused("a sqlite with-cleanup release".into())
            }
            ExprView::Ok(value) => Expr::Ok(Box::new(self.expr(value.raw())?)),
            ExprView::Err { value, cause: None } => Expr::Err(Box::new(self.expr(value.raw())?)),
            ExprView::Try { value, span } => Expr::Try { value: Box::new(self.expr(value.raw())?), at: at(span) },
            ExprView::Fail { message, .. } => Expr::Err(Box::new(Expr::Failure(Box::new(self.expr(message.raw())?)))),
            ExprView::ModuleCall { op: RuntimeOp::ErrorFailure, args, .. } => {
                let args = args.collect::<Read<Vec<_>>>()?;
                match args[..] {
                    [Some(message)] => Expr::Failure(Box::new(self.expr(message.raw())?)),
                    _ => Expr::Refused("error.failure without a message".into()),
                }
            }
            ExprView::ModuleCall { op: RuntimeOp::JsonDecode, args, span, .. } => {
                let args = args.collect::<Read<Vec<_>>>()?;
                match args[..] {
                    [Some(text)] => Expr::Decode { text: Box::new(self.expr(text.raw())?), at: at(span) },
                    _ => Expr::Refused("json.decode with options".into()),
                }
            }
            ExprView::ModuleCall { op, args, span, .. } if matches!(op, RuntimeOp::BytesReadLe | RuntimeOp::BytesReadBe) => {
                let big = matches!(op, RuntimeOp::BytesReadBe);
                let args = args.collect::<Read<Vec<_>>>()?;
                let mut parts = args.into_iter();
                match (parts.next(), parts.next(), parts.next(), parts.next()) {
                    (Some(Some(data)), Some(Some(width)), offset, None) => Expr::ReadBytes {
                        data: Box::new(self.expr(data.raw())?),
                        width: Box::new(self.expr(width.raw())?),
                        offset: match offset {
                            Some(Some(offset)) => Some(Box::new(self.expr(offset.raw())?)),
                            None => None,
                            Some(None) => return Ok(Expr::Refused("bytes.read with a spliced offset".into())),
                        },
                        big,
                        at: at(span),
                    },
                    _ => Expr::Refused("bytes.read with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op, args, span, .. } if matches!(op, RuntimeOp::BytesPackLe | RuntimeOp::BytesPackBe | RuntimeOp::BytesPackSigned) => {
                let args = args.collect::<Read<Vec<_>>>()?;
                let mut parts = args.into_iter();
                match (parts.next(), parts.next(), parts.next(), parts.next()) {
                    (Some(Some(value)), Some(Some(width)), endian, None) => {
                        let endian = match (op, endian) {
                            (RuntimeOp::BytesPackSigned, Some(Some(endian))) => PackEndian::Signed(Box::new(self.expr(endian.raw())?)),
                            (RuntimeOp::BytesPackSigned, _) => return Ok(Expr::Refused("bytes.pack_signed without its endian text".into())),
                            (RuntimeOp::BytesPackBe, None) => PackEndian::Big,
                            (_, None) => PackEndian::Little,
                            _ => return Ok(Expr::Refused("bytes.pack with extra arguments".into())),
                        };
                        Expr::PackBytes {
                            value: Box::new(self.expr(value.raw())?),
                            width: Box::new(self.expr(width.raw())?),
                            endian,
                            at: at(span),
                        }
                    }
                    _ => Expr::Refused("bytes.pack with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op: RuntimeOp::BytesZero, args, span, .. } => {
                let mut parts = args.collect::<Read<Vec<_>>>()?.into_iter();
                match (parts.next(), parts.next()) {
                    (Some(Some(length)), None) => Expr::ZeroBytes { length: Box::new(self.expr(length.raw())?), at: at(span) },
                    _ => Expr::Refused("bytes.zero with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op: RuntimeOp::BytesFromInts, args, span, .. } => {
                let mut parts = args.collect::<Read<Vec<_>>>()?.into_iter();
                match (parts.next(), parts.next()) {
                    (Some(Some(values)), None) => Expr::BytesFromInts { values: Box::new(self.expr(values.raw())?), at: at(span) },
                    _ => Expr::Refused("bytes.from_ints with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op: RuntimeOp::BytesFromText, args, .. } => {
                let mut parts = args.collect::<Read<Vec<_>>>()?.into_iter();
                match (parts.next(), parts.next()) {
                    (Some(Some(text)), None) => Expr::BytesFromText { text: Box::new(self.expr(text.raw())?) },
                    _ => Expr::Refused("bytes.from_text with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op: RuntimeOp::BytesConcat, args, span, .. } => {
                let mut parts = args.collect::<Read<Vec<_>>>()?.into_iter();
                match (parts.next(), parts.next()) {
                    (Some(Some(chunks)), None) => Expr::BytesConcat { chunks: Box::new(self.expr(chunks.raw())?), at: at(span) },
                    _ => Expr::Refused("bytes.concat with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op: RuntimeOp::BytesWithBytes, args, span, .. } => {
                let mut parts = args.collect::<Read<Vec<_>>>()?.into_iter();
                match (parts.next(), parts.next(), parts.next(), parts.next()) {
                    (Some(Some(data)), Some(Some(offset)), Some(Some(patch)), None) => Expr::BytesWith {
                        data: Box::new(self.expr(data.raw())?),
                        offset: Box::new(self.expr(offset.raw())?),
                        patch: Box::new(self.expr(patch.raw())?),
                        at: at(span),
                    },
                    _ => Expr::Refused("bytes.with_bytes with a spliced argument".into()),
                }
            }
            ExprView::ModuleCall { op, call_plan, args, span } => {
                let label = module_call_label(op);
                if call_plan.is_some() {
                    return Ok(Expr::Refused(format!("ExprModuleCall[{label}]: a call plan")));
                }
                if !super::module_call_supported(op) {
                    return Ok(Expr::Refused(format!("ExprModuleCall[{label}]: no native evaluator route")));
                }
                let raw = args.collect::<Read<Vec<_>>>()?;
                let mut read = Vec::with_capacity(raw.len());
                for arg in raw {
                    read.push(match arg {
                        Some(arg) => Some(self.expr(arg.raw())?),
                        None => None,
                    });
                }
                let sigs = module_call_candidates(op);
                if sigs.is_empty() {
                    return Ok(Expr::Refused(format!("ExprModuleCall[{label}]: no native signature")));
                }
                if sigs.iter().all(|sig| sig.unsupported.is_some()) {
                    let reason = sigs[0].unsupported.clone().unwrap_or_default();
                    return Ok(Expr::Refused(format!("ExprModuleCall[{label}]: {reason}")));
                }
                Expr::ModuleCall { op, sigs, args: read, at: at(span) }
            }
            ExprView::Require { value, check, span, .. } => Expr::Require {
                value: Box::new(self.expr(value.raw())?),
                id: raw,
                ty: type_ref(check.ty)?,
                at: at(span),
            },
            ExprView::FmtString(parts) => {
                let mut read = Vec::new();
                for part in parts {
                    read.push(match part? {
                        FmtPartView::Text(text) => Part::Text(text.to_string()),
                        FmtPartView::Expr(value, span, None) => Part::Value(self.expr(value.raw())?, at(span)),
                        FmtPartView::Expr(..) => return Ok(Expr::Refused("a format specification".into())),
                    });
                }
                Expr::Format(read)
            }
            ExprView::PathFmtString { parts, span } => {
                let mut read = Vec::new();
                for part in parts {
                    read.push(match part? {
                        FmtPartView::Text(text) => Part::Text(text.to_string()),
                        FmtPartView::Expr(value, span, None) => Part::Value(self.expr(value.raw())?, at(span)),
                        FmtPartView::Expr(..) => return Ok(Expr::Refused("a format specification".into())),
                    });
                }
                Expr::PathFormat { parts: read, at: at(span) }
            }
            ExprView::ListComp { value, qualifiers, .. } => {
                let mut clauses = Vec::new();
                for qualifier in qualifiers {
                    clauses.push(match qualifier? {
                        CompQualifierView::For { target: CompTargetView::Slot(slot), iter, span } => {
                            Clause::For { slot, iter: self.expr(iter.raw())?, at: at(span) }
                        }
                        CompQualifierView::For { target: CompTargetView::Discard, iter, span } => {
                            Clause::ForDiscard { iter: self.expr(iter.raw())?, at: at(span) }
                        }
                        CompQualifierView::For { .. } => return Ok(Expr::Refused("a comprehension over a record pattern".into())),
                        CompQualifierView::If { condition, .. } => Clause::If(self.expr(condition.raw())?),
                    });
                }
                Expr::Comprehension { value: Box::new(self.expr(value.raw())?), clauses }
            }
            ExprView::MapComp { key, value, qualifiers, span } => {
                let mut clauses = Vec::new();
                for qualifier in qualifiers {
                    clauses.push(match qualifier? {
                        CompQualifierView::For { target, iter, span } => {
                            let iter = self.expr(iter.raw())?;
                            match target.materialize()? {
                                LoweredCompTarget::Slot(slot) => Clause::For { slot, iter, at: at(span) },
                                LoweredCompTarget::Discard => Clause::ForDiscard { iter, at: at(span) },
                                LoweredCompTarget::Record { fields } => {
                                    let (mut key_slot, mut value_slot) = (None, None);
                                    for (name, field, _) in fields.iter() {
                                        let slot = match field.as_ref() {
                                            LoweredCompTarget::Slot(slot) => Some(*slot),
                                            LoweredCompTarget::Discard => None,
                                            LoweredCompTarget::Record { .. } => return Ok(Expr::Refused("a nested record target in a comprehension".into())),
                                        };
                                        match name.as_str().as_str() {
                                            "key" => key_slot = slot,
                                            "value" => value_slot = slot,
                                            other => return Ok(Expr::Refused(format!("a comprehension field {other} outside key and value"))),
                                        }
                                    }
                                    Clause::ForMap { key: key_slot, value: value_slot, iter, at: at(span) }
                                }
                            }
                        }
                        CompQualifierView::If { condition, .. } => Clause::If(self.expr(condition.raw())?),
                    });
                }
                Expr::MapComprehension {
                    key: Box::new(self.expr(key.raw())?),
                    value: Box::new(self.expr(value.raw())?),
                    clauses,
                    at: at(span),
                }
            }
            ExprView::ListPipeline { input, stages, span } => {
                let mut views = Vec::new();
                for stage in stages {
                    views.push(stage?);
                }
                if matches!(&views[..], [StageView::Enumerate]) {
                    return Ok(Expr::Enumerate { input: Box::new(self.expr(input.raw())?) });
                }
                let mut read = Vec::new();
                for view in &views {
                    match view {
                        StageView::Where { slot, predicate } => read.push(Stage::Where {
                            slot: *slot,
                            predicate: self.expr(predicate.raw())?,
                        }),
                        StageView::SortBy { slot, key, descending } => {
                            let key = self.expr(key.raw())?;
                            let descending = descending.map(|descending| self.expr(descending.raw())).transpose()?;
                            read.push(Stage::SortBy { slot: *slot, key, descending });
                        }
                        StageView::Sort { descending } => {
                            let descending = descending.map(|descending| self.expr(descending.raw())).transpose()?;
                            read.push(Stage::Sort { descending });
                        }
                        other => return Ok(Expr::Refused(format!("a pipeline stage {:?}", other.tag()))),
                    }
                }
                Expr::Pipeline { input: Box::new(self.expr(input.raw())?), stages: read, at: at(span) }
            }
            ExprView::Error(ErrorExprView::Structured { family, family_identity, variant, fields, facets }) => {
                if facets.len() != 0 { return Ok(Expr::Refused("error facets".into())); }
                let fields = fields.map(|field| {
                    let (name, value) = field?;
                    Ok((name.to_string(), self.expr(value.raw())?))
                }).collect::<Read<_>>()?;
                Expr::Error { family: family.to_string(), identity: family_identity.to_string(), variant: variant.to_string(), fields }
            }
            ExprView::PatternIf { branches, else_value, .. } => {
                let mut read = Vec::new();
                for branch in branches {
                    let (condition, value, _) = branch?;
                    read.push((self.expr(condition.raw())?, self.expr(value.raw())?));
                }
                let otherwise = self.expr(else_value.raw())?;
                read.into_iter().rev().fold(otherwise, |otherwise, (condition, then)| match condition {
                    Expr::Match { value, arms } => {
                        if let Some(slot) = optional_binding(&arms) {
                            Expr::IfLet { slot, value, then: Box::new(then), otherwise: Box::new(otherwise) }
                        } else if let Some((ok, slot, unit_only)) = result_binding(&arms) {
                            Expr::IfLetResult { ok, slot, unit_only, value, then: Box::new(then), otherwise: Box::new(otherwise) }
                        } else if let Some(pattern) = pattern_binding(&arms) {
                            Expr::Match { value, arms: vec![(pattern.clone(), then), (Pattern::Any, otherwise)] }
                        } else {
                            Expr::Refused("a condition with a pattern".into())
                        }
                    }
                    condition => Expr::If { branches: vec![(condition, then)], otherwise: Box::new(otherwise) },
                })
            }
            ExprView::MatchExpr { value, arms, .. } => {
                let value = Box::new(self.expr(value.raw())?);
                let mut read = Vec::new();
                for arm in arms {
                    let (pattern, guard, result) = arm?;
                    if guard.is_some() { return Ok(Expr::Refused("match guard".into())); }
                    read.push((self.pattern(pattern.raw())?, self.expr(result.raw())?));
                }
                Expr::Match { value, arms: read }
            }
            ExprView::StrMatchExpr { value, arms, fallback, span } => {
                let mut read = Vec::new();
                for arm in arms {
                    let (key, result) = arm?;
                    read.push((key.to_string(), self.expr(result.raw())?));
                }
                read.sort_by(|left, right| left.0.cmp(&right.0));
                let fallback = fallback.map(|value| self.expr(value.raw())).transpose()?.map(Box::new);
                Expr::StrMatch { value: Box::new(self.expr(value.raw())?), arms: read, fallback, at: at(span) }
            }
            ExprView::CheckedValue { value, check: ValueCheckView::Ground(ground), span } => Expr::Checked {
                value: Box::new(self.expr(value.raw())?),
                check: check(ground)?,
                at: at(span),
            },
            ExprView::ValueBlock { body, .. } => Expr::Block(self.block(body)?),
            _ => Expr::Refused(name),
        })
    }

    /// A variant pattern with fields: its field patterns and the variant's declared field types.
    fn tag_fields(&self, type_name: &str, variant: &str, fields: Vec<Pattern>) -> Read<Pattern> {
        if fields.is_empty() { return Ok(Pattern::Tag(variant.to_string())); }
        let types = match self.execution.pattern_variant_types(type_name, variant) {
            Some(types) => types.iter().map(|field| Some(ty(field))).collect(),
            None => Vec::new(),
        };
        Ok(Pattern::TagFields { variant: variant.to_string(), fields, types })
    }

    fn pattern(&mut self, raw: u32) -> Read<Pattern> {
        let (tag, payload) = self.execution.pattern(raw)?;
        Ok(match PatternView::decode(self.execution, tag, payload)? {
            PatternView::Wildcard => Pattern::Any,
            PatternView::Bind { slot } => Pattern::Bind(slot),
            PatternView::Literal(value) => Pattern::Is(constant(&value.materialize()?)),
            PatternView::Tag { type_name, name, slots } => {
                let mut fields = Vec::new();
                for slot in slots {
                    fields.push(match slot? { Some(slot) => Pattern::Bind(slot), None => Pattern::Any });
                }
                self.tag_fields(type_name.as_str().as_str(), name.as_str().as_str(), fields)?
            }
            PatternView::TagTest { type_name, name, fields } => {
                let mut read = Vec::new();
                for field in fields {
                    read.push(self.pattern(field?.raw())?);
                }
                self.tag_fields(type_name.as_str().as_str(), name.as_str().as_str(), read)?
            }
            PatternView::ErrorTest { family, variant, fields } => {
                let declared = self.execution.error_pattern_field_types(family.as_str().as_str(), variant.as_str().as_str());
                let mut read = Vec::new();
                for field in fields {
                    let (name, pattern) = field?;
                    let name = name.to_string();
                    let pattern = self.pattern(pattern.raw())?;
                    let field_ty = declared.as_ref().and_then(|types| types.iter().find(|(field, _)| *field == name).map(|(_, declared_ty)| ty(declared_ty)));
                    read.push((name, pattern, field_ty));
                }
                Pattern::ErrorTest { family: family.to_string(), variant: variant.to_string(), fields: read }
            }
            PatternView::ResultTest { ok, inner } => {
                Pattern::ResultTest { ok, inner: Box::new(self.pattern(inner.raw())?) }
            }
            PatternView::ResultOk { slot, unit_only } => Pattern::ResultOk(slot, unit_only),
            PatternView::ResultErr { slot, unit_only } => Pattern::ResultErr(slot, unit_only),
            PatternView::List { elements, rest } => {
                if rest.is_some() { return Ok(Pattern::Refused("a list pattern with a rest".into())); }
                let mut items = Vec::new();
                for element in elements { items.push(self.pattern(element?.raw())?); }
                Pattern::List { items }
            }
            PatternView::Alternation { patterns } => {
                let mut items = Vec::new();
                for pattern in patterns { items.push(self.pattern(pattern?.raw())?); }
                Pattern::Alternation(items)
            }
            _ => Pattern::Refused(format!("pattern {tag:?}")),
        })
    }

    fn int(&mut self, view: IntView<'_>, name: &str) -> Read<Expr> {
        Ok(match view {
            IntView::Int(value) => Expr::Int(value),
            IntView::Slot(slot) => Expr::Slot(slot),
            IntView::Binary { op, left, right, span } => self.binary(op, left.raw(), right.raw(), at(span))?,
            IntView::StrByteLenSlot { slot, span } => self.method(Expr::Slot(slot), "byte_len", Vec::new(), span),
            IntView::StrByteAtSlot { slot, index, default, span } => {
                let index = self.expr(index.raw())?;
                Expr::Fallback {
                    left: Box::new(self.method(Expr::Slot(slot), "byte_at", vec![index], span)),
                    right: Box::new(default.map_or(Ok(Expr::Int(-1)), |default| self.expr(default.raw()))?),
                }
            }
            IntView::FieldSlot { slot, field, span } => {
                Expr::Field { base: Box::new(Expr::Slot(slot)), name: field.to_string(), at: at(span), error_ty: None }
            }
            IntView::ListIndexSlot { slot, index, span } => Expr::Index {
                base: Box::new(Expr::Slot(slot)),
                index: Box::new(self.expr(index.raw())?),
                at: at(span),
            },
            _ => Expr::Refused(name.into()),
        })
    }

    fn bool(&mut self, view: BoolView<'_>, name: &str) -> Read<Expr> {
        Ok(match view {
            BoolView::Bool(value) => Expr::Bool(value),
            BoolView::Slot(slot) => Expr::Slot(slot),
            BoolView::And(left, right) => self.binary(BinaryOp::And, left.raw(), right.raw(), NOWHERE)?,
            BoolView::Or(left, right) => self.binary(BinaryOp::Or, left.raw(), right.raw(), NOWHERE)?,
            BoolView::IntCompare { op, left, right } => self.binary(op, left.raw(), right.raw(), NOWHERE)?,
            BoolView::LiteralCompareSlot { op, slot, value } => Expr::Binary {
                op,
                left: Box::new(Expr::Slot(slot)),
                right: Box::new(constant(&value.materialize()?)),
                at: NOWHERE,
            },
            BoolView::StrPredicateSlot { slot, predicate, needle, span } => match std::str::from_utf8(needle) {
                Ok(needle) => self.method(Expr::Slot(slot), predicate_name(predicate), vec![Expr::Str(needle.into())], span),
                Err(_) => self.method(Expr::Slot(slot), predicate_name(predicate), vec![Expr::Bytes(needle.to_vec())], span),
            },
            BoolView::StrContainsSlot { slot, needle, span } => Expr::Binary {
                op: BinaryOp::In,
                left: Box::new(Expr::Str(needle.to_string())),
                right: Box::new(Expr::Slot(slot)),
                at: at(span),
            },
            _ => Expr::Refused(name.into()),
        })
    }

    fn block<'a>(&mut self, body: impl Iterator<Item = Read<super::super::indexed::full::decode::StmtInstructionId<'a>>>) -> Read<Vec<Stmt>> {
        body.map(|statement| self.stmt(statement?.raw())).collect()
    }

    fn stmt(&mut self, raw: u32) -> Read<Stmt> {
        let (tag, payload) = self.execution.instruction_id(raw)?;
        let here = self.execution.statement_span(raw).map_or(NOWHERE, at);
        Ok(match StmtView::decode(self.execution, tag, payload)? {
            StmtView::Let { slot, value, annotation } => Stmt::Let {
                slot,
                value: self.expr(value.raw())?,
                ty: annotation.map(type_ref).transpose()?.unwrap_or(Ty::Unknown),
            },
            StmtView::LetInt { slot, value } => Stmt::Let { slot, value: self.expr(value.raw())?, ty: Ty::Int },
            StmtView::LetBool { slot, value } => Stmt::Let { slot, value: self.expr(value.raw())?, ty: Ty::Bool },
            StmtView::Guard { target: CompTargetView::Slot(slot), value, else_param_slot: None, else_body, .. } => {
                Stmt::Guard { slot, value: self.expr(value.raw())?, otherwise: self.block(else_body)? }
            }
            StmtView::Assign { slot, op, value, check: constraint, span } => Stmt::Assign {
                slot,
                op,
                value: self.expr(value.raw())?,
                check: constraint.map(check).transpose()?,
                at: at(span),
            },
            StmtView::AssignInt { slot, op, value, span } => {
                Stmt::Assign { slot, op, value: self.expr(value.raw())?, check: None, at: at(span) }
            }
            StmtView::AssignBool { slot, value } => {
                Stmt::Assign { slot, op: AssignOp::Set, value: self.expr(value.raw())?, check: None, at: here }
            }
            StmtView::AssignField { slot, field, op, value, span } => Stmt::Store {
                slot, path: vec![Step::Field(field.to_string())], op, value: self.expr(value.raw())?, check: None, at: at(span),
            },
            StmtView::AssignFieldInt { slot, field, op, value, span } => Stmt::Store {
                slot, path: vec![Step::Field(field.to_string())], op, value: self.expr(value.raw())?, check: None, at: at(span),
            },
            StmtView::DefaultParameter { slot, value, .. } => Stmt::Default { slot, value: self.expr(value.raw())? },
            StmtView::PatternIf { branches, else_body, .. } => {
                let mut read = Vec::new();
                for branch in branches {
                    let (condition, body, _) = branch?;
                    read.push((self.expr(condition.raw())?, self.block(body)?));
                }
                let otherwise = else_body.map_or(Ok(Vec::new()), |body| self.block(body))?;
                let mut chain = read.into_iter().rev().fold(otherwise, |otherwise, (condition, body)| vec![match condition {
                    Expr::Match { value, arms } => {
                        if let Some(slot) = optional_binding(&arms) {
                            Stmt::IfLet { slot, value: *value, body, otherwise }
                        } else if let Some((ok, slot, unit_only)) = result_binding(&arms) {
                            Stmt::IfLetResult { ok, slot, unit_only, value: *value, body, otherwise }
                        } else if let Some(pattern) = pattern_binding(&arms) {
                            Stmt::Match { value: *value, arms: vec![(pattern.clone(), body), (Pattern::Any, otherwise)], at: here }
                        } else {
                            Stmt::Refused("a condition with a pattern".into())
                        }
                    }
                    condition => Stmt::If { branches: vec![(condition, body)], otherwise },
                }]);
                chain.pop().unwrap_or(Stmt::Refused("an if without a branch".into()))
            }
            StmtView::AssignPath { slot, path, op, value, check: constraint, span } => {
                let mut steps = Vec::new();
                for step in path {
                    match step? {
                        AssignStepView::Field(name) => steps.push(Step::Field(name.to_string())),
                        AssignStepView::Index(index) | AssignStepView::IndexStore(index, _) => {
                            steps.push(Step::Index(self.expr(index.raw())?));
                        }
                        AssignStepView::CompoundOperation(_) | AssignStepView::StoreValue(_) => {}
                    }
                }
                Stmt::Store {
                    slot,
                    path: steps,
                    op,
                    value: self.expr(value.raw())?,
                    check: constraint.map(check).transpose()?,
                    at: at(span),
                }
            }
            StmtView::LetRecord { source, target, .. } => {
                let source = self.expr(source.raw())?;
                let target = target.materialize()?;
                let mut path = Vec::new();
                let mut bindings = Vec::new();
                if !record_bindings(&target, &mut path, &mut bindings) {
                    return Ok(Stmt::Refused("a record target in a let".into()));
                }
                if bindings.is_empty() {
                    Stmt::Discard { value: source }
                } else {
                    Stmt::LetRecord { source, bindings, at: here }
                }
            }
            StmtView::Value { value } => Stmt::Value(self.expr(value.raw())?),
            StmtView::Expr { value, span } => Stmt::Expr { value: self.expr(value.raw())?, at: at(span) },
            StmtView::If { branches, else_body } => {
                let branches = branches.map(|branch| {
                    let (condition, body) = branch?;
                    Ok((self.expr(condition.raw())?, self.block(body)?))
                }).collect::<Read<_>>()?;
                Stmt::If { branches, otherwise: else_body.map_or(Ok(Vec::new()), |body| self.block(body))? }
            }
            StmtView::IfBool { branches, else_body } => {
                let branches = branches.map(|branch| {
                    let (condition, body) = branch?;
                    Ok((self.expr(condition.raw())?, self.block(body)?))
                }).collect::<Read<_>>()?;
                Stmt::If { branches, otherwise: else_body.map_or(Ok(Vec::new()), |body| self.block(body))? }
            }
            StmtView::While { condition, body } => {
                Stmt::While { condition: self.expr(condition.raw())?, body: self.block(body)?, at: here }
            }
            StmtView::Loop { body } => Stmt::Loop { body: self.block(body)?, at: here },
            StmtView::WhileBool { condition, body } => {
                Stmt::While { condition: self.expr(condition.raw())?, body: self.block(body)?, at: here }
            }
            StmtView::For { slot, iter, body, span } => {
                Stmt::For { slot, iter: self.expr(iter.raw())?, body: self.block(body)?, at: at(span) }
            }
            StmtView::ForRecord { target, iter, body, span } => {
                let iter = self.expr(iter.raw())?;
                let target = target.materialize()?;
                let LoweredCompTarget::Record { fields } = target else { return Ok(Stmt::Refused("a for record target that is not a record".into())) };
                if let Expr::Enumerate { input } = iter {
                    let (mut index, mut value) = (None, None);
                    let mut names = 0;
                    for (name, target, _) in fields.iter() {
                        names += 1;
                        let slot = match target.as_ref() {
                            LoweredCompTarget::Slot(slot) => Some(*slot),
                            LoweredCompTarget::Discard => None,
                            LoweredCompTarget::Record { .. } => return Ok(Stmt::Refused("a nested record target in a for loop".into())),
                        };
                        match name.as_str().as_str() {
                            "index" => index = Some(slot),
                            "value" => value = Some(slot),
                            other => return Ok(Stmt::Refused(format!("a for loop field {other} outside index and value"))),
                        }
                    }
                    if names == 0 {
                        return Ok(Stmt::Refused("a record target in a for loop that is not index and value".into()));
                    }
                    return Ok(Stmt::ForEnumerate {
                        index: index.flatten(),
                        value: value.flatten(),
                        iter: *input,
                        body: self.block(body)?,
                        at: at(span),
                    });
                }
                let (mut key, mut value) = (None, None);
                let mut names = 0;
                for (name, target, _) in fields.iter() {
                    names += 1;
                    let slot = match target.as_ref() {
                        LoweredCompTarget::Slot(slot) => Some(*slot),
                        LoweredCompTarget::Discard => None,
                        LoweredCompTarget::Record { .. } => return Ok(Stmt::Refused("a nested record target in a for loop".into())),
                    };
                    match name.as_str().as_str() {
                        "key" => key = Some(slot),
                        "value" => value = Some(slot),
                        other => return Ok(Stmt::Refused(format!("a for loop field {other} outside key and value"))),
                    }
                }
                if names == 0 {
                    return Ok(Stmt::Refused("a record target in a for loop that is not key and value".into()));
                }
                Stmt::ForMap { key: key.flatten(), value: value.flatten(), iter, body: self.block(body)?, at: at(span) }
            }
            StmtView::StrMatch { value, arms, fallback, span } => {
                let mut read = Vec::new();
                for arm in arms {
                    let (key, body) = arm?;
                    read.push((key.to_string(), self.block(body)?));
                }
                read.sort_by(|left, right| left.0.cmp(&right.0));
                let fallback = fallback.map(|body| self.block(body)).transpose()?;
                Stmt::StrMatch { value: self.expr(value.raw())?, arms: read, fallback, at: at(span) }
            }
            StmtView::Match { value, arms, span } => {
                let value = self.expr(value.raw())?;
                let mut read = Vec::new();
                for arm in arms {
                    let (pattern, guard, body) = arm?;
                    if guard.is_some() { return Ok(Stmt::Refused("match guard".into())); }
                    read.push((self.pattern(pattern.raw())?, self.block(body)?));
                }
                Stmt::Match { value, arms: read, at: at(span) }
            }
            StmtView::Return { value } => Stmt::Return(self.expr(value.raw())?),
            StmtView::Break => Stmt::Break,
            StmtView::Continue => Stmt::Continue,
            StmtView::Print { args, stderr, flush, propagate_result, span } => {
                let args = args.map(|arg| self.expr(arg?.raw())).collect::<Read<Vec<_>>>()?;
                Stmt::Print { args, stderr, flush, propagate_result, at: at(span) }
            }
            StmtView::Defer { value, kind } => {
                use crate::runtime::eval::DeferKind as Ir;
                let kind = match kind {
                    Ir::Always => DeferKind::Always,
                    Ir::OnError => DeferKind::OnError,
                    Ir::ManagedRelease => DeferKind::ManagedRelease,
                };
                Stmt::Defer { value: self.expr(value.raw())?, kind, at: here }
            }
            _ => Stmt::Refused(format!("{tag:?}")),
        })
    }
}

fn predicate_name(predicate: LoweredStrPredicate) -> &'static str {
    match predicate {
        LoweredStrPredicate::StartsWith => "starts_with",
        LoweredStrPredicate::EndsWith => "ends_with",
    }
}

/// The traceback frame of a call to the function at `index`.
pub(super) fn frame(program: &FullProgram, index: usize, call: Span) -> TracebackFrame {
    let view = program.function_view_at(index).expect("a translated function belongs to its program");
    let (_, kind) = program.function_identity(index).expect("a verified function has a declaration");
    TracebackFrame {
        kind: if kind == CallableKind::Proc { TracebackFrameKind::Proc } else { TracebackFrameKind::Pure },
        name: view.traceback_name().expect("a verified function has a name"),
        definition_span: Some(view.definition_span().expect("a verified function has a definition")),
        call_span: Some(call),
    }
}

/// The constant that instruction `id` of the function at `index` holds.
pub(super) fn prepared(program: &FullProgram, index: usize, id: u32) -> Result<LoweredValue, String> {
    let read = || {
        let Some(view) = program.function_view_at(index) else { return Ok(None) };
        let execution = view.execution()?;
        let (tag, payload) = execution.instruction_id(id)?;
        Ok(match ExprView::decode(&execution, tag, payload)? {
            ExprView::PreparedConstant(value) => Some(value.0.clone()),
            ExprView::PreparedRegex(value) => Some(LoweredValue::Regex(Box::new(value.clone()))),
            ExprView::Tag { type_name, name, wire, fields } if fields.len() == 0 => Some(super::super::unit_tag_value(type_name, wire, name)),
            _ => None,
        })
    };
    read().map_err(|error: IrVerifyError| error.message.to_string())?.ok_or_else(|| format!("function {index} has no constant {id}"))
}

/// The check of the `require` that is instruction `id` of the function at `index`.
pub(super) fn requirement(program: &FullProgram, index: usize, id: u32) -> Result<LoweredTypeCheck, String> {
    let read = || {
        let Some(view) = program.function_view_at(index) else { return Ok(None) };
        let execution = view.execution()?;
        let (tag, payload) = execution.instruction_id(id)?;
        let ExprView::Require { check, .. } = ExprView::decode(&execution, tag, payload)? else { return Ok(None) };
        Ok(Some(LoweredTypeCheck { ty: check.ty.materialize()?.into(), name: check.name.into(), schema: check.schema.cloned() }))
    };
    read().map_err(|error: IrVerifyError| error.message.to_string())?.ok_or_else(|| format!("function {index} has no requirement {id}"))
}

fn capture_ty(checked: Option<&Type>, kind: LoweredType, name: &str) -> Result<Ty, String> {
    match kind {
        LoweredType::Module => return Err(format!("the captured module {name}")),
        LoweredType::Function(_) | LoweredType::SchemeCallable => return Err(format!("the captured callable {name}")),
        LoweredType::Stream => return Err(format!("the captured stream {name}")),
        LoweredType::Unit => return Err(format!("the captured variable {name} of Unit")),
        _ => {}
    }
    if let Some(checked) = checked { return Ok(ty(checked)); }
    Ok(match kind {
        LoweredType::Int => Ty::Int,
        LoweredType::Bool => Ty::Bool,
        LoweredType::Str => Ty::Str,
        LoweredType::Bytes => Ty::Bytes,
        LoweredType::Path => Ty::Other("Path".into()),
        LoweredType::Any => Ty::Any,
        LoweredType::List => Ty::List(Box::new(Ty::Any)),
        LoweredType::Map => Ty::Map(Box::new(Ty::Any), Box::new(Ty::Any)),
        LoweredType::Set => Ty::Set(Box::new(Ty::Unknown)),
        LoweredType::Result => Ty::Result(Box::new(Ty::Any)),
        other => return Err(format!("the captured variable {name} of unsupported runtime type {other:?}")),
    })
}

fn function(program: &FullProgram, index: usize) -> Read<Function> {
    let (key, kind) = program.function_identity(index)?;
    let view = program.function_view_at(index).expect("the program has a function at each index");
    let header = view.header()?;
    let definition = view.definition_span().ok().map(|span| {
        let file = program.shared_sources().get(span.source_id).map(|source| source.name().to_string()).unwrap_or_default();
        (file, span.start(), span.end())
    });
    let checked_types = view.capture_checked_types();
    let captured = header.captures.iter().enumerate().map(|(at, capture)| {
        let name = capture.name.to_string();
        let checked = checked_types.get(at).and_then(|ty| ty.as_deref());
        let (ty, refused) = match capture_ty(checked, capture.kind, &name) {
            Ok(ty) => (ty, None),
            Err(reason) => (Ty::Unknown, Some(reason)),
        };
        let refused = refused.or_else(|| capture.runtime_identity.is_none()
            .then(|| format!("the captured variable {name} has no lexical binding identity")));
        let refused = refused.or_else(|| (ty == Ty::Unknown)
            .then(|| format!("the captured variable {name} of unknown type")));
        Capture { slot: capture.slot, name, ty, mutable: capture.mutable, refused }
    }).collect();
    let mut read = Function {
        index,
        name: key.display_name(),
        definition,
        calls: Vec::new(),
        captured,
        params: Vec::new(),
        defaults: header.param_defaults.iter().enumerate().map(|(slot, default)| {
            default.as_ref().map(|value| match (constant(value), constant_ty(value)) {
                (written, _) if !refused(&written) => written,
                (_, Some(ty)) if !matches!(value, LoweredValue::OmittedArgument) => {
                    Expr::PreparedDefault { ty, function: index, slot }
                }
                (written, _) => written,
            })
        }).collect(),
        returns: Returns::Other("a stream".into()),
        rest: None,
        effects: None,
        slots: header.slot_count,
        body: Vec::new(),
    };
    let signature = match program.verified_callable_type(key, kind) {
        Some(signature) if kind != CallableKind::Stream => signature,
        _ => {
            read.body.push(Stmt::Refused(if kind == CallableKind::Stream { "a stream" } else { "a generic function" }.into()));
            return Ok(read);
        }
    };
    let execution = view.execution()?;
    let mut reader = Reader { function: index, execution: &execution, calls: Vec::new() };
    let (block, _) = view.body(&execution)?;
    read.body = reader.block(execution.statement_block_view_id(block)?)?;
    for statement in &read.body {
        if let Stmt::Default { slot, value } = statement { read.defaults[*slot] = Some(value.clone()); }
    }
    read.calls = reader.calls;
    read.rest = signature.params.iter().position(|param| param.rest);
    read.params = signature.params.iter().map(|param| match param.rest {
        true => Ty::Other("rest parameter".into()),
        false => ty(&param.ty),
    }).collect();
    read.effects = signature.effects.concrete().ok().flatten();
    read.returns = match (header.return_kind, ty(&signature.return_ty)) {
        (LoweredReturnKind::Plain(_), returned) => Returns::Plain(returned),
        (LoweredReturnKind::Result(_), Ty::Result(returned)) => Returns::Result(*returned),
        (kind, _) => Returns::Other(format!("{kind:?}")),
    };
    Ok(read)
}

/// Reads every function of a program, each at its own index.
pub(super) fn functions(program: &FullProgram) -> Result<Vec<Function>, String> {
    let _symbols = program.symbol_owner().enter();
    let count = program.function_identities().map_err(|error| error.message.to_string())?.len();
    (0..count).map(|index| function(program, index).map_err(|error| format!("function {index}: {}", error.message))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADOPTED_HANDLES: [&str; 6] = ["FsRoot", "SqliteDb", "TcpListener", "TcpConnection", "UdpSocket", "Tensor"];
    const REFUSED_HANDLES: [&str; 8] = [
        "FsFile", "FsLock", "SharedMap", "SshSession", "ProcessHandle", "NetJob", "HttpStream", "Http2Connection",
    ];

    #[test]
    fn adopted_handles_cross_compiled_boundaries() {
        for name in ADOPTED_HANDLES {
            let ty = Ty::Other(name.into());
            assert!(ty.value_abi(), "{name} has no value ABI");
            assert_eq!(ty.missing_handle_abi(), None, "{name} is reported as a refused handle");
        }
    }

    #[test]
    fn other_handles_stay_refused() {
        for name in REFUSED_HANDLES {
            let ty = Ty::Other(name.into());
            assert!(!ty.value_abi(), "{name} was admitted");
            assert_eq!(ty.missing_handle_abi(), Some(name));
        }
    }
}
