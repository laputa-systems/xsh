use crate::diagnostic::{DiagnosticCode, DiagnosticFamily, Severity};
use crate::map_key::MapKey;

use crate::diagnostic::Diagnostic;
use crate::modules::bytes::SharedBytes;
use crate::modules::RuntimeOp;
use crate::modules::api_spec;
use crate::modules::net::{NetAgent, NetAgentKey, NetPoolOptions, NetRuntimeOwner};
use crate::runtime::process::{
    CancellationDecision, CancellationPolicy, ManagedChild, ProcessGroup, ProcessSegmentStatus,
    ProcessSegmentStatusKind, ProcessStatus, ProcessStatusKind, SignalHandlerGuard, SignalSnapshot,
    TimedChildIdentity, cancel_managed, install_hook_signal_handler, path_bytes, release_to_reaper,
    signal_snapshot,
};
use crate::runtime::signal::{
    HookSignal, hook_signal_from_number, normalize_hook_signal, signal_rejection_message,
};
use xsh_registry::managed_resource::ResourceKind;
use crate::runtime::value::{
    AbortSignal, CommandPlan, DigestValue, DurationValue, ErrorContext, FloatValue, FsFileValue, SharedMapValue, FsLockValue, FsRootValue, SshSessionValue, SqliteDbValue, NetSocketValue,
    CallableValue, EnvPathListSnapshot, FunctionName, NetJobValue, PathValue, ProcessHandleValue, RecordMap, RegexValue, ResultValue,
    RuntimeError, StreamOwner, StreamSource, StreamValue, Value,
};
use crate::sema::check::{BindingId, CheckBundleView, CheckOutput, Checker, CompactDeclOutput};
use crate::sema::schemes::{CallInstantiation, SchemeBodyFacts, SchemeType, TypeScheme};
use crate::sema::types::{CallableType, Type};
use crate::source::{SourceId, SourceMap, Span};
use crate::symbol::{Name, QualifiedName};
use crate::syntax::arena::{
    ArenaCallArg, ArenaCallArgKind, ArenaExprKind, ArenaProgram, ArenaStmtKind, ExprId, StmtId,
};
use crate::syntax::node::{AssignOp, BinaryOp, FormatSpec, RedirectionKind, RunKind};
use crate::trace::{
    TraceArg, TraceEnv, TraceError, TraceEvent, TraceKind, TracePayload, TraceStatus,
    TraceStatusKind, TraceTiming, Traceback, TracebackFrame,
};
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::ops::ControlFlow;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use xsh_root::Root;

#[path = "profile.rs"]
pub mod profile;
use profile::{ProfileState, SiteKey, SiteKind};
#[cfg(feature = "native-lex")]
#[path = "native_profile.rs"]
pub(crate) mod native_profile;

mod body_contract;
pub use body_contract::{CheckedBodyContract, CheckedBodyContractError, checked_body_contracts};
mod call_plan;
use call_plan::ModuleCallPlan;
#[cfg(test)]
mod declaration_trace;
#[cfg(test)]
mod statement_cases_tests;
#[cfg(test)]
mod result_diagnostics_tests;
#[cfg(test)]
mod guarded_postfix_tests;
mod indexed;

pub(crate) fn full_instruction_tag_names() -> &'static [&'static str] {
    indexed::full::schema::INSTRUCTION_TAG_NAMES
}

mod lower;
use indexed::full::{
    BuildBoolRow, BuildExprRow, BuildIntRow, BuildPatternRow, BuildStmtRow, FullBuilder,
    FullProgram, LoweredPipelineStage, PreparedInvocationBindings,
};
mod lowered_ops;
use lowered_ops::{lowered_binding_for_kind, lowered_value_from_runtime_any, stored_binding_value};
pub(crate) use lowered_ops::registered_method_receiver_executes;
mod lowered_run;
#[cfg(feature = "net")]
pub(crate) use lowered_run::Http2Socket;
pub use lowered_run::SharedUnits;
mod module_contract;
mod prepared_image;
pub(crate) use prepared_image::{
    ImageProof, PreparedCliIndex, PreparedImage, PreparedImageBytes, PreparedImageSelection, ProofPolicy, SourceDigests, source_digests,
};
mod modules;
mod require;
mod set;
mod validated;
mod type_view;
pub(crate) mod route_witness;
mod json;
#[cfg(feature = "native-lex")]
#[path = "../../experiments/native-lex/runtime.rs"]
pub mod native_lex;
use type_view::{ValueView, value_matches_static_type};

pub(crate) fn borrowed_codec_value<'a>(
    format: crate::modules::codec::Format,
    value: &'a Value,
) -> impl deser::Serialize + 'a {
    json::borrowed_runtime(format, value)
}

pub(crate) fn encode_runtime_json(
    value: &Value,
    pretty: bool,
    span: Span,
) -> Result<String, RuntimeError> {
    json::encode_runtime(value, pretty, span)
}

pub(crate) fn runtime_value_type_name(value: &Value) -> &'static str {
    ValueView::Runtime(value).type_name()
}

#[cfg(feature = "native-tests")]
pub use modules::{LinuxFake, UnixFake};
mod net_job;
mod process_handle;
mod stream;

#[derive(Clone, Debug, Default)]
pub struct EvalOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub trace_events: Vec<TraceEvent>,
    pub trace_dropped_events: u64,
    pub profile: Option<ProfileState>,
    pub diagnostics: Vec<Diagnostic>,
    pub traceback: Option<Traceback>,
    pub sources: Arc<SourceMap>,
    pub status: u8,
    pub cwd: PathBuf,
    pub env: BTreeMap<Vec<u8>, Vec<u8>>,
    pub last_status: Option<ProcessStatus>,
}

/// A checked, reusable, declaration-only script used by shipped tooling.
#[cfg(feature = "tools")]
pub struct PreparedPureToolPolicy {
    sources: Arc<SourceMap>,
    program: Arc<FullProgram>,
    functions: BTreeMap<&'static str, LoweredFunctionKey>,
    span: Span,
}

#[cfg(feature = "tools")]
impl PreparedPureToolPolicy {
    pub fn prepare(label: &str, source: &str, exports: &[&'static str]) -> Result<Self, String> {
        let mut sources = SourceMap::new();
        let id = sources.add_file(label, source);
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(id, source);
        if let Some(diagnostic) = parsed.diagnostics.first() {
            return Err(diagnostic.message.clone());
        }
        let program = &parsed.arena;
        if program.statement_ids().any(|statement| {
            use crate::syntax::arena::ArenaStmtKind;
            let kind = match program.arena.stmt_kind(statement) {
                ArenaStmtKind::Export(inner) => program.arena.stmt_kind(inner),
                kind => kind,
            };
            !matches!(kind, ArenaStmtKind::PureDef(_) | ArenaStmtKind::TypeDef(_))
        }) {
            return Err("tool policy must contain only pure and type declarations".into());
        }
        program.symbol_owner().with_current(|| {
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
            let plan = evaluator.prepare_compact_indexed_only_or_diagnostic(program, id, false)
                .map_err(|diagnostic| diagnostic.message)?;
            let compiled = evaluator.indexed_program.take().ok_or_else(|| "tool policy did not install a checked program".to_string())?;
            let mut functions = BTreeMap::new();
            for &export in exports {
                let function = LoweredFunctionKey::Name(Name::intern(export));
                if compiled.function_view(function, CallableKind::Pure).ok().flatten().is_none() {
                    return Err(format!("tool policy does not declare pure function {export}"));
                }
                functions.insert(export, function);
            }
            Ok(Self { sources: Arc::clone(&evaluator.sources), program: compiled, functions, span: plan.script_span })
        })
    }

    pub fn evaluate(&self, export: &str, args: &[Value]) -> Result<Value, String> {
        let function = *self.functions.get(export).ok_or_else(|| format!("undeclared tool policy function {export}"))?;
        let mut evaluator = Evaluator::new_with_shared_sources(Vec::new(), Arc::clone(&self.sources));
        evaluator.indexed_program = Some(Arc::clone(&self.program));
        evaluator.call_indexed_direct(function, CallableKind::Pure, args, self.span)
            .ok_or_else(|| "checked tool policy function was not found".to_string())?
            .map_err(|error| error.message.clone())
    }
}

#[cfg(feature = "native-tests")]
#[derive(Clone, Debug, Default)]
pub struct TestEvalOutput {
    pub output: EvalOutput,
    pub result: Option<Value>,
}

/// Shared between the test harness and one test's evaluator: the harness
/// cancels a test that overran its time limit, and `test.timeout` replaces that
/// limit from inside the test.
#[cfg(feature = "native-tests")]
#[derive(Clone, Debug, Default)]
pub struct TestCancellation(Arc<TestCancellationState>);

#[cfg(feature = "native-tests")]
#[derive(Debug, Default)]
struct TestCancellationState {
    /// 0 running, 1 canceled, 2 forced.
    level: std::sync::atomic::AtomicU8,
    /// Requested limit in milliseconds plus one; zero means no request.
    timeout_millis: std::sync::atomic::AtomicU64,
}

#[cfg(feature = "native-tests")]
impl TestCancellation {
    /// Asks the test to stop: its evaluator raises a `canceled` error at the
    /// next checkpoint and asks its child processes to stop, and cleanup runs.
    pub fn cancel(&self) {
        self.0
            .level
            .fetch_max(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// Aborts the test without further cleanup and kills its child processes.
    pub fn force(&self) {
        self.0
            .level
            .fetch_max(2, std::sync::atomic::Ordering::SeqCst);
    }

    fn level(&self) -> u8 {
        self.0.level.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn request_timeout(&self, limit: Duration) {
        let millis = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX - 1);
        self.0.timeout_millis.store(
            millis.saturating_add(1),
            std::sync::atomic::Ordering::SeqCst,
        );
    }

    /// The limit the test requested through `test.timeout`, if any.
    pub fn requested_timeout(&self) -> Option<Duration> {
        match self
            .0
            .timeout_millis
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            0 => None,
            millis => Some(Duration::from_millis(millis - 1)),
        }
    }

    /// Identifies this test for resources the harness tracks on its behalf.
    pub fn id(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

#[cfg(feature = "native-tests")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeTestRunKind {
    Xsh,
    XshtTrace,
}

#[cfg(feature = "native-tests")]
#[derive(Clone, Debug)]
pub struct NativeTestRunRequest {
    pub kind: NativeTestRunKind,
    pub script_path: PathValue,
    pub source: String,
    pub tool_args: Vec<String>,
    /// The script's argv words as the bytes it receives: text as UTF-8 and
    /// a Path as its native bytes.
    pub script_args: Vec<std::ffi::OsString>,
    /// Overrides by name; a value is the bytes the script receives.
    pub env: BTreeMap<String, Vec<u8>>,
    /// Keeps test-spawned script processes on the explicit frame scheduler.
    pub force_frames: bool,
    pub stdin: Vec<u8>,
    /// The fakes the requesting test installed; the host runs the script
    /// under the same fakes.
    pub linux_fake: Option<LinuxFake>,
    pub unix_fake: Option<UnixFake>,
    /// The requesting test's cancellation, so the host can stop the child
    /// when that test times out.
    pub cancellation: Option<TestCancellation>,
    pub span: Span,
}

#[cfg(feature = "native-tests")]
impl NativeTestRunRequest {
    /// Attaches the one-use route context to the direct child command.
    #[doc(hidden)]
    pub fn attach_route_witness_transport(
        &self,
        command: &mut std::process::Command,
    ) -> std::io::Result<bool> {
        route_witness::attach_active_transport(command)
    }
}

const FORCE_FRAMES_ENV: &str = "XSH_INTERNAL_TEST_FORCE_FRAMES";

#[cfg(feature = "native-tests")]
pub const NATIVE_TEST_FORCE_FRAMES_ENV: &str = FORCE_FRAMES_ENV;

fn force_frames_from_marker(value: Option<&std::ffi::OsStr>) -> bool {
    match value {
        None => false,
        Some(value) if value == "1" => true,
        Some(value) => panic!(
            "reserved `{FORCE_FRAMES_ENV}` marker must be `1`, got {value:?}"
        ),
    }
}

#[cfg(feature = "native-tests")]
pub type NativeTestHost =
    Arc<dyn Fn(NativeTestRunRequest) -> Result<Value, RuntimeError> + Send + Sync>;

#[cfg(feature = "native-tests")]
pub struct PreparedTestProgram {
    plan: CompactIndexedRunPlan,
    script_span: Span,
    symbols: crate::symbol::SymbolOwner,
    shared: Arc<LoweredSharedState>,
    setup_shared: Arc<LoweredSharedState>,
    setup_failure: Option<TestEvalOutput>,
}

#[derive(Clone)]
pub(crate) struct CompactIndexedRunPlan {
    statements: Vec<CompactIndexedDriverStepPlan>,
    script_span: Span,
    auto_main_required: bool,
    compact_auto_main_args: Vec<Value>,
    compact_auto_main_invocation: Result<PreparedInvocationBindings, RuntimeError>,
    signature_cli: Option<SignatureCliRunPlan>,
}

impl CompactIndexedRunPlan {
    #[cfg(all(test, feature = "native-lex"))]
    pub(crate) fn has_no_signature_cli_for_observation(&self) -> bool {
        self.signature_cli.is_none()
    }

    pub(crate) fn selected_cli_statement(&self) -> Option<Span> {
        self.signature_cli.as_ref()?.selected_statement
    }

    pub(crate) fn has_explicit_help_request(&self, command: &str) -> bool {
        self.signature_cli.as_ref().is_some_and(|cli| cli.commands.requests_declared_help(&cli.argv, command))
    }
}

#[derive(Clone)]
struct SignatureCliRunPlan {
    commands: crate::modules::cli::PreparedSignatureCommands,
    /// The entry function of each command, in the commands' order.
    functions: Vec<Name>,
    argv: Vec<String>,
    preparation: CliPreparationScope,
    selected_statement: Option<Span>,
    entry_statements: Vec<Span>,
}

/// Whether preparation lowers every signature CLI entry or only the one argv selects.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CliLowering {
    EveryEntry,
    SelectedEntry,
}

/// Which CLI entries preparation lowered and verified.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CliPreparationScope {
    /// Every entry, as `xsht` and embedding paths prepare them.
    Eager,
    /// Only the entry argv selects; `None` when parsing stops or fails.
    Selected(Option<usize>),
}

/// The text of a doc comment block without its `##` or `#!` markers.
fn doc_comment_text(block: &str) -> String {
    block
        .lines()
        .map(|line| {
            line.trim_start()
                .trim_start_matches('#')
                .trim_start_matches('!')
                .trim_start()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Clone)]
struct CompactIndexedDriverStepPlan {
    span: Span,
    skip_auto_main: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CompactLowerBodyProbeOutput {
    pub functions: usize,
    pub lowerable_functions: usize,
    pub top_level_statements: usize,
    pub lowerable_top_level_statements: usize,
    pub statements: usize,
    pub lowerable_statements: usize,
    pub expressions: usize,
    pub lowerable_expressions: usize,
    pub patterns: usize,
    pub lowerable_patterns: usize,
    pub unsupported_statements: usize,
    pub unsupported_expressions: usize,
    pub unsupported_patterns: usize,
    pub expr_type_facts: usize,
}

impl CompactLowerBodyProbeOutput {
    /// Derive body-probe lowerability counts from the Construct probe's real
    /// lowering output. This replaces the former hand-synced `can_lower_*` gate
    /// (`CompactLowerBodyProbe`) with the single source of truth: the real
    /// lowering, which records `blocker_events` for any sub-node it cannot lower
    /// and refuses to commit functions whose bodies produced blockers.
    pub fn from_construct(constructed: &CompactLowerConstructProbeOutput) -> Self {
        Self {
            functions: constructed.functions,
            lowerable_functions: constructed.constructed_functions,
            top_level_statements: constructed.top_level_statements,
            lowerable_top_level_statements: constructed.constructed_top_level_statements,
            statements: constructed.statements,
            lowerable_statements: constructed.constructed_statements,
            expressions: constructed.expressions,
            lowerable_expressions: constructed.constructed_expressions,
            patterns: constructed.patterns,
            lowerable_patterns: constructed.constructed_patterns,
            unsupported_statements: constructed
                .statements
                .saturating_sub(constructed.constructed_statements),
            unsupported_expressions: constructed
                .expressions
                .saturating_sub(constructed.constructed_expressions),
            unsupported_patterns: constructed
                .patterns
                .saturating_sub(constructed.constructed_patterns),
            expr_type_facts: constructed.expr_type_facts,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompactLowerConstructProbeOutput {
    pub functions: usize,
    pub constructed_functions: usize,
    pub constructed_auto_main_functions: usize,
    pub function_blockers: [usize; COMPACT_FUNCTION_BLOCKER_KIND_COUNT],
    pub function_return_type_tags: [u32; COMPACT_TYPE_EXPR_TAG_COUNT],
    pub function_param_type_tags: [u32; COMPACT_TYPE_EXPR_TAG_COUNT],
    pub function_body_tail_stmt_kinds: [u32; COMPACT_STMT_KIND_COUNT],
    pub function_body_tail_command_kinds: [u32; COMPACT_COMMAND_BLOCKER_KIND_COUNT],
    pub function_body_tail_call_callees: BTreeMap<String, u32>,
    pub top_level_statements: usize,
    pub constructed_top_level_statements: usize,
    pub top_level_blockers: [usize; COMPACT_TOP_LEVEL_BLOCKER_KIND_COUNT],
    pub top_level_blocker_sample_spans: BTreeMap<String, Vec<Span>>,
    pub top_level_blocker_stmt_kinds: [u32; COMPACT_STMT_KIND_COUNT],
    pub top_level_binding_type_annotation_tags: [u32; COMPACT_TYPE_EXPR_TAG_COUNT],
    pub top_level_binding_type_expr_kinds: [u32; COMPACT_EXPR_KIND_COUNT],
    pub top_level_binding_type_call_blockers: [u32; COMPACT_CALL_BLOCKER_KIND_COUNT],
    pub top_level_binding_type_call_callees: BTreeMap<String, u32>,
    pub top_level_binding_expression_expr_kinds: [u32; COMPACT_EXPR_KIND_COUNT],
    pub top_level_binding_expression_call_blockers: [u32; COMPACT_CALL_BLOCKER_KIND_COUNT],
    pub top_level_binding_expression_call_callees: BTreeMap<String, u32>,
    pub top_level_expression_expr_kinds: [u32; COMPACT_EXPR_KIND_COUNT],
    pub top_level_expression_call_blockers: [u32; COMPACT_CALL_BLOCKER_KIND_COUNT],
    pub top_level_expression_call_callees: BTreeMap<String, u32>,
    pub top_level_command_kinds: [u32; COMPACT_COMMAND_BLOCKER_KIND_COUNT],
    pub statements: usize,
    pub constructed_statements: usize,
    pub statement_blockers: [u32; COMPACT_STMT_KIND_COUNT],
    pub statement_blocker_sample_spans: BTreeMap<String, Vec<Span>>,
    pub expressions: usize,
    pub constructed_expressions: usize,
    pub expression_blockers: [u32; COMPACT_EXPR_KIND_COUNT],
    pub call_blockers: [u32; COMPACT_CALL_BLOCKER_KIND_COUNT],
    pub call_blocker_callees: BTreeMap<String, u32>,
    pub call_blocker_sample_spans: BTreeMap<String, Vec<Span>>,
    pub patterns: usize,
    pub constructed_patterns: usize,
    pub expr_type_facts: usize,
    /// Count of expressions/statements that could not be lowered and were
    /// replaced with a `Unit` placeholder during the permissive measurement
    /// traversal. A function whose body increments this is NOT fully lowerable
    /// and must not be committed (see `lower_function_with_blocker`), so the
    /// fixpoint can retry it once its dependencies lower, or fall back honestly.
    pub blocker_events: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FrontendLoweredStats {
    pub function_count: usize,
    pub constructed_functions: usize,
    pub statement_count: usize,
    pub expression_count: usize,
    pub pattern_count: usize,
    pub blocker_events: u64,
    pub retained_estimate_bytes: usize,
}

impl Default for CompactLowerConstructProbeOutput {
    fn default() -> Self {
        Self {
            functions: 0,
            constructed_functions: 0,
            constructed_auto_main_functions: 0,
            function_blockers: [0; COMPACT_FUNCTION_BLOCKER_KIND_COUNT],
            function_return_type_tags: [0; COMPACT_TYPE_EXPR_TAG_COUNT],
            function_param_type_tags: [0; COMPACT_TYPE_EXPR_TAG_COUNT],
            function_body_tail_stmt_kinds: [0; COMPACT_STMT_KIND_COUNT],
            function_body_tail_command_kinds: [0; COMPACT_COMMAND_BLOCKER_KIND_COUNT],
            function_body_tail_call_callees: BTreeMap::new(),
            top_level_statements: 0,
            constructed_top_level_statements: 0,
            top_level_blockers: [0; COMPACT_TOP_LEVEL_BLOCKER_KIND_COUNT],
            top_level_blocker_sample_spans: BTreeMap::new(),
            top_level_blocker_stmt_kinds: [0; COMPACT_STMT_KIND_COUNT],
            top_level_binding_type_annotation_tags: [0; COMPACT_TYPE_EXPR_TAG_COUNT],
            top_level_binding_type_expr_kinds: [0; COMPACT_EXPR_KIND_COUNT],
            top_level_binding_type_call_blockers: [0; COMPACT_CALL_BLOCKER_KIND_COUNT],
            top_level_binding_type_call_callees: BTreeMap::new(),
            top_level_binding_expression_expr_kinds: [0; COMPACT_EXPR_KIND_COUNT],
            top_level_binding_expression_call_blockers: [0; COMPACT_CALL_BLOCKER_KIND_COUNT],
            top_level_binding_expression_call_callees: BTreeMap::new(),
            top_level_expression_expr_kinds: [0; COMPACT_EXPR_KIND_COUNT],
            top_level_expression_call_blockers: [0; COMPACT_CALL_BLOCKER_KIND_COUNT],
            top_level_expression_call_callees: BTreeMap::new(),
            top_level_command_kinds: [0; COMPACT_COMMAND_BLOCKER_KIND_COUNT],
            statements: 0,
            constructed_statements: 0,
            statement_blockers: [0; COMPACT_STMT_KIND_COUNT],
            statement_blocker_sample_spans: BTreeMap::new(),
            expressions: 0,
            constructed_expressions: 0,
            expression_blockers: [0; COMPACT_EXPR_KIND_COUNT],
            call_blockers: [0; COMPACT_CALL_BLOCKER_KIND_COUNT],
            call_blocker_callees: BTreeMap::new(),
            call_blocker_sample_spans: BTreeMap::new(),
            patterns: 0,
            constructed_patterns: 0,
            expr_type_facts: 0,
            blocker_events: 0,
        }
    }
}

pub const COMPACT_TOP_LEVEL_BLOCKER_KIND_COUNT: usize = 11;
pub const COMPACT_FUNCTION_BLOCKER_KIND_COUNT: usize = 6;
pub const COMPACT_TYPE_EXPR_TAG_COUNT: usize = 13;
pub const COMPACT_STMT_KIND_COUNT: usize = 30;
pub const COMPACT_EXPR_KIND_COUNT: usize = lower::COMPACT_EXPR_KIND_COUNT;
pub const COMPACT_CALL_BLOCKER_KIND_COUNT: usize = 6;
pub const COMPACT_COMMAND_BLOCKER_KIND_COUNT: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct CompactRuntimeDeclProbeOutput {
    pub type_defs: usize,
    pub tag_arities: usize,
    pub error_families: usize,
    pub error_variants: usize,
    pub error_fields: usize,
    pub error_facets: usize,
    pub procs: usize,
    pub pures: usize,
    pub streams: usize,
}

pub fn probe_compact_lower_constructed_bodies(
    program: &ArenaProgram,
    declarations: &CompactDeclOutput,
    source: &str,
) -> CompactLowerConstructProbeOutput {
    program.symbol_owner().with_current(|| {
        lower::probe_compact_lower_constructed_bodies(program, declarations, source)
    })
}

pub fn probe_compact_runtime_declarations(
    declarations: &CompactDeclOutput,
) -> CompactRuntimeDeclProbeOutput {
    let variants = || declarations.error_families_by_name.values().flat_map(|family| family.variants.values());
    CompactRuntimeDeclProbeOutput {
        type_defs: declarations.types.len(),
        tag_arities: declarations.tag_variants_by_name.len(),
        error_families: declarations.error_families_by_name.len(),
        error_variants: variants().count(),
        error_fields: variants().map(|variant| variant.fields.len()).sum(),
        error_facets: variants().map(|variant| variant.facets.len()).sum(),
        procs: declarations.procs.len(),
        pures: declarations.pures.len(),
        streams: declarations.streams.len(),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EvalFlow {
    Value(Value),
    Return(Value),
    Propagate(Propagation),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Propagation {
    pub error: Value,
    pub traceback: Traceback,
}

type BindingStore = indexmap::IndexMap<RuntimeBindingIdentity, Binding, rustc_hash::FxBuildHasher>;

#[derive(Clone, Debug)]
struct Binding {
    revision: u64,
    value: LoweredValue,
    mutable: bool,
}

#[derive(Debug)]
struct ScriptArguments {
    binding: Binding,
    all_text: std::sync::OnceLock<bool>,
    all_bytes: std::sync::OnceLock<bool>,
    byte_entry: bool,
}

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum ScriptArgumentWord {
    Text = 1,
    Bytes = 2,
}

impl ScriptArgumentWord {
    fn for_type(ty: &Type) -> Option<Self> {
        let Type::List(item) = ty else { return None; };
        match item.as_ref() {
            Type::Str => Some(Self::Text),
            Type::Bytes => Some(Self::Bytes),
            _ => None,
        }
    }

    fn for_captures(captures: &[LoweredTopLevelSlot]) -> Option<Self> {
        let [capture] = captures else { return None; };
        if capture.kind != LoweredType::List
            || !capture.runtime_identity.as_ref().is_some_and(|identity| identity.is_script_args())
        {
            return None;
        }
        Self::for_type(capture.checked_type.as_ref()?)
    }
}

impl ScriptArguments {
    fn new(words: Vec<Value>, byte_entry: bool) -> Self {
        let words = words.iter()
            .map(|word| lowered_value_from_runtime_any(word).expect("script argument words are lowerable"))
            .collect::<Vec<_>>();
        let value = if words.is_empty() {
            LoweredValue::List(words)
        } else {
            LoweredValue::SharedList(Arc::new(words))
        };
        Self {
            byte_entry,
            binding: Binding { revision: 0, value, mutable: false },
            all_text: std::sync::OnceLock::new(),
            all_bytes: std::sync::OnceLock::new(),
        }
    }

    fn matches(&self, ty: &Type) -> bool {
        if let Some(word) = ScriptArgumentWord::for_type(ty) {
            return self.matches_word(word);
        }
        value_matches_static_type(ValueView::Lowered(&self.binding.value), ty)
    }

    #[inline]
    fn matches_word(&self, word: ScriptArgumentWord) -> bool {
        let cache = match word {
            ScriptArgumentWord::Text => &self.all_text,
            ScriptArgumentWord::Bytes => &self.all_bytes,
        };
        *cache.get_or_init(|| {
            let item = match word {
                ScriptArgumentWord::Text => Type::Str,
                ScriptArgumentWord::Bytes => Type::Bytes,
            };
            value_matches_static_type(ValueView::Lowered(&self.binding.value), &Type::List(Box::new(item)))
        })
    }

    fn lowered(&self) -> LoweredValue {
        self.binding.value.clone()
    }
}

#[derive(Clone, Debug)]
pub(super) struct RuntimeBindingIdentity {
    namespace: u64,
    start: u32,
    len: u32,
    name: Arc<str>,
    source: Arc<str>,
    owner: Option<Arc<str>>,
}

fn same_text(left: &Arc<str>, right: &Arc<str>) -> bool {
    Arc::ptr_eq(left, right) || left == right
}

impl PartialEq for RuntimeBindingIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.namespace == other.namespace
            && self.start == other.start
            && self.len == other.len
            && same_text(&self.name, &other.name)
            && same_text(&self.source, &other.source)
            && match (&self.owner, &other.owner) {
                (Some(left), Some(right)) => same_text(left, right),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Eq for RuntimeBindingIdentity {}

impl std::hash::Hash for RuntimeBindingIdentity {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.namespace.hash(state);
        self.start.hash(state);
        self.len.hash(state);
        self.name.hash(state);
    }
}

impl RuntimeBindingIdentity {
    pub(super) fn script_args() -> Self {
        static IDENTITY: std::sync::OnceLock<RuntimeBindingIdentity> = std::sync::OnceLock::new();
        IDENTITY
            .get_or_init(|| Self {
                namespace: 0,
                name: Arc::from("args"),
                source: Arc::from(""),
                start: 0,
                len: 0,
                owner: None,
            })
            .clone()
    }

    pub(super) fn is_script_args(&self) -> bool {
        self.namespace == 0
            && self.name.as_ref() == "args"
            && self.source.is_empty()
            && self.start == 0
            && self.len == 0
            && self.owner.is_none()
    }
}

/// What the last prune left behind: the binding key namespaces that neither
/// the global namespace, the running program nor a dynamic function keeps
/// live. Keys and dynamic functions change only through their counted sites
/// or a prune, so while the revisions, length and program match, only these
/// namespaces can have died, through a released lease.
struct PrunedBindings {
    uncovered: Vec<u64>,
    keys_revision: u64,
    dynamic_functions_revision: u64,
    program_namespace: Option<u64>,
    len: usize,
}

#[derive(Clone, Default)]
pub(super) struct BindingNamespaceLeases {
    generation_revision: Arc<std::sync::atomic::AtomicU64>,
    active: Arc<Mutex<FxHashMap<u64, usize>>>,
    callback_count: Arc<std::sync::atomic::AtomicUsize>,
}

pub(super) struct BindingNamespaceLease {
    active: Arc<Mutex<FxHashMap<u64, usize>>>,
    namespace: u64,
    callback_count: Option<Arc<std::sync::atomic::AtomicUsize>>,
}

impl BindingNamespaceLease {
    pub(in crate::runtime) fn namespace(&self) -> u64 { self.namespace }
}

impl BindingNamespaceLeases {
    fn acquire(&self, namespace: u64) -> BindingNamespaceLease {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = active.entry(namespace).or_default();
        *count = count.checked_add(1).expect("binding namespace lease overflow");
        BindingNamespaceLease {
            active: Arc::clone(&self.active),
            namespace,
            callback_count: None,
        }
    }

    fn acquire_callback(&self, namespace: u64) -> BindingNamespaceLease {
        let mut lease = self.acquire(namespace);
        self.callback_count.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        lease.callback_count = Some(Arc::clone(&self.callback_count));
        lease
    }

}

impl Drop for BindingNamespaceLease {
    fn drop(&mut self) {
        if let Some(count) = &self.callback_count { count.fetch_sub(1, std::sync::atomic::Ordering::AcqRel); }
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = active
            .get_mut(&self.namespace)
            .expect("binding namespace lease is registered");
        *count -= 1;
        if *count == 0 {
            active.remove(&self.namespace);
        }
    }
}

#[derive(Clone, Debug)]
struct RegisteredSignalHook {
    signal: HookSignal,
    pre_cancel: DurationValue,
    indexed_body: RegisteredIndexedSignalBody,
    lowered_slots: Vec<LoweredTopLevelSlot>,
    scope: FxHashMap<Name, RuntimeBindingIdentity>,
    script_arguments: Arc<ScriptArguments>,
    binding_values: Arc<BindingStore>,
    binding_graph_edges: Arc<FxHashMap<RuntimeBindingIdentity, Vec<u64>>>,
    span: Span,
    ignore_pending_primary: bool,
}

#[derive(Clone, Debug)]
struct RegisteredIndexedSignalBody {
    program: Arc<indexed::full::FullProgram>,
    driver_step: usize,
    body: u32,
    slot_count: usize,
}

pub(in crate::runtime) struct ModuleGeneration {
    namespace: Name,
    _lease: BindingNamespaceLease,
    revision: Arc<std::sync::atomic::AtomicU64>,
}

impl ModuleGeneration {
    pub(in crate::runtime) fn binding_namespace(&self) -> u64 { self._lease.namespace() }
}

impl Drop for ModuleGeneration {
    fn drop(&mut self) {
        self.revision.fetch_add(1, std::sync::atomic::Ordering::Release);
    }
}

#[derive(Clone)]
struct DynamicFunction {
    scheme: Option<Arc<crate::sema::schemes::TypeScheme>>,
    checked_contract: Option<crate::sema::check::CheckedCallableContract>,
    generation: Option<std::sync::Weak<ModuleGeneration>>,
    program: Arc<FullProgram>,
    function: LoweredFunctionKey,
    kind: CallableKind,
}

#[derive(Clone)]
struct ActiveProcessGroup {
    group: ProcessGroup,
    hook_owned: bool,
    identity: Option<TimedChildIdentity>,
}

struct LiveProcessHandle {
    owner_scope: u64,
    child: ManagedChild,
    span: Span,
    profile_start: Option<Instant>,
}

struct OwnedStream {
    owner_scope: u64,
    source: Option<StreamSource>,
    script: Option<crate::runtime::value::ScriptStreamState>,
}

#[derive(Default)]
struct ResourceTransferWorklist {
    resources: Vec<OwnedHostResource>,
    streams: Vec<StreamTransfer>,
}

struct StreamTransfer {
    owner: StreamOwner,
    /// Retrying a lock-busy visit must traverse captures even after ownership moved.
    revisit: bool,
}

struct PendingStreamCapture {
    owner: StreamOwner,
    target_scope: u64,
}

use net_job::LiveNetJob;

#[derive(Clone, Debug, Default)]
struct EvaluatorSignalState {
    received_traced: bool,
    hook_started: bool,
    hook_running: bool,
    primary_forwarded: bool,
    escalated_traced: bool,
    escalation_serviced: bool,
    shutdown_status: Option<u8>,
    shutdown_force: bool,
    shutdown_complete: bool,
    pre_cancel_deadline: Option<Instant>,
    hook_span: Option<Span>,
    /// The failure of the signal's hook, kept because the statement it failed
    /// may take the error as a value (`wait`, `within`, `try`) and report nothing.
    hook_failure: Option<Box<HookFailure>>,
    /// The harness's test cancellation has been delivered once.
    test_cancel_delivered: bool,
    run_outcome_call: Option<LoweredFunctionKey>,
    outcome_decided: bool,
}

/// How a failed signal hook is reported.
#[derive(Clone, Debug)]
struct HookFailure {
    error: RuntimeError,
    traceback: Traceback,
    /// Cleanup already reported the error, so only the status is still owed.
    reported: bool,
}

impl EvaluatorSignalState {
    /// Whether a hook failed and nothing since then chose another status.
    fn hook_failed(&self) -> bool {
        self.hook_failure.is_some() && self.shutdown_status.is_none()
    }

    fn finish_hook_exit(&mut self, status: u8, force: bool) {
        // Leave the script-selected status in place after a decided success.
        if !self.outcome_decided || status != 0 {
            self.shutdown_status = Some(status);
        }
        self.shutdown_force = force;
        self.shutdown_complete = true;
    }
}

#[cfg(test)]
#[test]
fn signal_hook_exit_status_precedence() {
    for (outcome_decided, status, force, expected) in [
        (true, 0, false, None),
        (true, 0, true, None),
        (true, 9, false, Some(9)),
        (false, 0, false, Some(0)),
        (false, 9, true, Some(9)),
    ] {
        let mut state = EvaluatorSignalState {
            outcome_decided,
            ..Default::default()
        };
        state.finish_hook_exit(status, force);
        assert_eq!(state.shutdown_status, expected);
        assert_eq!(state.shutdown_force, force);
        assert!(state.shutdown_complete);
    }
}

/// What the evaluator still owes a harness test cancellation.
#[derive(Clone, Copy, Eq, PartialEq)]
enum TestCancelRequest {
    None,
    /// Raise one ordinary `canceled` error so cleanup runs.
    #[cfg(feature = "native-tests")]
    Cancel,
    /// Abort without cleanup: the test did not unwind in time.
    Force,
}

#[cfg(feature = "native-tests")]
#[derive(Clone, Debug)]
pub(super) struct TestMock {
    pub matcher: RecordMap,
    pub result: Value,
    pub remaining: i64,
}

#[cfg(feature = "native-tests")]
#[derive(Clone, Debug)]
pub(super) struct TestCall {
    pub op: String,
    pub args: RecordMap,
}

/// One native test's mocks and calls, in host-call interception order.
#[cfg(feature = "native-tests")]
#[derive(Default)]
struct TestHostEffects {
    mocks: FxHashMap<String, Vec<TestMock>>,
    calls: Vec<TestCall>,
}

macro_rules! build_id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        #[repr(transparent)]
        struct $name(u32);

        impl $name {
            fn new(index: usize) -> Self {
                Self(u32::try_from(index).expect("construction scratch exceeds u32"))
            }

            fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

build_id!(BuildExprId);
build_id!(BuildStmtId);
build_id!(BuildPatternId);
build_id!(BuildIntId);
build_id!(BuildBoolId);
build_id!(BuildTopStmtId);

#[derive(Clone, Debug, Default)]
struct SchemeGuardBuildFacts {
    expressions: BTreeMap<usize, crate::sema::guarded_requirements::GuardScopeId>,
    statements: BTreeMap<usize, crate::sema::guarded_requirements::GuardScopeId>,
    sites: BTreeMap<usize, Vec<crate::sema::guarded_requirements::GuardBodySite>>,
}

#[derive(Clone, Debug, Default)]
struct BuildScratch {
    prepared_schemas: Vec<(Type, Arc<require::PreparedSchema>)>,
    prepared_constants: FxHashMap<crate::syntax::arena::ExprId, PreparedConstantValue>,
    expressions: Vec<BuildExprRow>,
    expression_spans: Vec<Option<Span>>,
    checked_expr_types: Vec<Option<CheckedExprType>>,
    /// Lowered identities of checker-selected declarations, aligned with
    /// expressions until instruction encoding.
    checked_call_targets: Vec<Option<CheckedCallTarget>>,
    call_instantiations: Vec<Option<CallInstantiation>>,
    scheme_callable_calls: BTreeMap<usize, crate::sema::types::SchemeCallableId>,
    scheme_application_calls: Vec<Option<u32>>,
    scheme_application_returns: BTreeMap<usize, crate::sema::schemes::SchemeProcReturnSite>,
    scheme_completion_sources: BTreeMap<usize, SchemeCompletionSource>,
    scheme_noncompleting: std::collections::BTreeSet<usize>,
    scheme_constructors: BTreeMap<usize, crate::sema::schemes::NonmaterialConstructor>,
    scheme_operations: BTreeMap<usize, u32>,
    scheme_methods: BTreeMap<usize, u32>,
    scheme_wrappers: BTreeMap<usize, u32>,
    scheme_guards: SchemeGuardBuildFacts,
    checked_call_result_types: Vec<Option<Type>>,
    registered_calls: Vec<Option<Arc<crate::sema::schemes::RegisteredCallPlan>>>,
    /// Binary expressions with a checked operand other than Int (a Duration,
    /// even when the result is an Int interval count, or Str concatenation)
    /// prohibit integer-only specialization.
    non_int_binary_expressions: FxHashSet<usize>,
    int_record_slot_field_reads: FxHashSet<usize>,
    int_list_slot_index_reads: FxHashSet<usize>,
    /// Slot reads whose checked type differs from the type of the storage.
    /// Integer, Boolean and container slot rows require the storage type.
    narrowed_slot_reads: FxHashSet<usize>,
    statements: Vec<BuildStmtRow>,
    statement_spans: Vec<Option<Span>>,
    resource_transfers: Vec<bool>,
    patterns: Vec<BuildPatternRow>,
    checked_pattern_variants: BTreeMap<CheckedPatternVariantKey, Vec<CheckedPatternField>>,
    ints: Vec<BuildIntRow>,
    bools: Vec<BuildBoolRow>,
    bool_spans: Vec<Option<Span>>,
    top_statements: Vec<BuildTopStmtRow>,
    read_type_facts: FxHashMap<usize, (Type, ReadTypeFacts)>,
}

#[derive(Clone, Copy, Debug)]
struct ReadTypeFacts {
    inference: bool,
    recovery: bool,
    any: bool,
    canonical: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SchemeCompletionSourceForm {
    LiftedValue,
    ReturnedResult,
    AuthoredOk,
    AuthoredErr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct SchemeCompletionSource {
    producer: BuildExprId,
    form: SchemeCompletionSourceForm,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CheckedCallTarget {
    function: LoweredFunctionKey,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CheckedExprType {
    ty: Type,
    purpose: CheckedExprPurpose,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CheckedExprPurpose {
    CheckedContract {
        function_ref: Option<(FunctionName, CallableKind)>,
    },
    ProducerContext,
    CapturedErrorContract,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum CheckedPatternVariantKind {
    Tag,
    Error,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct CheckedPatternVariantKey {
    pub(super) kind: CheckedPatternVariantKind,
    pub(super) owner: Name,
    pub(super) variant: Name,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CheckedPatternField {
    pub(super) name: Option<Name>,
    pub(super) ty: Type,
}

impl BuildScratch {
    fn expr(&mut self, row: BuildExprRow) -> BuildExprId {
        let id = BuildExprId::new(self.expressions.len());
        self.expressions.push(row);
        self.expression_spans.push(None);
        self.checked_expr_types.push(None);
        self.checked_call_targets.push(None);
        self.call_instantiations.push(None);
        self.scheme_application_calls.push(None);
        self.checked_call_result_types.push(None);
        self.registered_calls.push(None);
        id
    }

    fn record_checked_call_target(
        &mut self,
        id: BuildExprId,
        function: LoweredFunctionKey,
    ) -> bool {
        let Some(target) = self.checked_call_targets.get_mut(id.index()) else {
            return false;
        };
        let checked = CheckedCallTarget { function };
        match target {
            Some(existing) => *existing == checked,
            None => {
                *target = Some(checked);
                true
            }
        }
    }

    fn record_scheme_application_call(&mut self, id: BuildExprId, ordinal: u32) -> bool {
        let Some(fact) = self.scheme_application_calls.get_mut(id.index()) else { return false; };
        match fact {
            Some(previous) => *previous == ordinal,
            None => { *fact = Some(ordinal); true }
        }
    }

    fn record_call_instantiation(
        &mut self,
        id: BuildExprId,
        instantiation: CallInstantiation,
    ) -> bool {
        let Some(fact) = self.call_instantiations.get_mut(id.index()) else {
            return false;
        };
        match fact {
            Some(existing) => *existing == instantiation,
            None => {
                *fact = Some(instantiation);
                true
            }
        }
    }

    fn record_checked_call_result_type(&mut self, id: BuildExprId, ty: Type) -> bool {
        let Some(fact) = self.checked_call_result_types.get_mut(id.index()) else {
            return false;
        };
        match fact {
            Some(existing) => *existing == ty,
            None => {
                *fact = Some(ty);
                true
            }
        }
    }

    fn record_checked_expr_type(
        &mut self,
        id: BuildExprId,
        ty: Type,
    ) -> bool {
        let Some(fact) = self.checked_expr_types.get_mut(id.index()) else {
            return false;
        };
        let function_ref = match self.expressions.get(id.index()) {
            Some(BuildExprRow::FunctionRef { function, kind }) => Some((*function, *kind)),
            _ => None,
        };
        let checked = CheckedExprType {
            ty,
            purpose: CheckedExprPurpose::CheckedContract { function_ref },
        };
        match fact {
            Some(existing) if existing.ty == checked.ty && existing.purpose == CheckedExprPurpose::ProducerContext => {
                *existing = checked;
                true
            }
            Some(existing) => *existing == checked,
            None => {
                *fact = Some(checked);
                true
            }
        }
    }

    fn record_producer_context(&mut self, id: BuildExprId, ty: Type) -> bool {
        let Some(fact) = self.checked_expr_types.get_mut(id.index()) else { return false };
        match fact {
            Some(existing) => existing.ty == ty,
            None => {
                *fact = Some(CheckedExprType { ty, purpose: CheckedExprPurpose::ProducerContext });
                true
            }
        }
    }

    fn record_captured_error_contract(&mut self, id: BuildExprId, ty: Type) -> bool {
        let Some(fact) = self.checked_expr_types.get_mut(id.index()) else { return false };
        let checked = CheckedExprType { ty, purpose: CheckedExprPurpose::CapturedErrorContract };
        match fact {
            Some(existing) => *existing == checked,
            None => { *fact = Some(checked); true }
        }
    }

    fn record_checked_pattern_variant(
        &mut self,
        key: CheckedPatternVariantKey,
        fields: Vec<CheckedPatternField>,
    ) -> bool {
        match self.checked_pattern_variants.get(&key) {
            Some(existing) => existing == &fields,
            None => {
                self.checked_pattern_variants.insert(key, fields);
                true
            }
        }
    }

    fn stmt(&mut self, row: BuildStmtRow) -> BuildStmtId {
        let id = BuildStmtId::new(self.statements.len());
        self.statements.push(row);
        self.statement_spans.push(None);
        self.resource_transfers.push(false);
        id
    }

    fn mark_resource_transfer(&mut self, id: BuildStmtId) {
        self.resource_transfers[id.index()] = true;
    }

    fn pattern(&mut self, row: BuildPatternRow) -> BuildPatternId {
        let id = BuildPatternId::new(self.patterns.len());
        self.patterns.push(row);
        id
    }

    fn int(&mut self, row: BuildIntRow) -> BuildIntId {
        let id = BuildIntId::new(self.ints.len());
        self.ints.push(row);
        id
    }

    fn bool(&mut self, row: BuildBoolRow) -> BuildBoolId {
        let id = BuildBoolId::new(self.bools.len());
        self.bools.push(row);
        self.bool_spans.push(None);
        id
    }

    fn top_stmt(&mut self, row: BuildTopStmtRow) -> BuildTopStmtId {
        let id = BuildTopStmtId::new(self.top_statements.len());
        self.top_statements.push(row);
        id
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SchemeLocalMutability { Immutable, Mutable }

#[derive(Clone, Debug)]
struct SchemeLocalDeclaration {
    ty: SchemeType,
    mutability: SchemeLocalMutability,
}

#[derive(Clone, Debug)]
struct FunctionBuild {
    callable_kind: crate::sema::types::CallableKind,
    params: LoweredParamNames,
    param_kinds: LoweredParamKinds,
    param_checks: LoweredParamChecks,
    param_rest: LoweredParamRest,
    param_defaults: LoweredParamDefaults,
    captures: LoweredTopLevelSlots,
    return_kind: LoweredReturnKind,
    return_check: Option<LoweredTypeCheck>,
    /// Exact checker return type used to verify calls through produced values.
    checked_return_type: Option<Type>,
    checked_return_schema: Option<crate::sema::constants::SchemaExpectation>,
    checked_parameter_schemas: Vec<Option<crate::sema::constants::SchemaExpectation>>,
    defaulted_proc_return: bool,
    /// Full checker signature used to correlate function-reference values with their targets.
    checked_function_signature: Option<crate::sema::types::CallableType>,
    slot_count: usize,
    /// One exact checked type per local dense slot when all source bindings agree.
    slot_type_facts: Vec<Option<Type>>,
    body: Vec<BuildStmtId>,
    scheme: Option<Arc<TypeScheme>>,
    scheme_body_types: BTreeMap<BuildExprId, SchemeType>,
    scheme_tail_types: BTreeMap<BuildStmtId, SchemeType>,
    scheme_local_declarations: BTreeMap<BuildStmtId, SchemeLocalDeclaration>,
    scheme_assignment_types: BTreeMap<BuildStmtId, SchemeType>,
    scratch: Rc<RefCell<BuildScratch>>,
}

#[derive(Clone, Debug)]
struct FunctionHeader {
    checked_records: lowered_run::CheckedRecordArguments,
    params: LoweredParamNames,
    param_kinds: LoweredParamKinds,
    param_checks: LoweredParamChecks,
    /// Semantic-pool type ids of the parameter checks, when the program's pool
    /// interns the check type. A check with an id is answered from the pool
    /// instead of walking the materialized `Type`.
    param_type_ids: SmallVec<[Option<indexed::TypeId>; 4]>,
    /// Whether a parameter's check type contains a `UInt` constraint, computed
    /// once when the header is decoded so a call does not walk the type tree.
    param_unsigned: SmallVec<[bool; 4]>,
    param_rest: LoweredParamRest,
    param_defaults: LoweredParamDefaults,
    captures: LoweredTopLevelSlots,
    script_argument_word: Option<ScriptArgumentWord>,
    return_kind: LoweredReturnKind,
    return_check: Option<LoweredTypeCheck>,
    slot_count: usize,
}

#[derive(Clone, Debug, Default)]
struct ProgramBuild {
    statements: Vec<Option<BuildTopStmtId>>,
    scratch: Rc<RefCell<BuildScratch>>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum LoweredFunctionKey {
    Name(Name),
    Qualified(QualifiedName),
}

impl LoweredFunctionKey {
    /// The traceback frame name for this function.
    ///
    /// The name *text* is captured here, while the call is running: a symbol's
    /// text is only available while it is still interned, and the handle itself
    /// is cheap to copy, so this costs two interner reads instead of the string
    /// the display name would allocate.
    pub(crate) fn traceback_name(self) -> crate::trace::TracebackName {
        match self {
            Self::Name(name) => crate::trace::TracebackName::Function {
                module: None,
                name: name.as_str(),
            },
            Self::Qualified(qualified) => crate::trace::TracebackName::Function {
                module: Some(qualified.namespace.as_str()),
                name: qualified.member.as_str(),
            },
        }
    }

    pub fn display_name(self) -> String {
        match self {
            Self::Name(name) => name.to_string(),
            Self::Qualified(name) => name.to_string(),
        }
    }

    pub fn is_qualified(self) -> bool {
        matches!(self, Self::Qualified(_))
    }
}

pub use crate::sema::types::CallableKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoweredFunctionBlocker {
    ReturnType,
    ParamDefault,
    ParamType,
    BlockParams,
    Body,
    NoReturn,
}

impl LoweredFunctionBlocker {
    pub fn index(self) -> usize {
        match self {
            Self::ReturnType => 0,
            Self::ParamDefault => 1,
            Self::ParamType => 2,
            Self::BlockParams => 3,
            Self::Body => 4,
            Self::NoReturn => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ReturnType => "return_type",
            Self::ParamDefault => "param_default",
            Self::ParamType => "param_type",
            Self::BlockParams => "block_params",
            Self::Body => "body",
            Self::NoReturn => "no_return",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoweredFunctionUnit {
    key: LoweredFunctionKey,
    kind: CallableKind,
    source_span: Span,
    definition_span: Span,
    owner: Option<Name>,
    exported: bool,
    param_count: usize,
    capture_count: usize,
    slot_count: usize,
    dependency_edges: Vec<LoweredFunctionKey>,
    body: Option<FunctionBuild>,
    blocker: Option<LoweredFunctionBlocker>,
    blocker_detail: Option<(Span, String)>,
    scc_member_count: usize,
    scc_group: Option<usize>,
}

impl LoweredFunctionUnit {
    pub fn key(&self) -> LoweredFunctionKey {
        self.key
    }

    pub fn kind(&self) -> CallableKind {
        self.kind
    }

    pub fn source_span(&self) -> Span {
        self.source_span
    }

    pub fn definition_span(&self) -> Span {
        self.definition_span
    }

    pub fn owner(&self) -> Option<Name> {
        self.owner
    }

    pub(in crate::runtime::eval) fn is_exported(&self) -> bool {
        self.exported
    }

    pub fn param_count(&self) -> usize {
        self.param_count
    }

    pub fn capture_count(&self) -> usize {
        self.capture_count
    }

    pub fn slot_count(&self) -> usize {
        self.slot_count
    }

    pub fn dependency_edges(&self) -> &[LoweredFunctionKey] {
        &self.dependency_edges
    }

    pub fn is_lowered(&self) -> bool {
        self.body.is_some()
    }

    pub fn blocker(&self) -> Option<LoweredFunctionBlocker> {
        self.blocker
    }

    pub fn blocker_detail(&self) -> Option<&(Span, String)> {
        self.blocker_detail.as_ref()
    }

    pub fn scc_member_count(&self) -> usize {
        self.scc_member_count
    }

    pub fn scc_group(&self) -> Option<usize> {
        self.scc_group
    }

    pub fn is_scc_member(&self) -> bool {
        self.scc_member_count > 1
    }

    fn lowered_body(&self) -> Option<FunctionBuild> {
        self.body.clone()
    }

    fn take_lowered_body(&mut self) -> Option<FunctionBuild> {
        self.body.take()
    }
}

struct LowerableFunctions<'a> {
    pures: Option<&'a FxHashSet<Name>>,
    procs: Option<&'a FxHashSet<Name>>,
    streams: Option<&'a FxHashSet<Name>>,
    qualified_pures: Option<&'a FxHashSet<QualifiedName>>,
    qualified_procs: Option<&'a FxHashSet<QualifiedName>>,
    qualified_streams: Option<&'a FxHashSet<QualifiedName>>,
    candidates: &'a [LoweredFunctionKey],
}

impl<'a> LowerableFunctions<'a> {
    fn all_with_candidates(
        pures: &'a FxHashSet<Name>,
        procs: &'a FxHashSet<Name>,
        streams: &'a FxHashSet<Name>,
        qualified_pures: &'a FxHashSet<QualifiedName>,
        qualified_procs: &'a FxHashSet<QualifiedName>,
        qualified_streams: &'a FxHashSet<QualifiedName>,
        candidates: &'a [LoweredFunctionKey],
    ) -> Self {
        Self {
            pures: Some(pures),
            procs: Some(procs),
            streams: Some(streams),
            qualified_pures: Some(qualified_pures),
            qualified_procs: Some(qualified_procs),
            qualified_streams: Some(qualified_streams),
            candidates,
        }
    }

    fn all(
        pures: &'a FxHashSet<Name>,
        procs: &'a FxHashSet<Name>,
        streams: &'a FxHashSet<Name>,
        qualified_pures: &'a FxHashSet<QualifiedName>,
        qualified_procs: &'a FxHashSet<QualifiedName>,
        qualified_streams: &'a FxHashSet<QualifiedName>,
    ) -> Self {
        Self {
            pures: Some(pures),
            procs: Some(procs),
            streams: Some(streams),
            qualified_pures: Some(qualified_pures),
            qualified_procs: Some(qualified_procs),
            qualified_streams: Some(qualified_streams),
            candidates: &[],
        }
    }

    fn contains(&self, key: LoweredFunctionKey) -> bool {
        self.candidates.contains(&key)
            || match key {
                LoweredFunctionKey::Name(name) => {
                    self.pures.is_some_and(|pures| pures.contains(&name))
                        || self.procs.is_some_and(|procs| procs.contains(&name))
                        || self.streams.is_some_and(|streams| streams.contains(&name))
                }
                LoweredFunctionKey::Qualified(name) => {
                    self.qualified_pures
                        .is_some_and(|pures| pures.contains(&name))
                        || self
                            .qualified_procs
                            .is_some_and(|procs| procs.contains(&name))
                        || self.qualified_streams.is_some_and(|streams| streams.contains(&name))
                }
            }
    }


}

#[derive(Clone, Debug)]
struct BuildTopStmtRow {
    kind: BuildTopKind,
    slots: LoweredTopLevelSlots,
    slot_count: usize,
    slot_type_facts: Vec<Option<Type>>,
}

#[derive(Clone, Debug)]
enum BuildTopKind {
    Use {
        key: Arc<str>,
        alias: Option<Name>,
        path: Vec<Name>,
        namespace: Name,
        exports: Vec<LoweredModuleExport>,
        /// Exact checker type registered for this imported module binding.
        checked_type: Option<Type>,
        binding_identity: Option<LoweredBindingIdentity>,
        module_statements: Vec<(Span, BuildTopStmtId)>,
        span: Span,
    },
    Let {
        target: Name,
        ty: Option<LoweredType>,
        validation: Option<LoweredTypeCheck>,
        annotation: Option<Type>,
        binding_identity: Option<LoweredBindingIdentity>,
        mutable: bool,
        value: BuildExprId,
        value_span: Span,
    },
    // Select the entire recursive target before exposing top-level names.
    LetRecord {
        source: BuildExprId,
        fields: Vec<(Name, usize)>,
        binding_identities: Vec<(LoweredBindingIdentity, usize)>,
        target: LoweredCompTarget,
        mutable: bool,
        span: Span,
    },
    Assign {
        target: Name,
        binding_identity: LoweredBindingIdentity,
        op: AssignOp,
        value: BuildExprId,
        span: Span,
    },
    Discard {
        value: BuildExprId,
        span: Span,
    },
    Stmt(BuildStmtId),
    Expr(BuildExprId),
    Defer {
        value: BuildExprId,
        /// Whether this is an `errdefer`: the action runs only when its scope
        /// leaves with an error.
        on_error: bool,
        span: Span,
    },
    SignalHook {
        signal: Name,
        pre_cancel: Option<String>,
        body: Vec<BuildStmtId>,
        slots: Vec<LoweredTopLevelSlot>,
        slot_count: usize,
        span: Span,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LoweredModuleExportBinding {
    Semantic(LoweredBindingIdentity),
    Encoded(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LoweredModuleExport {
    Value {
        name: Name,
        binding: LoweredModuleExportBinding,
    },
    Callable {
        kind: crate::sema::types::CallableKind,
        name: Name,
        function_namespace: Name,
    },
    GenericCallable {
        kind: crate::sema::types::CallableKind,
        name: Name,
        function_namespace: Name,
    },
}

#[derive(Clone, Debug)]
struct LoweredTopLevelSlot {
    name: Name,
    slot: usize,
    kind: LoweredType,
    checked_type: Option<Type>,
    binding_identity: Option<LoweredBindingIdentity>,
    runtime_identity: Option<Arc<RuntimeBindingIdentity>>,
    mutable: bool,
    use_span: Option<Span>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LoweredBindingIdentity {
    id: BindingId,
    name: Name,
    span: Span,
    owner: Option<Name>,
    built_in: bool,
    exported: bool,
}

struct RootBinding {
    identity: Arc<RuntimeBindingIdentity>,
    kind: LoweredType,
    index: usize,
    keys_revision: u64,
    write_revision: u64,
    /// Whether the value came back from a call it was handed to, and still has
    /// to be put in stored form once the script step ends.
    unsettled: bool,
}

impl RootBinding {
    fn track(
        bindings: &mut Vec<Option<Self>>, slot: &LoweredTopLevelSlot,
        identity: &Arc<RuntimeBindingIdentity>, store: &BindingStore, keys_revision: u64,
    ) {
        if bindings.len() <= slot.slot { bindings.resize_with(slot.slot + 1, || None); }
        let (index, _, stored) = store.get_full(identity.as_ref()).expect("hydrated mutable root binding exists");
        bindings[slot.slot] = Some(Self {
            identity: Arc::clone(identity),
            kind: slot.kind,
            index,
            keys_revision,
            write_revision: stored.revision,
            unsettled: false,
        });
    }

    fn store_index(&mut self, store: &BindingStore, keys_revision: u64) -> Option<usize> {
        if self.keys_revision != keys_revision {
            self.index = store.get_index_of(self.identity.as_ref())?;
            self.keys_revision = keys_revision;
        }
        Some(self.index)
    }
}

/// The script variables the running frame reads and writes through its slots.
/// The binding store owns their values and each slot shares one: a write goes to
/// the store with the slot, and a slot is reloaded once the store has moved on.
/// The frame is a script step, a signal hook, or a function that captures a
/// `var`. Calls nest, and only the table of the running frame's slots applies.
struct IndexedRootSlots {
    address: usize,
    scope_revision: u64,
    bindings: Vec<Option<RootBinding>>,
    faults: Vec<(usize, RootRefreshFault)>,
    caller: Option<Box<IndexedRootSlots>>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum RootRefreshFault {
    Missing,
    WrongType { revision: u64, actual: &'static str },
}

impl RootRefreshFault {
    fn error(self, binding: &RootBinding, span: Span) -> RuntimeError {
        let mut error = match self {
            Self::Missing => RuntimeError::new("unknown-name", binding.identity.name.to_string()),
            Self::WrongType { actual, .. } => RuntimeError::new("type-error", format!(
                "driver binding `{}` no longer matches its checked type (found {actual})", binding.identity.name)),
        }.with_span(span);
        error.root_refresh_fault = true;
        error
    }
}

impl IndexedRootSlots {
    fn clear_fault(&mut self, slot: usize) {
        if !self.faults.is_empty() { self.faults.retain(|&(index, _)| index != slot); }
    }

    fn fault(&self, span: Span) -> Option<RuntimeError> {
        let &(slot, reason) = self.faults.first()?;
        Some(reason.error(self.bindings[slot].as_ref().expect("only tracked bindings have refresh faults"), span))
    }
}

#[derive(Clone, Debug)]
struct LoweredTopLevelBinding {
    kind: LoweredType,
    checked: Option<Type>,
    binding_identity: Option<LoweredBindingIdentity>,
    mutable: bool,
    slot: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LoweredTypeCheck {
    schema: Option<Arc<require::PreparedSchema>>,
    ty: Arc<Type>,
    name: Arc<str>,
}

#[derive(Clone, Debug, PartialEq)]
struct LoweredRecordConstructorTemplate {
    schema: Arc<crate::sema::constants::RecordConstructorTemplate>,
    defaults: BTreeMap<Name, LoweredValue>,
}

#[derive(Clone, Debug, PartialEq)]
struct LoweredRecordConstructor {
    schema: crate::sema::constants::SchemaExpectation<crate::sema::schemes::SchemeType>,
    template: Arc<LoweredRecordConstructorTemplate>,
    defaults: Arc<[Name]>,
}

#[derive(Clone, Debug, PartialEq)]
enum LoweredValueCheck {
    MembershipKey(u32),
    MapKey(u32),
    FatalUIntKey,
    Ground(LoweredTypeCheck),
    RecordConstructor(Arc<LoweredRecordConstructor>),
    Materialization(Arc<crate::sema::value_materialization::ValueMaterialization<
        crate::sema::schemes::SchemeType,
        crate::sema::schemes::CallInstantiation,
    >>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
enum DeferKind {
    Always,
    OnError,
    ManagedRelease,
}

impl DeferKind {
    const INDEX_BITS: u32 = 30;
    const INDEX_LIMIT: u32 = 1 << Self::INDEX_BITS;

    fn from_encoded(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::Always),
            1 => Some(Self::OnError),
            2 => Some(Self::ManagedRelease),
            _ => None,
        }
    }

    fn for_error(on_error: bool) -> Self {
        if on_error { Self::OnError } else { Self::Always }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LoweredReturnKind {
    Plain(LoweredType),
    Result(LoweredType),
    /// A declared `Result[T, E]?`: the function returns `null`, an `Ok`, or
    /// an `Err` as the value it is. An `Err` here is data the caller asked
    /// for, not a failure of the call.
    OptionalResult,
    QuantifiedResult,
    Erased,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LoweredParamKind {
    Typed(LoweredType),
    Erased,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LoweredType {
    Any,
    Unit,
    Int,
    Float,
    Duration,
    Bool,
    Str,
    Bytes,
    Digest,
    FsTree,
    Regex,
    Status,
    Path,
    Command,
    ProcessHandle,
    NetJob,
    FsRoot,
    FsFile,
    SharedMap,
    FsLock,
    SshSession,
    SqliteDb,
    TcpListener,
    TcpConnection,
    UdpSocket,
    HttpStream,
    Http2Connection,
    Stream,
    Function(CallableKind),
    SchemeCallable,
    Error,
    Record,
    Module,
    List,
    Map,
    Tag,
    Result,
    Set,
}

pub(in crate::runtime::eval) fn driver_annotation_requires_validation(
    runtime_type: LoweredType,
    annotation: &Type,
) -> bool {
    if *annotation == Type::Any { return false; }
    matches!(
        runtime_type,
        LoweredType::Error
            | LoweredType::Record
            | LoweredType::Module
            | LoweredType::List
            | LoweredType::Stream
            | LoweredType::Map
            | LoweredType::Set
            | LoweredType::Tag
            | LoweredType::Result
            | LoweredType::Any
    ) || annotation.has_unsigned_constraint()
        || annotation.validated().is_some()
}

type LoweredParamNames = SmallVec<[Name; 4]>;
type LoweredParamKinds = SmallVec<[LoweredParamKind; 4]>;
type LoweredParamChecks = SmallVec<[Option<LoweredTypeCheck>; 4]>;
type LoweredParamRest = SmallVec<[bool; 4]>;
type LoweredParamDefaults = SmallVec<[Option<LoweredValue>; 4]>;
type LoweredTopLevelSlots = SmallVec<[LoweredTopLevelSlot; 4]>;
type BuildPatternIdSlots = SmallVec<[Option<usize>; 2]>;
type LoweredCompFields = SmallVec<[(Name, Box<LoweredCompTarget>, Span); 4]>;

#[derive(Clone, Debug)]
enum LoweredCompTarget {
    Discard,
    Slot(usize),
    Record { fields: LoweredCompFields },
}

#[derive(Clone, Debug)]
enum LoweredCompQualifier {
    For {
        target: Box<LoweredCompTarget>,
        iter: BuildExprId,
        span: Span,
    },
    If {
        condition: BuildExprId,
        span: Span,
    },
}

#[derive(Clone, Debug)]
struct LoweredCompQualifiers(Vec<LoweredCompQualifier>);

#[derive(Clone, Debug)]
enum LoweredRecordEntry {
    Field(Name, BuildExprId),
    Spread(BuildExprId),
}

/// Static replacement paths retain RHS expressions in source order.
#[derive(Clone, Debug)]
struct LoweredRecordUpdates(Vec<(Vec<Name>, BuildExprId, Span)>);

#[derive(Clone, Debug)]
struct LoweredProcessCommandArgv {
    target: BuildExprId,
    argv: BuildExprId,
    cwd: Option<BuildExprId>,
    env: Option<BuildExprId>,
    stdin: Option<BuildExprId>,
    stdout: Option<BuildExprId>,
    stderr: Option<BuildExprId>,
    stdout_append: Option<BuildExprId>,
    stderr_append: Option<BuildExprId>,
    timeout: Option<BuildExprId>,
    detach: Option<BuildExprId>,
    new_session: Option<BuildExprId>,
    ignore_hup: Option<BuildExprId>,
    cpu_max: Option<BuildExprId>,
    accept: Option<BuildExprId>,
    same_group: Option<BuildExprId>,
    env_clear: Option<BuildExprId>,
    span: Span,
}

#[derive(Clone, Debug)]
struct LoweredRunCapture {
    kind: RunKind,
    operands: LoweredRunOperands,
    // For Plain/Status run *values* with `?`, propagation is handled inside
    // eval_lowered_run_capture (Break on RunError, pass Status through),
    // because a Plain run yields a bare Status on success — not a Result the
    // external `Try` wrapper could unwrap. Capture kinds keep the external
    // Try and leave this false.
    propagate: bool,
    assert_success: bool,
    span: Span,
}

#[derive(Clone, Debug)]
struct LoweredSpawnRun {
    operands: LoweredRunOperands,
    span: Span,
}

#[derive(Clone, Debug)]
enum LoweredAssignStep {
    Field(Name),
    Index(BuildExprId),
    IndexStore(BuildExprId, u32),
    CompoundOperation(u32),
    StoreValue(u32),
}

#[derive(Clone, Debug)]
struct LoweredAssignPath(Vec<LoweredAssignStep>);







enum StmtFlow {
    None,
    Value(LoweredValue),
    Return(LoweredValue),
    Propagate(LoweredValue),
    Break(Option<LoweredValue>),
    Continue,
}

/// How far from the end of a list an index written as a negative literal
/// reads: 1 is the last item. It is never zero, which would name the item
/// one past the end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EndDistance(std::num::NonZeroU32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IndexOperand<I> {
    Ordinary(I),
    NegativeLiteral(EndDistance),
}

impl<I> IndexOperand<I> {
    fn ordinary(self) -> Option<I> {
        match self { Self::Ordinary(value) => Some(value), Self::NegativeLiteral(_) => None }
    }
}

impl EndDistance {
    fn new(distance: u32) -> Option<Self> {
        std::num::NonZeroU32::new(distance).map(Self)
    }

    fn get(self) -> usize {
        self.0.get() as usize
    }
}



#[derive(Clone, Debug)]
enum LoweredCallArg {
    /// A checked omitted slot selects the prepared callable's lexical default.
    Default(usize),
    Single(BuildExprId),
    Splice(BuildExprId),
}

#[derive(Clone, Debug)]
struct LoweredRunArg {
    kind: LoweredRunArgKind,
    span: Span,
}

#[derive(Clone, Debug)]
enum LoweredRunArgKind {
    Single(BuildExprId),
    SingleOrSplice(BuildExprId),
    Splice(BuildExprId),
}

#[derive(Clone, Debug)]
struct LoweredRunPipelineSegment {
    #[allow(dead_code)]
    kind: RunKind,
    operands: LoweredRunOperands,
}

#[derive(Clone, Debug)]
struct LoweredRunOperands {
    options: Vec<LoweredRunOption>,
    env: Vec<LoweredRunEnv>,
    target: LoweredRunArg,
    tail: Vec<LoweredRunTailOperand>,
}

#[derive(Clone, Debug)]
enum LoweredRunOption {
    Timeout(BuildExprId),
    CpuMax(BuildExprId),
    Accept(BuildExprId),
}

#[derive(Clone, Debug)]
enum LoweredRunTailOperand {
    Argument(LoweredRunArg),
    Redirection(LoweredRunRedirection),
}

#[derive(Clone, Debug)]
struct LoweredRunEnv {
    name: Name,
    value: LoweredRunArg,
}

#[derive(Clone, Debug)]
struct LoweredRunRedirection {
    kind: RedirectionKind,
    target: LoweredRunArg,
    span: Span,
}

#[derive(Clone, Debug)]
enum LoweredFmtPart {
    Text(Arc<str>),
    Expr(BuildExprId, Span, Option<FormatSpec>),
}

/// The aggregation a `reduce-by --sum|--min|--max` applies to the per-key
/// `value` produced by its block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReduceByOp {
    Sum,
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LoweredStrPredicate {
    StartsWith,
    EndsWith,
}

impl LoweredStrPredicate {
    fn method_name(self) -> &'static str {
        match self { Self::StartsWith => "starts_with", Self::EndsWith => "ends_with" }
    }
}

#[derive(Clone, Debug)]
enum ScanCondition {
    TrimEmpty,
    TrimStartsWith(Vec<u8>),
    StartsWith(Vec<u8>),
}

#[derive(Clone, Debug)]
struct ScanCheck {
    condition: ScanCondition,
    counter_slot: usize,
}

#[derive(Clone, Debug)]
struct ScanBytes {
    line_slot: usize,
    block_depth_slot: usize,
    code_seen_slot: usize,
    comment_seen_slot: usize,
    in_string_slot: usize,
    string_delim_slot: usize,
    escaped_slot: usize,
    span: Span,
}

#[derive(Clone, Debug)]
enum LoweredErrorExpr {
    Structured {
        family: String,
        family_identity: String,
        variant: String,
        fields: Vec<(Arc<str>, BuildExprId)>,
        facets: Vec<Name>,
    },
}

#[derive(Clone, Debug)]
struct LoweredStrView {
    text: Arc<str>,
    start: u32,
    end: u32,
}

impl LoweredStrView {
    fn try_new(text: Arc<str>, start: usize, end: usize) -> Option<Self> {
        debug_assert!(start <= end);
        debug_assert!(text.is_char_boundary(start));
        debug_assert!(text.is_char_boundary(end));
        let start = u32::try_from(start).ok()?;
        let end = u32::try_from(end).ok()?;
        Some(Self { text, start, end })
    }

    fn start(&self) -> usize {
        self.start as usize
    }

    fn end(&self) -> usize {
        self.end as usize
    }

    fn as_str(&self) -> &str {
        &self.text[self.start()..self.end()]
    }

    fn into_arc(self) -> Arc<str> {
        self.as_str().into()
    }
}

fn lowered_str_view_value(text: Arc<str>, start: usize, end: usize) -> LoweredValue {
    match LoweredStrView::try_new(text.clone(), start, end) {
        Some(view) => LoweredValue::StrView(view),
        None => LoweredValue::Str(Arc::from(&text[start..end])),
    }
}

fn assign_lowered_str_view(slot: &mut LoweredValue, text: &Arc<str>, start: usize, end: usize) {
    match slot {
        LoweredValue::StrView(view)
            if Arc::ptr_eq(&view.text, text)
                && let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) =>
        {
            debug_assert!(start <= end);
            debug_assert!(text.is_char_boundary(start as usize));
            debug_assert!(text.is_char_boundary(end as usize));
            view.start = start;
            view.end = end;
        }
        _ => {
            *slot = lowered_str_view_value(text.clone(), start, end);
        }
    }
}

#[derive(Clone, Debug)]
struct LoweredBytesView {
    bytes: SharedBytes,
    start: u32,
    end: u32,
}

impl LoweredBytesView {
    fn try_new(bytes: SharedBytes, start: usize, end: usize) -> Option<Self> {
        debug_assert!(start <= end);
        debug_assert!(end <= bytes.len());
        let start = u32::try_from(start).ok()?;
        let end = u32::try_from(end).ok()?;
        Some(Self { bytes, start, end })
    }

    fn start(&self) -> usize {
        self.start as usize
    }

    fn end(&self) -> usize {
        self.end as usize
    }

    fn as_slice(&self) -> &[u8] {
        &self.bytes[self.start()..self.end()]
    }
}

fn lowered_bytes_view_value(bytes: SharedBytes, start: usize, end: usize) -> LoweredValue {
    match LoweredBytesView::try_new(bytes.clone(), start, end) {
        Some(view) => LoweredValue::BytesView(view),
        None => LoweredValue::Bytes(bytes[start..end].into()),
    }
}

fn assign_lowered_bytes_view(slot: &mut LoweredValue, bytes: &SharedBytes, start: usize, end: usize) {
    match slot {
        LoweredValue::BytesView(view)
            if view.bytes.as_ptr() == bytes.as_ptr()
                && let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) =>
        {
            debug_assert!(start <= end);
            debug_assert!((end as usize) <= bytes.len());
            view.start = start;
            view.end = end;
        }
        _ => {
            *slot = lowered_bytes_view_value(bytes.clone(), start, end);
        }
    }
}

pub(crate) struct RetainedLoweredValue<'a>(&'a LoweredValue);

impl<'a> RetainedLoweredValue<'a> {
    pub(in crate::runtime::eval) fn new(value: &'a LoweredValue) -> Self { Self(value) }
    fn value(&self) -> &'a LoweredValue { self.0 }
}

pub(crate) enum RetainedValueRef<'a> {
    Lowered(RetainedLoweredValue<'a>),
    Runtime(&'a Value),
    Stream(&'a StreamValue),
}

pub(in crate::runtime::eval) fn visit_retained_lowered_value(
    value: &LoweredValue,
    visitor: &mut dyn for<'a> FnMut(RetainedValueRef<'a>),
) {
    visitor(RetainedValueRef::Lowered(RetainedLoweredValue::new(value)));
}

pub(in crate::runtime::eval) fn visit_retained_lowered_values<'value>(
    values: impl IntoIterator<Item = &'value LoweredValue>,
    visitor: &mut dyn for<'retained> FnMut(RetainedValueRef<'retained>),
) {
    for value in values {
        visit_retained_lowered_value(value, visitor);
    }
}

fn stream_return_item(mut ty: &Type) -> Option<&Type> {
    loop {
        match ty {
            Type::Stream(item) => return Some(item),
            Type::Result(ok, _) | Type::Optional(ok) => ty = ok,
            _ => return None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum PreparedStreamOrigin {
    Function(usize),
    Expression { owner: u32, instruction: u32 },
}

pub(super) struct PreparedStreamContract {
    program: Arc<FullProgram>,
    origin: PreparedStreamOrigin,
    invocation: indexed::full::PreparedInvocationBindings,
}

impl std::fmt::Debug for PreparedStreamContract {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("PreparedStreamContract").field(&self.origin).finish()
    }
}

impl PreparedStreamContract {
    fn matches(&self, expected: &Type) -> Result<bool, indexed::IrVerifyError> {
        let item = self.program.stream_origin_item_type(self.origin, &self.invocation)?;
        Ok(!item.any_flows_to_concrete(expected) && item.matches_stored(expected))
    }

    fn attach(self: &Arc<Self>, value: &mut LoweredValue, span: Span) -> Result<(), RuntimeError> {
        match value {
            LoweredValue::Stream(stream) => {
                let expected = self.program.stream_origin_item_type(self.origin, &self.invocation)
                    .map_err(|error| lowered_run::indexed_run::indexed_error(error, span))?;
                if let Some(actual) = &stream.contract {
                    if !actual.matches(&expected).map_err(|error| lowered_run::indexed_run::indexed_error(error, span))? {
                        return Err(RuntimeError::new("indexed-ir", "stream factory return disagrees with its actual producer").with_span(span));
                    }
                } else { stream.contract = Some(Arc::clone(self)); }
                Ok(())
            }
            LoweredValue::ResultOk(value) => self.attach(value, span),
            LoweredValue::ResultErr(_) | LoweredValue::Null => Ok(()),
            _ => Err(RuntimeError::new("indexed-ir", "stream factory did not return its checked stream envelope").with_span(span)),
        }
    }
}

#[derive(Clone)]
pub(super) struct PreparedCallable {
    program: Arc<FullProgram>,
    function: LoweredFunctionKey,
    kind: CallableKind,
    state: PreparedCallableState,
    pub(in crate::runtime) binding_lease: Option<crate::runtime::value::CallableBindingLease>,
    pub(in crate::runtime) declaration: Option<(u64, crate::runtime::value::FunctionName)>,
}

#[derive(Clone)]
enum PreparedCallableState { Instance(indexed::full::PreparedInvocationBindings), SchemeValue(u32) }

impl PreparedCallable {
    pub(in crate::runtime) fn kind(&self) -> CallableKind { self.kind }
    fn applications(&self) -> Option<&indexed::full::PreparedInvocationBindings> { match &self.state { PreparedCallableState::Instance(bindings) => Some(bindings), PreparedCallableState::SchemeValue(_) => None } }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DenseOptInts {
    values: Vec<i64>,
    present: Vec<u64>,
}

impl DenseOptInts {
    fn len(&self) -> usize { self.values.len() }
    fn is_present(&self, index: usize) -> bool {
        self.present.get(index / 64).is_some_and(|word| word & (1u64 << (index % 64)) != 0)
    }
    fn set_present(&mut self, index: usize, present: bool) {
        if self.present.len() <= index / 64 { self.present.resize(index / 64 + 1, 0); }
        let mask = 1u64 << (index % 64);
        if present { self.present[index / 64] |= mask; } else { self.present[index / 64] &= !mask; }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DenseBools {
    len: usize,
    bits: Vec<u64>,
}

impl DenseBools {
    fn len(&self) -> usize { self.len }
    fn get(&self, index: usize) -> Option<bool> {
        (index < self.len).then(|| self.bits[index / 64] & (1u64 << (index % 64)) != 0)
    }
    fn set(&mut self, index: usize, value: bool) {
        let mask = 1u64 << (index % 64);
        if value { self.bits[index / 64] |= mask; } else { self.bits[index / 64] &= !mask; }
    }
    fn push(&mut self, value: bool) {
        let index = self.len;
        if self.bits.len() <= index / 64 { self.bits.push(0); }
        self.len += 1;
        self.set(index, value);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum DenseList {
    Ints(Arc<Vec<i64>>),
    OptInts(Arc<DenseOptInts>),
    Bools(Arc<DenseBools>),
}

impl DenseList {
    fn len(&self) -> usize {
        match self { Self::Ints(values) => values.len(), Self::OptInts(values) => values.len(), Self::Bools(values) => values.len() }
    }

    fn has_null(&self) -> bool {
        match self {
            Self::Ints(_) | Self::Bools(_) => false,
            Self::OptInts(values) => (0..values.len()).any(|index| !values.is_present(index)),
        }
    }

    /// Whether any element is an integer rather than null. A dense list of
    /// only nulls fits any `List[T?]`, not just `List[Int?]`.
    fn has_int(&self) -> bool {
        match self {
            Self::Ints(values) => !values.is_empty(),
            Self::OptInts(values) => (0..values.len()).any(|index| values.is_present(index)),
            Self::Bools(_) => false,
        }
    }

    fn has_bool(&self) -> bool {
        matches!(self, Self::Bools(values) if values.len() > 0)
    }

    fn get(&self, index: usize) -> Option<LoweredValue> {
        match self {
            Self::Ints(values) => values.get(index).map(|value| LoweredValue::Int(*value)),
            Self::OptInts(values) => {
                if index >= values.len() { return None; }
                Some(if values.is_present(index) { LoweredValue::Int(values.values[index]) } else { LoweredValue::Null })
            }
            Self::Bools(values) => values.get(index).map(LoweredValue::Bool),
        }
    }

    fn to_values(&self) -> Vec<LoweredValue> {
        (0..self.len()).map(|index| self.get(index).expect("dense list index in range")).collect()
    }

    fn from_list_items(items: Vec<LoweredValue>) -> Result<Self, Vec<LoweredValue>> {
        if items.iter().any(|item| matches!(item, LoweredValue::Bool(_))) {
            if !items.iter().all(|item| matches!(item, LoweredValue::Bool(_))) {
                return Err(items);
            }
            let mut bits = vec![0u64; items.len().div_ceil(64)];
            for (index, item) in items.iter().enumerate() {
                if matches!(item, LoweredValue::Bool(true)) {
                    bits[index / 64] |= 1u64 << (index % 64);
                }
            }
            return Ok(Self::Bools(Arc::new(DenseBools { len: items.len(), bits })));
        }
        if items
            .iter()
            .any(|item| !matches!(item, LoweredValue::Int(_) | LoweredValue::Null))
        {
            return Err(items);
        }
        let mut ints = Vec::with_capacity(items.len());
        let mut any_null = false;
        for item in &items {
            match item {
                LoweredValue::Int(value) => ints.push(*value),
                LoweredValue::Null => { any_null = true; ints.push(0); }
                _ => return Err(items),
            }
        }
        if any_null {
            let mut present = vec![0u64; items.len().div_ceil(64)];
            for (index, item) in items.iter().enumerate() {
                if matches!(item, LoweredValue::Int(_)) { present[index / 64] |= 1u64 << (index % 64); }
            }
            Ok(Self::OptInts(Arc::new(DenseOptInts { values: ints, present })))
        } else {
            Ok(Self::Ints(Arc::new(ints)))
        }
    }

    fn shares_backing(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ints(left), Self::Ints(right)) => Arc::ptr_eq(left, right),
            (Self::OptInts(left), Self::OptInts(right)) => Arc::ptr_eq(left, right),
            (Self::Bools(left), Self::Bools(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }

    fn retained_bytes(&self) -> u64 {
        match self {
            Self::Ints(values) => (values.len() * std::mem::size_of::<i64>()) as u64,
            Self::OptInts(values) => (values.values.len() * std::mem::size_of::<i64>() + values.present.len() * 8) as u64,
            Self::Bools(values) => (values.bits.len() * std::mem::size_of::<u64>()) as u64,
        }
    }

    fn slice(&self, start: usize, end: usize) -> Self {
        match self {
            Self::Ints(values) => Self::Ints(Arc::new(values[start..end].to_vec())),
            Self::OptInts(values) => {
                let mut present = vec![0u64; (end - start).div_ceil(64)];
                for index in start..end {
                    if values.is_present(index) { present[(index - start) / 64] |= 1u64 << ((index - start) % 64); }
                }
                Self::OptInts(Arc::new(DenseOptInts { values: values.values[start..end].to_vec(), present }))
            }
            Self::Bools(values) => {
                let mut bits = vec![0u64; (end - start).div_ceil(64)];
                for index in start..end {
                    if values.get(index) == Some(true) { bits[(index - start) / 64] |= 1u64 << ((index - start) % 64); }
                }
                Self::Bools(Arc::new(DenseBools { len: end - start, bits }))
            }
        }
    }

    fn push_scalar(&mut self, value: LoweredValue) -> Result<(), LoweredValue> {
        match self {
            Self::Ints(_) => match value {
                LoweredValue::Int(number) => {
                    if let Self::Ints(values) = self { Arc::make_mut(values).push(number); }
                    Ok(())
                }
                LoweredValue::Null => {
                    let old = std::mem::replace(self, Self::Ints(Arc::new(Vec::new())));
                    let Self::Ints(values) = old else { unreachable!("dense ints") };
                    let mut raw = match Arc::try_unwrap(values) { Ok(raw) => raw, Err(values) => (*values).clone() };
                    let mut present = vec![0u64; (raw.len() + 1).div_ceil(64)];
                    for index in 0..raw.len() { present[index / 64] |= 1u64 << (index % 64); }
                    raw.push(0);
                    *self = Self::OptInts(Arc::new(DenseOptInts { values: raw, present }));
                    Ok(())
                }
                other => Err(other),
            },
            Self::OptInts(values) => match value {
                LoweredValue::Int(number) => {
                    let values = Arc::make_mut(values);
                    let index = values.values.len();
                    values.values.push(number);
                    values.set_present(index, true);
                    Ok(())
                }
                LoweredValue::Null => {
                    let values = Arc::make_mut(values);
                    let index = values.values.len();
                    values.values.push(0);
                    values.set_present(index, false);
                    Ok(())
                }
                other => Err(other),
            },
            Self::Bools(values) => match value {
                LoweredValue::Bool(flag) => { Arc::make_mut(values).push(flag); Ok(()) }
                other => Err(other),
            },
        }
    }

    fn assign(&mut self, index: usize, value: &LoweredValue) -> Result<(), ()> {
        match self {
            Self::Ints(values) => match value {
                LoweredValue::Int(new) => { Arc::make_mut(values)[index] = *new; Ok(()) }
                _ => Err(()),
            },
            Self::OptInts(values) => {
                let new = match value {
                    LoweredValue::Int(new) => Some(*new),
                    LoweredValue::Null => None,
                    _ => return Err(()),
                };
                let values = Arc::make_mut(values);
                if let Some(new) = new { values.values[index] = new; }
                values.set_present(index, new.is_some());
                Ok(())
            }
            Self::Bools(values) => match value {
                LoweredValue::Bool(flag) => { Arc::make_mut(values).set(index, *flag); Ok(()) }
                _ => Err(()),
            },
        }
    }
}

/// Record fields in `Name` order or insertion order, held in one allocation.
pub(in crate::runtime::eval) type RecordFields = Arc<[(Name, LoweredValue)]>;

// Empty containers share one allocation per thread: every holder of an empty
// container sees no entries, and copy-on-write keeps them isolated if one is
// later mutated, so no holder can observe the sharing.
thread_local! {
    static EMPTY_SHARED_LIST: Arc<Vec<LoweredValue>> = Arc::new(Vec::new());
    static EMPTY_RECORD_FIELDS: RecordFields = Arc::from(Vec::<(Name, LoweredValue)>::new());
    static EMPTY_MAP: Arc<BTreeMap<MapKey, LoweredValue>> = Arc::new(BTreeMap::new());
}

pub(in crate::runtime::eval) fn empty_shared_list() -> Arc<Vec<LoweredValue>> {
    EMPTY_SHARED_LIST.with(Arc::clone)
}

pub(in crate::runtime::eval) fn empty_record_fields() -> RecordFields {
    EMPTY_RECORD_FIELDS.with(Arc::clone)
}

pub(in crate::runtime::eval) fn empty_map() -> Arc<BTreeMap<MapKey, LoweredValue>> {
    EMPTY_MAP.with(Arc::clone)
}

/// An owned field sequence while a record is being assembled. Small records
/// stay on the stack until the single shared allocation is created.
pub(in crate::runtime::eval) const RECORD_FIELD_BUFFER_INLINE: usize = 16;
pub(in crate::runtime::eval) type RecordFieldBuffer = SmallVec<[(Name, LoweredValue); 16]>;

/// Enum payload fields: up to three fields live in the tag's own allocation.
pub(in crate::runtime::eval) type LoweredTagFields = SmallVec<[LoweredValue; 3]>;

/// Moves an owned field sequence into one shared slice allocation.
pub(in crate::runtime::eval) fn record_fields_from_iter<I>(fields: I) -> RecordFields
where
    I: IntoIterator<Item = (Name, LoweredValue)>,
    I::IntoIter: ExactSizeIterator,
{
    let mut source = fields.into_iter();
    let len = source.len();
    if len == 0 {
        return empty_record_fields();
    }
    let mut target = Arc::<[(Name, LoweredValue)]>::new_uninit_slice(len);
    {
        let slice = Arc::get_mut(&mut target).expect("new Arc has no aliases");
        for slot in slice.iter_mut() {
            let Some(value) = source.next() else {
                panic!("record field iterator ended before its declared length");
            };
            slot.write(value);
        }
    }
    assert!(source.next().is_none(), "record field iterator exceeded its declared length");
    // SAFETY: structure(none): reads no prepared IR; every slot was initialized above, so the whole slice is initialized.
    unsafe { target.assume_init() }
}

#[inline]
pub(in crate::runtime::eval) fn record_fields_from_vec(fields: Vec<(Name, LoweredValue)>) -> RecordFields {
    record_fields_from_iter(fields)
}

#[derive(Clone, Debug)]
enum LoweredValue {
    // This private marker survives argument binding only until callee entry.
    OmittedArgument,
    Null,
    Unit,
    Int(i64),
    Float(FloatValue),
    Duration(DurationValue),
    Bool(bool),
    Str(Arc<str>),
    StrView(LoweredStrView),
    Bytes(SharedBytes),
    BytesView(LoweredBytesView),
    Digest(Box<DigestValue>),
    FsTree(crate::runtime::value::FsTreeValue),
    Regex(Box<RegexValue>),
    Status(Box<ProcessStatus>),
    Path(PathValue),
    EnvPathList(EnvPathListSnapshot),
    FsEntry(crate::runtime::value::FsEntryValue),
    Command(Box<CommandPlan>),
    ProcessHandle(Box<ProcessHandleValue>),
    NetJob(Box<NetJobValue>),
    FsRoot(FsRootValue),
    FsFile(FsFileValue),
    SharedMap(SharedMapValue),
    FsLock(Box<FsLockValue>),
    SshSession(SshSessionValue),
    SqliteDb(SqliteDbValue),
    NetSocket(Box<NetSocketValue>),
    Stream(Box<StreamValue>),
    Callable(CallableValue),
    Error(Box<Value>),
    // Container payloads are shareable: reading a slot is a pointer bump
    // rather than a copy of every entry, and a mutation copies only when the
    // value is still shared (`Arc::make_mut`), which is what keeps value
    // semantics. `List`/`SharedList` already work this way.
    Record(Arc<BTreeMap<Arc<str>, LoweredValue>>),
    RecordVec(RecordFields),
    Stats {
        blanks: i64,
        code: i64,
        comments: i64,
    },
    StatsBlob(Box<LoweredStatsValue>),
    Module(Arc<BTreeMap<Arc<str>, LoweredValue>>),
    List(Vec<LoweredValue>),
    SharedList(Arc<Vec<LoweredValue>>),
    DenseList(DenseList),
    Map(Arc<BTreeMap<MapKey, LoweredValue>>),
    Set(Arc<BTreeSet<MapKey>>),
    Tag(Arc<LoweredTagValue>),
    ResultOk(Box<LoweredValue>),
    ResultErr(Box<Value>),
    UnavailableBinding,
}

type MethodArgs = SmallVec<[LoweredValue; 4]>;

fn retained_bytes(value: &LoweredValue, seen: &mut rustc_hash::FxHashSet<usize>) -> u64 {
    fn arc<T: ?Sized>(value: &Arc<T>, seen: &mut rustc_hash::FxHashSet<usize>) -> bool {
        seen.insert(Arc::as_ptr(value) as *const () as usize)
    }
    fn key(value: &MapKey, seen: &mut rustc_hash::FxHashSet<usize>) -> u64 {
        match value {
            MapKey::Str(s) if arc(s, seen) => s.len() as u64,
            MapKey::Bytes(s) | MapKey::Path(s) if arc(s, seen) => s.len() as u64,
            _ => 0,
        }
    }
    match value {
        LoweredValue::Str(s) if arc(s, seen) => s.len() as u64,
        LoweredValue::StrView(s) if arc(&s.text, seen) => s.text.len() as u64,
        LoweredValue::Bytes(s) if seen.insert(s.as_ptr() as usize) => s.len() as u64,
        LoweredValue::BytesView(s) if seen.insert(s.bytes.as_ptr() as usize) => s.bytes.len() as u64,
        LoweredValue::Path(p) => p.bytes.capacity() as u64,
        LoweredValue::List(v) => (v.capacity() * std::mem::size_of::<LoweredValue>()) as u64 + v.iter().map(|v| retained_bytes(v, seen)).sum::<u64>(),
        LoweredValue::SharedList(v) if arc(v, seen) => (v.capacity() * std::mem::size_of::<LoweredValue>()) as u64 + v.iter().map(|v| retained_bytes(v, seen)).sum::<u64>(),
        LoweredValue::DenseList(v) => v.retained_bytes(),
        LoweredValue::Record(v) | LoweredValue::Module(v) if arc(v, seen) => v.iter().map(|(k, v)| (std::mem::size_of::<(Arc<str>, LoweredValue)>() as u64) + if arc(k, seen) { k.len() as u64 } else { 0 } + retained_bytes(v, seen)).sum(),
        LoweredValue::RecordVec(v) if arc(v, seen) => (v.len() * std::mem::size_of::<(Name, LoweredValue)>()) as u64 + v.iter().map(|(_, v)| retained_bytes(v, seen)).sum::<u64>(),
        LoweredValue::Map(v) if arc(v, seen) => v.iter().map(|(k, v)| std::mem::size_of::<(MapKey, LoweredValue)>() as u64 + key(k, seen) + retained_bytes(v, seen)).sum(),
        LoweredValue::Set(v) if arc(v, seen) => v.iter().map(|k| std::mem::size_of::<MapKey>() as u64 + key(k, seen)).sum(),
        LoweredValue::Tag(v) if arc(v, seen) => std::mem::size_of::<LoweredTagValue>() as u64 + (if v.fields.spilled() { v.fields.capacity() * std::mem::size_of::<LoweredValue>() } else { 0 }) as u64 + if arc(&v.name, seen) { v.name.len() as u64 } else { 0 } + v.fields.iter().map(|v| retained_bytes(v, seen)).sum::<u64>(),
        LoweredValue::ResultOk(v) => std::mem::size_of::<LoweredValue>() as u64 + retained_bytes(v, seen),
        _ => 0,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct LoweredTagValue {
    type_name: Name,
    name: Arc<str>,
    fields: LoweredTagFields,
    wire: Option<Arc<crate::sema::wire_enums::WireEnumMapping>>,
}

const UNIT_TAG_SLOTS: usize = 1024;
const UNIT_TAG_PROBES: usize = 16;

struct UnitTagEntry {
    type_name: Name,
    name: Arc<str>,
    wire: Option<Arc<crate::sema::wire_enums::WireEnumMapping>>,
    value: Arc<LoweredTagValue>,
}

thread_local! {
    static UNIT_TAGS: std::cell::RefCell<[Option<UnitTagEntry>; UNIT_TAG_SLOTS]> =
        const { std::cell::RefCell::new([const { None }; UNIT_TAG_SLOTS]) };
}

fn unit_tag_slot(
    type_name: Name,
    wire: Option<&Arc<crate::sema::wire_enums::WireEnumMapping>>,
    name: &str,
) -> usize {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ u64::from(type_name.symbol().raw());
    for byte in name.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if let Some(wire) = wire {
        hash ^= Arc::as_ptr(wire) as usize as u64;
    }
    (hash as usize) & (UNIT_TAG_SLOTS - 1)
}

/// An enum value without fields. A fieldless variant carries only its type
/// and name, so one shared value serves every construction of it: building
/// one is a reference count bump instead of allocating the tag and its name.
pub(in crate::runtime::eval) fn unit_tag_value(
    type_name: Name,
    wire: Option<&Arc<crate::sema::wire_enums::WireEnumMapping>>,
    name: &str,
) -> LoweredValue {
    let start = unit_tag_slot(type_name, wire, name);
    let matches = |entry: &UnitTagEntry| {
        entry.type_name == type_name
            && entry.name.as_ref() == name
            && match (&entry.wire, wire) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
    };
    let interned = UNIT_TAGS.with_borrow(|cache| {
        for offset in 0..UNIT_TAG_PROBES {
            let slot = (start + offset) & (UNIT_TAG_SLOTS - 1);
            if let Some(entry) = &cache[slot] && matches(entry) {
                return Some(Arc::clone(&entry.value));
            }
        }
        None
    });
    if let Some(value) = interned {
        return LoweredValue::Tag(value);
    }
    let value = Arc::new(LoweredTagValue {
        type_name,
        name: Arc::from(name),
        fields: LoweredTagFields::new(),
        wire: wire.cloned(),
    });
    // Keep the first entry a probe window encounters: cached tags stay cached,
    // and a full window leaves this rare tag uncached rather than evicting one.
    UNIT_TAGS.with_borrow_mut(|cache| {
        for offset in 0..UNIT_TAG_PROBES {
            let slot = (start + offset) & (UNIT_TAG_SLOTS - 1);
            if cache[slot].is_none() {
                cache[slot] = Some(UnitTagEntry {
                    type_name,
                    name: Arc::clone(&value.name),
                    wire: wire.cloned(),
                    value: Arc::clone(&value),
                });
                break;
            }
        }
    });
    LoweredValue::Tag(value)
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::runtime::eval) struct LoweredStatsValue {
    pub(in crate::runtime::eval) blanks: i64,
    pub(in crate::runtime::eval) blobs: BTreeMap<MapKey, LoweredValue>,
    pub(in crate::runtime::eval) code: i64,
    pub(in crate::runtime::eval) comments: i64,
}

impl LoweredStatsValue {
    fn field_value(&self, field: &str) -> Option<LoweredValue> {
        Some(match field {
            "blanks" => LoweredValue::Int(self.blanks),
            "blobs" => LoweredValue::Map(Arc::new(self.blobs.clone())),
            "code" => LoweredValue::Int(self.code),
            "comments" => LoweredValue::Int(self.comments),
            _ => return None,
        })
    }

    pub(in crate::runtime::eval) fn to_record_vec(&self) -> Vec<(Name, LoweredValue)> {
        lowered_stats_to_record_vec(self.blanks, self.blobs.clone(), self.code, self.comments)
    }

    pub(in crate::runtime::eval) fn to_record_map(&self) -> RecordMap {
        RecordMap::from([
            (Arc::from("blanks"), Value::Int(self.blanks)),
            (
                Arc::from("blobs"),
                Value::Map(
                    self.blobs
                        .iter()
                        .map(|(key, value)| (key.clone(), value.clone().into_value()))
                        .collect(),
                ),
            ),
            (Arc::from("code"), Value::Int(self.code)),
            (Arc::from("comments"), Value::Int(self.comments)),
        ])
    }
}

pub(in crate::runtime::eval) fn lowered_stats_field_value(
    stats: &LoweredStatsValue,
    field: &str,
) -> Option<LoweredValue> {
    stats.field_value(field)
}

pub(in crate::runtime::eval) fn lowered_inline_stats_field_value(
    blanks: i64,
    code: i64,
    comments: i64,
    field: &str,
) -> Option<LoweredValue> {
    Some(match field {
        "blanks" => LoweredValue::Int(blanks),
        "blobs" => LoweredValue::Map(Arc::new(BTreeMap::new())),
        "code" => LoweredValue::Int(code),
        "comments" => LoweredValue::Int(comments),
        _ => return None,
    })
}

pub(in crate::runtime::eval) fn lowered_inline_stats_to_record_vec(
    blanks: i64,
    code: i64,
    comments: i64,
) -> Vec<(Name, LoweredValue)> {
    lowered_stats_to_record_vec(blanks, BTreeMap::new(), code, comments)
}

fn lowered_stats_to_record_vec(
    blanks: i64, blobs: BTreeMap<MapKey, LoweredValue>, code: i64, comments: i64,
) -> Vec<(Name, LoweredValue)> {
    vec![
        (Name::intern("blanks"), LoweredValue::Int(blanks)),
        (
            Name::intern("blobs"),
            LoweredValue::Map(Arc::new(blobs)),
        ),
        (Name::intern("code"), LoweredValue::Int(code)),
        (Name::intern("comments"), LoweredValue::Int(comments)),
    ]
}

pub(in crate::runtime::eval) fn lowered_inline_stats_to_record_map(
    blanks: i64,
    code: i64,
    comments: i64,
) -> RecordMap {
    RecordMap::from([
        (Arc::from("blanks"), Value::Int(blanks)),
        (Arc::from("blobs"), Value::Map(BTreeMap::new())),
        (Arc::from("code"), Value::Int(code)),
        (Arc::from("comments"), Value::Int(comments)),
    ])
}

pub(in crate::runtime::eval) fn lowered_record_vec_or_stats(
    record: RecordFields,
) -> LoweredValue {
    if let Some(stats) = lowered_stats_from_record_vec(&record) {
        if stats.blobs.is_empty() {
            return LoweredValue::Stats {
                blanks: stats.blanks,
                code: stats.code,
                comments: stats.comments,
            };
        }
        return LoweredValue::StatsBlob(Box::new(stats));
    }
    LoweredValue::RecordVec(record)
}

fn lowered_stats_from_record_vec(record: &[(Name, LoweredValue)]) -> Option<LoweredStatsValue> {
    if record.len() != 4
        || record[0].0 != "blanks"
        || record[1].0 != "blobs"
        || record[2].0 != "code"
        || record[3].0 != "comments"
    {
        return None;
    }
    let LoweredValue::Int(blanks) = record[0].1 else {
        return None;
    };
    let LoweredValue::Map(blobs) = &record[1].1 else {
        return None;
    };
    let LoweredValue::Int(code) = record[2].1 else {
        return None;
    };
    let LoweredValue::Int(comments) = record[3].1 else {
        return None;
    };
    Some(LoweredStatsValue {
        blanks,
        blobs: crate::runtime::eval::lower::take_shared(blobs.clone()),
        code,
        comments,
    })
}

#[inline]
fn lowered_record_vec_field_index(record: &[(Name, LoweredValue)], field: Name) -> Option<usize> {
    record.iter().position(|(name, _)| *name == field)
}

/// Compact records shorter than this are cheaper to scan than to index.
const RECORD_FIELD_SEARCH_MIN_LEN: usize = 8;

/// Where a [`RecordFieldLookup`] finds the fields of one compact record.
enum RecordFieldSearch {
    /// The fields are strictly ascending by name, so bisection finds them.
    Ascending,
    /// The fields hold another order and are short enough to scan.
    Scan,
    /// The fields hold another order and were indexed once by name.
    Indexed(rustc_hash::FxHashMap<Name, usize>),
}

/// Finds the fields of one compact record by name for a walk that visits a
/// type's field names in `Name` order. A record holding its fields in that
/// order is searched by bisection and one in another order is indexed once
/// here, so checking a wide record costs its own field count instead of a
/// scan per type field.
pub(in crate::runtime::eval) struct RecordFieldLookup<'a> {
    fields: &'a [(Name, LoweredValue)],
    search: RecordFieldSearch,
}

impl<'a> RecordFieldLookup<'a> {
    pub(in crate::runtime::eval) fn new(fields: &'a [(Name, LoweredValue)]) -> Self {
        let ascending = fields.windows(2).all(|pair| pair[0].0 < pair[1].0);
        let search = if ascending {
            RecordFieldSearch::Ascending
        } else if fields.len() < RECORD_FIELD_SEARCH_MIN_LEN {
            RecordFieldSearch::Scan
        } else {
            let mut positions = rustc_hash::FxHashMap::default();
            positions.reserve(fields.len());
            for (index, (name, _)) in fields.iter().enumerate() {
                // A repeated field name keeps its first position, as a scan finds it.
                positions.entry(*name).or_insert(index);
            }
            RecordFieldSearch::Indexed(positions)
        };
        Self { fields, search }
    }

    /// Whether the fields are strictly ascending by name.
    pub(in crate::runtime::eval) fn is_ascending(&self) -> bool {
        matches!(self.search, RecordFieldSearch::Ascending)
    }

    /// The first field named `name`, as `lowered_record_vec_get` finds it.
    #[inline]
    pub(in crate::runtime::eval) fn get(&self, name: Name) -> Option<&'a LoweredValue> {
        let fields = self.fields;
        match &self.search {
            RecordFieldSearch::Ascending => fields
                .binary_search_by_key(&name, |(held, _)| *held)
                .ok()
                .map(|index| &fields[index].1),
            RecordFieldSearch::Scan => fields
                .iter()
                .find(|(held, _)| *held == name)
                .map(|(_, value)| value),
            RecordFieldSearch::Indexed(positions) => {
                positions.get(&name).map(|&index| &fields[index].1)
            }
        }
    }
}

#[inline]
fn lowered_record_vec_get(record: &[(Name, LoweredValue)], field: Name) -> Option<&LoweredValue> {
    lowered_record_vec_field_index(record, field).map(|index| &record[index].1)
}

fn lowered_record_vec_get_mut(
    record: &mut [(Name, LoweredValue)],
    field: Name,
) -> Option<&mut LoweredValue> {
    lowered_record_vec_field_index(record, field).map(|index| &mut record[index].1)
}

pub(in crate::runtime::eval) fn lowered_record_vec_insert(
    record: &mut RecordFields,
    field: Name,
    value: LoweredValue,
) {
    if let Some(index) = record.iter().position(|(name, _)| *name == field) {
        Arc::make_mut(record)[index].1 = value;
    } else {
        let mut fields: Vec<(Name, LoweredValue)> = record.iter().cloned().collect();
        fields.push((field, value));
        fields.sort_unstable_by_key(|left| left.0);
        *record = record_fields_from_vec(fields);
    }
}

fn lowered_record_map_eq_vec_with(
    map: &BTreeMap<Arc<str>, LoweredValue>,
    vec: &[(Name, LoweredValue)],
    equal: impl Fn(&LoweredValue, &LoweredValue) -> bool,
) -> bool {
    map.len() == vec.len()
        && vec.iter().all(|(key, value)| {
            let key_text = key.as_str();
            map.get::<str>(key_text.as_str())
                .is_some_and(|left| equal(left, value))
        })
}

fn lowered_record_map_eq_vec(
    map: &BTreeMap<Arc<str>, LoweredValue>,
    vec: &[(Name, LoweredValue)],
) -> bool {
    lowered_record_map_eq_vec_with(map, vec, |left, right| left == right)
}

fn lowered_record_map_semantically_eq_vec(
    map: &BTreeMap<Arc<str>, LoweredValue>,
    vec: &[(Name, LoweredValue)],
) -> bool {
    lowered_record_map_eq_vec_with(map, vec, lowered_values_semantically_equal)
}

fn lowered_record_map_eq_stats_value_with(
    map: &BTreeMap<Arc<str>, LoweredValue>,
    stats: &LoweredValue,
    equal: impl Fn(&LoweredValue, &LoweredValue) -> bool,
) -> bool {
    map.len() == 4
        && map.get("blanks").is_some_and(|value| {
            lowered_stats_value_field(stats, "blanks").is_some_and(|field| equal(value, &field))
        })
        && map.get("blobs").is_some_and(|value| {
            lowered_stats_value_field(stats, "blobs").is_some_and(|field| equal(value, &field))
        })
        && map.get("code").is_some_and(|value| {
            lowered_stats_value_field(stats, "code").is_some_and(|field| equal(value, &field))
        })
        && map.get("comments").is_some_and(|value| {
            lowered_stats_value_field(stats, "comments").is_some_and(|field| equal(value, &field))
        })
}

fn lowered_record_map_eq_stats_value(
    map: &BTreeMap<Arc<str>, LoweredValue>,
    stats: &LoweredValue,
) -> bool {
    lowered_record_map_eq_stats_value_with(map, stats, |left, right| left == right)
}

fn lowered_record_map_semantically_eq_stats_value(
    map: &BTreeMap<Arc<str>, LoweredValue>,
    stats: &LoweredValue,
) -> bool {
    lowered_record_map_eq_stats_value_with(map, stats, lowered_values_semantically_equal)
}

fn lowered_record_vec_eq_stats_value_with(
    record: &[(Name, LoweredValue)],
    stats: &LoweredValue,
    equal: impl Fn(&LoweredValue, &LoweredValue) -> bool,
) -> bool {
    record.len() == 4
        && ["blanks", "blobs", "code", "comments"].into_iter().all(|field| {
            let value = Name::with_lookup(field, |name| lowered_record_vec_get(record, name)).flatten();
            value.is_some_and(|value| {
                lowered_stats_value_field(stats, field).is_some_and(|field| equal(value, &field))
            })
        })
}

fn lowered_record_vec_eq_stats_value(
    record: &[(Name, LoweredValue)],
    stats: &LoweredValue,
) -> bool {
    lowered_record_vec_eq_stats_value_with(record, stats, |left, right| left == right)
}

fn lowered_record_vec_semantically_eq_stats_value(
    record: &[(Name, LoweredValue)],
    stats: &LoweredValue,
) -> bool {
    lowered_record_vec_eq_stats_value_with(record, stats, lowered_values_semantically_equal)
}

fn lowered_stats_value_field(stats: &LoweredValue, field: &str) -> Option<LoweredValue> {
    match stats {
        LoweredValue::Stats {
            blanks,
            code,
            comments,
        } => lowered_inline_stats_field_value(*blanks, *code, *comments, field),
        LoweredValue::StatsBlob(stats) => lowered_stats_field_value(stats, field),
        _ => None,
    }
}

impl PartialEq for LoweredValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Unit, Self::Unit) | (Self::OmittedArgument, Self::OmittedArgument) => true,
            (Self::Int(left), Self::Int(right)) => left == right,
            (Self::Float(left), Self::Float(right)) => left == right,
            (Self::Duration(left), Self::Duration(right)) => left == right,
            (Self::Bool(left), Self::Bool(right)) => left == right,
            (Self::Str(left), Self::Str(right)) => left == right,
            (Self::Str(left), Self::StrView(right)) => left.as_ref() == right.as_str(),
            (Self::StrView(left), Self::Str(right)) => left.as_str() == right.as_ref(),
            (Self::StrView(left), Self::StrView(right)) => left.as_str() == right.as_str(),
            (Self::Bytes(left), Self::Bytes(right)) => left == right,
            (Self::Bytes(left), Self::BytesView(right)) => left.as_ref() == right.as_slice(),
            (Self::BytesView(left), Self::Bytes(right)) => left.as_slice() == right.as_ref(),
            (Self::BytesView(left), Self::BytesView(right)) => left.as_slice() == right.as_slice(),
            (Self::Digest(left), Self::Digest(right)) => left == right,
            (Self::FsTree(left), Self::FsTree(right)) => left == right,
            (Self::Regex(left), Self::Regex(right)) => left == right,
            (Self::Status(left), Self::Status(right)) => left == right,
            (Self::Path(left), Self::Path(right)) => left == right,
            (Self::EnvPathList(left), Self::EnvPathList(right)) => left == right,
            (Self::FsEntry(left), Self::FsEntry(right)) => left == right,
            (Self::Command(left), Self::Command(right)) => left == right,
            (Self::ProcessHandle(left), Self::ProcessHandle(right)) => left == right,
            (Self::NetJob(left), Self::NetJob(right)) => left == right,
            (Self::FsRoot(left), Self::FsRoot(right)) => left == right,
            (Self::FsFile(left), Self::FsFile(right)) => left == right,
            (Self::SharedMap(left), Self::SharedMap(right)) => left == right,
            (Self::SqliteDb(left), Self::SqliteDb(right)) => left == right,
            (Self::NetSocket(left), Self::NetSocket(right)) => left == right,
            (Self::FsLock(left), Self::FsLock(right)) => left == right,
            (Self::Stream(left), Self::Stream(right)) => left == right,
            (Self::Callable(left), Self::Callable(right)) => left == right,
            (Self::Error(left), Self::Error(right)) => left == right,
            (Self::Record(left), Self::Record(right)) => left == right,
            (Self::RecordVec(left), Self::RecordVec(right)) => left == right,
            (
                Self::Stats {
                    blanks: left_blanks,
                    code: left_code,
                    comments: left_comments,
                },
                Self::Stats {
                    blanks: right_blanks,
                    code: right_code,
                    comments: right_comments,
                },
            ) => {
                left_blanks == right_blanks
                    && left_code == right_code
                    && left_comments == right_comments
            }
            (Self::StatsBlob(left), Self::StatsBlob(right)) => left == right,
            (Self::Record(left), Self::RecordVec(right)) => lowered_record_map_eq_vec(left, right),
            (Self::RecordVec(left), Self::Record(right)) => lowered_record_map_eq_vec(right, left),
            (Self::Record(left), right @ (Self::Stats { .. } | Self::StatsBlob(_))) => {
                lowered_record_map_eq_stats_value(left, right)
            }
            (left @ (Self::Stats { .. } | Self::StatsBlob(_)), Self::Record(right)) => {
                lowered_record_map_eq_stats_value(right, left)
            }
            (Self::RecordVec(left), right @ (Self::Stats { .. } | Self::StatsBlob(_))) => {
                lowered_record_vec_eq_stats_value(left, right)
            }
            (left @ (Self::Stats { .. } | Self::StatsBlob(_)), Self::RecordVec(right)) => {
                lowered_record_vec_eq_stats_value(right, left)
            }
            (Self::Module(left), Self::Module(right)) => left == right,
            (Self::List(left), Self::List(right)) => left == right,
            (Self::List(left), Self::SharedList(right)) => left == right.as_ref(),
            (Self::SharedList(left), Self::List(right)) => left.as_ref() == right,
            (Self::SharedList(left), Self::SharedList(right)) => left == right,
            (Self::Map(left), Self::Map(right)) => left == right,
            (Self::Set(left), Self::Set(right)) => left == right,
            (Self::Tag(left), Self::Tag(right)) => left == right,
            (Self::ResultOk(left), Self::ResultOk(right)) => left == right,
            (Self::ResultErr(left), Self::ResultErr(right)) => left == right,
            _ => false,
        }
    }
}

/// Language equality uses IEEE Float comparisons while representation equality
/// keeps FloatValue's raw-bit contract for codecs and internal storage.
pub(in crate::runtime::eval) fn lowered_values_semantically_equal(
    left: &LoweredValue,
    right: &LoweredValue,
) -> bool {
    match (left, right) {
        (LoweredValue::EnvPathList(paths), LoweredValue::List(items)) | (LoweredValue::List(items), LoweredValue::EnvPathList(paths)) => {
            paths.entries().len() == items.len() && paths.entries().iter().zip(items).all(|(path, item)| matches!(item, LoweredValue::Path(item) if path == item))
        }
        (LoweredValue::EnvPathList(paths), LoweredValue::SharedList(items)) | (LoweredValue::SharedList(items), LoweredValue::EnvPathList(paths)) => {
            paths.entries().len() == items.len() && paths.entries().iter().zip(items.iter()).all(|(path, item)| matches!(item, LoweredValue::Path(item) if path == item))
        }
        (LoweredValue::Float(left), LoweredValue::Float(right)) => left.0 == right.0,
        (LoweredValue::Record(left), LoweredValue::Record(right))
        | (LoweredValue::Module(left), LoweredValue::Module(right)) => {
            lowered_semantic_map_eq(left, right)
        }
        (LoweredValue::Record(left), LoweredValue::RecordVec(right)) => {
            lowered_record_map_semantically_eq_vec(left, right)
        }
        (LoweredValue::RecordVec(left), LoweredValue::Record(right)) => {
            lowered_record_map_semantically_eq_vec(right, left)
        }
        (
            LoweredValue::Record(left),
            right @ (LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)),
        ) => lowered_record_map_semantically_eq_stats_value(left, right),
        (
            left @ (LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)),
            LoweredValue::Record(right),
        ) => lowered_record_map_semantically_eq_stats_value(right, left),
        (
            LoweredValue::RecordVec(left),
            right @ (LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)),
        ) => lowered_record_vec_semantically_eq_stats_value(left, right),
        (
            left @ (LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_)),
            LoweredValue::RecordVec(right),
        ) => lowered_record_vec_semantically_eq_stats_value(right, left),
        (LoweredValue::StatsBlob(left), LoweredValue::StatsBlob(right)) => {
            left.blanks == right.blanks
                && left.code == right.code
                && left.comments == right.comments
                && lowered_semantic_map_eq(&left.blobs, &right.blobs)
        }
        (LoweredValue::RecordVec(left), LoweredValue::RecordVec(right)) => {
            if left.len() != right.len() { return false; }
            for (index, ((left_key, left_value), (right_key, right_value))) in left.iter().zip(right.iter()).enumerate() {
                if left_key != right_key {
                    let mut ordered = right.iter().collect::<Vec<_>>();
                    ordered.sort_unstable_by_key(|(key, _)| *key);
                    return left[index..].iter().all(|(key, value)| {
                        ordered.binary_search_by_key(key, |(key, _)| *key)
                            .is_ok_and(|index| lowered_values_semantically_equal(value, &ordered[index].1))
                    });
                }
                if !lowered_values_semantically_equal(left_value, right_value) { return false; }
            }
            true
        }
        (LoweredValue::DenseList(left), LoweredValue::DenseList(right)) => left == right,
        (LoweredValue::DenseList(left), right @ (LoweredValue::List(_) | LoweredValue::SharedList(_))) => {
            let left = left.to_values();
            match right {
                LoweredValue::List(right) => lowered_semantic_slice_eq(&left, right),
                LoweredValue::SharedList(right) => lowered_semantic_slice_eq(&left, right),
                _ => false,
            }
        }
        (left @ (LoweredValue::List(_) | LoweredValue::SharedList(_)), LoweredValue::DenseList(right)) => {
            let right_values = right.to_values();
            match left {
                LoweredValue::List(left) => lowered_semantic_slice_eq(left, &right_values),
                LoweredValue::SharedList(left) => lowered_semantic_slice_eq(left, &right_values),
                _ => false,
            }
        }
        (LoweredValue::List(left), LoweredValue::List(right)) => {
            lowered_semantic_slice_eq(left, right)
        }
        (LoweredValue::List(left), LoweredValue::SharedList(right)) => {
            lowered_semantic_slice_eq(left, right)
        }
        (LoweredValue::SharedList(left), LoweredValue::List(right)) => {
            lowered_semantic_slice_eq(left, right)
        }
        (LoweredValue::SharedList(left), LoweredValue::SharedList(right)) => {
            lowered_semantic_slice_eq(left, right)
        }
        (LoweredValue::Map(left), LoweredValue::Map(right)) => {
            lowered_semantic_map_eq(left, right)
        }
        (LoweredValue::Tag(left), LoweredValue::Tag(right)) => {
            left.type_name == right.type_name
                && left.name == right.name
                && left.wire == right.wire
                && lowered_semantic_slice_eq(&left.fields, &right.fields)
        }
        (LoweredValue::ResultOk(left), LoweredValue::ResultOk(right)) => {
            lowered_values_semantically_equal(left, right)
        }
        (LoweredValue::ResultErr(left), LoweredValue::ResultErr(right))
        | (LoweredValue::Error(left), LoweredValue::Error(right)) => {
            runtime_values_semantically_equal(left, right)
        }
        _ => left == right,
    }
}

fn lowered_semantic_slice_eq(left: &[LoweredValue], right: &[LoweredValue]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| lowered_values_semantically_equal(left, right))
}

fn lowered_semantic_map_eq<K: Ord>(
    left: &BTreeMap<K, LoweredValue>,
    right: &BTreeMap<K, LoweredValue>,
) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|((left_key, left), (right_key, right))| {
            left_key == right_key && lowered_values_semantically_equal(left, right)
        })
}

fn runtime_records_semantically_equal(left: &RecordMap, right: &RecordMap) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .all(|(key, value)| right.get(key).is_some_and(|other| runtime_values_semantically_equal(value, other)))
}

fn runtime_values_semantically_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::EnvPathList(paths), Value::List(items)) | (Value::List(items), Value::EnvPathList(paths)) => {
            paths.entries().len() == items.len() && paths.entries().iter().zip(items).all(|(path, item)| matches!(item, Value::Path(item) if path == item))
        }
        (Value::Float(left), Value::Float(right)) => left.0 == right.0,
        (Value::List(left), Value::List(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| runtime_values_semantically_equal(left, right))
        }
        (Value::Map(left), Value::Map(right)) => {
            left.len() == right.len()
                && left.iter().zip(right).all(|((left_key, left), (right_key, right))| {
                    left_key == right_key && runtime_values_semantically_equal(left, right)
                })
        }
        (Value::Record(left), Value::Record(right))
        | (Value::Module(left), Value::Module(right)) => runtime_records_semantically_equal(left, right),
        (Value::Error(left), Value::Error(right)) => left.eq_with_payload(right, runtime_records_semantically_equal),
        (Value::Result(ResultValue::Ok(left)), Value::Result(ResultValue::Ok(right)))
        | (Value::Result(ResultValue::Err(left)), Value::Result(ResultValue::Err(right))) => {
            runtime_values_semantically_equal(left, right)
        }
        (
            Value::Tag {
                type_name: left_type,
                name: left_name,
                fields: left_fields,
                wire: left_wire,
            },
            Value::Tag {
                type_name: right_type,
                name: right_name,
                fields: right_fields,
                wire: right_wire,
            },
        ) => {
            left_type == right_type
                && left_name == right_name
                && left_wire == right_wire
                && left_fields.len() == right_fields.len()
                && left_fields
                    .iter()
                    .zip(right_fields)
                    .all(|(left, right)| runtime_values_semantically_equal(left, right))
        }
        _ => left == right,
    }
}

#[cfg(test)]
mod semantic_float_equality_tests {
    use super::{LoweredValue, lowered_values_semantically_equal};
    use crate::runtime::value::FloatValue;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    #[test]
    fn semantic_float_equality_is_ieee_and_representation_equality_stays_bitwise() {
        let positive_zero = LoweredValue::Float(FloatValue(0.0));
        let negative_zero = LoweredValue::Float(FloatValue(-0.0));
        assert_ne!(positive_zero, negative_zero);
        assert!(lowered_values_semantically_equal(
            &positive_zero,
            &negative_zero,
        ));

        let nan_bits = 0x7ff8_0000_0000_0001;
        let nan = LoweredValue::Float(FloatValue(f64::from_bits(nan_bits)));
        let same_bits_nan = LoweredValue::Float(FloatValue(f64::from_bits(nan_bits)));
        assert_eq!(nan, same_bits_nan);
        assert!(!lowered_values_semantically_equal(&nan, &same_bits_nan));

        let positive = LoweredValue::List(vec![positive_zero]);
        let negative = LoweredValue::List(vec![negative_zero]);
        assert_ne!(positive, negative);
        assert!(lowered_values_semantically_equal(&positive, &negative));

        let positive_map = LoweredValue::Map(Arc::new(BTreeMap::from([(
            crate::map_key::MapKey::Str(Arc::from("value")),
            LoweredValue::Float(FloatValue(0.0)),
        )])));
        let negative_map = LoweredValue::Map(Arc::new(BTreeMap::from([(
            crate::map_key::MapKey::Str(Arc::from("value")),
            LoweredValue::Float(FloatValue(-0.0)),
        )])));
        assert!(lowered_values_semantically_equal(
            &positive_map,
            &negative_map,
        ));
    }
}

/// The slot of an allocation address in a fixed-size cache. The address is
/// scattered with the splitmix64 finalizer, so page-aligned allocations, whose
/// low bits are all zero, spread over the whole table instead of colliding in
/// its first slot.
pub(super) fn allocation_slot(address: usize, slots: usize) -> usize {
    let mut mixed = address as u64;
    mixed ^= mixed >> 33;
    mixed = mixed.wrapping_mul(0xff51_afd7_ed55_8ccd);
    mixed ^= mixed >> 33;
    mixed = mixed.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    mixed ^= mixed >> 33;
    mixed as usize % slots
}

#[cfg(test)]
#[test]
fn allocation_slot_spreads_page_aligned_addresses() {
    let slots = 256;
    let mapped: std::collections::BTreeSet<usize> =
        (0..slots).map(|page| allocation_slot((page + 1) * 0x1000, slots)).collect();
    assert!(mapped.len() > slots / 2, "page-aligned addresses collide in {} of {slots} slots", slots - mapped.len());
}

const SHARED_LIST_FACT_CACHE: usize = 64;
const SHARED_LIST_FACT_MIN_LEN: usize = 64;

#[derive(Clone, Copy, Default)]
struct SharedListFacts {
    inert: bool,
    context_plain: bool,
}

struct SharedListFactEntry {
    items: std::sync::Weak<Vec<LoweredValue>>,
    facts: SharedListFacts,
}

thread_local! {
    static SHARED_LIST_FACTS: std::cell::RefCell<[Option<SharedListFactEntry>; SHARED_LIST_FACT_CACHE]> =
        const { std::cell::RefCell::new([const { None }; SHARED_LIST_FACT_CACHE]) };
}

/// Whether every item of a shared list is inert at every depth: no host
/// resource, stream, error payload, callable or view can be reached from it.
/// A short list answers only for its own leaves, so an unremembered answer
/// never costs more than the walk it would save.
fn shared_list_is_inert(items: &Arc<Vec<LoweredValue>>) -> bool {
    if items.len() < SHARED_LIST_FACT_MIN_LEN {
        return items.iter().all(LoweredValue::is_inert_leaf);
    }
    if known_shared_list_facts(items).inert {
        return true;
    }
    let inert = items.iter().all(LoweredValue::is_inert);
    if inert {
        remember_shared_list_facts(items, SharedListFacts { inert: true, context_plain: true });
    }
    inert
}

/// Whether a shared list contains only ordinary data that a context scope can
/// never refuse. Unlike inertness, this includes string and byte views: they
/// cannot carry a resource, but still need binding normalization.
fn shared_list_is_context_plain(items: &Arc<Vec<LoweredValue>>) -> bool {
    if known_shared_list_facts(items).context_plain || shared_list_is_inert(items) {
        return true;
    }
    let context_plain = items.iter().all(|item| item.is_plain_data(true));
    if context_plain && items.len() >= SHARED_LIST_FACT_MIN_LEN {
        remember_shared_list_facts(items, SharedListFacts { inert: false, context_plain: true });
    }
    context_plain
}

fn known_shared_list_facts(items: &Arc<Vec<LoweredValue>>) -> SharedListFacts {
    let address = Arc::as_ptr(items);
    let entry = allocation_slot(address as usize, SHARED_LIST_FACT_CACHE);
    SHARED_LIST_FACTS.with_borrow(|cache| cache[entry].as_ref()
        .filter(|known| std::ptr::eq(known.items.as_ptr(), address))
        .map_or_else(SharedListFacts::default, |known| known.facts))
}

/// A weak entry pins the address, and `Arc::make_mut` moves the list if a weak
/// entry exists, so a memoized identity always names the contents it proved.
fn remember_shared_list_facts(items: &Arc<Vec<LoweredValue>>, facts: SharedListFacts) {
    let address = Arc::as_ptr(items);
    let entry = allocation_slot(address as usize, SHARED_LIST_FACT_CACHE);
    SHARED_LIST_FACTS.with_borrow_mut(|cache| {
        match &mut cache[entry] {
            Some(known) if std::ptr::eq(known.items.as_ptr(), address) => {
                known.facts.inert |= facts.inert;
                known.facts.context_plain |= facts.context_plain;
            }
            slot => *slot = Some(SharedListFactEntry { items: Arc::downgrade(items), facts }),
        }
    });
}

/// Drops every weak cache entry that names the list at `address`, except the
/// accepted type, which [`make_mut_shared_list`] hands back to its caller.
fn forget_shared_list_caches(address: *const Vec<LoweredValue>) {
    SHARED_LIST_FACTS.with_borrow_mut(|cache| {
        for slot in cache.iter_mut() {
            if slot.as_ref().is_some_and(|known| std::ptr::eq(known.items.as_ptr(), address)) {
                *slot = None;
            }
        }
    });
    LIST_EXTENSIONS.with_borrow_mut(|cache| {
        for slot in cache.iter_mut() {
            if slot.as_ref().is_some_and(|entry| {
                std::ptr::eq(entry.source.as_ptr(), address)
                    || std::ptr::eq(entry.target.as_ptr(), address)
            }) {
                *slot = None;
            }
        }
    });
}

/// What the caches proved about a shared list before a write, so the write can
/// put back what its changed items still support.
struct SharedListEvidence {
    facts: SharedListFacts,
    accepted: Option<Type>,
    /// The semantic-pool accepted entries the list had, with the unvalidated
    /// change each carried. Put back after the write under the list's address;
    /// the next check validates the one item the write changed.
    semantic: Vec<(u64, indexed::TypeId, indexed::PendingCheck)>,
}

/// A mutable view of `items` for a write. A cache weak reference would make
/// `Arc::make_mut` move the list to a new address, and the next fact or type
/// check would then walk the whole list again. When the caller is the only
/// strong owner, nothing else names the old contents, so the cache entries
/// are dropped and the write stays in place; the returned evidence lets the
/// caller re-establish them from the changed items. A list another strong
/// holder still references copies on write.
fn make_mut_shared_list(items: &mut Arc<Vec<LoweredValue>>) -> (&mut Vec<LoweredValue>, SharedListEvidence) {
    let evidence = take_shared_list_evidence(items);
    let strong = std::sync::Arc::strong_count(items);
    if strong == 1 && std::sync::Arc::weak_count(items) > 0 {
        forget_shared_list_caches(Arc::as_ptr(items));
    }
    let list = Arc::make_mut(items);
    #[cfg(feature = "native-lex")]
    if strong > 1 {
        crate::runtime::eval::native_profile::record_cow(
            crate::runtime::eval::native_profile::CowKind::ListCopyOnWrite,
            list.len(),
            list.len() * std::mem::size_of::<LoweredValue>(),
        );
    }
    (list, evidence)
}

fn take_shared_list_evidence(items: &Arc<Vec<LoweredValue>>) -> SharedListEvidence {
    let facts = known_shared_list_facts(items);
    let sole = std::sync::Arc::strong_count(items) == 1;
    let address = Arc::as_ptr(items) as usize;
    let accepted = sole.then(|| crate::runtime::eval::lowered_run::release_accepted(address)).flatten();
    let semantic = if sole { indexed::take_accepted_container(address) } else { Vec::new() };
    SharedListEvidence { facts, accepted, semantic }
}

/// Puts back the facts and accepted type of a shared list after one item
/// changed in place, when the changed item still supports them.
fn restore_shared_list_item_evidence(items: &Arc<Vec<LoweredValue>>, evidence: SharedListEvidence, index: usize) {
    let Some(item) = items.get(index) else { return; };
    let inert = evidence.facts.inert && item.is_inert();
    let context_plain = inert || evidence.facts.context_plain && item.is_plain_data(true);
    if context_plain {
        remember_shared_list_facts(items, SharedListFacts { inert, context_plain });
    }
    if let Some(ty) = evidence.accepted
        && matches!(&ty, Type::List(item_ty) if crate::runtime::eval::lowered_run::lowered_value_fits(item, item_ty))
    {
        crate::runtime::eval::lowered_run::remember_accepted(
            crate::runtime::eval::lowered_run::CheckedRecord::List(Arc::downgrade(items)),
            &ty,
        );
    }
    restore_semantic_list_evidence(items, evidence.semantic, index);
}

/// Puts the semantic-pool accepted entries of a shared list back under its
/// current address. Each entry carries the changed index for the next check
/// to validate against its own item type before trusting the entry.
fn restore_semantic_list_evidence(
    items: &Arc<Vec<LoweredValue>>, semantic: Vec<(u64, indexed::TypeId, indexed::PendingCheck)>, index: usize,
) {
    let address = Arc::as_ptr(items) as usize;
    for (store, ty, pending) in semantic {
        indexed::restore_accepted_container(
            store,
            ty,
            address,
            crate::runtime::eval::lowered_run::CheckedRecord::List(Arc::downgrade(items)),
            pending.merge(indexed::PendingCheck::Index(index)),
        );
    }
}

const LIST_EXTENSION_CACHE: usize = 64;
const LIST_EXTENSION_DEPTH: usize = 4;

struct ListExtension {
    source: std::sync::Weak<Vec<LoweredValue>>,
    prefix: usize,
    target: std::sync::Weak<Vec<LoweredValue>>,
}

thread_local! {
    static LIST_EXTENSIONS: std::cell::RefCell<[Option<ListExtension>; LIST_EXTENSION_CACHE]> =
        const { std::cell::RefCell::new([const { None }; LIST_EXTENSION_CACHE]) };
}

/// Append to a shared list. When another holder remembers the list by
/// identity (it has a weak reference), the new identity is recorded as an
/// extension of the old one, so a check that accepted the old contents need
/// only examine the appended items. Both weak entries pin their addresses, and
/// a list with a weak reference is moved by every write, so a recorded pair
/// always names the old contents and a list that begins with them.
///
/// A list whose only strong reference is the slot being extended is owned by
/// this write alone: cache weak entries cannot observe the old contents, so
/// the append stays in place through [`make_mut_shared_list`].
fn append_shared_list(items: &mut Arc<Vec<LoweredValue>>, suffix: &mut Vec<LoweredValue>) {
    let evidence = take_shared_list_evidence(items);
    let inert = evidence.facts.inert && suffix.iter().all(LoweredValue::is_inert);
    let context_plain = inert || evidence.facts.context_plain && suffix.iter().all(|item| item.is_plain_data(true));
    if std::sync::Arc::strong_count(items) == 1 {
        if std::sync::Arc::weak_count(items) > 0 {
            forget_shared_list_caches(Arc::as_ptr(items));
        }
        if std::sync::Arc::weak_count(items) == 0 {
            let accepted_fits = matches!(
                &evidence.accepted,
                Some(Type::List(item_ty)) if suffix.iter().all(|value| crate::runtime::eval::lowered_run::lowered_value_fits(value, item_ty))
            );
            Arc::make_mut(items).append(suffix);
            if context_plain {
                remember_shared_list_facts(items, SharedListFacts { inert, context_plain });
            }
            if let Some(ty) = evidence.accepted && accepted_fits {
                crate::runtime::eval::lowered_run::remember_accepted(
                    crate::runtime::eval::lowered_run::CheckedRecord::List(Arc::downgrade(items)),
                    &ty,
                );
            }
            return;
        }
    }
    let source = Arc::downgrade(items);
    let prefix = items.len();
    if std::sync::Arc::strong_count(items) == 1 {
        // Cache weak entries still name the list, but this write is its only strong owner:
        // `Arc::make_mut` moves the vector into a new `Arc` without copying its buffer,
        // which invalidates those entries, and the append then grows that buffer in place.
        Arc::make_mut(items).append(suffix);
    } else {
        // Another strong holder shares the list: copy it into one allocation with the
        // suffix appended instead of an exact-length clone and a grow.
        let mut copy = Vec::with_capacity(prefix + suffix.len());
        copy.extend_from_slice(items);
        copy.append(suffix);
        *items = Arc::new(copy);
        #[cfg(feature = "native-lex")]
        {
            let len = items.len();
            crate::runtime::eval::native_profile::record_cow(
                crate::runtime::eval::native_profile::CowKind::ListAppendCopyOnWrite,
                len,
                len * std::mem::size_of::<LoweredValue>(),
            );
        }
    }
    if context_plain {
        remember_shared_list_facts(items, SharedListFacts { inert, context_plain });
    }
    let target = Arc::downgrade(items);
    let entry = allocation_slot(Arc::as_ptr(items) as usize, LIST_EXTENSION_CACHE);
    LIST_EXTENSIONS.with_borrow_mut(|cache| cache[entry] = Some(ListExtension { source, prefix, target }));
}

/// Replace one item of a shared list, keeping what is known of the others.
/// Like [`append_shared_list`], a sole owner writes in place; a genuinely
/// shared list copies on write.
fn replace_shared_list_item(items: &mut Arc<Vec<LoweredValue>>, index: usize, value: LoweredValue) {
    let (list, evidence) = make_mut_shared_list(items);
    let inert = evidence.facts.inert && value.is_inert();
    let context_plain = inert || evidence.facts.context_plain && value.is_plain_data(true);
    let accepted_fits = matches!(
        &evidence.accepted,
        Some(Type::List(item_ty)) if crate::runtime::eval::lowered_run::lowered_value_fits(&value, item_ty)
    );
    list[index] = value;
    if context_plain {
        remember_shared_list_facts(items, SharedListFacts { inert, context_plain });
    }
    if let Some(ty) = evidence.accepted && accepted_fits {
        crate::runtime::eval::lowered_run::remember_accepted(
            crate::runtime::eval::lowered_run::CheckedRecord::List(Arc::downgrade(items)),
            &ty,
        );
    }
    restore_semantic_list_evidence(items, evidence.semantic, index);
}

#[cfg(test)]
#[test]
fn a_replaced_item_keeps_only_the_facts_it_shares() {
    let mut items = Arc::new(vec![LoweredValue::Int(1); SHARED_LIST_FACT_MIN_LEN]);
    assert!(shared_list_is_inert(&items));
    replace_shared_list_item(&mut items, 0, LoweredValue::Int(2));
    assert!(known_shared_list_facts(&items).inert);
    replace_shared_list_item(&mut items, 0, lowered_str_view_value(Arc::from(" row "), 1, 4));
    let facts = known_shared_list_facts(&items);
    assert!(facts.context_plain && !facts.inert);
    replace_shared_list_item(&mut items, 1, LoweredValue::Int(3));
    assert!(!known_shared_list_facts(&items).inert);
}

#[cfg(test)]
#[test]
fn a_sole_owner_writes_a_pinned_list_in_place_and_a_shared_one_copies() {
    let mut items = Arc::new(vec![LoweredValue::Int(1); SHARED_LIST_FACT_MIN_LEN]);
    assert!(shared_list_is_context_plain(&items));
    assert!(Arc::weak_count(&items) > 0, "the facts cache pins the list");
    let address = Arc::as_ptr(&items);
    let (list, _) = make_mut_shared_list(&mut items);
    list[0] = LoweredValue::Int(2);
    assert_eq!(Arc::as_ptr(&items), address, "a sole owner writes in place");
    assert_eq!(Arc::weak_count(&items), 0, "the write dropped the stale cache entry");
    assert_eq!(items[0], LoweredValue::Int(2));
    assert!(shared_list_is_context_plain(&items));
    assert!(Arc::weak_count(&items) > 0, "the facts cache pins the list again");

    replace_shared_list_item(&mut items, 0, LoweredValue::Int(3));
    assert_eq!(Arc::as_ptr(&items), address, "a sole owner replaces in place");
    assert!(known_shared_list_facts(&items).inert);
    append_shared_list(&mut items, &mut vec![LoweredValue::Int(4)]);
    assert_eq!(Arc::as_ptr(&items), address, "a sole owner appends in place");
    assert_eq!(items.len(), SHARED_LIST_FACT_MIN_LEN + 1);
    assert!(known_shared_list_facts(&items).inert);

    let snapshot = Arc::clone(&items);
    let (list, _) = make_mut_shared_list(&mut items);
    list[0] = LoweredValue::Int(5);
    assert_ne!(Arc::as_ptr(&items), Arc::as_ptr(&snapshot), "a shared list copies on write");
    assert_eq!(snapshot[0], LoweredValue::Int(3));
    assert_eq!(items[0], LoweredValue::Int(5));
}

#[cfg(test)]
#[test]
fn appending_to_a_sole_owner_pinned_by_a_cache_weak_moves_the_vector_not_its_buffer() {
    let mut data = Vec::with_capacity(SHARED_LIST_FACT_MIN_LEN + 4);
    data.extend((0..SHARED_LIST_FACT_MIN_LEN as i64).map(LoweredValue::Int));
    let mut items = Arc::new(data);
    // A weak entry that no cache cleanup reaches, like an argument slot's accepted record.
    let pinned = Arc::downgrade(&items);
    let buffer = items.as_ptr();
    append_shared_list(&mut items, &mut vec![LoweredValue::Int(9)]);
    assert_ne!(Arc::as_ptr(&items), pinned.as_ptr(), "the write moves the list off the pinned address");
    assert!(pinned.upgrade().is_none(), "the stale weak entry can no longer reach the list");
    assert_eq!(items.as_ptr(), buffer, "a sole strong owner keeps the vector's buffer");
    assert_eq!(items[SHARED_LIST_FACT_MIN_LEN], LoweredValue::Int(9));

    let sibling = Arc::clone(&items);
    append_shared_list(&mut items, &mut vec![LoweredValue::Int(10)]);
    assert_ne!(items.as_ptr(), buffer, "another strong holder makes the append copy the buffer");
    assert_eq!(sibling.len(), SHARED_LIST_FACT_MIN_LEN + 1, "the sibling keeps the old length");
    assert_eq!(items.len(), SHARED_LIST_FACT_MIN_LEN + 2);
}

#[cfg(test)]
#[test]
fn scoped_plain_list_facts_do_not_imply_inertness_or_survive_other_writes() {
    let view = lowered_str_view_value(Arc::from(" row "), 1, 4);
    let mut items = Arc::new(vec![view; SHARED_LIST_FACT_MIN_LEN]);
    assert!(shared_list_is_context_plain(&items));
    assert!(!shared_list_is_inert(&items));

    append_shared_list(&mut items, &mut vec![LoweredValue::Int(7)]);
    assert!(known_shared_list_facts(&items).context_plain);
    assert!(!known_shared_list_facts(&items).inert);

    Arc::make_mut(&mut items)[0] = LoweredValue::Int(0);
    assert!(!known_shared_list_facts(&items).context_plain);
}

/// The length of the prefix that `items` shares with `accepted` when `items`
/// was built from it by appends recorded through [`append_shared_list`].
fn shared_list_extension(accepted: &std::sync::Weak<Vec<LoweredValue>>, items: &Arc<Vec<LoweredValue>>) -> Option<usize> {
    let goal = accepted.as_ptr();
    let mut current = Arc::as_ptr(items);
    let mut prefix = items.len();
    LIST_EXTENSIONS.with_borrow(|cache| {
        for _ in 0..LIST_EXTENSION_DEPTH {
            let entry = cache[allocation_slot(current as usize, LIST_EXTENSION_CACHE)].as_ref()
                .filter(|entry| std::ptr::eq(entry.target.as_ptr(), current))?;
            prefix = prefix.min(entry.prefix);
            current = entry.source.as_ptr();
            if std::ptr::eq(current, goal) { return Some(prefix); }
        }
        None
    })
}

/// The length of the prefix that `items` shares with an earlier list that
/// `accepted` names by address, following the same recorded appends.
fn shared_list_accepted_prefix(items: &Arc<Vec<LoweredValue>>, mut accepted: impl FnMut(*const Vec<LoweredValue>) -> bool) -> Option<usize> {
    let mut current = Arc::as_ptr(items);
    let mut prefix = items.len();
    LIST_EXTENSIONS.with_borrow(|cache| {
        for _ in 0..LIST_EXTENSION_DEPTH {
            let entry = cache[allocation_slot(current as usize, LIST_EXTENSION_CACHE)].as_ref()
                .filter(|entry| std::ptr::eq(entry.target.as_ptr(), current))?;
            prefix = prefix.min(entry.prefix);
            current = entry.source.as_ptr();
            if accepted(current) { return Some(prefix); }
        }
        None
    })
}

impl LoweredValue {
    fn is_inert_leaf(&self) -> bool {
        matches!(
            self,
            Self::Null | Self::Unit | Self::Int(_) | Self::Float(_) | Self::Duration(_) | Self::Bool(_)
                | Self::Str(_) | Self::Bytes(_) | Self::Path(_)
        )
    }

    fn is_inert(&self) -> bool {
        self.is_plain_data(false)
    }

    fn is_plain_data(&self, allow_views: bool) -> bool {
        match self {
            Self::Record(fields) => fields.values().all(|value| value.is_plain_data(allow_views)),
            Self::RecordVec(fields) => fields.iter().all(|(_, value)| value.is_plain_data(allow_views)),
            Self::Map(values) => values.values().all(|value| value.is_plain_data(allow_views)),
            Self::List(items) => items.iter().all(|value| value.is_plain_data(allow_views)),
            Self::SharedList(items) if allow_views => shared_list_is_context_plain(items),
            Self::SharedList(items) => shared_list_is_inert(items),
            Self::DenseList(_) => true,
            Self::Tag(tag) => tag.fields.iter().all(|value| value.is_plain_data(allow_views)),
            Self::ResultOk(value) => value.is_plain_data(allow_views),
            Self::StrView(_) | Self::BytesView(_) if allow_views => true,
            value => value.is_inert_leaf(),
        }
    }

    fn visit_children_mut(&mut self, visit: &mut impl FnMut(&mut LoweredValue), visit_runtime: &mut impl FnMut(&mut Value)) {
        match self {
            LoweredValue::Record(fields) | LoweredValue::Module(fields) => for value in Arc::make_mut(fields).values_mut() { visit(value); },
            LoweredValue::RecordVec(fields) => for (_, value) in Arc::make_mut(fields) { visit(value); },
            LoweredValue::StatsBlob(stats) => for value in stats.blobs.values_mut() { visit(value); },
            LoweredValue::List(values) => for value in values { visit(value); },
            LoweredValue::SharedList(values) => for value in Arc::make_mut(values) { visit(value); },
            LoweredValue::Map(values) => for value in Arc::make_mut(values).values_mut() { visit(value); },
            LoweredValue::Stream(stream) => for item in &mut stream.items { visit_runtime(&mut item.value); },
            LoweredValue::Tag(tag) => for value in &mut Arc::make_mut(tag).fields { visit(value); },
            LoweredValue::ResultOk(value) => visit(value),
            LoweredValue::ResultErr(value) | LoweredValue::Error(value) => visit_runtime(value),
            _ => {}
        }
    }

    fn materialize_validated_list(self, ty: &Type) -> Self {
        if matches!(ty.unvalidated(), Type::List(_)) { self.materialize_list() } else { self }
    }

    fn materialize_list(self) -> Self {
        match self {
            Self::EnvPathList(paths) => Self::List(paths.entries().iter().cloned().map(Self::Path).collect()),
            value => value,
        }
    }

    fn into_list_items(self) -> Option<Vec<LoweredValue>> {
        match self.materialize_list() {
            Self::List(items) => Some(items),
            Self::SharedList(items) => Some(lower::take_shared(items)),
            Self::DenseList(items) => Some(items.to_values()),
            _ => None,
        }
    }

    fn into_value(self) -> Value {
        match self {
            Self::UnavailableBinding => unreachable!("unavailable root binding escaped its frame"),
            Self::OmittedArgument => unreachable!("omitted argument escaped callee entry"),
            Self::Null => Value::Null,
            Self::Unit => Value::Unit,
            Self::Int(value) => Value::Int(value),
            Self::Float(value) => Value::Float(value),
            Self::Duration(value) => Value::Duration(value),
            Self::Bool(value) => Value::Bool(value),
            Self::Str(value) => Value::Str(value),
            Self::StrView(value) => Value::Str(value.into_arc()),
            Self::Bytes(value) => Value::Bytes(value.to_vec()),
            Self::BytesView(value) => Value::Bytes(value.as_slice().to_vec()),
            Self::Digest(value) => Value::Digest(value),
            Self::FsTree(value) => Value::FsTree(value),
            Self::Regex(value) => Value::Regex(*value),
            Self::Status(value) => Value::Status(*value),
            Self::Path(value) => Value::Path(value),
            Self::EnvPathList(value) => Value::EnvPathList(value),
            Self::FsEntry(value) => Value::FsEntry(value),
            Self::Command(value) => Value::Command(value),
            Self::ProcessHandle(value) => Value::ProcessHandle(value),
            Self::NetJob(value) => Value::NetJob(value),
            Self::FsRoot(value) => Value::FsRoot(value),
            Self::FsFile(value) => Value::FsFile(value),
            Self::SharedMap(value) => Value::SharedMap(value),
            Self::FsLock(value) => Value::FsLock(value),
            Self::SshSession(value) => Value::SshSession(value),
            Self::SqliteDb(value) => Value::SqliteDb(value),
            Self::NetSocket(value) => Value::NetSocket(value),
            Self::Stream(value) => Value::Stream(value),
            Self::Callable(value) => Value::Callable(value),
            Self::Error(value) => *value,
            Self::Record(value) => Value::Record(RecordMap::from_name_values(
                crate::runtime::eval::lower::take_shared(value)
                    .into_iter()
                    .map(|(key, value)| (Name::intern(key.as_ref()), value.into_value()))
                    .collect(),
            )),
            Self::RecordVec(value) => Value::Record(RecordMap::from_name_values(
                value
                    .iter()
                    .map(|(key, value)| (*key, value.clone().into_value()))
                    .collect(),
            )),
            Self::Stats {
                blanks,
                code,
                comments,
            } => Value::Record(lowered_inline_stats_to_record_map(blanks, code, comments)),
            Self::StatsBlob(value) => Value::Record(value.to_record_map()),
            Self::Module(value) => Value::Module(RecordMap::from_name_values(
                crate::runtime::eval::lower::take_shared(value)
                    .into_iter()
                    .map(|(key, value)| (Name::intern(key.as_ref()), value.into_value()))
                    .collect(),
            )),
            Self::List(value) => {
                Value::List(value.into_iter().map(LoweredValue::into_value).collect())
            }
            Self::SharedList(value) => Value::List(
                value
                    .iter()
                    .cloned()
                    .map(LoweredValue::into_value)
                    .collect(),
            ),
            Self::DenseList(value) => Value::List(
                value.to_values().into_iter().map(LoweredValue::into_value).collect(),
            ),
            Self::Map(value) => {
                let mut map = BTreeMap::new();
                for (key, value) in value.iter() {
                    map.insert(key.clone(), value.clone().into_value());
                }
                Value::Map(map)
            }
            Self::Set(value) => Value::Set(crate::runtime::eval::lower::take_shared(value)),
            Self::Tag(value) => Value::Tag {
                type_name: value.type_name,
                wire: value.wire.clone(),
                name: value.name.clone(),
                fields: value
                    .fields
                    .iter()
                    .cloned()
                    .map(LoweredValue::into_value)
                    .collect(),
            },
            Self::ResultOk(value) => Value::ok(value.into_value()),
            Self::ResultErr(value) => Value::err(*value),
        }
    }

    fn type_name(&self) -> &'static str {
        ValueView::Lowered(self).type_name()
    }
}

/// Method names the lowering pass will emit (as `BuildExprRow::Method` or a
/// dedicated node). Kept as data — not a `matches!` — so it is the single source
/// of truth shared by `lowered_method_name`, the consistency test, and
/// `tools/xsh-ir-coverage.xsh`, which parses this declaration directly.
const LOWERED_METHOD_NAMES: &[&str] = &[
    "count_lines",
    "count_words",
    "count_chars",
    "byte_len",
    "is_empty",
    "len",
    "length",
    "byte_at",
    "byte_slice",
    "slice",
    "utf8",
    "decode_lossy",
    "find",
    "trim",
    "trim_end",
    "ord",
    "repeat",
    "lower",
    "upper",
    "nfc",
    "nfd",
    "nfkc",
    "nfkd",
    "remove_combining",
    "close_matches",
    "reverse",
    "lines",
    "bytes_lines",
    "words",
    "fields",
    "split",
    "replace",
    "wrap",
    "translate",
    "delete",
    "squeeze",
    "matches",
    "captures",
    "summary",
    "nodes",
    "children",
    "ancestors",
    "removal",
    "parse_int",
    "parse_int_decimal",
    "parse_uint",
    "parse_uint_positive",
    "parse_float",
    "float",
    "bit_and",
    "bit_or",
    "clear_bits",
    "word_and",
    "word_or",
    "word_xor",
    "word_shl",
    "word_shr",
    "word_sar",
    "floor",
    "ceil",
    "round",
    "format",
    "format_number",
    "sqrt",
    "pow",
    "exp",
    "ln",
    "log",
    "atan2",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "abs",
    "exited",
    "signaled",
    "exited_with",
    "exit_code",
    "signal_number",
    "shell_code",
    "usage",
    "display",
    "name",
    "name_bytes",
    "basename",
    "basename_bytes",
    "dirname",
    "ext",
    "ext_bytes",
    "ext_or",
    "ext_bytes_or",
    "with_ext",
    "with_ext_bytes",
    "normalize",
    "parent",
    "strip_prefix",
    "relative_to",
    "copy",
    "rename",
    "remove_dir",
    "touch",
    "touch_from",
    "truncate",
    "chmod",
    "hardlink",
    "unlink",
    "md5",
    "sha1",
    "sha256",
    "sha512",
    "compare",
    "dump",
    "strings",
    "chunks",
    "hex",
    "base64",
    "base32",
    "base64_decode",
    "base32_decode",
    "percent_decode",
    "percent_encode",
    "starts_with",
    "ends_with",
    "write_lines",
    "read_lines",
    "glob",
    "rglob",
    "components",
    "bytes",
    "wait",
    "cancel",
    "context",
    "collect",
    "get",
    "keys",
    "values",
    "len",
    "join",
    "push",
    "extend",
    "set",
    "remove",
    "first",
    "last",
    "to_set",
    "to_list",
    "to_queue",
    "add",
];

fn lowered_method_name(name: &str) -> bool {
    LOWERED_METHOD_NAMES.contains(&name)
}

/// One open `within DURATION { ... }` scope.
///
/// The deadline is a point on the monotonic clock, fixed when the scope is
/// entered. It is delivered once: the checkpoint that first finds it passed
/// raises an error marked with `id`, which unwinds through the body's cleanup
/// to the scope.
#[derive(Clone, Debug)]
pub(super) struct WithinDeadline {
    id: u64,
    at: Instant,
    /// While [`coarse_monotonic`] reads less than this, `at` has not passed.
    quiet_until: Duration,
    limit: Duration,
    span: Span,
    delivered: bool,
}

/// A monotonic reading for a fraction of the cost of `Instant::now`, which
/// every statement under a live deadline would otherwise pay. It lags by at
/// most one timer tick, 10 ms on the slowest kernel configuration. A platform
/// without one reads as if every quiet time had passed.
#[inline]
fn coarse_monotonic() -> Duration {
    #[cfg(target_os = "linux")]
    {
        let now = rustix::time::clock_gettime(rustix::time::ClockId::MonotonicCoarse);
        Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Duration::MAX
    }
}

const COARSE_LAG: Duration = Duration::from_millis(20);

#[must_use]
struct CleanupShield(Vec<WithinDeadline>);

fn choose_due_within_deadline(deadlines: &[WithinDeadline], now: Instant) -> Option<usize> {
    deadlines
        .iter()
        .enumerate()
        .filter(|(_, deadline)| !deadline.delivered && now >= deadline.at)
        .min_by_key(|(index, deadline)| (deadline.at, *index))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod arith_conformance;

#[cfg(test)]
mod deadline_policy_conformance;
#[cfg(test)]
mod cleanup_policy_conformance;
#[cfg(test)]
mod cleanup_order_conformance;

#[cfg(test)]
mod membership_conformance;

pub(crate) struct ScopedProducerContext {
    cwd: Option<PathBuf>,
    env: Option<RuntimeEnv>,
}

#[derive(Clone, Debug, Default)]
struct RuntimeEnv {
    values: Option<Arc<BTreeMap<Vec<u8>, Vec<u8>>>>,
    par_map_depth: usize,
}

impl RuntimeEnv {
    fn inherited() -> Self {
        Self::default()
    }

    fn from_snapshot(env: BTreeMap<Vec<u8>, Vec<u8>>) -> Self {
        Self { values: Some(Arc::new(env)), par_map_depth: 0 }
    }

    fn snapshot(&mut self) -> &BTreeMap<Vec<u8>, Vec<u8>> {
        self.values.get_or_insert_with(|| Arc::new(initial_env()))
    }

    fn snapshot_mut(&mut self) -> &mut BTreeMap<Vec<u8>, Vec<u8>> {
        Arc::make_mut(self.values.get_or_insert_with(|| Arc::new(initial_env())))
    }

    fn snapshot_clone(&mut self) -> BTreeMap<Vec<u8>, Vec<u8>> {
        self.snapshot().clone()
    }

    fn get_owned(&self, key: &[u8]) -> Option<Vec<u8>> {
        match &self.values {
            None if route_witness::is_harness_control_env_name_bytes(key) => None,
            None => std::env::var_os(OsStr::from_bytes(key))
                .map(|value| value.as_os_str().as_bytes().to_vec()),
            Some(env) => env.get(key).cloned(),
        }
    }

    fn remove_harness_control_env(&mut self) {
        self.snapshot_mut()
            .retain(|name, _| !route_witness::is_harness_control_env_name_bytes(name));
    }

    fn insert(&mut self, name: Vec<u8>, value: Vec<u8>) {
        self.snapshot_mut().insert(name, value);
    }

    fn extend(&mut self, overlay: BTreeMap<Vec<u8>, Vec<u8>>) {
        self.snapshot_mut().extend(overlay);
    }

    fn into_snapshot(self) -> BTreeMap<Vec<u8>, Vec<u8>> {
        self.values.map_or_else(initial_env, Arc::unwrap_or_clone)
    }
}

struct ParMapItemGuard(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for ParMapItemGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Evaluator {
    fn par_map_depth(&self) -> usize {
        self.par_map_depth.as_ref().map_or(0, |depth| depth.load(std::sync::atomic::Ordering::Relaxed))
    }

    fn enter_par_map_item(&mut self) -> ParMapItemGuard {
        let depth = self.par_map_depth.get_or_insert_with(Arc::default);
        depth.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ParMapItemGuard(Arc::clone(depth))
    }

    fn check_env_write(&self, span: Span) -> Result<(), RuntimeError> {
        // A signal hook runs in the parent, not in the parallel item it
        // interrupted. The parallel workers have their own signal state.
        if !self.signal_state.hook_running && self.par_map_depth() > self.env.par_map_depth {
            return Err(RuntimeError::new("par-map-captured-write",
                "a par-map callback cannot write its caller's environment").with_span(span));
        }
        Ok(())
    }
}

/// Signature of a function exported by a dynamically loaded module, captured
/// from the compact declaration probe so `module.require` can validate
/// `export proc`/`export pure` contract fields.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ModuleExportSignature {
    pub(super) kind: CallableKind,
    pub(super) sig: CallableType,
}

pub struct Evaluator {
    sources: Arc<SourceMap>,
    command_name: String,
    script_operand: Option<Arc<str>>,
    exe_path: String,
    scopes: Vec<FxHashMap<Name, RuntimeBindingIdentity>>,
    script_arguments: Arc<ScriptArguments>,
    binding_values: Arc<BindingStore>,
    binding_graph_edges: Arc<FxHashMap<RuntimeBindingIdentity, Vec<u64>>>,
    binding_keys_revision: u64,
    dynamic_functions_revision: u64,
    pruned_generation_revision: u64,
    prunable_binding_namespaces: FxHashSet<u64>,
    pruned_bindings: Option<PrunedBindings>,
    binding_namespace_leases: BindingNamespaceLeases,
    // Signatures of functions exported by dynamically loaded modules
    // (`module.load`), keyed by the export's `FunctionName`. Captured from the
    // compact declaration probe at load time so `module.require` can validate
    // `export proc`/`export pure` contract fields without the old recursive AST.
    module_export_signatures:
        Arc<FxHashMap<crate::runtime::value::FunctionName, ModuleExportSignature>>,
    indexed_program: Option<Arc<FullProgram>>,
    stream_consumer_program: Option<usize>,
    indexed_root_slots: Option<Box<IndexedRootSlots>>,
    checked_storage_record: lowered_run::CheckedStorageRecord,
    scope_write_revision: u64,
    root_refresh_pending: bool,
    indexed_dynamic_functions: Arc<FxHashMap<QualifiedName, DynamicFunction>>,
    lowered_slot_pool: Vec<Vec<LoweredValue>>,
    module_value_cache: Arc<FxHashMap<OsString, lowered_run::CachedModule>>,
    function_modules: Arc<FxHashMap<Name, String>>,
    qualified_function_modules: Arc<FxHashMap<QualifiedName, String>>,
    active_modules: Vec<OsString>,
    /// Extra `use` search roots for modules loaded by `module.load`, so a
    /// loaded module resolves imports like the program that loads it.
    module_roots: Arc<[PathBuf]>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    /// Whether `stdout` and `stderr` buffer this process's own streams, so
    /// they are written out before a child that shares those streams runs.
    shared_stdio: bool,
    capture_process_output: bool,
    cwd: PathBuf,
    env: RuntimeEnv,
    interactive: bool,
    interactive_command_dispatcher: Option<InteractiveCommandDispatcher>,
    last_status: Option<ProcessStatus>,
    trace_enabled: bool,
    profile: Option<Box<ProfileState>>,
    scalar_call_recorder: profile::ScalarCallRecorder,
    coverage: Option<CoverageCounts>,
    module_cache: Option<Arc<crate::prepared_cache::PreparedCache>>,
    pending_value_block_flow: Option<StmtFlow>,
    // An eager stage error was wrapped before it entered explicit unwinding.
    // Consume this once so an outer pending map callback does not wrap it too.
    pending_stream_item_error_unwind: bool,
    cleanup_error_contexts: Vec<ErrorContext>,
    trace_events: Vec<TraceEvent>,
    trace_limit: Option<usize>,
    trace_dropped_events: u64,
    event_stack: Vec<TraceFrame>,
    call_stack: Vec<TracebackFrame>,
    // The traceback of the failure that is still unwinding: recorded where a
    // `?` fails (or a signal hook raises), carried while that `Err` returns
    // through callers, and taken by the `?` that re-propagates it or by the
    // report of the uncaught failure. An error that is still unwinding starts
    // no new evaluation (cleanup sets the slot aside), so a statement, a
    // function call, or a `?` operand that starts means any recorded `Err` was
    // handled; each discards the slot so a traceback only ever describes the
    // error it is reported for.
    pending_traceback: Option<Traceback>,
    unix_next_pid: i64,
    host_capabilities: BTreeMap<usize, OwnedHostCapability>,
    next_host_capability: usize,
    resource_owner: Arc<()>,
    net_runtime: Option<NetRuntimeOwner>,
    net_agents: FxHashMap<NetAgentKey, NetAgent>,
    net_pool_options: FxHashMap<String, NetPoolOptions>,
    utils_cache: FxHashMap<lowered_run::UtilsCacheKey, Value>,
    signal_hooks: FxHashMap<String, RegisteredSignalHook>,
    signal_handler_guards: Vec<SignalHandlerGuard>,
    daemon_signal_capture: Option<crate::modules::unix::daemon::SignalCapture>,
    active_process_groups: Vec<ActiveProcessGroup>,
    next_process_handle_id: u64,
    process_handles: BTreeMap<u64, LiveProcessHandle>,
    next_net_job_id: u64,
    net_jobs: BTreeMap<u64, LiveNetJob>,
    next_stream_id: u64,
    owned_streams: BTreeMap<u64, OwnedStream>,
    pending_stream_captures: Vec<PendingStreamCapture>,
    pending_stream_capture_error: Option<RuntimeError>,
    net_job_reserved_response_bytes: u64,
    network_wait_depth: u32,
    /// Set on the worker of a parallel stage: the evaluator that started the
    /// stage raises the flag when it gives the stage up, and the worker then
    /// stops its running child and fails at its next checkpoint.
    stage_abandoned: Option<Arc<std::sync::atomic::AtomicBool>>,
    stage_abandon_delivered: bool,
    /// Whether this worker has acted on its stage being stopped since the
    /// flag was last taken: it failed at a checkpoint for it, or stopped a
    /// child for it. What an item does after that is the stage's doing.
    stage_stop_observed: bool,
    /// The open `within` scopes, outermost first.
    within_deadlines: Vec<WithinDeadline>,
    next_within_id: u64,
    scope_ids: Vec<u64>,
    next_runtime_scope_id: u64,
    owned_scope_parents: ScopeParents,
    owned_scope_counts: FxHashMap<u64, OwnedHostCounts>,
    signal_state: EvaluatorSignalState,
    /// Non-forced shutdown stops ordinary work but lets registered cleanup finish.
    cleanup_depth: usize,
    par_map_depth: Option<Arc<std::sync::atomic::AtomicUsize>>,
    /// Native machine activations share a depth across recursively entered work.
    frame_machine_depth: Arc<std::sync::atomic::AtomicUsize>,
    /// The frame engine's reusable scratch vectors.
    frame_scratch: crate::runtime::eval::lowered_run::indexed_run::explicit_run::FrameScratch,
    /// Test-only policy that requires executed instructions to have frame handlers.
    force_frames: bool,
    route_witness_sink: Option<route_witness::RouteWitnessSink>,
    route_witness_invocation: Option<route_witness::InvocationContext>,
    // Suspended process cursors keep signal checkpoints active between pulls.
    live_process_streams: usize,
    #[cfg(feature = "native-tests")]
    test_host_effects: Option<Arc<Mutex<TestHostEffects>>>,
    #[cfg(feature = "native-tests")]
    pub(super) native_test_host: Option<NativeTestHost>,
    #[cfg(feature = "native-tests")]
    pub(super) linux_fake: Option<Arc<LinuxFake>>,
    #[cfg(feature = "native-tests")]
    pub(super) unix_fake: Option<Arc<UnixFake>>,
    #[cfg(feature = "native-tests")]
    pub(super) test_cancellation: Option<TestCancellation>,
    #[cfg(feature = "native-tests")]
    test_temp_counter: Arc<std::sync::atomic::AtomicU64>,
}

impl Drop for Evaluator {
    fn drop(&mut self) {
        // Evaluation paths normally clean lexical scopes before producing an
        // output. This fallback covers root-owned jobs in early returns and
        // worker evaluators, and it deliberately ignores cleanup diagnostics:
        // destructors must not panic or replace a primary evaluation result.
        let _ = self.finish_owned_resources();
        let _ = self.cancel_net_jobs_for_signal(zero_span());
        self.net_agents.clear();
        if let Some(mut runtime) = self.net_runtime.take() {
            runtime.shutdown();
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
enum CoverageOutcome<'a> {
    IfArm(usize), IfElse, MatchArm(usize), MatchKey(std::borrow::Cow<'a, str>), MatchFallback,
    Bool(bool), Loop(bool), TryContinue, TryExit, FusedSpan,
}

impl CoverageOutcome<'_> {
    fn owned(&self) -> CoverageOutcome<'static> {
        match self {
            Self::IfArm(n) => CoverageOutcome::IfArm(*n),
            Self::IfElse => CoverageOutcome::IfElse,
            Self::MatchArm(n) => CoverageOutcome::MatchArm(*n),
            Self::MatchKey(key) => CoverageOutcome::MatchKey(std::borrow::Cow::Owned(key.to_string())),
            Self::MatchFallback => CoverageOutcome::MatchFallback,
            Self::Bool(v) => CoverageOutcome::Bool(*v),
            Self::Loop(v) => CoverageOutcome::Loop(*v),
            Self::TryContinue => CoverageOutcome::TryContinue,
            Self::TryExit => CoverageOutcome::TryExit,
            Self::FusedSpan => CoverageOutcome::FusedSpan,
        }
    }

    fn render(&self) -> String {
        match self {
            Self::IfArm(n) => format!("if:arm:{n}"), Self::IfElse => "if:else".into(),
            Self::MatchArm(n) => format!("match:arm:{n}"), Self::MatchKey(key) => format!("match:key:{key}"),
            Self::MatchFallback => "match:fallback".into(), Self::Bool(v) => format!("bool:{v}"),
            Self::Loop(v) => format!("loop:{v}"), Self::TryContinue => "try:continue".into(),
            Self::TryExit => "try:exit".into(), Self::FusedSpan => "fused:span".into(),
        }
    }
}

#[derive(Default)]
struct CoverageSpan {
    statement: Option<u64>,
    outcomes: BTreeMap<CoverageOutcome<'static>, u64>,
    match_keys: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct CoverageTraceSite {
    kind: u8,
    api_id: Option<String>,
    name: Option<String>,
    source_span: Option<Span>,
    definition_span: Option<Span>,
}

impl CoverageTraceSite {
    fn of(event: TraceEvent) -> Self {
        let TraceEvent { kind, api_id, name, source_span, definition_span, .. } = event;
        Self {
            kind: kind as u8,
            api_id,
            // Coverage only needs declaration names, not runtime command names.
            name: if matches!(kind, TraceKind::ProcEnter | TraceKind::PureEnter) { name } else { None },
            source_span,
            definition_span,
        }
    }

    fn into_event(self, event_id: u64, count: u64) -> TraceEvent {
        let mut event = TraceEvent::new(
            event_id,
            TraceKind::ALL[usize::from(self.kind)],
        )
        .with_payload(TracePayload::Coverage { count, outcome: None });
        if let Some(span) = self.source_span {
            event = event.with_span(span);
        }
        if let Some(span) = self.definition_span {
            event = event.with_definition_span(span);
        }
        if let Some(name) = self.name {
            event = event.with_name(name);
        }
        if let Some(api_id) = self.api_id {
            event = event.with_api_id(api_id);
        }
        event
    }
}

struct CoverageData {
    sources: SourceMap,
    source_ids: FxHashMap<usize, SourceId>,
    source_snapshots: Vec<SourceMap>,
    hits: BTreeMap<Span, CoverageSpan>,
    trace_sites: BTreeMap<CoverageTraceSite, u64>,
}

impl CoverageSpan {
    fn merge(&mut self, other: CoverageSpan) {
        if let Some(count) = other.statement { *self.statement.get_or_insert(0) += count; }
        for (outcome, count) in other.outcomes { *self.outcomes.entry(outcome).or_default() += count; }
        for (key, count) in other.match_keys { *self.match_keys.entry(key).or_default() += count; }
    }
}

impl CoverageData {
    /// The collector's id for `file`, registering the file and keeping
    /// `sources` alive the first time it is seen.
    fn source_id(&mut self, identity: usize, file: &crate::source::SourceFile, sources: &SourceMap) -> SourceId {
        if let Some(&id) = self.source_ids.get(&identity) { return id; }
        let id = match self.sources.files().iter().find(|candidate| candidate.name() == file.name() && candidate.text() == file.text()) {
            Some(candidate) => candidate.id(),
            None => self.sources.add_file(file.name(), file.text()),
        };
        self.source_snapshots.push(sources.clone());
        self.source_ids.insert(identity, id);
        id
    }
}

/// One evaluator's handle on the shared coverage collector. Counts gather
/// in the handle and merge into the collector when it is flushed or
/// dropped, so a counted event takes no lock.
struct CoverageCounts {
    shared: Arc<CoverageShared>,
    local: RefCell<CoverageLocal>,
}

struct CoverageShared {
    counted_trace: bool,
    #[cfg(feature = "native-tests")]
    impact: Option<Arc<Mutex<Option<ImpactPaths>>>>,
    data: Mutex<CoverageData>,
}

/// Metadata sampled before a test operation reads a filesystem operand.
#[cfg(feature = "native-tests")]
#[doc(hidden)]
#[derive(Clone, PartialEq, Eq)]
pub enum ImpactPathState {
    Absent,
    File {
        device: u64, inode: u64, mode: u32, size: u64,
        accessed: i64, accessed_ns: i64,
        modified: i64, modified_ns: i64, changed: i64, changed_ns: i64,
    },
}

#[cfg(feature = "native-tests")]
#[doc(hidden)]
pub type ImpactPaths = BTreeMap<PathBuf, ImpactPathState>;

#[cfg(feature = "native-tests")]
impl ImpactPathState {
    fn sample(path: &std::path::Path) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => Some(Self::File {
                device: m.dev(), inode: m.ino(), mode: m.mode(), size: m.len(),
                accessed: m.atime(), accessed_ns: m.atime_nsec(),
                modified: m.mtime(), modified_ns: m.mtime_nsec(), changed: m.ctime(), changed_ns: m.ctime_nsec(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Self::Absent),
            _ => None,
        }
    }
}

#[derive(Default)]
struct CoverageLocal {
    last_source: Option<(usize, SourceId)>,
    source_ids: FxHashMap<usize, SourceId>,
    index: FxHashMap<Span, u32>,
    recent: [Option<(Span, u32)>; 4],
    spans: Vec<(Span, LocalCoverageSpan)>,
    trace_sites: FxHashMap<CoverageTraceSite, u64>,
}

/// A span's counts in one handle. Boolean and loop decisions, the counts
/// a loop updates on every pass, are held apart from the other outcomes.
#[derive(Default)]
struct LocalCoverageSpan {
    decisions: [[Option<u64>; 2]; 2],
    counts: CoverageSpan,
}

impl LocalCoverageSpan {
    fn into_counts(self) -> CoverageSpan {
        let mut counts = self.counts;
        for (kind, values) in self.decisions.into_iter().enumerate() {
            for (value, count) in values.into_iter().enumerate() {
                let Some(count) = count else { continue };
                let value = value == 1;
                let outcome = if kind == CoverageDecision::Bool as usize { CoverageOutcome::Bool(value) } else { CoverageOutcome::Loop(value) };
                *counts.outcomes.entry(outcome).or_default() += count;
            }
        }
        counts
    }
}

impl CoverageLocal {
    fn span(&mut self, span: Span) -> &mut LocalCoverageSpan {
        let slot = (span.start() ^ span.end().rotate_left(2)) & 3;
        let index = match self.recent[slot] {
            Some((recent, index)) if recent == span => index,
            _ => {
                let next = self.spans.len() as u32;
                let index = *self.index.entry(span).or_insert(next);
                if index == next {
                    self.spans.push((span, LocalCoverageSpan::default()));
                }
                self.recent[slot] = Some((span, index));
                index
            }
        };
        &mut self.spans[index as usize].1
    }
}

impl CoverageCounts {
    fn new(shared: Arc<CoverageShared>) -> Self {
        Self { shared, local: RefCell::default() }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CoverageData> {
        self.shared.data.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn flush(&self) {
        let (spans, trace_sites) = {
            let mut local = self.local.borrow_mut();
            local.index.clear();
            local.recent = Default::default();
            (
                std::mem::take(&mut local.spans),
                std::mem::take(&mut local.trace_sites),
            )
        };
        if spans.is_empty() && trace_sites.is_empty() { return; }
        let mut data = self.lock();
        for (span, counts) in spans {
            data.hits.entry(span).or_default().merge(counts.into_counts());
        }
        for (site, count) in trace_sites {
            let total = data.trace_sites.entry(site).or_default();
            *total = total.saturating_add(count);
        }
    }
}

impl Clone for CoverageCounts {
    fn clone(&self) -> Self {
        Self::new(Arc::clone(&self.shared))
    }
}

impl Drop for CoverageCounts {
    fn drop(&mut self) {
        self.flush();
    }
}

impl CoverageCounts {
    /// The handle's counts for `span`, registering its source file with the
    /// collector the first time the handle sees it.
    fn span_counts<'a>(&self, local: &'a mut CoverageLocal, sources: &SourceMap, span: Span) -> &'a mut LocalCoverageSpan {
        let file = sources.get(span.source_id).expect("coverage span source is missing");
        let identity = file as *const _ as usize;
        let id = match local.last_source {
            Some((last, id)) if last == identity => id,
            _ => {
                let id = match local.source_ids.get(&identity) {
                    Some(&id) => id,
                    None => {
                        let id = self.lock().source_id(identity, file, sources);
                        local.source_ids.insert(identity, id);
                        id
                    }
                };
                local.last_source = Some((identity, id));
                id
            }
        };
        local.span(Span::new(id, span.start(), span.end()))
    }

    /// Counts a two-way decision: `taken` once, the other outcome zero times.
    fn decide(&self, sources: &SourceMap, span: Span, kind: CoverageDecision, taken: bool) {
        let mut local = self.local.borrow_mut();
        let counts = &mut self.span_counts(&mut local, sources, span).decisions[kind as usize];
        *counts[usize::from(taken)].get_or_insert(0) += 1;
        counts[usize::from(!taken)].get_or_insert(0);
    }
}

#[derive(Clone, Copy)]
enum CoverageDecision {
    Bool = 0,
    Loop = 1,
}

fn coverage_count(coverage: &CoverageCounts, sources: &SourceMap, span: Span, outcome: Option<CoverageOutcome<'_>>, count: u64) {
    let mut local = coverage.local.borrow_mut();
    let hits = coverage.span_counts(&mut local, sources, span);
    match outcome {
        None => *hits.counts.statement.get_or_insert(0) += count,
        Some(CoverageOutcome::Bool(value)) => *hits.decisions[CoverageDecision::Bool as usize][usize::from(value)].get_or_insert(0) += count,
        Some(CoverageOutcome::Loop(value)) => *hits.decisions[CoverageDecision::Loop as usize][usize::from(value)].get_or_insert(0) += count,
        Some(CoverageOutcome::MatchKey(key)) => {
            if let Some(value) = hits.counts.match_keys.get_mut(key.as_ref()) { *value += count; }
            else { hits.counts.match_keys.insert(key.into_owned(), count); }
        }
        Some(outcome) => *hits.counts.outcomes.entry(outcome.owned()).or_default() += count,
    }
}

struct LoweredSharedState {
    par_map_depth: usize,
    /// Workers started where waits outlive a recorded primary signal (in
    /// cleanup, in a hook, or after the run's outcome was decided) treat it as
    /// their parent does: it ends their work only by escalating.
    waits_outlive_primary: bool,
    /// The `within` scopes open where the workers were started. A worker
    /// obeys them too, and its timeout error unwinds in the evaluator that
    /// owns the scope.
    within_deadlines: Vec<WithinDeadline>,
    sources: Arc<SourceMap>,
    coverage: Option<Arc<CoverageShared>>,
    module_cache: Option<Arc<crate::prepared_cache::PreparedCache>>,
    command_name: String,
    script_operand: Option<Arc<str>>,
    exe_path: String,
    scopes: Vec<FxHashMap<Name, RuntimeBindingIdentity>>,
    script_arguments: Arc<ScriptArguments>,
    binding_values: Arc<BindingStore>,
    binding_graph_edges: Arc<FxHashMap<RuntimeBindingIdentity, Vec<u64>>>,
    binding_namespace_leases: BindingNamespaceLeases,
    module_export_signatures:
        Arc<FxHashMap<crate::runtime::value::FunctionName, ModuleExportSignature>>,
    indexed_program: Option<Arc<FullProgram>>,
    indexed_dynamic_functions: Arc<FxHashMap<QualifiedName, DynamicFunction>>,
    module_value_cache: Arc<FxHashMap<OsString, lowered_run::CachedModule>>,
    function_modules: Arc<FxHashMap<Name, String>>,
    qualified_function_modules: Arc<FxHashMap<QualifiedName, String>>,
    active_modules: Vec<OsString>,
    module_roots: Arc<[PathBuf]>,
    cwd: PathBuf,
    env: RuntimeEnv,
    force_frames: bool,
    route_witness_sink: Option<route_witness::RouteWitnessSink>,
    route_witness_invocation: Option<route_witness::InvocationContext>,
    #[cfg(feature = "native-tests")]
    native_test_host: Option<NativeTestHost>,
    #[cfg(feature = "native-tests")]
    test_host_effects: Option<Arc<Mutex<TestHostEffects>>>,
    #[cfg(feature = "native-tests")]
    test_temp_counter: Arc<std::sync::atomic::AtomicU64>,
    #[cfg(feature = "native-tests")]
    linux_fake: Option<Arc<LinuxFake>>,
    #[cfg(feature = "native-tests")]
    unix_fake: Option<Arc<UnixFake>>,
}

#[cfg(feature = "native-tests")]
#[derive(Clone)]
pub(crate) enum TestObservation {
    None,
    Trace,
    Coverage,
    Impact(Arc<Mutex<Option<ImpactPaths>>>),
}

#[cfg(feature = "native-tests")]
impl PreparedTestProgram {
    pub fn eval_test(
        &self,
        test_name: &str,
        ctx: Value,
        trace_enabled: bool,
        force_frames: bool,
        env_overlay: Vec<(Vec<u8>, Vec<u8>)>,
        cancellation: TestCancellation,
    ) -> TestEvalOutput {
        let observation = if trace_enabled { TestObservation::Trace } else { TestObservation::None };
        self.eval_test_observed(test_name, ctx, observation, force_frames, env_overlay, cancellation)
    }

    /// Evaluate a native XSHT coverage case. A nested coverage environment
    /// alone never changes the format of a public full trace.
    #[doc(hidden)]
    pub fn eval_test_for_coverage(
        &self,
        test_name: &str,
        ctx: Value,
        force_frames: bool,
        env_overlay: Vec<(Vec<u8>, Vec<u8>)>,
        cancellation: TestCancellation,
    ) -> TestEvalOutput {
        self.eval_test_observed(test_name, ctx, TestObservation::Coverage, force_frames, env_overlay, cancellation)
    }

    #[doc(hidden)]
    pub fn eval_test_for_impact(
        &self,
        test_name: &str,
        ctx: Value,
        force_frames: bool,
        env_overlay: Vec<(Vec<u8>, Vec<u8>)>,
        cancellation: TestCancellation,
    ) -> (TestEvalOutput, Option<ImpactPaths>) {
        let paths = Arc::new(Mutex::new(None));
        let output = self.eval_test_observed(test_name, ctx, TestObservation::Impact(Arc::clone(&paths)), force_frames, env_overlay, cancellation.clone());
        let paths = if cancellation.level() == 0 && output.output.status == 0 && output.output.diagnostics.is_empty() {
            paths.lock().ok().and_then(|mut paths| paths.take())
        } else {
            None
        };
        (output, paths)
    }

    fn eval_test_observed(
        &self,
        test_name: &str,
        ctx: Value,
        observation: TestObservation,
        force_frames: bool,
        env_overlay: Vec<(Vec<u8>, Vec<u8>)>,
        cancellation: TestCancellation,
    ) -> TestEvalOutput {
        let (route_witness_invocation, env_overlay) =
            match route_witness::take_invocation_context(env_overlay) {
            Ok(context) => context,
            Err(message) => return self.invalid_route_witness_invocation(message),
        };
        self.eval_test_with_route_witness_sink(
            test_name,
            ctx,
            observation,
            force_frames,
            env_overlay,
            cancellation,
            None,
            route_witness_invocation,
        )
    }

    fn invalid_route_witness_invocation(&self, message: String) -> TestEvalOutput {
        let diagnostic = runtime_diagnostic(
            self.script_span,
            &message,
            DiagnosticCode::RuntimeError,
        );
        TestEvalOutput {
            output: EvalOutput {
                diagnostics: vec![diagnostic],
                sources: Arc::clone(&self.shared.sources),
                status: 3,
                ..EvalOutput::default()
            },
            result: Some(module_error("route-witness", &message, self.script_span)),
        }
    }

    pub(crate) fn eval_test_with_route_witness_sink(
        &self,
        test_name: &str,
        ctx: Value,
        observation: TestObservation,
        force_frames: bool,
        env_overlay: Vec<(Vec<u8>, Vec<u8>)>,
        cancellation: TestCancellation,
        route_witness_sink: Option<route_witness::RouteWitnessSink>,
        route_witness_invocation: Option<route_witness::InvocationContext>,
    ) -> TestEvalOutput {
        let symbols = self.symbols.clone();
        run_eval(move || {
            symbols.with_current(|| {
                let trace_enabled = !matches!(&observation, TestObservation::None);
                if !trace_enabled && let Some(failure) = &self.setup_failure {
                    return failure.clone();
                }
                let shared = if trace_enabled {
                    &self.shared
                } else {
                    &self.setup_shared
                };
                let mut evaluator = Evaluator::new_lowered_worker(shared);
                evaluator.test_temp_counter = Arc::default();
                evaluator.test_host_effects = Some(Arc::default());
                evaluator.route_witness_sink = route_witness_sink;
                evaluator.route_witness_invocation = route_witness_invocation;
                evaluator.force_frames |= force_frames;
                evaluator.capture_process_output = true;
                evaluator.test_cancellation = Some(cancellation);
                let coverage_enabled = env_overlay.iter().any(|(name, _)|
                    name == crate::execution::script::XSH_COVERAGE_TRACE_DIR.as_bytes());
                for (name, value) in env_overlay {
                    evaluator = evaluator.with_env_var(name, value);
                }
                evaluator = evaluator.without_harness_control_env();
                if matches!(&observation, TestObservation::Coverage | TestObservation::Impact(_)) {
                    evaluator = evaluator.with_coverage_tracing();
                    if let TestObservation::Impact(paths) = observation {
                        if let Ok(mut collected) = paths.lock() {
                            *collected = Some(BTreeMap::new());
                        }
                        if let Some(coverage) = &mut evaluator.coverage {
                            Arc::get_mut(&mut coverage.shared).expect("new coverage collector").impact = Some(paths);
                        }
                    }
                } else {
                    if coverage_enabled {
                        evaluator = evaluator.with_coverage();
                    }
                    if trace_enabled {
                        evaluator = evaluator.with_tracing();
                    }
                }
                if trace_enabled {
                    evaluator.eval_installed_indexed_test_inner(
                        &self.plan,
                        self.script_span,
                        test_name,
                        ctx,
                    )
                } else {
                    evaluator.eval_installed_test_call_inner(self.script_span, test_name, ctx)
                }
            })
        })
    }
}

struct ScopeParent {
    scope: u64,
    parent: u64,
    /// The number of parent steps to a scope with no entry of its own.
    depth: u32,
}

/// Scope parents in scope order, with each scope's depth so descent can skip
/// chains that are too shallow before walking them.
#[derive(Default)]
struct ScopeParents(Vec<ScopeParent>);

impl ScopeParents {
    fn find(&self, scope: u64) -> Option<usize> {
        match self.0.last() {
            Some(last) if last.scope == scope => Some(self.0.len() - 1),
            _ => self.0.binary_search_by_key(&scope, |entry| entry.scope).ok(),
        }
    }

    fn get(&self, scope: &u64) -> Option<&u64> {
        self.find(*scope).map(|at| &self.0[at].parent)
    }

    fn depth(&self, scope: u64) -> u32 {
        self.find(scope).map_or(0, |at| self.0[at].depth)
    }

    #[cfg(test)]
    fn contains_key(&self, scope: &u64) -> bool {
        self.find(*scope).is_some()
    }

    fn insert(&mut self, scope: u64, parent: u64) {
        if self.0.last().is_none_or(|last| last.scope < scope) {
            let depth = self.depth(parent) + 1;
            self.0.push(ScopeParent { scope, parent, depth });
            return;
        }
        match self.0.binary_search_by_key(&scope, |entry| entry.scope) {
            Ok(at) => {
                if self.0[at].parent == parent {
                    return;
                }
                self.0[at].parent = parent;
                // A reparented scope (a resumed producer) changes the depth of the
                // scopes entered inside it, which follow it in scope order.
                for index in at..self.0.len() {
                    let parent = self.0[index].parent;
                    let depth = self.0.binary_search_by_key(&parent, |entry| entry.scope)
                        .map_or(0, |parent_at| self.0[parent_at].depth) + 1;
                    self.0[index].depth = depth;
                }
            }
            Err(at) => {
                let depth = self.depth(parent) + 1;
                self.0.insert(at, ScopeParent { scope, parent, depth });
            }
        }
    }

    fn remove(&mut self, scope: &u64) {
        if self.0.last().is_some_and(|last| last.scope == *scope) {
            self.0.pop();
        } else if let Some(at) = self.find(*scope) {
            self.0.remove(at);
        }
    }
}

impl FromIterator<(u64, u64)> for ScopeParents {
    fn from_iter<I: IntoIterator<Item = (u64, u64)>>(entries: I) -> Self {
        let mut parents = Self::default();
        for (scope, parent) in entries {
            parents.insert(scope, parent);
        }
        parents
    }
}

#[derive(Default)]
struct OwnedHostCounts { activities: usize, capabilities: usize }

impl OwnedHostCounts {
    fn count(&self, kind: ResourceKind) -> usize {
        match kind { ResourceKind::Activity => self.activities, ResourceKind::Capability => self.capabilities }
    }
    fn count_mut(&mut self, kind: ResourceKind) -> &mut usize {
        match kind { ResourceKind::Activity => &mut self.activities, ResourceKind::Capability => &mut self.capabilities }
    }
}

/// The shared slot order is creation order across roots, locks, databases and sockets. Ownership
/// belongs to the live slot, so aliases cannot disagree about their lifetime.
struct OwnedHostCapability { owner_scope: u64, value: HostCapability }

enum HostCapability { Root(Box<FsRootHandle>), File(std::fs::File), Map(crate::modules::fs::SharedMapping), Lock(std::fs::File), Sqlite(crate::modules::sqlite::Database), Socket(crate::modules::net_socket::NetSocket) }

#[derive(Clone)]
enum OwnedHostResource { Process(u64), Net(u64), Capability(usize), Ssh(u64) }

pub(in crate::runtime::eval) enum FsRootHandle {
    Dir(Root),
    TempDir(crate::modules::fs::TempRoot),
}

impl FsRootHandle {
    pub(in crate::runtime::eval) fn root(&self) -> &Root {
        match self {
            Self::Dir(root) => root,
            Self::TempDir(temp) => temp.root(),
        }
    }
}

pub struct InteractiveCommandContext<'a> {
    pub stdout: &'a mut Vec<u8>,
    pub stderr: &'a mut Vec<u8>,
    pub cwd: &'a std::path::Path,
    pub env: &'a BTreeMap<Vec<u8>, Vec<u8>>,
}

pub type InteractiveCommandDispatcher =
    fn(&str, Vec<Vec<u8>>, &mut InteractiveCommandContext<'_>) -> u8;

impl Evaluator {
    pub(crate) fn install_route_witness_sink(
        &mut self,
        sink: route_witness::RouteWitnessSink,
    ) {
        self.route_witness_sink = Some(sink);
    }

    pub(crate) fn without_harness_control_env(mut self) -> Self {
        self.env.remove_harness_control_env();
        self
    }

    pub(crate) fn with_module_cache(mut self, cache: Option<Arc<crate::prepared_cache::PreparedCache>>) -> Self {
        self.module_cache = cache;
        self
    }

    pub fn new(argv: Vec<String>) -> Self {
        Self::new_with_sources(argv, SourceMap::new())
    }

    pub fn new_with_sources(argv: Vec<String>, sources: SourceMap) -> Self {
        Self::new_with_sources_and_command(argv, sources, "command".to_string())
    }

    pub fn frontend_lowered_stats(&self) -> FrontendLoweredStats {
        if let Some(indexed) = &self.indexed_program {
            return FrontendLoweredStats {
                function_count: indexed.function_count(),
                constructed_functions: indexed.function_count(),
                statement_count: 0,
                expression_count: indexed.instruction_count(),
                pattern_count: 0,
                blocker_events: 0,
                retained_estimate_bytes: indexed.store_retained_bytes(),
            };
        }
        FrontendLoweredStats::default()
    }

    pub fn new_with_shared_sources(argv: Vec<String>, sources: Arc<SourceMap>) -> Self {
        Self::new_with_shared_sources_and_command(argv, sources, "command".to_string())
    }

    pub fn new_with_sources_and_command(
        argv: Vec<String>,
        sources: SourceMap,
        command_name: String,
    ) -> Self {
        Self::new_with_sources_and_command_inner(
            argv.into_iter().map(|word| Value::Str(word.into())).collect(),
            Arc::new(sources), command_name, None,
        )
    }

    pub fn new_with_shared_sources_and_command(
        argv: Vec<String>,
        sources: Arc<SourceMap>,
        command_name: String,
    ) -> Self {
        Self::new_with_sources_and_command_inner(
            argv.into_iter().map(|word| Value::Str(word.into())).collect(),
            sources, command_name, None,
        )
    }

    fn new_with_sources_and_command_inner(
        argv: Vec<Value>,
        sources: Arc<SourceMap>,
        command_name: String,
        cwd: Option<PathBuf>,
    ) -> Self {
        let cwd = cwd.unwrap_or_else(|| {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            PROCESS_CWD.get_or_init(|| cwd.clone());
            cwd
        });
        Self {
            sources,
            command_name,
            script_operand: None,
            // The invocation name is available without reading process metadata.
            exe_path: std::env::args_os()
                .next()
                .and_then(|arg| arg.into_string().ok())
                .unwrap_or_default(),
            scopes: vec![FxHashMap::default()],
            script_arguments: Arc::new(ScriptArguments::new(argv, false)),
            binding_values: Arc::new(BindingStore::default()),
            binding_graph_edges: Arc::new(FxHashMap::default()),
            binding_keys_revision: 0,
            dynamic_functions_revision: 0,
            pruned_generation_revision: 0,
            prunable_binding_namespaces: FxHashSet::default(),
            pruned_bindings: None,
            binding_namespace_leases: BindingNamespaceLeases::default(),
            module_export_signatures: Arc::new(FxHashMap::default()),
            indexed_program: None,
            stream_consumer_program: None,
            indexed_root_slots: None,
            checked_storage_record: Default::default(),
            scope_write_revision: 0,
            root_refresh_pending: false,
            indexed_dynamic_functions: Arc::new(FxHashMap::default()),
            lowered_slot_pool: Vec::new(),
            module_value_cache: Arc::new(FxHashMap::default()),
            function_modules: Arc::new(FxHashMap::default()),
            qualified_function_modules: Arc::new(FxHashMap::default()),
            active_modules: Vec::new(),
            module_roots: Arc::from(Vec::new()),
            stdout: Vec::new(),
            stderr: Vec::new(),
            shared_stdio: false,
            capture_process_output: false,
            cwd,
            env: RuntimeEnv::inherited(),
            interactive: false,
            interactive_command_dispatcher: None,
            last_status: None,
            trace_enabled: false,
            profile: None,
            scalar_call_recorder: Default::default(),
            coverage: None,
            module_cache: None,
            pending_value_block_flow: None,
            pending_stream_item_error_unwind: false,
            cleanup_error_contexts: Vec::new(),
            trace_events: Vec::new(),
            trace_limit: None,
            trace_dropped_events: 0,
            event_stack: Vec::new(),
            call_stack: Vec::new(),
            pending_traceback: None,
            unix_next_pid: 1000,
            host_capabilities: BTreeMap::new(),
            next_host_capability: 0,
            resource_owner: Arc::new(()),
            net_runtime: None,
            net_agents: FxHashMap::default(),
            net_pool_options: FxHashMap::default(),
            utils_cache: FxHashMap::default(),
            signal_hooks: FxHashMap::default(),
            signal_handler_guards: Vec::new(),
            daemon_signal_capture: None,
            active_process_groups: Vec::new(),
            next_process_handle_id: 1,
            process_handles: BTreeMap::new(),
            next_net_job_id: 1,
            net_jobs: BTreeMap::new(),
            next_stream_id: 1,
            owned_streams: BTreeMap::new(),
            pending_stream_captures: Vec::new(),
            pending_stream_capture_error: None,
            net_job_reserved_response_bytes: 0,
            network_wait_depth: 0,
            stage_abandoned: None,
            stage_abandon_delivered: false,
            stage_stop_observed: false,
            within_deadlines: Vec::new(),
            next_within_id: 1,
            scope_ids: vec![0],
            next_runtime_scope_id: 1,
            owned_scope_parents: ScopeParents::default(),
            owned_scope_counts: FxHashMap::default(),
            signal_state: EvaluatorSignalState::default(),
            cleanup_depth: 0,
            par_map_depth: None,
            frame_machine_depth: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            frame_scratch:
                crate::runtime::eval::lowered_run::indexed_run::explicit_run::FrameScratch::default(
                ),
            force_frames: force_frames_from_marker(
                std::env::var_os(FORCE_FRAMES_ENV).as_deref(),
            ),
            route_witness_sink: None,
            route_witness_invocation: None,
            live_process_streams: 0,
            #[cfg(feature = "native-tests")]
            test_host_effects: None,
            #[cfg(feature = "native-tests")]
            native_test_host: None,
            #[cfg(feature = "native-tests")]
            linux_fake: None,
            #[cfg(feature = "native-tests")]
            unix_fake: None,
            #[cfg(feature = "native-tests")]
            test_cancellation: None,
            #[cfg(feature = "native-tests")]
            test_temp_counter: Arc::default(),
        }
    }

    /// Construct a byte entry's argument binding without decoding OS words.
    pub(crate) fn new_with_byte_sources_and_command(
        arguments: Vec<Vec<u8>>,
        sources: Arc<SourceMap>,
        command_name: String,
    ) -> Self {
        Self::new_with_sources_and_command_inner(
            arguments.into_iter().map(Value::Bytes).collect(),
            sources, command_name, None,
        )
    }

    fn include_sources(&mut self, sources: &SourceMap) {
        if sources.files().iter().any(|file| self.sources.get(file.id()).is_none()) {
            Arc::make_mut(&mut self.sources).include(sources);
        }
    }

    #[cfg(all(test, feature = "native-lex"))]
    pub(crate) fn assert_prepared_argument_observation(
        &self, byte_entry: bool, expected: &[OsString], operand: &str, command: &str,
    ) {
        assert!(self.indexed_program.is_some(), "checked indexed program installed");
        assert_eq!(self.script_arguments.byte_entry, byte_entry);
        assert_eq!(self.command_name, command);
        assert_eq!(self.script_operand.as_deref(), Some(operand));
        assert!(self.stdout.is_empty() && self.stderr.is_empty(), "no execution output");
        let Value::List(words) = self.script_arguments.binding.value.clone().into_value()
            else { panic!("prepared argument binding is not a list") };
        assert_eq!(words.len(), expected.len());
        for (word, expected) in words.iter().zip(expected) {
            let bytes = match word {
                Value::Str(text) if !byte_entry => text.as_bytes(),
                Value::Bytes(bytes) if byte_entry => bytes.as_slice(),
                _ => panic!("prepared argument has wrong checked type"),
            };
            assert_eq!(bytes, expected.as_bytes());
        }
    }

    pub fn into_sources(self) -> SourceMap {
        Arc::try_unwrap(Arc::clone(&self.sources)).unwrap_or_else(|sources| (*sources).clone())
    }

    /// Treats buffered output as this process's stdout and stderr: it is
    /// written out before any child that shares those streams starts or is
    /// waited on, instead of only when the run finishes.
    pub fn with_shared_stdio(mut self) -> Self {
        self.shared_stdio = true;
        self
    }

    pub(super) fn flush_shared_stdio(&mut self) {
        use std::io::Write;
        if !self.shared_stdio || self.capture_process_output {
            return;
        }
        if !self.stdout.is_empty() {
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(&self.stdout);
            let _ = stdout.flush();
            self.stdout.clear();
        }
        if !self.stderr.is_empty() {
            let _ = std::io::stderr().lock().write_all(&self.stderr);
            self.stderr.clear();
        }
    }

    pub fn profile_calibration_ns() -> u64 {
        let mut state = ProfileState::default();
        let key = SiteKey { kind: SiteKind::Proc, definition: None, call_site: None, module: None, function_name: None };
        state.enter(key.clone());
        state.exit();
        let mut samples = [0; 5];
        for sample in &mut samples {
            let start = Instant::now();
            for _ in 0..128 { state.enter(key.clone()); state.exit(); }
            std::hint::black_box(&state);
            *sample = profile::nanos(start) / 256;
        }
        samples.sort_unstable();
        samples[2]
    }

    pub fn with_profiling(mut self) -> Self {
        self.profile = Some(Box::new(ProfileState::default()));
        self
    }

    fn profile_enter(&mut self, kind: SiteKind, definition: Option<Span>, call_site: Option<Span>) {
        if let Some(profile) = &mut self.profile { profile.enter(SiteKey { kind, definition, call_site, module: None, function_name: None }); }
    }

    /// Whether a scalar call's route must record the calls it runs: a
    /// profile or a trace attributes each call to its own site, and coverage
    /// counts the statements of each plan it keeps.
    #[inline]
    pub(in crate::runtime::eval) fn observes_scalar_calls(&self) -> bool {
        self.profile.is_some() || self.trace_enabled || self.coverage.is_some()
    }

    /// Runs one scalar call on `plan` under observation. Under coverage a
    /// plan whose branches or calls lack their own events declines, and a
    /// kept result counts each of the plan's statements once, as the frame
    /// route does for a call that completes.
    #[inline(never)]
    pub(in crate::runtime::eval) fn observe_scalar_plan<T>(
        &mut self,
        sources: &SourceMap,
        site: indexed::full::scalar_calls::ScalarCallSite,
        (statement_spans, needs_frame_for_observation): (&[Span], bool),
        evaluate: impl FnOnce(&mut profile::ScalarCallRecorder) -> Result<Option<T>, RuntimeError>,
    ) -> Result<Option<T>, RuntimeError> {
        if self.coverage.is_some() && needs_frame_for_observation {
            return Ok(None);
        }
        let result = self.observe_scalar_call(sources, site, evaluate);
        if let Ok(Some(_)) = &result {
            for &span in statement_spans {
                self.coverage_hit(sources, span, None);
            }
        }
        result
    }

    /// Runs one scalar call on its plan and records it, with every call the
    /// plan runs inside it, only when the plan's result is kept.
    #[inline(never)]
    pub(in crate::runtime::eval) fn observe_scalar_call<T, E>(
        &mut self,
        sources: &SourceMap,
        site: indexed::full::scalar_calls::ScalarCallSite,
        evaluate: impl FnOnce(&mut profile::ScalarCallRecorder) -> Result<Option<T>, E>,
    ) -> Result<Option<T>, E> {
        let mut recorder = std::mem::take(&mut self.scalar_call_recorder);
        let result = recorder.observe_call(site, self.coverage.is_some(), evaluate);
        let trace_unwind = self.replay_scalar_calls(&mut recorder, sources, 0);
        debug_assert!(trace_unwind.is_empty());
        result
    }

    /// Runs a scalar plan body whose own call was already entered on the
    /// frame route, and records the calls it runs inside.
    #[inline(never)]
    pub(in crate::runtime::eval) fn observe_scalar_body<T, E>(
        &mut self,
        sources: &SourceMap,
        evaluate: impl FnOnce(&mut profile::ScalarCallRecorder) -> Result<T, E>,
    ) -> (Result<T, E>, Vec<indexed::full::scalar_calls::ScalarCallSite>) {
        let mut recorder = std::mem::take(&mut self.scalar_call_recorder);
        let (result, unwind) = recorder.observe_body(evaluate);
        let trace_unwind = self.replay_scalar_calls(&mut recorder, sources, unwind);
        (result, trace_unwind)
    }

    fn replay_scalar_calls(
        &mut self, recorder: &mut profile::ScalarCallRecorder, sources: &SourceMap, unwind_count: usize,
    ) -> Vec<indexed::full::scalar_calls::ScalarCallSite> {
        if let Some(profile) = &mut self.profile {
            profile.replay_scalar_calls(recorder, sources);
        }
        let mut trace_unwind = Vec::new();
        if self.trace_enabled {
            let mut open = Vec::new();
            let calls = recorder.calls();
            let first_unwind = calls.len() - unwind_count;
            for (index, (site, at)) in calls.enumerate() {
                match site {
                    Some(site) => {
                        match site {
                            indexed::full::scalar_calls::ScalarSite::Call(call) => {
                                let name = call.function.display_name();
                                self.trace_enter_at(TraceKind::PureEnter, Some(call.call_span), Some(call.definition_span), Some(&name), at);
                            }
                            indexed::full::scalar_calls::ScalarSite::Method(method) => {
                                let name = format!("{}.{}", method.receiver, method.name);
                                self.trace_enter_at(TraceKind::MethodCall, Some(method.span), None, Some(&name), at);
                            }
                        }
                        open.push(site);
                    }
                    None => match open.pop().expect("a recorded exit closes a recorded call") {
                        // The frame route attributes errors before it unwinds functions;
                        // methods finish dispatch first, even when the method fails.
                        indexed::full::scalar_calls::ScalarSite::Call(call) if index >= first_unwind => {
                            trace_unwind.push(call);
                        }
                        indexed::full::scalar_calls::ScalarSite::Call(call) => {
                            let name = call.function.display_name();
                            self.trace_exit_at(TraceKind::PureExit, Some(call.call_span), Some(&name), at);
                        }
                        indexed::full::scalar_calls::ScalarSite::Method(method) => {
                            let name = format!("{}.{}", method.receiver, method.name);
                            self.trace_exit_at(TraceKind::MethodResult, Some(method.span), Some(&name), at);
                        }
                    },
                }
            }
        }
        if let Some(coverage) = &self.coverage {
            for &event in recorder.coverage_events() {
                match event {
                    profile::ScalarCoverageEvent::Bool(span, Some(taken)) =>
                        coverage_count(coverage, sources, span, Some(CoverageOutcome::Bool(taken)), 1),
                    profile::ScalarCoverageEvent::Bool(span, None) => {
                        for taken in [false, true] {
                            coverage_count(coverage, sources, span, Some(CoverageOutcome::Bool(taken)), 0);
                        }
                    }
                    profile::ScalarCoverageEvent::IfSelection { span, branches, selected } => {
                        for ordinal in 0..branches {
                            coverage_count(coverage, sources, span, Some(CoverageOutcome::IfArm(usize::from(ordinal))), u64::from(selected == ordinal));
                        }
                        coverage_count(coverage, sources, span, Some(CoverageOutcome::IfElse), u64::from(selected == branches));
                    }
                    profile::ScalarCoverageEvent::Statement(span) =>
                        coverage_count(coverage, sources, span, None, 1),
                }
            }
        }
        recorder.reset();
        self.scalar_call_recorder = std::mem::take(recorder);
        trace_unwind
    }

    fn trace_scalar_error_exits(&mut self, calls: &[indexed::full::scalar_calls::ScalarCallSite]) {
        for call in calls {
            let name = call.function.display_name();
            self.trace_exit_with_definition(
                TraceKind::PureExit, Some(call.call_span), Some(call.definition_span), Some(&name), TracePayload::None,
            );
        }
    }

    fn profile_exit(&mut self) {
        if let Some(profile) = &mut self.profile { profile.exit(); }
    }

    fn profile_opaque(&mut self, kind: &'static str, span: Span, start: Option<Instant>, overlapping: bool) {
        if let (Some(profile), Some(start)) = (&mut self.profile, start) { profile.opaque(kind, Some(span), profile::nanos(start), overlapping); }
    }

    pub fn with_tracing(mut self) -> Self {
        self.trace_enabled = true;
        self
    }

    pub fn with_coverage(self) -> Self {
        self.with_coverage_mode(false)
    }

    pub(crate) fn with_coverage_tracing(self) -> Self {
        self.with_tracing().with_coverage_mode(true)
    }

    fn with_coverage_mode(mut self, counted_trace: bool) -> Self {
        self.coverage = Some(CoverageCounts::new(Arc::new(CoverageShared {
            counted_trace,
            #[cfg(feature = "native-tests")]
            impact: None,
            data: Mutex::new(CoverageData { sources: (*self.sources).clone(), source_ids: FxHashMap::default(), source_snapshots: Vec::new(), hits: BTreeMap::new(), trace_sites: BTreeMap::new() }),
        })));
        self
    }

    fn coverage_hit(&mut self, sources: &SourceMap, span: Span, outcome: Option<CoverageOutcome<'_>>) {
        if let Some(coverage) = &self.coverage {
            coverage_count(coverage, sources, span, outcome, 1);
        }
    }

    fn coverage_decision(&self, sources: &SourceMap, span: Span, kind: &str, taken: bool) {
        if let Some(coverage) = &self.coverage {
            let kind = match kind { "bool" => CoverageDecision::Bool, "loop" => CoverageDecision::Loop, _ => unreachable!() };
            coverage.decide(sources, span, kind, taken);
        }
    }

    fn coverage_try(&self, sources: &SourceMap, span: Span, value: &LoweredValue) {
        if let Some(coverage) = &self.coverage
            && sources.span_text(span).is_some_and(|text| text.trim_end().ends_with('?'))
        {
            for (outcome, taken) in [
                (CoverageOutcome::TryContinue, matches!(value, LoweredValue::ResultOk(_))),
                (CoverageOutcome::TryExit, matches!(value, LoweredValue::ResultErr(_))),
            ] {
                coverage_count(coverage, sources, span, Some(outcome), u64::from(taken));
            }
        }
    }

    fn take_trace_events(&mut self) -> Vec<TraceEvent> {
        if let Some(coverage) = self.coverage.take() {
            coverage.flush();
            let mut coverage = coverage.lock();
            self.sources = Arc::new(coverage.sources.clone());
            let mut hits = Vec::new();
            for (span, counts) in std::mem::take(&mut coverage.hits) {
                if let Some(count) = counts.statement { hits.push(((span, None), count)); }
                hits.extend(counts.outcomes.into_iter().map(|(outcome, count)| ((span, Some(outcome.render())), count)));
                hits.extend(counts.match_keys.into_iter().map(|(key, count)| ((span, Some(format!("match:key:{key}"))), count)));
            }
            hits.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            for ((span, outcome), count) in hits {
                let kind = if outcome.is_some() { TraceKind::CoverageBranch } else { TraceKind::CoverageStatement };
                let event = TraceEvent::new(next_event_id(&self.trace_events), kind)
                    .with_span(span)
                    .with_payload(TracePayload::Coverage { count, outcome });
                self.trace_events.push(event);
            }
            for (site, count) in std::mem::take(&mut coverage.trace_sites) {
                let event_id = next_event_id(&self.trace_events);
                self.trace_events.push(site.into_event(event_id, count));
            }
        }
        std::mem::take(&mut self.trace_events)
    }

    pub fn with_trace_limit(mut self, limit: usize) -> Self {
        self.trace_limit = Some(limit);
        self
    }

    fn record_trace_event(&mut self, event: TraceEvent) {
        if let Some(coverage) = &self.coverage
            && coverage.shared.counted_trace
        {
            let site = CoverageTraceSite::of(event);
            let mut local = coverage.local.borrow_mut();
            let count = local.trace_sites.entry(site).or_default();
            *count = count.saturating_add(1);
            return;
        }
        if self.trace_limit.is_some_and(|limit| self.trace_events.len() >= limit) {
            self.trace_dropped_events += 1;
        } else {
            self.trace_events.push(event);
        }
    }

    /// Supplies the script operand exactly as passed to the execution frontend.
    pub fn with_script_operand(mut self, operand: &str) -> Self {
        self.script_operand = Some(Arc::from(operand));
        self
    }

    pub fn with_module_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.module_roots = Arc::from(roots);
        self
    }

    #[cfg(feature = "native-tests")]
    pub fn with_native_test_host(mut self, host: NativeTestHost) -> Self {
        self.native_test_host = Some(host);
        self
    }

    fn register_indexed_signal_hook(
        &mut self,
        signal: &str,
        pre_cancel: Option<&str>,
        program: Arc<indexed::full::FullProgram>,
        driver_step: usize,
        body: u32,
        hook_slots: Vec<LoweredTopLevelSlot>,
        slot_count: usize,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if self.daemon_signal_capture.is_some() {
            return Err(RuntimeError::new("signal-hook", "entry-script signal hooks conflict with signal capture").with_span(span));
        }
        let signal = normalize_hook_signal(signal, span).map_err(|rejection| {
            RuntimeError::new("signal-hook", signal_rejection_message(signal, rejection))
                .with_span(span)
        })?;
        let pre_cancel = match pre_cancel {
            Some(literal) => DurationValue::from_literal(literal).ok_or_else(|| {
                RuntimeError::new("signal-hook", "`--pre-cancel` expects a duration literal")
                    .with_span(span)
            })?,
            None => DurationValue { millis: 150 },
        };
        let Some(guard) = install_hook_signal_handler(signal.number)
            .map_err(|error| RuntimeError::host("signal-hook", &error).with_span(span))?
        else {
            // Keep an ignored disposition ignored, including the evaluator's
            // shortcut for signals sent to its own process.
            return Ok(());
        };
        self.signal_handler_guards.push(guard);
        #[cfg(feature = "native-tests")]
        crate::runtime::process::native_test_pause_signal_hook_arming()
            .map_err(|error| RuntimeError::host("signal-hook", &error).with_span(span))?;
        let ignore_pending_primary = signal_snapshot().primary == Some(signal.number);
        self.signal_hooks.insert(
            signal.name.clone(),
            RegisteredSignalHook {
                signal,
                pre_cancel,
                indexed_body: RegisteredIndexedSignalBody {
                    program,
                    driver_step,
                    body,
                    slot_count,
                },
                lowered_slots: hook_slots,
                scope: self.scopes.first().cloned().unwrap_or_default(),
                script_arguments: Arc::clone(&self.script_arguments),
                binding_values: Arc::clone(&self.binding_values),
                binding_graph_edges: Arc::clone(&self.binding_graph_edges),
                span,
                ignore_pending_primary,
            },
        );
        self.prune_binding_values();
        Ok(())
    }

    fn lowered_shared_state(&self) -> Arc<LoweredSharedState> {
        // Prepared test and module snapshots outlive a single invocation.
        self.snapshot_lowered_state(false)
    }

    fn lowered_worker_state(&self) -> Arc<LoweredSharedState> {
        self.snapshot_lowered_state(true)
    }

    fn snapshot_lowered_state(&self, for_worker: bool) -> Arc<LoweredSharedState> {
        #[cfg(not(feature = "native-tests"))]
        let _ = for_worker;
        Arc::new(LoweredSharedState {
            par_map_depth: self.par_map_depth(),
            waits_outlive_primary: self.waits_outlive_primary(),
            within_deadlines: self.within_deadlines.clone(),
            sources: self.sources.clone(),
            coverage: self.coverage.as_ref().map(|coverage| Arc::clone(&coverage.shared)),
            module_cache: self.module_cache.clone(),
            command_name: self.command_name.clone(),
            script_operand: self.script_operand.clone(),
            exe_path: self.exe_path.clone(),
            scopes: self.scopes.clone(),
            script_arguments: Arc::clone(&self.script_arguments),
            binding_values: self.binding_values.clone(),
            binding_graph_edges: self.binding_graph_edges.clone(),
            binding_namespace_leases: self.binding_namespace_leases.clone(),
            module_export_signatures: self.module_export_signatures.clone(),
            indexed_program: self.indexed_program.clone(),
            indexed_dynamic_functions: self.indexed_dynamic_functions.clone(),
            module_value_cache: self.module_value_cache.clone(),
            function_modules: self.function_modules.clone(),
            qualified_function_modules: self.qualified_function_modules.clone(),
            active_modules: self.active_modules.clone(),
            module_roots: Arc::clone(&self.module_roots),
            cwd: self.cwd.clone(),
            env: self.env.clone(),
            force_frames: self.force_frames,
            route_witness_sink: self.route_witness_sink.clone(),
            route_witness_invocation: self.route_witness_invocation.clone(),
            #[cfg(feature = "native-tests")]
            native_test_host: self.native_test_host.clone(),
            #[cfg(feature = "native-tests")]
            test_host_effects: if for_worker { self.test_host_effects.clone() } else { None },
            #[cfg(feature = "native-tests")]
            test_temp_counter: Arc::clone(&self.test_temp_counter),
            #[cfg(feature = "native-tests")]
            linux_fake: self.linux_fake.clone(),
            #[cfg(feature = "native-tests")]
            unix_fake: self.unix_fake.clone(),
        })
    }

    fn new_lowered_worker(shared: &LoweredSharedState) -> Self {
        Self {
            sources: shared.sources.clone(),
            command_name: shared.command_name.clone(),
            script_operand: shared.script_operand.clone(),
            exe_path: shared.exe_path.clone(),
            scopes: shared.scopes.clone(),
            script_arguments: Arc::clone(&shared.script_arguments),
            binding_values: shared.binding_values.clone(),
            binding_graph_edges: shared.binding_graph_edges.clone(),
            binding_keys_revision: 0,
            dynamic_functions_revision: 0,
            pruned_generation_revision: 0,
            prunable_binding_namespaces: FxHashSet::default(),
            pruned_bindings: None,
            binding_namespace_leases: shared.binding_namespace_leases.clone(),
            module_export_signatures: shared.module_export_signatures.clone(),
            indexed_program: shared.indexed_program.clone(),
            stream_consumer_program: None,
            indexed_root_slots: None,
            checked_storage_record: Default::default(),
            scope_write_revision: 0,
            root_refresh_pending: false,
            indexed_dynamic_functions: shared.indexed_dynamic_functions.clone(),
            lowered_slot_pool: Vec::new(),
            module_value_cache: shared.module_value_cache.clone(),
            function_modules: shared.function_modules.clone(),
            qualified_function_modules: shared.qualified_function_modules.clone(),
            active_modules: shared.active_modules.clone(),
            module_roots: Arc::clone(&shared.module_roots),
            stdout: Vec::new(),
            stderr: Vec::new(),
            shared_stdio: false,
            capture_process_output: false,
            cwd: shared.cwd.clone(),
            env: shared.env.clone(),
            #[cfg(feature = "native-tests")]
            native_test_host: shared.native_test_host.clone(),
            #[cfg(feature = "native-tests")]
            linux_fake: shared.linux_fake.clone(),
            #[cfg(feature = "native-tests")]
            unix_fake: shared.unix_fake.clone(),
            interactive: false,
            interactive_command_dispatcher: None,
            last_status: None,
            trace_enabled: false,
            profile: None,
            scalar_call_recorder: Default::default(),
            coverage: shared.coverage.clone().map(CoverageCounts::new),
            module_cache: shared.module_cache.clone(),
            pending_value_block_flow: None,
            pending_stream_item_error_unwind: false,
            cleanup_error_contexts: Vec::new(),
            trace_events: Vec::new(),
            trace_limit: None,
            trace_dropped_events: 0,
            event_stack: Vec::new(),
            call_stack: Vec::new(),
            pending_traceback: None,
            unix_next_pid: 1000,
            host_capabilities: BTreeMap::new(),
            next_host_capability: 0,
            resource_owner: Arc::new(()),
            net_runtime: None,
            net_agents: FxHashMap::default(),
            net_pool_options: FxHashMap::default(),
            utils_cache: FxHashMap::default(),
            signal_hooks: FxHashMap::default(),
            signal_handler_guards: Vec::new(),
            daemon_signal_capture: None,
            active_process_groups: Vec::new(),
            next_process_handle_id: 1,
            process_handles: BTreeMap::new(),
            next_net_job_id: 1,
            net_jobs: BTreeMap::new(),
            next_stream_id: 1,
            owned_streams: BTreeMap::new(),
            pending_stream_captures: Vec::new(),
            pending_stream_capture_error: None,
            net_job_reserved_response_bytes: 0,
            network_wait_depth: 0,
            stage_abandoned: None,
            stage_abandon_delivered: false,
            stage_stop_observed: false,
            within_deadlines: shared.within_deadlines.clone(),
            // Scopes a worker opens never share an identity with the ones it
            // inherited.
            next_within_id: shared
                .within_deadlines
                .iter()
                .map(|deadline| deadline.id + 1)
                .max()
                .unwrap_or(1),
            scope_ids: (0..shared.scopes.len() as u64).collect(),
            next_runtime_scope_id: shared.scopes.len() as u64,
            owned_scope_parents: (1..shared.scopes.len() as u64).map(|id| (id, id - 1)).collect(),
            owned_scope_counts: FxHashMap::default(),
            signal_state: EvaluatorSignalState {
                outcome_decided: shared.waits_outlive_primary,
                ..EvaluatorSignalState::default()
            },
            cleanup_depth: 0,
            par_map_depth: (shared.par_map_depth > 0).then(|| Arc::new(shared.par_map_depth.into())),
            frame_machine_depth: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            frame_scratch:
                crate::runtime::eval::lowered_run::indexed_run::explicit_run::FrameScratch::default(
                ),
            force_frames: shared.force_frames,
            route_witness_sink: shared.route_witness_sink.clone(),
            route_witness_invocation: shared.route_witness_invocation.clone(),
            live_process_streams: 0,
            #[cfg(feature = "native-tests")]
            test_host_effects: shared.test_host_effects.clone(),
            #[cfg(feature = "native-tests")]
            test_cancellation: None,
            #[cfg(feature = "native-tests")]
            test_temp_counter: Arc::clone(&shared.test_temp_counter),
        }
    }

    /// Whether the evaluator has been asked to shut down and has no time left
    /// for more items; loops check this between iterations. A non-forced
    /// shutdown still allows deferred cleanup to run to completion.
    #[inline]
    pub(super) fn shutting_down(&self) -> bool {
        self.signal_state.shutdown_complete
            && (self.signal_state.shutdown_force || self.cleanup_depth == 0 && !self.signal_state.outcome_decided)
    }

    /// Record an ordinary failure at the same cleanup checkpoint as success.
    /// A signal already recorded before this decision still owns cancellation.
    fn decide_failure_cleanup(&mut self) {
        if !self.signal_state.shutdown_complete
            && self.signal_state.shutdown_status.is_none()
            && signal_snapshot().primary.is_none()
        {
            self.signal_state.outcome_decided = true;
        }
    }

    /// Whether waits go on despite a recorded primary signal: inside a hook,
    /// and in cleanup that runs after the signal was handled or after the
    /// run's outcome was decided. Only an escalation ends those waits.
    fn waits_outlive_primary(&self) -> bool {
        self.signal_state.hook_running
            || self.signal_state.outcome_decided
            || self.signal_state.shutdown_complete && self.cleanup_depth > 0 && !self.signal_state.shutdown_force
    }

    /// The signal that ends a host wait now, if any; waits that run their own
    /// child processes take the same decision in `check_process_group`.
    pub(super) fn signal_ending_wait(&self) -> Option<i32> {
        let snapshot = signal_snapshot();
        if let Some(escalation) = snapshot.escalation {
            return Some(snapshot.primary.unwrap_or(escalation));
        }
        let primary = snapshot.primary?;
        (!self.waits_outlive_primary()).then_some(primary)
    }

    #[inline]
    pub(super) fn shutdown_abort(&self, span: Span) -> Result<(), RuntimeError> {
        self.shutdown_abort_at(|| span)
    }

    /// `shutdown_abort` with its span built only when the shutdown is reported.
    #[inline(always)]
    pub(super) fn shutdown_abort_at(&self, span: impl Fn() -> Span) -> Result<(), RuntimeError> {
        if self.shutting_down() {
            return Err(self.shutdown_abort_error(span()));
        }
        Ok(())
    }

    /// The checkpoint a long stage or materialization takes between bounded
    /// amounts of work: a deadline, a stopped worker or a signal ends it with
    /// the failure that unwinds the expression.
    #[cold]
    #[inline(never)]
    pub(super) fn stage_checkpoint(&mut self, span: Span) -> Result<(), RuntimeError> {
        self.service_pending_signal(span)?;
        self.shutdown_abort(span)
    }

    /// Whether a deadline, an armed hook or a stage owner can interrupt this
    /// evaluator, so work it runs in one piece has to stay short.
    pub(super) fn expects_interruption(&self) -> bool {
        !self.within_deadlines.is_empty() || !self.signal_hooks.is_empty() || self.stage_abandoned.is_some()
    }

    pub(super) fn blocking_wait_abort(&self, span: Span) -> Result<(), RuntimeError> {
        if !self.signal_state.shutdown_complete {
            return Ok(());
        }
        self.blocking_wait_abort_from_snapshot(span, signal_snapshot())
    }

    fn blocking_wait_abort_from_snapshot(
        &self,
        span: Span,
        snapshot: SignalSnapshot,
    ) -> Result<(), RuntimeError> {
        let escalated = self.signal_state.shutdown_complete && snapshot.escalation.is_some();
        if escalated || self.shutting_down() {
            return Err(self.shutdown_abort_error(span));
        }
        Ok(())
    }

    #[cold]
    fn shutdown_abort_error(&self, span: Span) -> RuntimeError {
        RuntimeError::shutdown_abort(
            self.signal_state.shutdown_status.unwrap_or(3),
            self.signal_state.shutdown_force,
        )
        .with_span(span)
    }

    #[cfg(feature = "native-tests")]
    #[inline]
    fn test_cancel_request(&self) -> TestCancelRequest {
        match self
            .test_cancellation
            .as_ref()
            .map_or(0, TestCancellation::level)
        {
            0 => TestCancelRequest::None,
            1 if self.signal_state.test_cancel_delivered => TestCancelRequest::None,
            1 => TestCancelRequest::Cancel,
            _ if self.signal_state.shutdown_complete => TestCancelRequest::None,
            _ => TestCancelRequest::Force,
        }
    }

    #[cfg(not(feature = "native-tests"))]
    #[inline]
    fn test_cancel_request(&self) -> TestCancelRequest {
        TestCancelRequest::None
    }

    /// Delivers a harness test cancellation. The first request stops owned
    /// children the way an unhooked SIGTERM does and raises one `canceled`
    /// error, which unwinds through ordinary cleanup; a forced request aborts
    /// without cleanup.
    #[cold]
    fn deliver_test_cancel(
        &mut self,
        request: TestCancelRequest,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.signal_state.test_cancel_delivered = true;
        if request == TestCancelRequest::Force {
            self.kill_active_process_groups();
            self.signal_state.shutdown_status = Some(default_signal_status(
                &hook_signal_from_number(libc::SIGTERM),
            ));
            self.signal_state.shutdown_force = true;
            self.signal_state.shutdown_complete = true;
            return Ok(());
        }
        if !self.process_handles.is_empty() {
            self.cancel_process_handles_for_signal(libc::SIGTERM, span)?;
        }
        if self.live_process_streams > 0 {
            self.kill_active_process_groups();
        }
        self.cancel_net_jobs_for_signal(span)?;
        Err(RuntimeError::new("canceled", "the test harness canceled this test").with_span(span))
    }

    /// Enters a `within` scope that allows its body `limit` from now, and
    /// returns the identity its timeout error will carry.
    pub(super) fn open_within_deadline(&mut self, limit: Duration, span: Span) -> u64 {
        let id = self.next_within_id;
        self.next_within_id += 1;
        let coarse = coarse_monotonic();
        let now = Instant::now();
        self.within_deadlines.push(WithinDeadline {
            id,
            // A limit too long for the clock never expires.
            at: now
                .checked_add(limit)
                .unwrap_or(now + Duration::from_secs(u32::MAX as u64)),
            quiet_until: coarse.saturating_add(limit).saturating_sub(COARSE_LAG),
            limit,
            span,
            delivered: false,
        });
        id
    }

    /// Leaves the `within` scope `id`, whose body finished or was unwound.
    pub(super) fn close_within_deadline(&mut self, id: u64) {
        self.within_deadlines.retain(|deadline| deadline.id != id);
    }

    /// The open scope whose deadline has passed and has not been delivered:
    /// the earliest deadline, and of equal ones the outermost scope.
    pub(super) fn due_within_deadline(&self) -> Option<usize> {
        if self.within_deadlines.is_empty() {
            return None;
        }
        let coarse = coarse_monotonic();
        if self.within_deadlines.iter().all(|deadline| coarse < deadline.quiet_until) {
            return None;
        }
        let now = Instant::now();
        choose_due_within_deadline(&self.within_deadlines, now)
    }

    /// Called where code runs with no failure unwinding: an interruption that
    /// was delivered and is not unwinding was swallowed on its way, turned
    /// into a `Result` value by the operation it interrupted and then
    /// handled or dropped by the program. It is due again, so the code that
    /// took it cannot go on past its deadline or its abandoned stage.
    pub(super) fn rearm_swallowed_interruptions(&mut self) {
        self.stage_abandon_delivered = false;
        for deadline in &mut self.within_deadlines {
            deadline.delivered = false;
        }
    }

    /// A cancellation checkpoint for `within`: fails with the error that
    /// unwinds to the scope whose deadline has passed.
    #[cold]
    pub(super) fn check_within_deadline(&mut self, span: Span) -> Result<(), RuntimeError> {
        let Some(index) = self.due_within_deadline() else {
            return Ok(());
        };
        let deadline = &mut self.within_deadlines[index];
        deadline.delivered = true;
        let mut error = RuntimeError::new(
            "within-deadline",
            format!(
                "the block did not finish within {}",
                within_limit_text(deadline.limit)
            ),
        )
        .with_span(span);
        error.within = Some(deadline.id);
        Err(error)
    }

    /// How long a wait that began at `since` may block before it services
    /// signals again. The longer it has waited, the less often it looks, so an
    /// idle program is seldom woken. A deadline keeps the short interval.
    pub(super) fn idle_wait(&self, since: Instant) -> Duration {
        use crate::runtime::process::{IDLE_WAIT_POLL, WAIT_POLL};
        if self.within_deadlines.is_empty() {
            (since.elapsed() / 8).clamp(WAIT_POLL, IDLE_WAIT_POLL)
        } else {
            WAIT_POLL
        }
    }

    /// [`Self::idle_wait`] for a parallel worker. A deadline or a child fed by
    /// this evaluator needs attention sooner.
    pub(super) fn worker_wait(&self, since: Instant) -> Duration {
        if self.process_handles.is_empty() && self.within_deadlines.is_empty() {
            self.idle_wait(since)
        } else {
            Duration::from_millis(1)
        }
    }

    fn enter_cleanup_action(&mut self) -> CleanupShield {
        self.cleanup_depth += 1;
        CleanupShield(std::mem::take(&mut self.within_deadlines))
    }

    fn leave_cleanup_action(&mut self, shield: CleanupShield) {
        self.cleanup_depth = self.cleanup_depth.checked_sub(1)
            .expect("deferred action cleanup depth is balanced");
        self.within_deadlines = shield.0;
    }

    /// Ends the scope `id` by its deadline and returns the error its `Result`
    /// carries, which implements `Timeout`.
    pub(super) fn finish_within_timeout(&mut self, id: u64) -> RuntimeError {
        let closed = self
            .within_deadlines
            .iter()
            .position(|deadline| deadline.id == id)
            .map(|index| self.within_deadlines.remove(index));
        let (limit, span) = closed.map_or((Duration::ZERO, zero_span()), |deadline| {
            (deadline.limit, deadline.span)
        });
        RuntimeError::host(
            "timeout",
            &std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "the block did not finish within {}",
                    within_limit_text(limit)
                ),
            ),
        )
        .with_span(span)
    }

    /// Makes this evaluator the worker of a parallel stage that `abandoned`
    /// can stop.
    pub(super) fn obey_stage_abandonment(&mut self, abandoned: Arc<std::sync::atomic::AtomicBool>) {
        self.stage_abandoned = Some(abandoned);
    }

    /// Whether this worker acted on its stage being stopped since the last
    /// call, which clears the answer. A parallel stage asks after each item:
    /// an item that fails after it was interrupted did not fail on its own.
    pub(super) fn take_stage_stop_observed(&mut self) -> bool {
        std::mem::take(&mut self.stage_stop_observed)
    }

    /// Whether the stage this worker belongs to was given up and the worker
    /// has not yet failed for it. The failure is raised once, so the cleanup
    /// it starts runs to its end.
    #[inline]
    fn stage_abandonment_pending(&self) -> bool {
        !self.stage_abandon_delivered
            && self
                .stage_abandoned
                .as_ref()
                .is_some_and(|abandoned| abandoned.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Whether the fast routes may run. Observation does not change the
    /// answer: each route emits the profile, trace and coverage events the
    /// frame route emits, or declines where it cannot. Nor does a deadline, a
    /// child, a stream or a job that is live but idle: every loop a fast route
    /// runs takes a checkpoint after a bounded amount of work. An interruption
    /// that is pending, or was delivered and not yet rearmed, needs the
    /// statement checkpoints of the frame route.
    #[inline]
    pub(in crate::runtime::eval) fn scalar_fast_path_ready(&self) -> bool {
        !self.force_frames
            && self.route_witness_sink.is_none()
            && self.pending_value_block_flow.is_none()
            && self.within_deadlines.iter().all(|deadline| !deadline.delivered)
            && self.network_wait_depth == 0
            && !self.signal_state.hook_running
            && !self.signal_state.hook_started
            && !self.signal_state.shutdown_complete
            && !self.stage_abandonment_pending()
            && !self.shutting_down()
            && self.test_cancel_request() == TestCancelRequest::None
            && signal_snapshot().primary.is_none()
    }

    /// A normal checkpoint has no pending interruption. Keep the common
    /// prefix small so a compiled loop can inline it without the signal hook
    /// and shutdown machinery. The order and the single signal snapshot are
    /// shared with the interpreter, including at a native back edge.
    #[inline(always)]
    pub(super) fn service_pending_signal(&mut self, span: Span) -> Result<(), RuntimeError> {
        self.service_pending_signal_at(|| span)
    }

    #[cfg(feature = "native-lex")]
    /// Whether every local condition a checkpoint tests is quiet and stays quiet
    /// until some in-thread code that can change them runs. It leaves out the
    /// process-wide signal snapshot, which a native loop loads at every back edge.
    /// Stage abandonment and test cancellation can be raised from another thread,
    /// so a set-up worker or test is never called quiet here.
    #[inline(always)]
    pub(super) fn checkpoint_local_quiet(&self) -> bool {
        let stage_quiet = self.stage_abandon_delivered || self.stage_abandoned.is_none();
        #[cfg(feature = "native-tests")]
        let cancel_quiet = self.test_cancellation.is_none();
        #[cfg(not(feature = "native-tests"))]
        let cancel_quiet = true;
        stage_quiet
            & self.within_deadlines.is_empty()
            & self.process_handles.is_empty()
            & cancel_quiet
            & !self.signal_state.shutdown_complete
    }

    #[cfg(feature = "native-lex")]
    /// The exact checkpoint sequence: stage abandonment, deadlines, children, test
    /// cancellation, signal snapshot and shutdown, in that order, with the span built
    /// only when one is delivered.
    #[cold]
    #[inline(never)]
    fn service_interruption(&mut self, span: impl Fn() -> Span) -> Result<(), RuntimeError> {
        self.service_pending_signal_at(&span)?;
        self.shutdown_abort_at(span)
    }

    #[cfg(feature = "native-lex")]
    /// The checkpoint sequence with its location as its three parts.
    #[cold]
    #[inline(never)]
    pub(super) fn service_interruption_at(&mut self, file: u32, start: u32, end: u32) -> Result<(), RuntimeError> {
        self.service_interruption(|| Span::new(SourceId::new(file as usize), start as usize, end as usize))
    }

    #[cfg(feature = "native-lex")]
    /// The checkpoint sequence for a while loop, whose span is its function's logical
    /// call site, borrowed so a quiet checkpoint does not copy it.
    #[cold]
    #[inline(never)]
    pub(super) fn service_interruption_while(
        &mut self,
        call_span: &Option<Span>,
        file: u32,
        start: u32,
        end: u32,
    ) -> Result<(), RuntimeError> {
        self.service_interruption(|| {
            call_span.unwrap_or_else(|| Span::new(SourceId::new(file as usize), start as usize, end as usize))
        })
    }

    /// `service_pending_signal` with its span built only when an interruption is delivered.
    #[inline(always)]
    pub(super) fn service_pending_signal_at(&mut self, span: impl Fn() -> Span) -> Result<(), RuntimeError> {
        if self.stage_abandonment_pending() {
            return Err(self.deliver_stage_abandonment(span()));
        }
        if !self.within_deadlines.is_empty() {
            self.check_within_deadline(span())?;
        }
        if !self.process_handles.is_empty() {
            self.drive_checkpoint_input();
        }
        let test_cancel = self.test_cancel_request();
        if test_cancel != TestCancelRequest::None {
            return self.deliver_test_cancel(test_cancel, span());
        }
        let snapshot = signal_snapshot();
        let Some(primary_number) = snapshot.primary else {
            return Ok(());
        };
        self.service_recorded_signal(primary_number, snapshot.escalation, span())
    }

    #[cold]
    fn deliver_stage_abandonment(&mut self, span: Span) -> RuntimeError {
        self.stage_abandon_delivered = true;
        self.stage_stop_observed = true;
        RuntimeError::new(
            "canceled",
            "the parallel stage that started this worker was stopped",
        )
        .with_span(span)
    }

    #[cold]
    #[inline(never)]
    fn drive_checkpoint_input(&mut self) {
        for live in self.process_handles.values_mut() {
            // Delivery failures remain owned by the handle and surface through
            // its wait or cleanup result, alongside other process I/O failures.
            let _ = crate::runtime::process::drive_managed_input(&mut live.child);
        }
    }

    #[cold]
    #[inline(never)]
    fn service_recorded_signal(
        &mut self,
        primary_number: i32,
        escalation: Option<i32>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let primary = hook_signal_from_number(primary_number);
        if let Some(escalation_number) = escalation {
            self.service_signal_escalation(&primary, escalation_number, span);
            return Ok(());
        }

        if self.signal_state.hook_running {
            if let Some(deadline) = self.signal_state.pre_cancel_deadline
                && Instant::now() >= deadline
            {
                self.forward_primary_to_active(&primary, span);
            }
            return Ok(());
        }
        if self.signal_state.hook_started || self.signal_state.shutdown_complete {
            return Ok(());
        }
        let hook = self
            .signal_hooks
            .get(&primary.name)
            .cloned()
            .filter(|hook| !hook.ignore_pending_primary);
        let Some(hook) = hook else {
            if self.signal_state.outcome_decided {
                self.signal_state.shutdown_complete = true;
                return Ok(());
            }
            if !self.process_handles.is_empty()
                || self.live_process_streams > 0
                || !self.net_jobs.is_empty()
                || self.network_wait_depth != 0
            {
                if !self.process_handles.is_empty() {
                    self.cancel_process_handles_for_signal(primary_number, span)?;
                }
                if self.live_process_streams > 0 {
                    self.kill_active_process_groups();
                }
                self.cancel_net_jobs_for_signal(span)?;
                self.signal_state.shutdown_complete = true;
                self.signal_state.shutdown_status = Some(default_signal_status(&primary));
                return Err(RuntimeError::new(
                    "canceled",
                    format!("process work was canceled by signal {primary_number}"),
                )
                .with_span(span));
            }
            self.signal_state.shutdown_status = Some(default_signal_status(&primary));
            self.signal_state.shutdown_complete = true;
            return Ok(());
        };

        self.signal_state.hook_started = true;
        self.signal_state.hook_span = Some(hook.span);
        self.signal_state.pre_cancel_deadline =
            Some(Instant::now() + Duration::from_millis(hook.pre_cancel.millis));
        self.trace_signal_received(&primary, &hook, span);
        self.trace_leaf(
            TraceKind::SignalHookEnter,
            Some(hook.span),
            Some(&hook.signal.name),
            self.signal_payload(&primary, "hook", true, None),
        );
        self.signal_state.hook_running = true;
        let hook_result = self.execute_signal_hook(&hook);
        self.signal_state.hook_running = false;
        let hook_error = signal_hook_error(&hook_result);
        self.trace_leaf(
            TraceKind::SignalHookExit,
            Some(hook.span),
            Some(&hook.signal.name),
            self.signal_payload(&primary, "hook", true, hook_error.clone()),
        );
        if !self.signal_state.outcome_decided {
            self.forward_primary_to_active(&primary, span);
            if !self.process_handles.is_empty() {
                self.cancel_process_handles_for_signal(primary_number, span)?;
            }
            if self.live_process_streams > 0 {
                self.kill_active_process_groups();
            }
            self.cancel_net_jobs_for_signal(span)?;
        }

        let outcome = match hook_result {
            Ok(Flow::Continue(Value::Result(ResultValue::Err(error)))) => {
                let error_value = *error;
                let error = runtime_error_from_value(error_value.clone(), hook.span);
                self.signal_state.shutdown_complete = true;
                self.pending_traceback =
                    Some(self.traceback_for_value(hook.span, "signal.hook", &error_value));
                Err(error)
            }
            Ok(Flow::Propagate(propagation)) => {
                self.signal_state.shutdown_complete = true;
                self.pending_traceback = Some(propagation.traceback);
                Err(runtime_error_from_value(propagation.error, hook.span))
            }
            Ok(Flow::Return(_) | Flow::Break(_) | Flow::ContinueLoop) => {
                self.signal_state.shutdown_complete = true;
                Err(
                    RuntimeError::new("signal-hook", "signal hook produced invalid control flow")
                        .with_span(hook.span),
                )
            }
            Ok(Flow::Continue(_)) => {
                if !self.signal_state.outcome_decided {
                    self.signal_state.shutdown_status = Some(default_signal_status(&primary));
                }
                self.signal_state.shutdown_complete = true;
                Ok(())
            }
            Err(error) => {
                if let Some(abort) = error.abort {
                    self.signal_state.finish_hook_exit(abort.status, abort.force);
                    if self.signal_state.outcome_decided && abort.status != 0 {
                        self.write_stderr_line(&format!(
                            "signal {} hook ended cleanup with status {}",
                            primary.name, abort.status
                        ));
                        return Err(error);
                    }
                    Ok(())
                } else {
                    self.signal_state.shutdown_complete = true;
                    if !error.propagated {
                        // What is recorded then belongs to an `Err` the hook handled.
                        self.pending_traceback = None;
                    }
                    Err(error)
                }
            }
        };
        if let Err(error) = &outcome
            && error.abort.is_none()
        {
            self.record_hook_failure(error, hook.span);
        }
        outcome
    }

    #[cold]
    fn record_hook_failure(&mut self, error: &RuntimeError, hook_span: Span) {
        let mut error = error.clone();
        let span = *error.span.get_or_insert(hook_span);
        let traceback = self.pending_traceback.clone().unwrap_or_else(|| {
            self.traceback_for_value(span, "signal.hook", &Value::Error(Box::new(error.clone())))
        });
        self.signal_state.hook_failure = Some(Box::new(HookFailure { error, traceback, reported: false }));
    }

    /// Ends the script with its hook's failure if nothing else has failed it,
    /// whatever became of the error in the statement the signal interrupted
    /// (12.2). A status the script chose gives way, as to any failure (12.3).
    fn report_hook_failure(
        &mut self,
        diagnostics: &mut Vec<Diagnostic>,
        traceback: &mut Option<Traceback>,
        abort: &mut Option<AbortSignal>,
        status: &mut u8,
    ) {
        if traceback.is_some() || abort.is_some_and(|signal| signal.force) || !self.signal_state.hook_failed() {
            return;
        }
        let Some(failure) = self.signal_state.hook_failure.as_mut() else {
            return;
        };
        if std::mem::replace(&mut failure.reported, true) {
            *status = 3;
            *abort = Some(AbortSignal { status: 3, force: false, shutdown: true });
            return;
        }
        diagnostics.push(runtime_diagnostic(
            failure.error.span.unwrap_or_else(zero_span),
            &failure.error.message,
            DiagnosticCode::RuntimeError,
        ));
        *traceback = Some(failure.traceback.clone());
        *abort = None;
    }

    fn service_signal_escalation(&mut self, primary: &HookSignal, escalation: i32, span: Span) {
        let escalation = hook_signal_from_number(escalation);
        self.trace_signal_escalate(primary, &escalation, span);
        self.kill_active_process_groups();
        let _ = self.cancel_net_jobs_for_signal(span);
        self.signal_state.shutdown_status = Some(default_signal_status(primary));
        self.signal_state.shutdown_complete = true;
        self.signal_state.escalation_serviced = true;
    }

    fn execute_signal_hook(&mut self, hook: &RegisteredSignalHook) -> Result<Flow, RuntimeError> {
        let saved_scopes = std::mem::replace(&mut self.scopes, vec![hook.scope.clone()]);
        let saved_root_slots = self.indexed_root_slots.take();
        let saved_arguments = std::mem::replace(&mut self.script_arguments, Arc::clone(&hook.script_arguments));
        let saved_binding_values =
            std::mem::replace(&mut self.binding_values, Arc::clone(&hook.binding_values));
        let saved_binding_graph_edges =
            std::mem::replace(&mut self.binding_graph_edges, Arc::clone(&hook.binding_graph_edges));
        self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        let result = self.execute_signal_hook_body(hook);
        self.script_arguments = saved_arguments;
        self.binding_values = saved_binding_values;
        self.binding_graph_edges = saved_binding_graph_edges;
        self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        self.indexed_root_slots = saved_root_slots;
        self.update_root_refresh_pending();
        self.scopes = saved_scopes;
        result
    }

    fn execute_signal_hook_body(&mut self, hook: &RegisteredSignalHook) -> Result<Flow, RuntimeError> {
        let call_span = hook.span;
        let slot_count = hook.indexed_body.slot_count;
        let mut slots = vec![LoweredValue::Unit; slot_count];
        let mut bindings = Vec::new();
        for slot_info in &hook.lowered_slots {
            let Some(identity) = slot_info.runtime_identity.as_ref() else {
                return Err(RuntimeError::new(
                    "indexed-ir",
                    "signal hook slot has no lexical binding identity",
                )
                .with_span(call_span));
            };
            let Some(binding) = self.binding_by_identity(identity) else {
                return Err(RuntimeError::new(
                    "unknown-name",
                    format!("unknown captured binding `{}`", slot_info.name),
                )
                .with_span(call_span));
            };
            if identity.is_script_args()
                && slot_info.checked_type.as_ref().is_some_and(|ty| !self.script_arguments.matches(ty))
            {
                return Err(RuntimeError::new(
                    "type-error",
                    "script arguments do not match their checked type",
                )
                .with_span(call_span));
            }
            let Some(value) = lowered_binding_for_kind(&binding.value, slot_info.kind) else {
                return Err(RuntimeError::new(
                    "type-error",
                    format!("signal hook binding `{}` no longer matches its checked type", slot_info.name),
                )
                .with_span(call_span));
            };
            slots[slot_info.slot] = Self::share_indexed_root_value(value);
            if slot_info.mutable {
                RootBinding::track(&mut bindings, slot_info, identity, &self.binding_values, self.binding_keys_revision);
            }
        }
        let indexed_body = &hook.indexed_body;
        let program = Arc::clone(&indexed_body.program);
        let view = program
            .driver_step_view_absolute(indexed_body.driver_step)
            .map_err(|error| RuntimeError::new("indexed-ir", error.message.clone()).with_span(call_span))?;
        self.bind_root_slots(&slots, bindings);
        let result = self.eval_indexed_body_as_signal_hook(
            view, indexed_body.body, &mut slots, call_span,
        );
        let publication = self.sync_indexed_root_slots(&mut slots, call_span);
        self.finish_signal_hook_publication(result, publication, call_span)
    }

    fn finish_signal_hook_publication(
        &mut self,
        result: Result<Flow, RuntimeError>,
        publication: Result<(), RuntimeError>,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        match (result, publication) {
            (Err(mut primary), Err(secondary)) => {
                if primary.abort.is_some() || secondary.abort.is_some() {
                    self.report_cleanup_error(&secondary, span);
                    return Err(primary);
                }
                primary.contexts.push(ErrorContext {
                    kind: secondary.kind.clone(),
                    message: Some(secondary.message.clone()),
                    span: secondary.span,
                });
                let previous = primary.cause.take();
                let secondary = Value::Error(Box::new(secondary));
                let cause = previous.map_or(secondary.clone(), |previous| {
                    crate::runtime::process::append_error_cause(
                        previous.as_value().clone(), secondary,
                    )
                });
                let Value::Error(primary) = Value::Error(Box::new(primary))
                    .with_error_cause(cause)
                    .expect("non-aborting hook failures accept error causes")
                else {
                    unreachable!("attaching a cause preserves the hook error")
                };
                Err(*primary)
            }
            (Ok(Flow::Propagate(mut propagation)), Err(secondary)) => {
                if secondary.abort.is_some() {
                    self.report_cleanup_error(&secondary, span);
                } else {
                    propagation.error = crate::runtime::process::append_error_cause(
                        propagation.error, Value::Error(Box::new(secondary)),
                    );
                    propagation.traceback.error = TraceError::from_propagated_value(&propagation.error);
                }
                Ok(Flow::Propagate(propagation))
            }
            (Ok(Flow::Continue(Value::Result(ResultValue::Err(error)))), Err(secondary)) => {
                let error = if secondary.abort.is_some() {
                    self.report_cleanup_error(&secondary, span);
                    *error
                } else {
                    crate::runtime::process::append_error_cause(
                        *error, Value::Error(Box::new(secondary)),
                    )
                };
                Ok(Flow::Continue(Value::Result(ResultValue::Err(Box::new(error)))))
            }
            (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
            (Ok(flow), Ok(())) => Ok(flow),
        }
    }

    fn track_process_group(&mut self, group: ProcessGroup) {
        self.track_process_group_with_identity(group, None);
    }

    fn track_process_group_with_identity(
        &mut self,
        group: ProcessGroup,
        identity: Option<TimedChildIdentity>,
    ) {
        let hook_owned = self.signal_state.hook_running;
        if let Some(active) = self
            .active_process_groups
            .iter_mut()
            .find(|active| active.group == group && active.hook_owned == hook_owned)
        {
            if identity.is_some() {
                active.identity = identity;
            }
            return;
        }
        self.active_process_groups.push(ActiveProcessGroup {
            group,
            hook_owned,
            identity,
        });
    }

    fn untrack_process_group(&mut self, group: ProcessGroup) {
        self.active_process_groups
            .retain(|active| active.group != group);
    }

    fn forward_primary_to_active(&mut self, primary: &HookSignal, span: Span) {
        if self.signal_state.primary_forwarded {
            return;
        }
        for active in &self.active_process_groups {
            if !active.hook_owned {
                if let Some(identity) = &active.identity {
                    identity.signal_group(active.group, primary.number);
                } else {
                    active.group.signal(primary.number);
                }
            }
        }
        self.signal_state.primary_forwarded = true;
        self.trace_leaf(
            TraceKind::SignalForward,
            Some(span),
            Some(&primary.name),
            self.signal_payload(primary, "forward", true, None),
        );
    }

    fn kill_active_process_groups(&mut self) {
        for active in &self.active_process_groups {
            if let Some(identity) = &active.identity {
                identity.signal_group(active.group, libc::SIGKILL);
            } else {
                active.group.kill();
            }
        }
    }

    fn trace_signal_received(
        &mut self,
        primary: &HookSignal,
        hook: &RegisteredSignalHook,
        span: Span,
    ) {
        if self.signal_state.received_traced {
            return;
        }
        self.signal_state.received_traced = true;
        self.trace_leaf(
            TraceKind::SignalReceived,
            Some(span),
            Some(&primary.name),
            self.signal_payload(primary, "pending", true, None),
        );
        if hook.signal.name != primary.name {
            self.trace_leaf(
                TraceKind::SignalReceived,
                Some(hook.span),
                Some(&hook.signal.name),
                self.signal_payload(&hook.signal, "registered", true, None),
            );
        }
    }

    fn trace_signal_escalate(&mut self, primary: &HookSignal, escalation: &HookSignal, span: Span) {
        if self.signal_state.escalated_traced {
            return;
        }
        self.signal_state.escalated_traced = true;
        self.write_stderr_line(&format!(
            "signal {} escalated cleanup after {}",
            escalation.name, primary.name
        ));
        self.trace_leaf(
            TraceKind::SignalEscalate,
            Some(span),
            Some(&primary.name),
            self.signal_payload_with_escalation(primary, "escalated", escalation),
        );
    }

    fn signal_payload(
        &self,
        signal: &HookSignal,
        phase: &str,
        matching_hook: bool,
        hook_error: Option<TraceError>,
    ) -> TracePayload {
        TracePayload::Signal {
            signal_name: signal.name.clone(),
            signal_number: signal.number,
            phase: phase.to_string(),
            matching_hook,
            forwarded: self.signal_state.primary_forwarded,
            pre_cancel_ms: self.signal_state.pre_cancel_deadline.map(|_| {
                self.signal_hooks
                    .get(&signal.name)
                    .map_or(150, |hook| hook.pre_cancel.millis)
            }),
            escalation_signal_name: None,
            escalation_signal_number: None,
            hook_error,
        }
    }

    fn signal_payload_with_escalation(
        &self,
        signal: &HookSignal,
        phase: &str,
        escalation: &HookSignal,
    ) -> TracePayload {
        TracePayload::Signal {
            signal_name: signal.name.clone(),
            signal_number: signal.number,
            phase: phase.to_string(),
            matching_hook: self.signal_hooks.contains_key(&signal.name),
            forwarded: self.signal_state.primary_forwarded,
            pre_cancel_ms: self
                .signal_hooks
                .get(&signal.name)
                .map(|hook| hook.pre_cancel.millis),
            escalation_signal_name: Some(escalation.name.clone()),
            escalation_signal_number: Some(escalation.number),
            hook_error: None,
        }
    }

    pub fn with_interactive_command_dispatcher(
        mut self,
        dispatcher: InteractiveCommandDispatcher,
    ) -> Self {
        self.interactive_command_dispatcher = Some(dispatcher);
        self
    }

    pub fn new_interactive_with_sources(argv: Vec<String>, sources: SourceMap) -> Self {
        let mut evaluator = Self::new_with_sources(argv, sources);
        evaluator.interactive = true;
        evaluator
    }

    pub fn new_interactive_session_with_sources(
        argv: Vec<String>,
        sources: SourceMap,
        cwd: PathBuf,
        env: BTreeMap<Vec<u8>, Vec<u8>>,
        last_status: Option<ProcessStatus>,
    ) -> Self {
        let mut evaluator = Self::new_interactive_with_sources(argv, sources);
        evaluator.cwd = cwd;
        evaluator.env = RuntimeEnv::from_snapshot(env);
        evaluator.last_status = last_status;
        evaluator
    }

    pub fn with_env_var(mut self, name: impl Into<Vec<u8>>, value: impl Into<Vec<u8>>) -> Self {
        self.env.insert(name.into(), value.into());
        self
    }

    /// Build, verify, and execute the indexed program. The arena is used only
    /// during construction and is never consulted by the installed evaluator.
    pub fn eval(mut self, program: &ArenaProgram, source_id: SourceId) -> EvalOutput {
        let symbols = program.symbol_owner().clone();
        run_eval(move || {
            symbols.with_current(|| {
                let plan = match self
                    .prepare_compact_indexed_only_or_diagnostic(program, source_id, false)
                {
                    Ok(plan) => plan,
                    Err(diagnostic) => {
                        let status = if diagnostic
                            .code
                            .is_some_and(|code| code.family() == DiagnosticFamily::Check)
                        {
                            2
                        } else {
                            1
                        };
                        return EvalOutput {
                            stdout: std::mem::take(&mut self.stdout),
                            stderr: std::mem::take(&mut self.stderr),
                            trace_events: self.take_trace_events(),
                            trace_dropped_events: self.trace_dropped_events,
                            profile: self.profile.take().map(|mut state| { state.finish(); *state }),
                            diagnostics: vec![diagnostic],
                            traceback: None,
                            sources: Arc::clone(&self.sources),
                            status,
                            cwd: std::mem::take(&mut self.cwd),
                            env: self.env.clone().into_snapshot(),
                            last_status: self.last_status.take(),
                        };
                    }
                };
                self.try_eval_installed_compact_indexed_only_inner(plan)
                    .unwrap_or_else(|_| unreachable!("verified indexed program remains installed"))
            })
        })
    }

    pub(super) fn write_stdout_line(&mut self, line: &str) {
        self.stdout.extend_from_slice(line.as_bytes());
        self.stdout.push(b'\n');
    }

    pub(super) fn report_cleanup_error(&mut self, error: &RuntimeError, fallback: Span) {
        if self.signal_state.escalated_traced && error.abort.is_some_and(|signal| signal.shutdown) {
            return;
        }
        if let Some(failure) = &mut self.signal_state.hook_failure
            && failure.error.span == error.span
            && failure.error.kind == error.kind
            && failure.error.message == error.message
        {
            failure.reported = true;
        }
        let contextual =
            self.cleanup_error_contexts
                .iter()
                .rev()
                .fold(error.clone(), |error, context| {
                    if error.abort.is_some() {
                        return error;
                    }
                    let Value::Error(error) =
                        add_error_context(Value::Error(Box::new(error)), context.clone())
                    else {
                        unreachable!()
                    };
                    *error
                });
        let error = &contextual;
        let span = error.span.unwrap_or(fallback);
        let location = self
            .sources
            .get(span.source_id)
            .and_then(|source| {
                source.location(span.start()).map(|location| {
                    format!("{}:{}:{}", source.name(), location.line, location.column)
                })
            })
            .unwrap_or_else(|| "deferred cleanup".to_string());
        self.write_stderr_line(&format!(
            "cleanup error [{}] at {location}: {}",
            error.kind, error.message
        ));
    }

    pub(super) fn write_stderr_line(&mut self, line: &str) {
        self.stderr.extend_from_slice(line.as_bytes());
        self.stderr.push(b'\n');
    }

    pub(super) fn flush_stdout_line(&mut self, line: &str) {
        use std::io::Write;
        self.flush_shared_stdio();

        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(line.as_bytes());
        let _ = stdout.write_all(b"\n");
        let _ = stdout.flush();
    }

    pub(super) fn flush_stderr_line(&mut self, line: &str) {
        use std::io::Write;
        self.flush_shared_stdio();

        let mut stderr = std::io::stderr().lock();
        let _ = stderr.write_all(line.as_bytes());
        let _ = stderr.write_all(b"\n");
        let _ = stderr.flush();
    }

    /// Validate an embedded implementation module through the production
    /// preparation gate: check declarations and bodies, lower, and verify
    /// the whole store.
    ///
    /// Used by the catalog test so an unused or target-specific embedded source
    /// is still fully checked.
    #[cfg(test)]
    pub(crate) fn probe_embedded_module_lowering(
        program: &ArenaProgram,
        declarations: &crate::sema::check::CompactDeclOutput,
        source: &str,
        sources: Arc<SourceMap>,
        source_id: SourceId,
    ) -> Result<(), String> {
        crate::runtime::eval::FullBuilder::build_compact_with_options(
            program,
            declarations,
            source,
            sources,
            source_id,
            false,
            crate::runtime::eval::lower::StdlibLowerLinkage::Local,
        )
        .map(|_| ())
        .map_err(|error| {
            let message = match error.span {
                Some(span) => format!("{} at bytes {}..{}", error.construct, span.start(), span.end()),
                None => error.construct.to_string(),
            };
            match error.detail {
                Some(detail) => format!("{message}: {detail}"),
                None => message,
            }
        })
    }

    /// Call one helper of an embedded implementation module with literal
    /// arguments.
    ///
    /// Test-only companion to [`Self::probe_embedded_module_lowering`]. The
    /// module identity is resolved in the compiled catalog, the module goes
    /// through the same preparation and verification the runtime performs, and
    /// the call enters through the same indexed entry point a prepared function
    /// uses, so a fixture test observes the real embedded body and the ordinary
    /// verifier instead of a copy of the algorithm. The compiled catalog is the
    /// only provenance: no path, environment value, or user parameter selects
    /// the module or its source, and the route is not reachable from production
    /// or user module loading. Arguments are ordinary values, so a helper that
    /// reads a fixture path reads the path the test names.
    #[cfg(test)]
    pub(crate) fn probe_embedded_call(
        identity: &str,
        function: &str,
        kind: CallableKind,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        // The interpreter recurses per statement and expression, so the probe
        // runs on the same evaluation stack the ordinary entry point uses
        // rather than on the test harness's smaller thread stack.
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(debug_test_eval_stack_size(12 * 1024 * 1024))
                .spawn_scoped(scope, || {
                    Self::probe_embedded_call_on_this_stack(identity, function, kind, args)
                })
                .expect("spawn the embedded probe thread")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        })
    }

    #[cfg(test)]
    fn probe_embedded_call_on_this_stack(
        identity: &str,
        function: &str,
        kind: CallableKind,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let module = crate::stdlib::find(identity)
            .unwrap_or_else(|| panic!("`{identity}` is not an embedded catalog identity"));
        let owner = crate::symbol::SymbolOwner::new();
        owner.with_current(|| {
            let (sources, parsed) = crate::loader::prepare_stdlib_catalog_module(module.identity)
                .expect("catalog identity resolves");
            assert!(
                parsed.diagnostics.is_empty(),
                "{}: {:?}",
                module.label,
                parsed.diagnostics
            );
            let source_id = parsed
                .arena
                .arena
                .span_source_id
                .expect("embedded module has a source identity");
            let source = sources
                .get(source_id)
                .expect("embedded module source exists")
                .text()
                .to_string();
            let declarations =
                Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            assert!(
                !declarations
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.severity == Severity::Error),
                "{}: {:?}",
                module.label,
                declarations.diagnostics
            );
            let sources = Arc::new(sources);
            let program = FullBuilder::build_compact(
                &parsed.arena,
                &declarations,
                &source,
                Arc::clone(&sources),
                source_id,
            )
            .expect("embedded module lowers");
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*sources).clone());
            evaluator.indexed_program = Some(Arc::new(program));
            let namespace = Name::intern(crate::stdlib::namespace_text(module.identity));
            let name = Name::intern(function);
            let key = LoweredFunctionKey::Qualified(QualifiedName::new(namespace, name));
            evaluator
                .call_indexed_direct(key, kind, args, zero_span())
                .expect("the prepared embedded function is directly callable")
        })
    }

    /// Call one pure helper of an embedded implementation module.
    #[cfg(test)]
    pub(crate) fn probe_embedded_pure_call(
        identity: &str,
        function: &str,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Self::probe_embedded_call(identity, function, CallableKind::Pure, args)
    }

    pub(crate) fn prepare_compact_indexed_only(
        &mut self,
        program: &ArenaProgram,
        source_id: SourceId,
    ) -> Option<CompactIndexedRunPlan> {
        program.symbol_owner().with_current(|| {
            self.prepare_compact_indexed_only_or_diagnostic(program, source_id, false)
                .ok()
        })
    }

    fn prepare_compact_indexed_only_or_diagnostic(
        &mut self,
        program: &ArenaProgram,
        source_id: SourceId,
        allow_checker_only: bool,
    ) -> Result<CompactIndexedRunPlan, Diagnostic> {
        self.prepare_checked_compact_indexed_only(
            program,
            source_id,
            allow_checker_only,
            Checker::check_compact_declarations(program, &self.sources, source_id),
        )
    }

    /// Prepare a program from the declarations of the check that already
    /// produced its diagnostics, so its bodies are not checked again.
    pub(crate) fn prepare_checked_compact_indexed_only(
        &mut self,
        program: &ArenaProgram,
        source_id: SourceId,
        allow_checker_only: bool,
        declarations: CompactDeclOutput,
    ) -> Result<CompactIndexedRunPlan, Diagnostic> {
        if let Some(diagnostic) = declarations
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.severity == Severity::Error)
        {
            return Err(diagnostic.clone());
        }
        let scope = lower::CompactRootScope::whole_program(program);
        self.prepare_compact_indexed_only_or_diagnostic_with_parts(
            program,
            source_id,
            allow_checker_only,
            declarations,
            &scope,
            CliLowering::EveryEntry,
            None,
        )
    }

    pub(crate) fn prepare_checked_compact_indexed_for_run(
        &mut self,
        program: &ArenaProgram,
        source_id: SourceId,
        declarations: CompactDeclOutput,
    ) -> Result<CompactIndexedRunPlan, Diagnostic> {
        if let Some(diagnostic) = declarations.diagnostics.iter().find(|diagnostic| diagnostic.severity == Severity::Error) {
            return Err(diagnostic.clone());
        }
        let scope = lower::CompactRootScope::whole_program(program);
        self.prepare_compact_indexed_only_or_diagnostic_with_parts(
            program,
            source_id,
            false,
            declarations,
            &scope,
            CliLowering::SelectedEntry,
            None,
        )
    }

    pub(crate) fn prepare_checked_compact_indexed_only_with_view(
        &mut self,
        view: &CheckBundleView<'_>,
        source_id: SourceId,
        allow_checker_only: bool,
        declarations: CompactDeclOutput,
        shared: Option<(&SharedUnits, &lowered_run::CheckedContracts)>,
    ) -> Result<CompactIndexedRunPlan, Diagnostic> {
        if let Some(diagnostic) = declarations
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.severity == Severity::Error)
        {
            return Err(diagnostic.clone());
        }
        let scope = lower::CompactRootScope::from_view(view);
        self.prepare_compact_indexed_only_or_diagnostic_with_parts(
            view.program(),
            source_id,
            allow_checker_only,
            declarations,
            &scope,
            CliLowering::EveryEntry,
            shared,
        )
    }

    fn prepare_compact_indexed_only_or_diagnostic_with_parts(
        &mut self,
        program: &ArenaProgram,
        source_id: SourceId,
        allow_checker_only: bool,
        mut declarations: CompactDeclOutput,
        scope: &lower::CompactRootScope<'_>,
        cli_lowering: CliLowering,
        shared: Option<(&SharedUnits, &lowered_run::CheckedContracts)>,
    ) -> Result<CompactIndexedRunPlan, Diagnostic> {
        if !allow_checker_only
            && let Some(span) = compact_reveal_type_call_span(program, scope)
        {
            return Err(compact_lowerability_diagnostic(
                span,
                "`reveal_type` is available only through `xsht check`",
                DiagnosticCode::CheckRevealType,
            ));
        }
        // Text-only embedding APIs supply UTF-8 words; a checked byte entry
        // exposes their exact bytes through both main and imported args readers.
        let byte_script_arguments = crate::sema::check::byte_argument_main_for_root(
            program,
            scope.root_statements(),
            &declarations.parameter_types,
        );
        declarations.loaded_with_byte_arguments = byte_script_arguments;
        if !self.interactive && byte_script_arguments {
            self.expose_byte_script_arguments()?;
        }
        let entry_source_id = source_id;
        let source_id = program.source_text_source_id().unwrap_or(source_id);
        let Some(source) = self.sources.get(source_id).map(|source| source.text()) else {
            return Err(compact_lowerability_diagnostic(
                zero_span(),
                "source text was unavailable while building indexed IR",
                DiagnosticCode::CompactIndexedSource,
            ));
        };
        let mut signature_cli = match cli_lowering {
            CliLowering::SelectedEntry => self.prepare_signature_cli(program, &declarations)?,
            CliLowering::EveryEntry => None,
        };
        let scope = scope.clone().with_unbound_modules(program, &declarations.bodies, &declarations);
        let selected_scope = match (signature_cli.as_mut(), cli_lowering) {
            (Some(cli), _) => {
                let selected = self.select_signature_cli_command(cli);
                let definition = selected.map(|index| declarations.cli_entries[index].definition);
                Some(scope.clone().reachable_from_entry(program, &declarations.bodies, &self.sources, definition))
            }
            (None, CliLowering::SelectedEntry) => Some(scope.clone().reachable_from_root(program, &declarations.bodies, &self.sources)),
            (None, CliLowering::EveryEntry) => None,
        };
        let scope = selected_scope.as_ref().unwrap_or(&scope);
        let build = |scope: &lower::CompactRootScope<'_>| FullBuilder::build_compact_with_scope(
            program,
            &declarations,
            source,
            Arc::clone(&self.sources),
            source_id,
            allow_checker_only,
            crate::runtime::eval::lower::StdlibLowerLinkage::Local,
            scope,
        );
        let linked = shared.and_then(|(units, contracts)| lowered_run::build_sharing_units(
            program, &self.sources, units, byte_script_arguments, &declarations, contracts, entry_source_id, scope, build,
        ));
        let indexed = match linked {
            Some(linked) => linked,
            None => build(scope).map_err(|error| {
                let refused = (error.construct == "full_ir_verification")
                    .then(|| Checker::untyped_loop_source(program, &declarations.bodies)).flatten();
                refused.unwrap_or_else(|| compact_checker_only_build_diagnostic(error, entry_source_id, program, allow_checker_only))
            })?,
        };
        let root = program.arena.stmt_ids(scope.root_statements()).collect::<Vec<_>>();
        let main_scheme = root.iter().find_map(|&statement| compact_root_proc_main_def(program, statement))
            .and_then(|definition| {
                let body = program.arena.block(program.arena.function_def(definition).body);
                declarations.scheme_bodies.get(&program.arena.span(body.span))
            })
            .map(|facts| facts.scheme().as_ref());
        self.finish_compact_preparation(program, &root, indexed, main_scheme, allow_checker_only, |evaluator| match signature_cli {
            Some(cli) => Ok(Some(cli)),
            None if cli_lowering == CliLowering::EveryEntry => evaluator.prepare_signature_cli(program, &declarations),
            None => Ok(None),
        })
    }

    fn finish_compact_preparation(
        &mut self,
        program: &ArenaProgram,
        root: &[StmtId],
        mut indexed: FullProgram,
        main_scheme: Option<&TypeScheme>,
        allow_checker_only: bool,
        signature_cli: impl FnOnce(&Self) -> Result<Option<SignatureCliRunPlan>, Diagnostic>,
    ) -> Result<CompactIndexedRunPlan, Diagnostic> {
        let driver_steps = indexed.driver_step_count().map_err(|error| {
            compact_lowerability_diagnostic(
                root.first()
                    .map(|stmt| program.arena.stmt(*stmt).span)
                    .unwrap_or_else(zero_span),
                &format!("indexed driver verification failed: {}", error.message),
                DiagnosticCode::CompactIndexedDriver,
            )
        })?;
        if driver_steps != root.len() {
            return Err(compact_lowerability_diagnostic(
                root.first()
                    .map(|stmt| program.arena.stmt(*stmt).span)
                    .unwrap_or_else(zero_span),
                "indexed driver statement count did not match the source program",
                DiagnosticCode::CompactStatementCount,
            ));
        }
        let signature_cli = signature_cli(self)?;
        indexed.lower_script_driver(program, root);
        let dispatch = indexed.script_dispatch(signature_cli.is_some()).map_err(|error| {
            compact_lowerability_diagnostic(zero_span(), &error.message, DiagnosticCode::CompactIndexedDriver)
        })?;
        let auto_main_required = dispatch.automatic;
        if auto_main_required && !compact_main_functions_lowered(&indexed, signature_cli.as_ref()) {
            let span = root
                .iter()
                .copied()
                .find_map(|stmt| compact_root_proc_main_span(program, stmt))
                .unwrap_or_else(zero_span);
            return Err(compact_lowerability_diagnostic(
                span,
                "proc main could not be encoded in indexed IR",
                DiagnosticCode::CompactUnloweredMain,
            ));
        }
        let indexed = Arc::new(indexed);
        self.indexed_program = Some(Arc::clone(&indexed));
        self.prune_binding_values();
        let compact_auto_main_invocation = if auto_main_required && signature_cli.is_none() {
            match main_scheme {
                Some(scheme) => prepare_compact_main_invocation(&indexed, scheme, zero_span()),
                None => Ok(PreparedInvocationBindings::default()),
            }
        } else {
            Ok(PreparedInvocationBindings::default())
        };
        let compact_auto_main_args = if auto_main_required && signature_cli.is_none() {
            self.compact_auto_main_args(compact_auto_main_invocation.as_ref().ok()).ok_or_else(|| {
                compact_lowerability_diagnostic(
                    zero_span(),
                    "script arguments could not be converted for compact main dispatch",
                    DiagnosticCode::CompactMainArgs,
                )
            })?
        } else {
            Vec::new()
        };
        let mut statements = Vec::with_capacity(root.len());
        for (index, stmt) in root.iter().copied().enumerate() {
            let skip_auto_main = dispatch.forward_arguments && index + 1 == root.len();
            let encoded = !indexed.driver_step_is_skip(index).map_err(|error| {
                compact_lowerability_diagnostic(
                    program.arena.stmt(stmt).span,
                    &format!("indexed driver verification failed: {}", error.message),
                    DiagnosticCode::CompactIndexedDriver,
                )
            })?;
            if !encoded
                && !skip_auto_main
                && !compact_top_level_stmt_is_skippable(program, stmt, allow_checker_only)
            {
                return Err(compact_lowerability_diagnostic(
                    program.arena.stmt(stmt).span,
                    "top-level statement could not be encoded in indexed IR",
                    DiagnosticCode::CompactUnloweredStatement,
                ));
            }
            statements.push(CompactIndexedDriverStepPlan {
                span: program.arena.stmt(stmt).span,
                skip_auto_main,
            });
        }
        Ok(CompactIndexedRunPlan {
            script_span: statements
                .first()
                .map(|statement| statement.span)
                .unwrap_or_else(zero_span),
            statements,
            auto_main_required,
            compact_auto_main_args,
            compact_auto_main_invocation,
            signature_cli,
        })
    }

    fn prepare_signature_cli(&self, program: &ArenaProgram, declarations: &CompactDeclOutput) -> Result<Option<SignatureCliRunPlan>, Diagnostic> {
        Ok(if declarations.cli_entries.is_empty() {
            None
        } else {
            let source_text = |span: Span| {
                self.sources
                    .get(span.source_id)
                    .and_then(|source| source.text().get(span.start()..span.end()))
            };
            let module_doc = program
                .module_doc_for(program.statements)
                .and_then(source_text)
                .map(doc_comment_text)
                .unwrap_or_default();
            let mut commands = Vec::new();
            let mut functions = Vec::new();
            for entry in &declarations.cli_entries {
                let span = program.arena.stmt(entry.statement).span;
                let parameters = entry
                    .parameters
                    .iter()
                    .map(|parameter| {
                        use crate::modules::cli::SignatureDefault;
                        use crate::sema::cli_entry::CliEntryDefault;
                        let default = match &parameter.default {
                            None => None,
                            Some(CliEntryDefault::Constant(constant)) => {
                                debug_assert!(constant.matches_data_type(&parameter.ty));
                                let value = lower::lower_literal_constant(
                                    constant,
                                    Some(&declarations.wire_enums),
                                )
                                .map(LoweredValue::into_value)
                                .ok_or_else(|| {
                                    compact_lowerability_diagnostic(
                                        span,
                                        "a prepared CLI default cannot be represented",
                                        DiagnosticCode::CompactCliDefault,
                                    )
                                })?;
                                Some(SignatureDefault::Value(value))
                            }
                            // Help shows the expression as written. A program
                            // prepared without its text still runs the same.
                            Some(CliEntryDefault::Computed(expression)) => {
                                Some(SignatureDefault::Computed(
                                    source_text(program.arena.expr(*expression).span)
                                        .unwrap_or("computed")
                                        .to_string(),
                                ))
                            }
                        };
                        Ok(crate::modules::cli::SignatureParameter {
                            name: parameter.name.to_string(),
                            type_name: parameter.parser_type.clone(),
                            default,
                            rest: parameter.rest,
                            metadata: parameter.metadata.clone(),
                        })
                    })
                    .collect::<Result<Vec<_>, Diagnostic>>()?;
                let entry_doc = program
                    .cli_entry_doc(entry.statement)
                    .and_then(source_text)
                    .map(doc_comment_text);
                // The only entry of a script speaks for the script, so it
                // falls back to the module's description. A subcommand's help
                // is its own; the module's description heads the listing.
                let description = match &entry_doc {
                    Some(doc) => doc.clone(),
                    None if entry.path.is_empty() => module_doc.clone(),
                    None => String::new(),
                };
                let parser = crate::modules::cli::PreparedSignatureCli::prepare(
                    parameters,
                    description,
                    &entry.metadata,
                    span,
                )
                .map_err(|error| {
                    compact_lowerability_diagnostic(
                        span,
                        &error.message,
                        DiagnosticCode::CheckCliEntry,
                    )
                })?;
                commands.push(crate::modules::cli::SignatureCommand {
                    path: entry.path.clone(),
                    summary: entry_doc
                        .as_deref()
                        .and_then(|doc| doc.lines().next())
                        .unwrap_or_default()
                        .to_string(),
                    parser,
                });
                functions.push(program.arena.function_def(entry.definition).name);
            }
            let span = program
                .arena
                .stmt(declarations.cli_entries[0].statement)
                .span;
            let argv = self
                .signature_cli_argv()
                .ok_or_else(|| {
                    compact_lowerability_diagnostic(
                        span,
                        "incoming script arguments must be a List[Str]",
                        DiagnosticCode::CompactCliArgs,
                    )
                })?;
            Some(SignatureCliRunPlan {
                commands: crate::modules::cli::PreparedSignatureCommands {
                    commands,
                    description: module_doc,
                    span,
                },
                functions,
                argv,
                preparation: CliPreparationScope::Eager,
                selected_statement: None,
                entry_statements: declarations.cli_entries.iter().map(|entry| program.arena.stmt_span(entry.statement)).collect(),
            })
        }
        )
    }

    pub fn compact_indexed_diagnostics(
        program: &ArenaProgram,
        source_id: SourceId,
        sources: SourceMap,
        argv: Vec<String>,
        command_name: String,
    ) -> Vec<Diagnostic> {
        Self::new_with_sources_and_command(argv, sources, command_name)
            .compact_indexed_diagnostics_for_evaluator(program, source_id)
    }

    pub(crate) fn compact_indexed_diagnostics_for_evaluator(
        mut self,
        program: &ArenaProgram,
        source_id: SourceId,
    ) -> Vec<Diagnostic> {
        program.symbol_owner().with_current(|| {
            match self.prepare_compact_indexed_only_or_diagnostic(program, source_id, false) {
                Ok(_) => Vec::new(),
                Err(diagnostic) => vec![diagnostic],
            }
        })
    }

    pub fn compact_lowerability_diagnostics(
        program: &ArenaProgram,
        source_id: SourceId,
        sources: SourceMap,
        argv: Vec<String>,
        command_name: String,
    ) -> Vec<Diagnostic> {
        program.symbol_owner().with_current(|| {
            let mut evaluator = Self::new_with_sources_and_command(argv, sources, command_name);
            match evaluator.prepare_compact_indexed_only_or_diagnostic(program, source_id, true) {
                Ok(_) => Vec::new(),
                Err(diagnostic) => vec![diagnostic],
            }
        })
    }

    pub fn compact_lowerability_diagnostics_with_parts(
        program: &ArenaProgram,
        source_id: SourceId,
        sources: SourceMap,
        declarations: CompactDeclOutput,
        argv: Vec<String>,
        command_name: String,
    ) -> Vec<Diagnostic> {
        program.symbol_owner().with_current(|| {
            let mut evaluator = Self::new_with_sources_and_command(argv, sources, command_name);
            match evaluator.prepare_checked_compact_indexed_only(
                program,
                source_id,
                true,
                declarations,
            ) {
                Ok(_) => Vec::new(),
                Err(diagnostic) => vec![diagnostic],
            }
        })
    }

    /// The diagnostics of lowering a checked root and every module it loads.
    /// The roots of one workspace pass the same `units`, which lowers and
    /// verifies each stateless module they import once for all of them; a root
    /// checked alone passes `None`.
    pub fn compact_lowerability_diagnostics_with_view(
        view: &CheckBundleView<'_>,
        source_id: SourceId,
        sources: Arc<SourceMap>,
        checked: CheckOutput,
        units: Option<&SharedUnits>,
        argv: Vec<String>,
        command_name: String,
    ) -> Vec<Diagnostic> {
        view.program().symbol_owner().with_current(|| {
            let mut evaluator =
                Self::new_with_shared_sources_and_command(argv, sources, command_name);
            let shared = units.map(|units| (units, lowered_run::checked_contracts(&checked.checked_declarations)));
            match evaluator.prepare_checked_compact_indexed_only_with_view(
                view,
                source_id,
                true,
                Checker::compact_declarations(view.program(), checked),
                shared.as_ref().map(|(units, contracts)| (*units, contracts)),
            ) {
                Ok(_) => Vec::new(),
                Err(diagnostic) => vec![diagnostic],
            }
        })
    }

    pub(crate) fn eval_installed_compact_indexed_only(
        self,
        plan: CompactIndexedRunPlan,
    ) -> Result<EvalOutput, Self> {
        let symbols = self
            .indexed_program
            .as_ref()
            .map(|program| program.symbol_owner().clone());
        run_eval(move || match symbols {
            Some(symbols) => {
                symbols.with_current(|| self.try_eval_installed_compact_indexed_only_inner(plan))
            }
            None => self.try_eval_installed_compact_indexed_only_inner(plan),
        })
    }

    fn try_eval_installed_compact_indexed_only_inner(
        mut self,
        plan: CompactIndexedRunPlan,
    ) -> Result<EvalOutput, Self> {
        let statement_count = self
            .indexed_program
            .as_ref()
            .and_then(|indexed| indexed.driver_step_count().ok())
            .unwrap_or(usize::MAX);
        if statement_count != plan.statements.len() {
            let span = plan.script_span;
            let message = "compact lowered statement count did not match the source program";
            let diagnostics = vec![runtime_diagnostic(
                span,
                message,
                DiagnosticCode::CompactStatementCount,
            )];
            let traceback = Some(self.traceback_for_value(
                span,
                "runtime.error",
                &Value::Error(Box::new(RuntimeError::new(
                    "compact-statement-count",
                    message,
                ))),
            ));
            return Ok(EvalOutput {
                stdout: std::mem::take(&mut self.stdout),
                stderr: std::mem::take(&mut self.stderr),
                trace_events: self.take_trace_events(),
                trace_dropped_events: self.trace_dropped_events,
                profile: self.profile.take().map(|mut state| { state.finish(); *state }),
                diagnostics,
                traceback,
                sources: Arc::clone(&self.sources),
                status: 0,
                cwd: std::mem::take(&mut self.cwd),
                env: self.env.clone().into_snapshot(),
                last_status: self.last_status.take(),
            });
        }
        let script_span = plan.script_span;
        self.trace_enter(
            TraceKind::ScriptEnter,
            Some(script_span),
            Some("script"),
            TracePayload::None,
        );

        let mut traceback = None;
        let mut status = 0;
        let mut abort = None;
        let mut stopped = false;
        let mut last_value = Value::Unit;
        let mut diagnostics = Vec::new();
        let mut compact_indexed_defers = Vec::new();
        let mut main_arguments = plan.compact_auto_main_args.clone();
        let mut main_function = Name::intern("main");
        // Options with a computed default that the command line did not
        // give: the entry evaluates those defaults itself, as any call that
        // omits an argument does, so their failures and effects are its own.
        let mut main_omitted = Vec::new();
        let mut main_cli_entry = None;
        if let Some(cli) = &plan.signature_cli {
            let parsed = cli.commands.parse(&cli.argv, &self.command_name);
            if let CliPreparationScope::Selected(expected) = cli.preparation {
                let selected = parsed.as_ref().ok().map(|(command, _)| *command);
                assert_eq!(expected, selected, "CLI selection changed after preparation");
                if let Some(command) = selected {
                    let entry = cli.functions[command];
                    let verified = self.indexed_program.as_ref().is_some_and(|indexed| {
                        indexed.contains_function(LoweredFunctionKey::Name(entry), CallableKind::Proc)
                    });
                    assert!(verified, "selected CLI entry was not verified");
                }
            }
            match parsed {
                Ok((command, arguments)) => {
                    main_function = cli.functions[command];
                    let entry = &cli.commands.commands[command];
                    if entry.parser.requires_bound_validation() {
                        let mut parser = entry.parser.clone();
                        if parser.name.is_none() {
                            parser.name = Some(std::iter::once(self.command_name.as_str()).chain(entry.path.iter().map(String::as_str)).collect::<Vec<_>>().join(" "));
                        }
                        main_cli_entry = Some(Box::new(parser));
                    }
                    main_omitted = arguments
                        .iter()
                        .enumerate()
                        .filter_map(|(index, argument)| argument.is_none().then_some(index))
                        .collect();
                    main_arguments = arguments
                        .into_iter()
                        .map(|argument| argument.unwrap_or(Value::Null))
                        .collect();
                }
                Err(error) => {
                    let error = Value::Error(Box::new(error));
                    if let Some(stop_status) = self.handle_cli_parse_stop(&error) {
                        status = stop_status;
                    } else {
                        diagnostics.push(runtime_diagnostic(
                            cli.commands.span,
                            "CLI argument binding failed",
                            DiagnosticCode::RuntimeCliArgs,
                        ));
                        traceback =
                            Some(self.traceback_for_value(cli.commands.span, "cli.parse", &error));
                    }
                    stopped = true;
                }
            }
        }
        for (index, stmt) in plan.statements.iter().enumerate() {
            if stopped {
                break;
            }
            let span = stmt.span;
            if let Err(error) = self.service_pending_signal(span) {
                let pending_traceback = self.take_traceback_for_runtime_error(&error);
                diagnostics.push(runtime_diagnostic(
                    error.span.unwrap_or(span),
                    &error.message,
                    DiagnosticCode::RuntimeError,
                ));
                traceback = Some(pending_traceback.unwrap_or_else(|| {
                    self.traceback_for_value(
                        error.span.unwrap_or(span),
                        "signal.hook",
                        &Value::Error(Box::new(error)),
                    )
                }));
                break;
            }
            if self.signal_state.shutdown_complete {
                break;
            }
            if stmt.skip_auto_main {
                continue;
            }
            let indexed = self
                .indexed_program
                .as_ref()
                .expect("verified indexed program remains installed");
            match indexed.driver_step_is_defer(index) {
                Ok(true) => {
                    compact_indexed_defers.push(index);
                    continue;
                }
                Ok(false) => {}
                Err(error) => {
                    let error = RuntimeError::new(
                        "indexed-driver",
                        format!("indexed driver verification failed: {}", error.message),
                    )
                    .with_span(span);
                    diagnostics.push(runtime_diagnostic(
                        span,
                        &error.message,
                        DiagnosticCode::CompactIndexedDriver,
                    ));
                    traceback = Some(self.traceback_for_value(
                        span,
                        "runtime.error",
                        &Value::Error(Box::new(error)),
                    ));
                    break;
                }
            }
            let evaluated = self
                .eval_indexed_driver_step(index, span)
                .unwrap_or_else(|| {
                    Err(RuntimeError::new(
                        "indexed-driver",
                        "verified indexed driver step has no direct executor",
                    )
                    .with_span(span))
                });
            match evaluated {
                Ok(Some(Flow::Continue(value))) => last_value = value,
                Ok(Some(Flow::Return(value))) => {
                    diagnostics.push(runtime_diagnostic(
                        span,
                        "return outside function",
                        DiagnosticCode::RuntimeReturnOutsideFunction,
                    ));
                    traceback = Some(self.traceback_for_value(
                        span,
                        "return",
                        &Value::Error(Box::new(RuntimeError::new(
                            "return-outside-function",
                            format!("unexpected {}", value.type_name()),
                        ))),
                    ));
                    break;
                }
                Ok(Some(Flow::Break(_) | Flow::ContinueLoop)) => {
                    diagnostics.push(runtime_diagnostic(
                        span,
                        "loop control outside loop",
                        DiagnosticCode::RuntimeLoopControl,
                    ));
                    traceback = Some(self.traceback_for_value(
                        span,
                        "loop-control",
                        &Value::Error(Box::new(RuntimeError::new(
                            "loop-control",
                            "loop control outside loop",
                        ))),
                    ));
                    break;
                }
                Ok(Some(Flow::Propagate(propagation))) => {
                    if let Some(stop_status) = self.handle_cli_parse_stop(&propagation.error) {
                        status = stop_status;
                        stopped = true;
                    } else {
                        traceback = Some(propagation.traceback);
                    }
                    break;
                }
                Ok(None) => {
                    let message = "statement could not run in the compact runtime";
                    diagnostics.push(runtime_diagnostic(
                        span,
                        message,
                        DiagnosticCode::RuntimeCompactUnsupportedStatement,
                    ));
                    traceback = Some(self.traceback_for_value(
                        span,
                        "runtime.error",
                        &Value::Error(Box::new(RuntimeError::new(
                            "compact-unsupported-statement",
                            message,
                        ))),
                    ));
                    break;
                }
                Err(error) => {
                    if let Some(signal) = error.abort {
                        abort = Some(signal);
                        status = signal.status;
                        break;
                    }
                    let pending_traceback = self.take_traceback_for_runtime_error(&error);
                    self.trace_leaf(
                        TraceKind::RuntimeError,
                        Some(error.span.unwrap_or(span)),
                        None,
                        TracePayload::RuntimeError {
                            error: TraceError::from_runtime_error(&error),
                        },
                    );
                    diagnostics.push(runtime_diagnostic(
                        error.span.unwrap_or(span),
                        &error.message,
                        DiagnosticCode::RuntimeError,
                    ));
                    traceback = Some(pending_traceback.unwrap_or_else(|| {
                        self.traceback_for_value(
                            error.span.unwrap_or(span),
                            "runtime.error",
                            &Value::Error(Box::new(error)),
                        )
                    }));
                    break;
                }
            }
            if let Err(error) = self.service_pending_signal(span) {
                let pending_traceback = self.take_traceback_for_runtime_error(&error);
                diagnostics.push(runtime_diagnostic(
                    error.span.unwrap_or(span),
                    &error.message,
                    DiagnosticCode::RuntimeError,
                ));
                traceback = Some(pending_traceback.unwrap_or_else(|| {
                    self.traceback_for_value(
                        error.span.unwrap_or(span),
                        "signal.hook",
                        &Value::Error(Box::new(error)),
                    )
                }));
                break;
            }
            if self.signal_state.shutdown_complete {
                break;
            }
        }

        // Final signal check after the statement loop.  A child process (e.g.
        // `sh -c "kill -USR1 \$PPID"`) may send a signal and exit on CPU A
        // while this process's `waitpid(NOHANG)` returns on CPU B.  The
        // child's `exit` changes its zombie state atomically, so `waitpid`
        // sees it immediately.  But the child's `kill` sets TIF_SIGPENDING on
        // our task_struct — the cross-CPU IPI may not arrive until after
        // `waitpid` returns to userspace.  Signal delivery only happens at
        // the next kernel re-entry.  If the script has no more syscalls
        // (e.g. the last statement was a fast `run`), TIF_SIGPENDING stays
        // unobserved, the handler never writes PRIMARY_SIGNAL, and
        // service_pending_signal never sees the hook signal.
        // yield_now() forces sched_yield, a real syscall, so the kernel
        // checks pending signals before returning and delivers any that
        // raced in after the last poll.  Handle the result inline to
        // propagate shutdown status from the hook's abort(0).
        std::thread::yield_now();
        if let Err(error) = self.service_pending_signal(script_span) {
            diagnostics.push(runtime_diagnostic(
                error.span.unwrap_or(script_span),
                &error.message,
                DiagnosticCode::RuntimeError,
            ));
            traceback = Some(
                self.take_traceback_for_runtime_error(&error)
                    .unwrap_or_else(|| {
                        self.traceback_for_value(
                            error.span.unwrap_or(script_span),
                            "signal.hook",
                            &Value::Error(Box::new(error)),
                        )
                    }),
            );
        }
        self.report_hook_failure(&mut diagnostics, &mut traceback, &mut abort, &mut status);
        if self.signal_state.shutdown_complete
            && traceback.is_none()
            && abort.is_none()
            && !stopped
            && let Some(shutdown_status) = self.signal_state.shutdown_status
        {
            status = shutdown_status;
        }

        if plan.auto_main_required
            && traceback.is_none()
            && abort.is_none()
            && !stopped
            && !self.signal_state.shutdown_complete
        {
            let zero = zero_span();
            self.signal_state.run_outcome_call = Some(LoweredFunctionKey::Name(main_function));
            let call_result = match plan.compact_auto_main_invocation {
                Ok(invocation) => self.call_indexed_direct_omitting(
                    LoweredFunctionKey::Name(main_function),
                    CallableKind::Proc,
                    &main_arguments,
                    &main_omitted,
                    main_cli_entry,
                    invocation,
                    zero,
                ),
                Err(error) => Some(Err(error)),
            };
            if let Some(call_result) = call_result {
                match call_result {
                    Ok(Value::Result(ResultValue::Err(error))) => {
                        if let Some(stop_status) = self.handle_cli_parse_stop(error.as_ref()) {
                            status = stop_status;
                            stopped = true;
                            self.pending_traceback = None;
                        } else {
                            traceback = Some(self.pending_traceback.take().unwrap_or_else(|| {
                                self.traceback_for_value(zero, "main", error.as_ref())
                            }));
                        }
                    }
                    Ok(value) => last_value = value,
                    Err(error) => {
                        if let Some(stop_status) = self.handle_cli_error_stop(&error) {
                            status = stop_status;
                            stopped = true;
                            self.pending_traceback = None;
                        } else if let Some(signal) = error.abort {
                            abort = Some(signal);
                            status = signal.status;
                        } else {
                            let pending_traceback = self.take_traceback_for_runtime_error(&error);
                            diagnostics.push(runtime_diagnostic(
                                error.span.unwrap_or(zero),
                                &error.message,
                                DiagnosticCode::RuntimeError,
                            ));
                            traceback = Some(pending_traceback.unwrap_or_else(|| {
                                self.traceback_for_value(
                                    error.span.unwrap_or(zero),
                                    "runtime.error",
                                    &Value::Error(Box::new(error)),
                                )
                            }));
                        }
                    }
                }
            } else {
                let span = plan.script_span;
                let message = "proc main could not run in the compact runtime";
                diagnostics.push(runtime_diagnostic(
                    span,
                    message,
                    DiagnosticCode::RuntimeCompactUnsupportedMain,
                ));
                traceback = Some(self.traceback_for_value(
                    span,
                    "main",
                    &Value::Error(Box::new(RuntimeError::new(
                        "compact-unsupported-main",
                        message,
                    ))),
                ));
                stopped = true;
            }
        }

        // Auto-invoked `main` runs after the top-level statement loop. Check
        // signals once more before script cleanup and status commit.
        if plan.auto_main_required && traceback.is_none() && abort.is_none() && !stopped {
            std::thread::yield_now();
            if let Err(error) = self.service_pending_signal(script_span) {
                diagnostics.push(runtime_diagnostic(
                    error.span.unwrap_or(script_span),
                    &error.message,
                    DiagnosticCode::RuntimeError,
                ));
                traceback = Some(
                    self.take_traceback_for_runtime_error(&error)
                        .unwrap_or_else(|| {
                            self.traceback_for_value(
                                error.span.unwrap_or(script_span),
                                "signal.hook",
                                &Value::Error(Box::new(error)),
                            )
                        }),
                );
            }
            if self.signal_state.shutdown_complete
                && traceback.is_none()
                && let Some(shutdown_status) = self.signal_state.shutdown_status
            {
                status = shutdown_status;
            }
        }

        self.signal_state.run_outcome_call = None;
        self.report_hook_failure(&mut diagnostics, &mut traceback, &mut abort, &mut status);
        if traceback.is_none() && abort.is_none() && !stopped && self.signal_state.shutdown_status.is_none() {
            self.signal_state.outcome_decided = true;
        } else if traceback.is_some() && abort.is_none() {
            self.decide_failure_cleanup();
        }
        let cleanup_result = if abort.is_some_and(|signal: AbortSignal| signal.force)
            || self.signal_state.shutdown_force
        {
            Ok(Flow::Continue(Value::Unit))
        } else {
            let mut cleanup = self.cleanup_scope_owned_activities(
                self.current_scope_id(),
                Ok(Flow::Continue(Value::Unit)),
            );
            // The script leaves its top level with an error when a
            // statement failed, it exited with a nonzero status, or a
            // signal is shutting it down; a failed cleanup action makes
            // that true for the actions registered before it. `exit 0`
            // ends the script in success.
            let script_failed = traceback.is_some()
                || abort.is_some_and(|signal: AbortSignal| signal.status != 0)
                || self.signal_state.shutdown_status.is_some();
            for index in compact_indexed_defers.into_iter().rev() {
                let on_error = self
                    .indexed_program
                    .as_ref()
                    .expect("verified indexed program remains installed")
                    .driver_step_defers_on_error(index)
                    .expect("a verified deferred step carries its trigger");
                let cleanup_failed = cleanup.is_err() || matches!(cleanup, Ok(Flow::Propagate(_)));
                if on_error && !script_failed && !cleanup_failed && !self.signal_state.hook_failed() {
                    continue;
                }
                let action = self
                    .eval_indexed_driver_step(index, script_span)
                    .unwrap_or_else(|| {
                        Err(RuntimeError::new(
                            "indexed-driver",
                            "verified indexed defer has no direct executor",
                        )
                        .with_span(script_span))
                    })
                    .map(|flow| flow.unwrap_or(Flow::Continue(Value::Unit)));
                if action
                    .as_ref()
                    .err()
                    .is_some_and(|error| error.abort.as_ref().is_some_and(|signal| signal.force))
                {
                    cleanup = action;
                    break;
                }
                if cleanup.is_err() || matches!(cleanup, Ok(Flow::Propagate(_))) {
                    if let Err(error) = action {
                        self.report_cleanup_error(&error, script_span);
                    }
                } else {
                    cleanup = action;
                }
            }
            if !cleanup.as_ref().err().is_some_and(|error| error.abort.is_some_and(|signal| signal.force)) {
                cleanup = self.cleanup_scope_owned_activities(self.current_scope_id(), cleanup);
                if !self.signal_state.shutdown_force { self.release_owned_capabilities(self.current_scope_id()); }
            }
            // A cleanup failure takes precedence over a script-chosen exit (12.3).
            if traceback.is_none()
                && abort.is_some_and(|signal: AbortSignal| !signal.force)
                && self.signal_state.shutdown_status.is_none()
                && (matches!(cleanup, Ok(Flow::Propagate(_)))
                    || cleanup.as_ref().err().is_some_and(|error| error.abort.is_none()))
            {
                abort = None;
            }
            if (traceback.is_some() || abort.is_some())
                && let Err(error) = &cleanup
                && !error.abort.as_ref().is_some_and(|signal| signal.force)
            {
                self.report_cleanup_error(error, script_span);
            }
            cleanup
        };
        if let Err(error) = &cleanup_result
            && let Some(signal) = &error.abort
            && signal.force
        {
            status = signal.status;
            abort = Some(*signal);
            traceback = None;
        }
        if traceback.is_none() && abort.is_none() {
            match cleanup_result {
                Ok(Flow::Continue(_)) => {}
                Ok(Flow::Propagate(propagation)) => traceback = Some(propagation.traceback),
                Ok(Flow::Return(_) | Flow::Break(_) | Flow::ContinueLoop) => {
                    diagnostics.push(runtime_diagnostic(
                        script_span,
                        "deferred cleanup produced invalid control flow",
                        DiagnosticCode::RuntimeDeferControlFlow,
                    ));
                    traceback = Some(self.traceback_for_value(
                        script_span,
                        "defer",
                        &Value::Error(Box::new(RuntimeError::new(
                            "defer-control-flow",
                            "deferred cleanup produced invalid control flow",
                        ))),
                    ));
                }
                Err(error) => {
                    if let Some(signal) = error.abort {
                        status = signal.status;
                        abort = Some(signal);
                    } else {
                        diagnostics.push(runtime_diagnostic(
                            error.span.unwrap_or(script_span),
                            &error.message,
                            DiagnosticCode::RuntimeError,
                        ));
                        traceback = Some(self.traceback_for_value(
                            error.span.unwrap_or(script_span),
                            "defer",
                            &Value::Error(Box::new(error)),
                        ));
                    }
                }
            }
        }
        self.report_hook_failure(&mut diagnostics, &mut traceback, &mut abort, &mut status);
        if traceback.is_none()
            && abort.is_none()
            && !stopped
            && let Some(shutdown_status) = self.signal_state.shutdown_status
        {
            status = shutdown_status;
        } else if traceback.is_none() && abort.is_none() && !stopped {
            match script_status_from_value(&last_value, script_span) {
                Ok(script_status) => status = script_status,
                Err(error) => {
                    diagnostics.push(runtime_diagnostic(
                        error.span.unwrap_or(script_span),
                        &error.message,
                        DiagnosticCode::RuntimeExitStatus,
                    ));
                    traceback = Some(self.traceback_for_value(
                        error.span.unwrap_or(script_span),
                        "script.exit",
                        &Value::Error(Box::new(error)),
                    ));
                }
            }
        }
        self.trace_exit(
            TraceKind::ScriptExit,
            Some(script_span),
            Some("script"),
            TracePayload::None,
        );

        Ok(EvalOutput {
            stdout: std::mem::take(&mut self.stdout),
            stderr: std::mem::take(&mut self.stderr),
            trace_events: self.take_trace_events(),
            trace_dropped_events: self.trace_dropped_events,
            profile: self.profile.take().map(|mut state| { state.finish(); *state }),
            diagnostics,
            traceback,
            sources: Arc::clone(&self.sources),
            status,
            cwd: std::mem::take(&mut self.cwd),
            env: self.env.clone().into_snapshot(),
            last_status: self.last_status.take(),
        })
    }

    fn compact_auto_main_args(&self, invocation: Option<&PreparedInvocationBindings>) -> Option<Vec<Value>> {
        let binding = self.lookup(Name::intern("args"))?;
        let Value::List(mut args) = binding.value.clone().into_value() else {
            return None;
        };
        let main_name = Name::intern("main");
        let default_invocation = PreparedInvocationBindings::default();
        let indexed_param_types = self.indexed_program.as_ref().and_then(|program| {
            program
                .function_param_types(
                    LoweredFunctionKey::Name(main_name),
                    CallableKind::Proc,
                    invocation.unwrap_or(&default_invocation),
                )
                .ok()
                .flatten()
        });
        if let Some(param_types) = indexed_param_types {
            for (index, arg) in args.iter_mut().enumerate() {
                if let Some(parameter) = param_types.get(index)
                    && let Value::Str(text) = arg
                    && let Some(path) = script_main_path_argument(parameter, text)
                {
                    *arg = Value::Path(path);
                }
            }
        }
        Some(args)
    }

    #[cfg(feature = "native-tests")]
    pub fn eval_test(
        mut self,
        program: &ArenaProgram,
        source_id: SourceId,
        test_name: &str,
        ctx: Value,
    ) -> TestEvalOutput {
        self.capture_process_output = true;
        self.test_host_effects = Some(Arc::default());
        let symbols = program.symbol_owner().clone();
        run_eval(move || {
            symbols.with_current(|| self.eval_test_inner(program, source_id, test_name, ctx))
        })
    }

    #[cfg(feature = "native-tests")]
    pub fn prepare_test_program(
        mut self,
        program: Arc<ArenaProgram>,
        source_id: SourceId,
        declarations: CompactDeclOutput,
    ) -> Result<PreparedTestProgram, Diagnostic> {
        self.capture_process_output = true;
        let plan = program.symbol_owner().with_current(|| {
            self.prepare_checked_compact_indexed_only(&program, source_id, false, declarations)
        })?;
        let script_span = plan.script_span;
        let shared = self.lowered_shared_state();
        let (diagnostics, traceback) = self.eval_installed_indexed_test_setup(&plan);
        let (setup_shared, setup_failure) = if traceback.is_some() {
            (
                Arc::clone(&shared),
                Some(self.finish_test_output(diagnostics, traceback, None)),
            )
        } else {
            (self.lowered_shared_state(), None)
        };
        Ok(PreparedTestProgram {
            plan,
            script_span,
            symbols: program.symbol_owner().clone(),
            shared,
            setup_shared,
            setup_failure,
        })
    }

    #[cfg(feature = "native-tests")]
    pub fn prepare_test_program_for_view(
        mut self,
        view: &CheckBundleView<'_>,
        source_id: SourceId,
        declarations: CompactDeclOutput,
    ) -> Result<PreparedTestProgram, Diagnostic> {
        self.capture_process_output = true;
        let program = view.program();
        let plan = program.symbol_owner().with_current(|| {
            self.prepare_checked_compact_indexed_only_with_view(
                view,
                source_id,
                false,
                declarations,
                None,
            )
        })?;
        let script_span = plan.script_span;
        let shared = self.lowered_shared_state();
        let (diagnostics, traceback) = self.eval_installed_indexed_test_setup(&plan);
        let (setup_shared, setup_failure) = if traceback.is_some() {
            (
                Arc::clone(&shared),
                Some(self.finish_test_output(diagnostics, traceback, None)),
            )
        } else {
            (self.lowered_shared_state(), None)
        };
        Ok(PreparedTestProgram {
            plan,
            script_span,
            symbols: program.symbol_owner().clone(),
            shared,
            setup_shared,
            setup_failure,
        })
    }

    #[cfg(feature = "native-tests")]
    fn eval_test_inner(
        mut self,
        program: &ArenaProgram,
        source_id: SourceId,
        test_name: &str,
        ctx: Value,
    ) -> TestEvalOutput {
        let Some(plan) = self.prepare_compact_indexed_only(program, source_id) else {
            let span = program
                .statement_ids()
                .next()
                .map(|stmt| program.arena.stmt(stmt).span)
                .unwrap_or_else(zero_span);
            return self.finish_test_output(
                vec![runtime_diagnostic(
                    span,
                    "native-test program could not be encoded in indexed IR",
                    DiagnosticCode::RuntimeTestSetup,
                )],
                None,
                None,
            );
        };
        self.eval_installed_indexed_test_inner(&plan, plan.script_span, test_name, ctx)
    }

    #[cfg(feature = "native-tests")]
    fn eval_installed_indexed_test_inner(
        mut self,
        plan: &CompactIndexedRunPlan,
        script_span: Span,
        test_name: &str,
        ctx: Value,
    ) -> TestEvalOutput {
        self.trace_enter(
            TraceKind::ScriptEnter,
            Some(script_span),
            Some("test"),
            TracePayload::None,
        );

        let mut result = None;
        let (mut diagnostics, mut traceback) = self.eval_installed_indexed_test_setup(plan);

        if traceback.is_none() {
            match self.call_installed_test_proc(script_span, test_name, ctx) {
                Ok(value) => result = value,
                Err((diagnostic, call_traceback, value)) => {
                    diagnostics.push(diagnostic);
                    traceback = Some(call_traceback);
                    result = value;
                }
            }
        }

        self.trace_exit(
            TraceKind::ScriptExit,
            Some(script_span),
            Some("test"),
            TracePayload::None,
        );
        self.finish_test_output(diagnostics, traceback, result)
    }

    #[cfg(feature = "native-tests")]
    fn eval_installed_indexed_test_setup(
        &mut self,
        plan: &CompactIndexedRunPlan,
    ) -> (Vec<Diagnostic>, Option<Traceback>) {
        let mut diagnostics = Vec::new();
        let mut traceback = None;
        for (index, statement) in plan.statements.iter().enumerate() {
            let span = statement.span;
            let Some(program) = self.indexed_program.as_ref() else {
                diagnostics.push(runtime_diagnostic(
                    span,
                    "indexed native-test program is not installed",
                    DiagnosticCode::RuntimeTestSetup,
                ));
                break;
            };
            if program.driver_step_is_skip(index).unwrap_or(false)
                || program.driver_step_is_defer(index).unwrap_or(false)
            {
                continue;
            }
            match self.eval_indexed_driver_step(index, span) {
                Some(Ok(Some(Flow::Continue(_)) | None)) => {}
                Some(Ok(Some(Flow::Propagate(propagation)))) => {
                    traceback = Some(propagation.traceback);
                    break;
                }
                Some(Ok(Some(Flow::Return(_) | Flow::Break(_) | Flow::ContinueLoop))) => {
                    diagnostics.push(runtime_diagnostic(
                        span,
                        "invalid top-level control flow in test setup",
                        DiagnosticCode::RuntimeTestSetup,
                    ));
                    traceback = Some(self.traceback_for_value(
                        span,
                        "test.setup",
                        &Value::Error(Box::new(RuntimeError::new(
                            "test-setup",
                            "invalid top-level control flow in test setup",
                        ))),
                    ));
                    break;
                }
                Some(Err(error)) => {
                    let pending_traceback = self.take_traceback_for_runtime_error(&error);
                    self.trace_leaf(
                        TraceKind::RuntimeError,
                        Some(error.span.unwrap_or(span)),
                        None,
                        TracePayload::RuntimeError {
                            error: TraceError::from_runtime_error(&error),
                        },
                    );
                    diagnostics.push(runtime_diagnostic(
                        error.span.unwrap_or(span),
                        &error.message,
                        DiagnosticCode::RuntimeError,
                    ));
                    traceback = Some(pending_traceback.unwrap_or_else(|| {
                        self.traceback_for_value(
                            error.span.unwrap_or(span),
                            "test.setup",
                            &Value::Error(Box::new(error)),
                        )
                    }));
                    break;
                }
                None => {
                    diagnostics.push(runtime_diagnostic(
                        span,
                        "indexed native-test driver step is not available",
                        DiagnosticCode::RuntimeTestSetup,
                    ));
                    break;
                }
            }
        }
        (diagnostics, traceback)
    }

    #[cfg(feature = "native-tests")]
    fn eval_installed_test_call_inner(
        mut self,
        script_span: Span,
        test_name: &str,
        ctx: Value,
    ) -> TestEvalOutput {
        self.trace_enter(
            TraceKind::ScriptEnter,
            Some(script_span),
            Some("test"),
            TracePayload::None,
        );
        let mut diagnostics = Vec::new();
        let mut traceback = None;
        let result = match self.call_installed_test_proc(script_span, test_name, ctx) {
            Ok(value) => value,
            Err((diagnostic, call_traceback, value)) => {
                diagnostics.push(diagnostic);
                traceback = Some(call_traceback);
                value
            }
        };
        self.trace_exit(
            TraceKind::ScriptExit,
            Some(script_span),
            Some("test"),
            TracePayload::None,
        );
        self.finish_test_output(diagnostics, traceback, result)
    }

    #[cfg(feature = "native-tests")]
    fn call_installed_test_proc(
        &mut self,
        script_span: Span,
        test_name: &str,
        ctx: Value,
    ) -> Result<Option<Value>, (Diagnostic, Traceback, Option<Value>)> {
        let name = Name::intern(test_name);
        let key = LoweredFunctionKey::Name(name);
        let args = match self
            .indexed_program
            .as_ref()
            .and_then(|program| {
                program
                    .function_view(key, CallableKind::Proc)
                    .ok()
                    .flatten()
            })
            .and_then(|view| view.header().ok())
        {
            Some(header) if header.params.is_empty() => Vec::new(),
            Some(_) => vec![ctx],
            None => Vec::new(),
        };
        match self.call_indexed_direct(key, CallableKind::Proc, &args, script_span) {
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(error)) => {
                let span = error.span.unwrap_or(script_span);
                let pending_traceback = self.take_traceback_for_runtime_error(&error);
                self.trace_leaf(
                    TraceKind::RuntimeError,
                    Some(span),
                    None,
                    TracePayload::RuntimeError {
                        error: TraceError::from_runtime_error(&error),
                    },
                );
                let diagnostic =
                    runtime_diagnostic(span, &error.message, DiagnosticCode::RuntimeError);
                let traceback = pending_traceback.unwrap_or_else(|| {
                    self.traceback_for_value(span, "test.call", &Value::Error(Box::new(error)))
                });
                Err((diagnostic, traceback, None))
            }
            None => {
                let diagnostic = runtime_diagnostic(
                    script_span,
                    "test proc was not found",
                    DiagnosticCode::RuntimeTestMissing,
                );
                let traceback = self.traceback_for_value(
                    script_span,
                    "test.call",
                    &Value::Error(Box::new(RuntimeError::new("test-missing", test_name))),
                );
                let result = Some(Value::err(Value::Error(Box::new(RuntimeError::new(
                    "test-missing",
                    test_name,
                )))));
                Err((diagnostic, traceback, result))
            }
        }
    }

    #[cfg(feature = "native-tests")]
    fn finish_test_output(
        mut self,
        diagnostics: Vec<Diagnostic>,
        traceback: Option<Traceback>,
        result: Option<Value>,
    ) -> TestEvalOutput {
        let status = if traceback.is_some() { 3 } else { 0 };
        TestEvalOutput {
            output: EvalOutput {
                stdout: std::mem::take(&mut self.stdout),
                stderr: std::mem::take(&mut self.stderr),
                trace_events: self.take_trace_events(),
                trace_dropped_events: self.trace_dropped_events,
                profile: self.profile.take().map(|mut state| { state.finish(); *state }),
                diagnostics,
                traceback,
                sources: Arc::clone(&self.sources),
                status,
                cwd: std::mem::take(&mut self.cwd),
                env: self.env.clone().into_snapshot(),
                last_status: self.last_status.take(),
            },
            result,
        }
    }

    fn signature_cli_argv(&self) -> Option<Vec<String>> {
        self.lookup(Name::intern("args")).and_then(|binding| match binding.value.clone().into_value() {
            Value::List(values) => values
                .iter()
                .map(|value| match value {
                    Value::Str(text) => Some(text.to_string()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>(),
            _ => None,
        })
    }

    fn select_signature_cli_command(&self, cli: &mut SignatureCliRunPlan) -> Option<usize> {
        let selected = cli.commands.select(&cli.argv, &self.command_name);
        cli.preparation = CliPreparationScope::Selected(selected);
        cli.selected_statement = selected.map(|index| cli.entry_statements[index]);
        selected
    }

    fn expose_byte_script_arguments(&mut self) -> Result<(), Diagnostic> {
        let Some(binding) = self.lookup(Name::intern("args")) else {
            return Err(compact_lowerability_diagnostic(zero_span(),
                "script argument binding is not a list", DiagnosticCode::CompactMainArgs));
        };
        let Value::List(words) = binding.value.clone().into_value() else {
            return Err(compact_lowerability_diagnostic(zero_span(),
                "script argument binding is not a list", DiagnosticCode::CompactMainArgs));
        };
        let words = words.iter().map(|word| match word {
            Value::Str(text) => Some(Value::Bytes(text.as_bytes().to_vec())),
            Value::Bytes(bytes) => Some(Value::Bytes(bytes.clone())),
            _ => None,
        }).collect::<Option<Vec<_>>>().ok_or_else(|| compact_lowerability_diagnostic(
            zero_span(), "byte script arguments must be bytes or UTF-8 words",
            DiagnosticCode::CompactMainArgs))?;
        self.script_arguments = Arc::new(ScriptArguments::new(words, true));
        Ok(())
    }

}

impl Evaluator {
    fn question_flow(&mut self, value: Value, span: Span) -> Flow {
        match value {
            Value::Result(ResultValue::Ok(value)) => Flow::Continue(*value),
            Value::Result(ResultValue::Err(error)) => {
                let error = *error;
                let kind = error.error_kind().unwrap_or("error").to_string();
                self.trace_leaf(
                    TraceKind::ResultPropagate,
                    Some(span),
                    None,
                    TracePayload::ResultPropagate {
                        error: TraceError::caused_from_value(&error),
                        error_kind: kind.clone(),
                    },
                );
                // A recorded traceback belongs to one error. The operand may
                // have handled that `Err` and produced another without
                // starting a statement or a call, as `(f() ?? Err(other))?`
                // does, so the record is reused only for the error it
                // describes; any other error starts its traceback here.
                let propagated = TraceError::from_propagated_value(&error);
                let traceback = self
                    .pending_traceback
                    .take()
                    .filter(|recorded| recorded.error == propagated)
                    .unwrap_or_else(|| Traceback {
                        failing_span: Some(span),
                        exe_path: self.exe_path_for_traceback(),
                        operation_kind: "result.propagate".to_string(),
                        error: propagated,
                        frames: self.call_stack.clone(),
                    });
                Flow::Propagate(Propagation { error, traceback })
            }
            other => Flow::Propagate(Propagation {
                error: Value::Error(Box::new(
                    RuntimeError::new(
                        "type-error",
                        format!("`?` expected Result, found {}", other.type_name()),
                    )
                    .with_span(span),
                )),
                traceback: Traceback {
                    failing_span: Some(span),
                    exe_path: self.exe_path_for_traceback(),
                    operation_kind: "result.propagate".to_string(),
                    error: TraceError::new("type-error", "`?` expected Result"),
                    frames: self.call_stack.clone(),
                },
            }),
        }
    }

    /// Takes the pending traceback when it describes `error`, the runtime error
    /// being reported. A `?` records its traceback for the `Err` it propagates,
    /// so only that failure crossing as a propagated runtime error, or a signal
    /// hook's failure (recorded as the hook raises it), may report it; any
    /// other runtime error gets a traceback of its own.
    fn take_traceback_for_runtime_error(&mut self, error: &RuntimeError) -> Option<Traceback> {
        let traceback = self.pending_traceback.take();
        traceback.filter(|_| error.propagated || self.signal_state.shutdown_complete)
    }

    fn exe_path_for_traceback(&self) -> String {
        self.exe_path.clone()
    }

    fn traceback_for_value(&self, span: Span, operation: &str, value: &Value) -> Traceback {
        Traceback {
            failing_span: Some(span),
            exe_path: self.exe_path_for_traceback(),
            operation_kind: operation.to_string(),
            error: TraceError::from_value(value),
            frames: self.call_stack.clone(),
        }
    }

    fn record_returned_failure(&mut self, error: &Value, span: Span, frames: Vec<TracebackFrame>) {
        let error = TraceError::from_propagated_value(error);
        if self.pending_traceback.as_ref().is_some_and(|recorded| recorded.error == error) {
            return;
        }
        self.pending_traceback = Some(Traceback {
            failing_span: Some(span),
            exe_path: self.exe_path_for_traceback(),
            operation_kind: "result.propagate".to_string(),
            error,
            frames,
        });
    }

    fn handle_cli_parse_stop(&mut self, value: &Value) -> Option<u8> {
        let Value::Error(error) = value else {
            return None;
        };
        self.handle_cli_error_stop(error)
    }

    fn handle_cli_error_stop(&mut self, error: &RuntimeError) -> Option<u8> {
        if error.kind == "cli-help" {
            self.write_stdout_line(&error.message);
            return Some(0);
        }
        if error.kind == "cli-parse"
            && matches!(error.payload.get("cli_usage"), Some(Value::Bool(true)))
        {
            self.stderr.extend_from_slice(&expand_cli_raw_arguments(&error.message));
            self.stderr.push(b'\n');
            // GNU-mode diagnostics carry the utility's own usage-error status.
            return Some(match error.payload.get("cli_status") {
                Some(Value::Int(status)) => u8::try_from(*status).unwrap_or(2),
                _ => 2,
            });
        }
        None
    }

    fn trace_enter(
        &mut self,
        kind: TraceKind,
        span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
    ) {
        self.trace_enter_with_definition(kind, span, None, name, payload);
    }

    fn trace_enter_with_definition(
        &mut self,
        kind: TraceKind,
        span: Option<Span>,
        definition_span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
    ) {
        if !self.trace_enabled {
            return;
        }
        let event_id = next_event_id(&self.trace_events);
        let start_time_us = trace_epoch_us();
        let started_at = Instant::now();
        let event = self
            .make_trace_event_with_definition(
                event_id,
                kind,
                span,
                definition_span,
                name,
                payload,
                TraceNesting {
                    parent_event_id: self.event_stack.last().map(|frame| frame.event_id),
                    depth: self.event_stack.len() as u32,
                },
            )
            .with_timing(TraceTiming::new(Some(start_time_us), None));
        self.event_stack.push(TraceFrame {
            event_id,
            start_time_us,
            started_at,
        });
        self.record_trace_event(event);
    }

    /// Records a call entered at `at`, a past instant, as a trace enter event.
    fn trace_enter_at(&mut self, kind: TraceKind, span: Option<Span>, definition_span: Option<Span>, name: Option<&str>, at: Instant) {
        let event_id = next_event_id(&self.trace_events);
        let start_time_us = trace_epoch_us().saturating_sub(elapsed_micros(at));
        let event = self
            .make_trace_event_with_definition(
                event_id,
                kind,
                span,
                definition_span,
                name,
                TracePayload::None,
                TraceNesting {
                    parent_event_id: self.event_stack.last().map(|frame| frame.event_id),
                    depth: self.event_stack.len() as u32,
                },
            )
            .with_timing(TraceTiming::new(Some(start_time_us), None));
        self.event_stack.push(TraceFrame { event_id, start_time_us, started_at: at });
        self.record_trace_event(event);
    }

    /// Records the exit, at `at`, of the call [`Self::trace_enter_at`] entered last.
    fn trace_exit_at(&mut self, kind: TraceKind, span: Option<Span>, name: Option<&str>, at: Instant) {
        let frame = self.event_stack.pop().expect("a recorded exit closes a recorded enter");
        let event_id = next_event_id(&self.trace_events);
        let duration = at.saturating_duration_since(frame.started_at).as_micros().min(u64::MAX as u128) as u64;
        let event = self
            .make_trace_event_with_definition(
                event_id,
                kind,
                span,
                None,
                name,
                TracePayload::None,
                TraceNesting { parent_event_id: Some(frame.event_id), depth: self.event_stack.len() as u32 },
            )
            .with_timing(TraceTiming::new(Some(frame.start_time_us), Some(duration)));
        self.record_trace_event(event);
    }

    fn trace_exit(
        &mut self,
        kind: TraceKind,
        span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
    ) {
        self.trace_exit_with_definition(kind, span, None, name, payload);
    }

    fn trace_exit_with_definition(
        &mut self,
        kind: TraceKind,
        span: Option<Span>,
        definition_span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
    ) {
        if !self.trace_enabled {
            return;
        }
        let frame = self.event_stack.pop();
        let event_id = next_event_id(&self.trace_events);
        let (parent_event_id, timing) = frame.map_or_else(
            || (None, TraceTiming::new(Some(trace_epoch_us()), None)),
            |frame| {
                (
                    Some(frame.event_id),
                    TraceTiming::new(
                        Some(frame.start_time_us),
                        Some(elapsed_micros(frame.started_at)),
                    ),
                )
            },
        );
        let event = self
            .make_trace_event_with_definition(
                event_id,
                kind,
                span,
                definition_span,
                name,
                payload,
                TraceNesting {
                    parent_event_id,
                    depth: self.event_stack.len() as u32,
                },
            )
            .with_timing(timing);
        self.record_trace_event(event);
    }

    pub(super) fn adopt_worker_trace(&mut self, events: Vec<TraceEvent>, dropped: u64) {
        self.trace_dropped_events += dropped;
        let offset = next_event_id(&self.trace_events) - 1;
        let parent = self.event_stack.last().map(|frame| frame.event_id);
        let depth = self.event_stack.len() as u32;
        for mut event in events {
            event.event_id += offset;
            event.parent_event_id = event.parent_event_id.map(|id| id + offset).or(parent);
            event.depth += depth;
            self.record_trace_event(event);
        }
    }

    pub(super) fn trace_leaf(
        &mut self,
        kind: TraceKind,
        span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
    ) {
        if !self.trace_enabled {
            return;
        }
        let event_id = next_event_id(&self.trace_events);
        let event = self
            .make_trace_event(
                event_id,
                kind,
                span,
                name,
                payload,
                TraceNesting {
                    parent_event_id: self.event_stack.last().map(|frame| frame.event_id),
                    depth: self.event_stack.len() as u32,
                },
            )
            .with_timing(TraceTiming::new(Some(trace_epoch_us()), None));
        self.record_trace_event(event);
    }

    /// Materializes a driver-recorded leaf event without replacing its actual
    /// transport timestamp with the later evaluator observation time.
    pub(super) fn trace_leaf_with_timing(
        &mut self,
        kind: TraceKind,
        span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
        timing: TraceTiming,
    ) {
        if !self.trace_enabled {
            return;
        }
        let event_id = next_event_id(&self.trace_events);
        let event = self
            .make_trace_event(
                event_id,
                kind,
                span,
                name,
                payload,
                TraceNesting {
                    parent_event_id: self.event_stack.last().map(|frame| frame.event_id),
                    depth: self.event_stack.len() as u32,
                },
            )
            .with_timing(timing);
        self.record_trace_event(event);
    }

    fn make_trace_event(
        &self,
        event_id: u64,
        kind: TraceKind,
        span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
        nesting: TraceNesting,
    ) -> TraceEvent {
        self.make_trace_event_with_definition(event_id, kind, span, None, name, payload, nesting)
    }

    fn make_trace_event_with_definition(
        &self,
        event_id: u64,
        kind: TraceKind,
        span: Option<Span>,
        definition_span: Option<Span>,
        name: Option<&str>,
        payload: TracePayload,
        nesting: TraceNesting,
    ) -> TraceEvent {
        let mut event = TraceEvent::new(event_id, kind);
        event.depth = nesting.depth;
        event.parent_event_id = nesting.parent_event_id;
        if let Some(span) = span {
            event = event.with_span(span);
        }
        if let Some(span) = definition_span {
            event = event.with_definition_span(span);
        }
        if let Some(name) = name {
            event = event.with_name(name);
        }
        if let Some(api_id) = trace_api_id(kind, name, &payload) {
            event = event.with_api_id(api_id);
        }
        event.with_payload(payload)
    }

    fn lookup<N: Into<Name>>(&self, name: N) -> Option<std::borrow::Cow<'_, Binding>> {
        let name = name.into();
        match self.scopes.iter().rev().find_map(|scope| scope.get(&name)) {
            Some(identity) => self.binding_by_identity(identity),
            None => (name == Name::intern("args"))
                .then_some(std::borrow::Cow::Borrowed(&self.script_arguments.binding)),
        }
    }

    fn define<N: Into<Name>>(&mut self, name: N, identity: RuntimeBindingIdentity, binding: Binding) {
        self.publish_binding_identity(&identity, binding);
        self.scopes
            .last_mut()
            .expect("evaluator has a scope")
            .insert(name.into(), identity);
    }

    fn publish_binding_identity(&mut self, identity: &RuntimeBindingIdentity, binding: Binding) {
        let value = self.internalize_stored_binding(identity, stored_binding_value(binding.value));
        self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        let bindings = Arc::make_mut(&mut self.binding_values);
        let revision = bindings.get(identity).map_or(0, |previous| {
            self.root_refresh_pending = self.indexed_root_slots.is_some();
            self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
            previous.revision.wrapping_add(1)
        });
        bindings.insert(identity.clone(), Binding { revision, value, mutable: binding.mutable });
    }

    fn internalize_stored_binding(&mut self, identity: &RuntimeBindingIdentity, mut value: LoweredValue) -> LoweredValue {
        if self.binding_graph_edges.is_empty()
            && self.binding_namespace_leases.callback_count.load(std::sync::atomic::Ordering::Acquire) == 0
        { return value; }
        let mut edges = Vec::new();
        lowered_run::module_utils::internalize_lowered_binding_value(&mut value, &mut edges);
        edges.sort_unstable();
        edges.dedup();
        if !edges.is_empty() || self.binding_graph_edges.contains_key(identity) {
            let graph = Arc::make_mut(&mut self.binding_graph_edges);
            if edges.is_empty() { graph.remove(identity); } else { graph.insert(identity.clone(), edges); }
        }
        value
    }

    fn binding_by_identity(
        &self,
        identity: &RuntimeBindingIdentity,
    ) -> Option<std::borrow::Cow<'_, Binding>> {
        if identity.is_script_args() { return Some(std::borrow::Cow::Borrowed(&self.script_arguments.binding)); }
        let binding = self.binding_values.get(identity)?;
        if !self.binding_graph_edges.contains_key(identity) { return Some(std::borrow::Cow::Borrowed(binding)); }
        let mut binding = binding.clone();
        self.promote_lowered_binding_value(&mut binding.value);
        Some(std::borrow::Cow::Owned(binding))
    }

    fn prune_binding_values(&mut self) {
        let generation_revision = self.binding_namespace_leases.generation_revision.load(std::sync::atomic::Ordering::Acquire);
        if generation_revision != self.pruned_generation_revision {
            self.pruned_generation_revision = generation_revision;
            let dead_functions: Vec<_> = self.indexed_dynamic_functions.iter()
                .filter_map(|(&name, function)| function.generation.as_ref()
                    .filter(|generation| generation.strong_count() == 0).map(|_| name))
                .collect();
            if !dead_functions.is_empty() {
                let functions = self.dynamic_functions_mut();
                for name in &dead_functions { functions.remove(name); }
                let signatures = Arc::make_mut(&mut self.module_export_signatures);
                for name in dead_functions { signatures.remove(&FunctionName::qualified(name)); }
            }
        }
        let program_namespace = self.indexed_program.as_ref().map(|program| program.binding_namespace());
        let current = self.pruned_bindings.as_ref().is_some_and(|pruned| {
            pruned.keys_revision == self.binding_keys_revision
                && pruned.dynamic_functions_revision == self.dynamic_functions_revision
                && pruned.program_namespace == program_namespace
                && pruned.len == self.binding_values.len()
        });
        if !current {
            let namespaces = &mut self.prunable_binding_namespaces;
            namespaces.clear();
            namespaces.extend(self.binding_values.keys().map(|identity| identity.namespace).filter(|&namespace| {
                namespace != 0 && Some(namespace) != program_namespace
            }));
            if !namespaces.is_empty() {
                for function in self.indexed_dynamic_functions.values() {
                    namespaces.remove(&function.program.binding_namespace());
                }
            }
            self.pruned_bindings = Some(PrunedBindings {
                uncovered: namespaces.iter().copied().collect(),
                keys_revision: self.binding_keys_revision,
                dynamic_functions_revision: self.dynamic_functions_revision,
                program_namespace,
                len: self.binding_values.len(),
            });
        }
        let Some(pruned) = &self.pruned_bindings else { return };
        if pruned.uncovered.is_empty() {
            return;
        }
        let mut dead = pruned.uncovered.clone();
        for hook in self.signal_hooks.values() {
            let namespace = hook.indexed_body.program.binding_namespace();
            dead.retain(|&candidate| candidate != namespace);
        }
        let lease_table = Arc::clone(&self.binding_namespace_leases.active);
        let active = lease_table.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        dead.retain(|namespace| !active.contains_key(namespace));
        if !dead.is_empty() && !self.binding_graph_edges.is_empty() {
            let candidates: FxHashSet<_> = dead.iter().copied().collect();
            let mut graph: FxHashMap<u64, Vec<u64>> = FxHashMap::default();
            for (identity, targets) in self.binding_graph_edges.iter() {
                graph.entry(identity.namespace).or_default().extend(targets.iter().copied());
            }
            let mut reachable: FxHashSet<u64> = graph.keys().filter(|namespace| !candidates.contains(namespace)).copied().collect();
            let mut pending: Vec<_> = reachable.iter().copied().collect();
            while let Some(namespace) = pending.pop() {
                if let Some(targets) = graph.get(&namespace) {
                    for &target in targets {
                        if reachable.insert(target) { pending.push(target); }
                    }
                }
            }
            dead.retain(|namespace| !reachable.contains(namespace));
        }
        if dead.is_empty() {
            return;
        }
        debug_assert!(self.indexed_root_slots.as_ref().is_none_or(|root|
            root.bindings.iter().flatten().all(|binding| !dead.contains(&binding.identity.namespace))
        ), "pruning would invalidate an active root frame");
        let bindings = Arc::make_mut(&mut self.binding_values);
        let identities: Vec<_> = bindings.keys().filter(|identity| dead.contains(&identity.namespace)).cloned().collect();
        let mut removed = Vec::new();
        for identity in identities { if let Some(binding) = bindings.swap_remove(&identity) { removed.push(binding); } }
        self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        let mut removed_scope_binding = false;
        for scope in &mut self.scopes {
            let len = scope.len();
            scope.retain(|_, identity| !dead.contains(&identity.namespace));
            removed_scope_binding |= scope.len() != len;
        }
        if removed_scope_binding {
            self.root_refresh_pending = self.indexed_root_slots.is_some();
            self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
        }
        if !self.binding_graph_edges.is_empty() {
            Arc::make_mut(&mut self.binding_graph_edges).retain(|identity, _| !dead.contains(&identity.namespace));
        }
        drop(active);
        drop(removed);
        let len = self.binding_values.len();
        if let Some(pruned) = &mut self.pruned_bindings {
            pruned.uncovered.retain(|namespace| !dead.contains(namespace));
            pruned.len = len;
        }
    }

    fn dynamic_functions_mut(&mut self) -> &mut FxHashMap<QualifiedName, DynamicFunction> {
        self.dynamic_functions_revision = self.dynamic_functions_revision.wrapping_add(1);
        Arc::make_mut(&mut self.indexed_dynamic_functions)
    }

    pub(super) fn retain_binding_namespace(&self, namespace: u64) -> BindingNamespaceLease {
        self.binding_namespace_leases.acquire(namespace)
    }

    pub(super) fn retain_callback_namespace(&self, namespace: u64) -> BindingNamespaceLease {
        self.binding_namespace_leases.acquire_callback(namespace)
    }

    /// A call frame's lease on its program's binding namespace, or `None` when
    /// pruning always keeps that namespace: the global one and the running
    /// program's own.
    pub(super) fn retain_call_binding_namespace(&self, namespace: u64) -> Option<BindingNamespaceLease> {
        let always_live = namespace == 0
            || self
                .indexed_program
                .as_ref()
                .is_some_and(|program| program.binding_namespace() == namespace);
        (!always_live).then(|| self.binding_namespace_leases.acquire(namespace))
    }

    fn assign_binding_identity(
        &mut self,
        identity: &RuntimeBindingIdentity,
        value: LoweredValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let Some(binding) = self.binding_values.get(identity).or_else(|| identity.is_script_args().then_some(&self.script_arguments.binding)) else {
            return Err(RuntimeError::new(
                "unknown-name",
                format!("unknown captured binding `{}`", identity.name),
            )
            .with_span(span));
        };
        if !binding.mutable {
            return Err(RuntimeError::new(
                "immutable-binding",
                "cannot assign to immutable binding",
            )
            .with_span(span));
        }
        let target_scope = self.scope_ids.first().copied().unwrap_or(0);
        self.transfer_owned_host_resources_in_lowered_value(&value, target_scope);
        let stored = self.internalize_stored_binding(identity, value);
        let binding = Arc::make_mut(&mut self.binding_values)
            .get_mut(identity)
            .expect("binding existence checked");
        binding.value = stored;
        binding.revision = binding.revision.wrapping_add(1);
        self.root_refresh_pending = self.indexed_root_slots.is_some();
        self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
        Ok(())
    }

    fn current_scope_id(&self) -> u64 {
        *self.scope_ids.last().expect("evaluator has a scope id")
    }

    /// Indexed execution keeps lexical values in slots rather than nested
    /// binding maps, so host-resource ownership needs its own scope stack.
    /// Every evaluated statement block receives a fresh ID; escaping values
    /// are explicitly transferred before this ID is cleaned up.
    pub(super) fn enter_owned_host_scope(&mut self) -> u64 {
        let scope_id = self.next_runtime_scope_id;
        self.next_runtime_scope_id = self.next_runtime_scope_id.wrapping_add(1);
        self.owned_scope_parents.insert(scope_id, self.current_scope_id());
        self.scope_ids.push(scope_id);
        scope_id
    }

    /// Takes a suspended producer's scopes off the evaluator's stack.
    ///
    /// While nothing is pulling it, the producer's body is not running, and the
    /// consumer's own scopes must be able to open and close above whatever the
    /// consumer is doing. Detaching keeps the stack valid for both.
    pub(super) fn detach_owned_host_scopes(&mut self, count: usize) {
        for _ in 0..count {
            self.scope_ids.pop();
        }
    }

    /// Puts a producer's scopes back for a pull, in the order they opened.
    pub(super) fn reattach_owned_host_scopes(&mut self, scopes: &[u64]) {
        if let Some(scope) = scopes.first() {
            self.owned_scope_parents.insert(*scope, self.current_scope_id());
        }
        self.scope_ids.extend_from_slice(scopes);
    }

    pub(super) fn parent_owned_host_scope(&self) -> u64 {
        self.scope_ids
            .iter()
            .rev()
            .nth(1)
            .copied()
            .expect("owned host scope has a parent")
    }

    /// Finish activities born in defers, then release capabilities newest first.
    /// Empty owners never scan a live table, even while other scopes own work.
    pub(super) fn exit_owned_host_scope(&mut self, scope_id: u64) -> Result<(), RuntimeError> {
        debug_assert_eq!(self.current_scope_id(), scope_id);
        let cleanup = self.release_owned_host_resources(scope_id);
        if !self.signal_state.shutdown_force {
            self.release_owned_capabilities(scope_id);
        }
        self.scope_ids.pop();
        self.owned_scope_parents.remove(&scope_id);
        cleanup
    }

    fn owned_resource_count(&self, scope: u64, kind: ResourceKind) -> usize {
        self.owned_scope_counts.get(&scope).map_or(0, |counts| counts.count(kind))
    }

    fn register_owned_resource(&mut self, scope: u64, kind: ResourceKind) {
        *self.owned_scope_counts.entry(scope).or_default().count_mut(kind) += 1;
    }

    fn forget_owned_resource(&mut self, scope: u64, kind: ResourceKind) {
        let counts = self.owned_scope_counts.get_mut(&scope).expect("live resource has an owner");
        *counts.count_mut(kind) -= 1;
        if counts.activities == 0 && counts.capabilities == 0 { self.owned_scope_counts.remove(&scope); }
    }

    fn scope_descends_from(&self, scope: u64, ancestor: u64) -> bool {
        self.scope_descends_from_depth(scope, ancestor, self.owned_scope_parents.depth(ancestor))
    }

    /// `scope_descends_from` with the ancestor's depth already looked up.
    fn scope_descends_from_depth(&self, mut scope: u64, ancestor: u64, ancestor_depth: u32) -> bool {
        let Some(mut at) = self.owned_scope_parents.find(scope) else { return scope == ancestor; };
        loop {
            if scope == ancestor {
                return true;
            }
            let entry = &self.owned_scope_parents.0[at];
            if entry.depth <= ancestor_depth {
                return false;
            }
            scope = entry.parent;
            match self.owned_scope_parents.find(scope) {
                Some(next) => at = next,
                None => return scope == ancestor,
            }
        }
    }

    /// Whether a value could carry a live resource out to `target`. Ownership
    /// only moves from a scope to one of its ancestors, so without an owner
    /// below `target` a value need not be searched, however large it is. With
    /// many owners, asking each one could cost more than the search.
    #[inline]
    fn may_own_below(&self, target: u64) -> bool {
        const ASKED: usize = 8;
        if self.owned_scope_counts.is_empty() {
            return false;
        }
        if self.owned_scope_counts.len() > ASKED {
            return true;
        }
        let target_depth = self.owned_scope_parents.depth(target);
        self.owned_scope_counts.keys().any(|scope| {
            *scope != target && self.scope_descends_from_depth(*scope, target, target_depth)
        })
    }

    fn push_host_capability(&mut self, value: HostCapability) -> i64 {
        let owner_scope = self.current_scope_id();
        self.register_owned_resource(owner_scope, ResourceKind::Capability);
        let index = self.next_host_capability;
        self.next_host_capability += 1;
        self.host_capabilities.insert(index, OwnedHostCapability { owner_scope, value });
        self.next_host_capability as i64
    }

    fn take_host_capability(&mut self, index: usize) -> Option<HostCapability> {
        let owned = self.host_capabilities.remove(&index)?;
        self.forget_owned_resource(owned.owner_scope, ResourceKind::Capability);
        Some(owned.value)
    }

    fn take_process_handle(&mut self, id: &u64) -> Option<LiveProcessHandle> {
        let live = self.process_handles.remove(id)?;
        self.profile_opaque("spawned-child-observed", live.span, live.profile_start, true);
        self.forget_owned_resource(live.owner_scope, ResourceKind::Activity);
        Some(live)
    }

    fn take_net_job(&mut self, id: &u64) -> Option<LiveNetJob> {
        let live = self.net_jobs.remove(id)?;
        self.forget_owned_resource(live.owner_scope, ResourceKind::Activity);
        Some(live)
    }

    fn take_owned_stream(&mut self, id: &u64) -> Option<OwnedStream> {
        let live = self.owned_streams.remove(id)?;
        self.forget_owned_resource(live.owner_scope, ResourceKind::Activity);
        Some(live)
    }

    fn release_owned_streams(&mut self, scope_id: u64) -> Result<(), RuntimeError> {
        if self.owned_resource_count(scope_id, ResourceKind::Activity) == 0 {
            return Ok(());
        }
        let ids = self
            .owned_streams
            .iter()
            .filter_map(|(id, stream)| (stream.owner_scope == scope_id).then_some(*id))
            .collect::<Vec<_>>();
        let mut first_error = None;
        for id in ids {
            let Some(stream) = self.take_owned_stream(&id) else {
                continue;
            };
            if let Some(script) = stream.script
                && let Err(error) = self.cancel_script_state(script, zero_span())
            {
                first_error.get_or_insert(error);
            }
            if let Some(source) = stream.source
                && let Err(error) = source.cancel(zero_span())
            {
                first_error.get_or_insert(error);
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn release_owned_capabilities(&mut self, scope: u64) {
        if self.owned_resource_count(scope, ResourceKind::Capability) == 0 { return; }
        let owned: Vec<usize> = self.host_capabilities.iter().rev()
            .filter(|(_, live)| live.owner_scope == scope).map(|(index, _)| *index).collect();
        for index in owned {
            match self.take_host_capability(index) {
                Some(HostCapability::File(file)) => { let _ = crate::modules::fs::close_file(file, zero_span()); }
                Some(HostCapability::Map(mapping)) => { let _ = crate::modules::fs::close_map(mapping, zero_span()); }
                Some(HostCapability::Lock(file)) => { let _ = crate::modules::fs::unlock_file(&file, zero_span()); }
                _ => {}
            }
        }
        for _ in crate::modules::ssh::take_scope(&self.resource_owner, scope) {
            self.forget_owned_resource(scope, ResourceKind::Capability);
        }
    }

    /// Cancels and reaps the non-detached process handles `scope_id` owns,
    /// hands its detached ones to the reaper, and cancels and drains its
    /// network jobs, while the scope itself stays open. A scope does this
    /// before its deferred actions run, so an action never finds a child the
    /// scope dropped still running; the scope's exit then only has to release
    /// what the actions themselves created.
    pub(super) fn release_owned_host_resources(
        &mut self,
        scope_id: u64,
    ) -> Result<(), RuntimeError> {
        if self.signal_state.shutdown_force {
            return Ok(());
        }
        if self.owned_resource_count(scope_id, ResourceKind::Activity) == 0
            && self.pending_stream_captures.is_empty()
            && self.pending_stream_capture_error.is_none()
        {
            return Ok(());
        }
        let cleanup = self.cleanup_scope_owned_activities(
            scope_id,
            Ok(Flow::Continue(Value::Unit)),
        );
        match cleanup {
            Ok(Flow::Continue(_)) => Ok(()),
            Ok(_) => Err(RuntimeError::new(
                "host-resource-cleanup",
                "host-resource cleanup produced invalid control flow",
            )),
            Err(error) => Err(error),
        }
    }

    /// Close worker activities before its result becomes visible to the stage.
    pub(super) fn finish_owned_resources(&mut self) -> Option<RuntimeError> {
        let scopes = self.owned_scope_counts.keys().copied().collect::<Vec<_>>();
        let mut first_error = None;
        for scope in &scopes {
            if let Err(error) = self.release_owned_host_resources(*scope)
                && first_error.is_none()
            {
                first_error = Some(error);
            }
        }
        for scope in scopes { self.release_owned_capabilities(scope); }
        first_error
    }

    fn cleanup_scope_owned_activities(
        &mut self,
        scope_id: u64,
        primary: Result<Flow, RuntimeError>,
    ) -> Result<Flow, RuntimeError> {
        if self.signal_state.shutdown_force {
            return primary;
        }
        let primary_failed = matches!(&primary, Err(_) | Ok(Flow::Propagate(_)));
        let primary = match self.flush_pending_stream_captures() {
            Ok(()) => primary,
            Err(_) if primary_failed => primary,
            Err(error) => Err(error),
        };
        let primary_failed = matches!(&primary, Err(_) | Ok(Flow::Propagate(_)));
        let primary = match (self.release_owned_streams(scope_id), primary) {
            (Ok(()), primary) => primary,
            (Err(_), primary) if primary_failed => primary,
            (Err(error), _) => Err(error),
        };
        let primary_failed = matches!(&primary, Err(_) | Ok(Flow::Propagate(_)));
        let primary = match self.flush_pending_stream_captures() {
            Ok(()) => primary,
            Err(_) if primary_failed => primary,
            Err(error) => Err(error),
        };
        self.cleanup_scope_process_handles(scope_id, primary)
    }

    fn swap_producer_context(&mut self, context: ScopedProducerContext) -> ScopedProducerContext {
        ScopedProducerContext {
            cwd: context.cwd.map(|cwd| std::mem::replace(&mut self.cwd, cwd)),
            env: context.env.map(|env| std::mem::replace(&mut self.env, env)),
        }
    }

    fn transfer_owned_host_resource(&mut self, resource: OwnedHostResource, target: u64) {
        let owner = match resource {
            OwnedHostResource::Process(id) => self.process_handles.get(&id).map(|live| live.owner_scope),
            OwnedHostResource::Net(id) => self.net_jobs.get(&id).map(|live| live.owner_scope),
            OwnedHostResource::Capability(index) => self.host_capabilities.get(&index).map(|live| live.owner_scope),
            OwnedHostResource::Ssh(id) => crate::modules::ssh::owner_scope(id, &self.resource_owner),
        };
        let Some(owner) = owner else { return; };
        if owner == target || !self.scope_descends_from(owner, target) { return; }
        let kind = match resource {
            OwnedHostResource::Process(id) => { self.process_handles.get_mut(&id).expect("live owner checked").owner_scope = target; ResourceKind::Activity }
            OwnedHostResource::Net(id) => { self.net_jobs.get_mut(&id).expect("live owner checked").owner_scope = target; ResourceKind::Activity }
            OwnedHostResource::Capability(index) => { self.host_capabilities.get_mut(&index).expect("live owner checked").owner_scope = target; ResourceKind::Capability }
            OwnedHostResource::Ssh(id) => { crate::modules::ssh::transfer(id, &self.resource_owner, target); ResourceKind::Capability }
        };
        self.forget_owned_resource(owner, kind);
        self.register_owned_resource(target, kind);
    }

    pub(super) fn register_returned_stream(&mut self, stream: &mut StreamValue, span: Span) -> Result<(), RuntimeError> {
        if stream.owner.is_some() {
            return Ok(());
        }
        let id = self.next_stream_id;
        self.next_stream_id = id.checked_add(1).ok_or_else(|| {
            RuntimeError::new("stream-owner", "stream owner identity space is exhausted")
                .with_span(span)
        })?;
        let owner_scope = self.current_scope_id();
        let source = stream.source.clone();
        let script = stream.script().cloned();
        stream.owner = Some(StreamOwner { id, evaluator: Arc::clone(&self.resource_owner) });
        self.owned_streams.insert(id, OwnedStream { owner_scope, source, script });
        self.register_owned_resource(owner_scope, ResourceKind::Activity);
        Ok(())
    }

    fn register_returned_lowered_streams(
        &mut self,
        flow: &mut ControlFlow<LoweredValue, LoweredValue>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let value = match flow {
            ControlFlow::Continue(value) | ControlFlow::Break(value) => value,
        };
        self.register_returned_lowered_stream(value, span)
    }

    fn register_returned_lowered_stream(
        &mut self,
        value: &mut LoweredValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        match value {
            LoweredValue::Stream(stream) => self.register_returned_stream(stream, span),
            LoweredValue::ResultOk(value) => self.register_returned_lowered_stream(value, span),
            _ => Ok(()),
        }
    }

    pub(super) fn register_returned_runtime_streams(
        &mut self,
        value: &mut Value,
        span: Span,
    ) -> Result<(), RuntimeError> {
        match value {
            Value::Stream(stream) => self.register_returned_stream(stream, span),
            Value::Result(ResultValue::Ok(value)) => self.register_returned_runtime_streams(value, span),
            _ => Ok(()),
        }
    }

    pub(super) fn validate_stream_owner(&self, stream: &StreamValue, span: Span) -> Result<(), RuntimeError> {
        let Some(owner) = stream.owner() else {
            return Err(RuntimeError::new("stream-owner", "stream has no evaluator owner").with_span(span));
        };
        if !Arc::ptr_eq(&owner.evaluator, &self.resource_owner) {
            return Err(RuntimeError::new("stream-owner", "stream belongs to another evaluator").with_span(span));
        }
        if !self.owned_streams.contains_key(&owner.id) {
            return Err(RuntimeError::new("stream-owner", "stream owner is no longer active").with_span(span));
        }
        Ok(())
    }

    fn collect_lowered_resources(&self, value: &LoweredValue, worklist: &mut ResourceTransferWorklist) {
        match value {
            LoweredValue::ProcessHandle(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                worklist.resources.push(OwnedHostResource::Process(handle.id));
            }
            LoweredValue::NetJob(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                worklist.resources.push(OwnedHostResource::Net(handle.id));
            }
            LoweredValue::FsRoot(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                self.collect_capability(handle.id, worklist);
            }
            LoweredValue::FsFile(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                self.collect_capability(handle.id, worklist);
            }
            LoweredValue::SharedMap(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                self.collect_capability(handle.id, worklist);
            }
            LoweredValue::SqliteDb(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                self.collect_capability(handle.id, worklist);
            }
            LoweredValue::NetSocket(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                self.collect_capability(handle.id, worklist);
            }
            LoweredValue::FsLock(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                self.collect_capability(handle.id, worklist);
            }
            LoweredValue::StatsBlob(stats) => {
                for value in stats.blobs.values() { self.collect_lowered_resources(value, worklist); }
            }
            LoweredValue::Stream(stream) => self.collect_stream_resources(stream, worklist),
            LoweredValue::List(values) => {
                for value in values.iter().filter(|value| !value.is_inert_leaf()) { self.collect_lowered_resources(value, worklist); }
            }
            // String and byte views cannot contain resources even when binding
            // publication still has to normalize their storage. This positive
            // data-only fact is tied to the checked list identity.
            LoweredValue::SharedList(values) if !shared_list_is_context_plain(values) => {
                for value in values.iter().filter(|value| !value.is_inert_leaf()) { self.collect_lowered_resources(value, worklist); }
            }
            LoweredValue::Map(values) => {
                for value in values.values() { self.collect_lowered_resources(value, worklist); }
            }
            LoweredValue::SshSession(session) => {
                worklist.resources.push(OwnedHostResource::Ssh(session.id));
            }
            LoweredValue::Record(fields) | LoweredValue::Module(fields) => {
                for value in fields.values() { self.collect_lowered_resources(value, worklist); }
            }
            LoweredValue::RecordVec(fields) => {
                for (_, value) in fields.iter() { self.collect_lowered_resources(value, worklist); }
            }
            LoweredValue::Tag(tag) => {
                for value in &tag.fields { self.collect_lowered_resources(value, worklist); }
            }
            LoweredValue::ResultOk(value) => self.collect_lowered_resources(value, worklist),
            LoweredValue::ResultErr(value) | LoweredValue::Error(value) => {
                self.collect_runtime_resources(value, worklist);
            }
            _ => {}
        }
    }

    fn collect_runtime_resources(&self, value: &Value, worklist: &mut ResourceTransferWorklist) {
        for value in value.resource_reachable_values() {
            match value {
                Value::ProcessHandle(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    worklist.resources.push(OwnedHostResource::Process(handle.id));
                }
                Value::NetJob(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    worklist.resources.push(OwnedHostResource::Net(handle.id));
                }
                Value::FsRoot(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    self.collect_capability(handle.id, worklist);
                }
                Value::FsFile(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    self.collect_capability(handle.id, worklist);
                }
                Value::SharedMap(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    self.collect_capability(handle.id, worklist);
                }
                Value::SqliteDb(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    self.collect_capability(handle.id, worklist);
                }
                Value::NetSocket(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    self.collect_capability(handle.id, worklist);
                }
                Value::FsLock(handle) if Arc::ptr_eq(&handle.owner, &self.resource_owner) => {
                    self.collect_capability(handle.id, worklist);
                }
                Value::SshSession(session) => {
                    worklist.resources.push(OwnedHostResource::Ssh(session.id));
                }
                Value::Stream(stream) => self.collect_stream_resources(stream, worklist),
                _ => {}
            }
        }
    }

    fn collect_capability(&self, id: i64, worklist: &mut ResourceTransferWorklist) {
        if let Some(index) = id.checked_sub(1).and_then(|id| usize::try_from(id).ok()) {
            worklist.resources.push(OwnedHostResource::Capability(index));
        }
    }

    fn collect_stream_resources(&self, stream: &StreamValue, worklist: &mut ResourceTransferWorklist) {
        if let Some(owner) = stream.owner()
            && Arc::ptr_eq(&owner.evaluator, &self.resource_owner)
            && self.owned_streams.contains_key(&owner.id)
        {
            worklist.streams.push(StreamTransfer { owner: owner.clone(), revisit: false });
        }
        for item in &stream.items {
            self.collect_runtime_resources(&item.value, worklist);
        }
    }

    fn collect_retained_value(&self, value: crate::runtime::eval::RetainedValueRef<'_>, worklist: &mut ResourceTransferWorklist) {
        match value {
            RetainedValueRef::Lowered(value) => self.collect_lowered_resources(value.value(), worklist),
            RetainedValueRef::Runtime(value) => self.collect_runtime_resources(value, worklist),
            RetainedValueRef::Stream(value) => self.collect_stream_resources(value, worklist),
        }
    }

    fn apply_resource_transfer_worklist(&mut self, mut worklist: ResourceTransferWorklist, target: u64) {
        for resource in worklist.resources.drain(..) {
            self.transfer_owned_host_resource(resource, target);
        }
        let mut expanded = FxHashSet::default();
        while let Some(StreamTransfer { owner, revisit }) = worklist.streams.pop() {
            if !Arc::ptr_eq(&owner.evaluator, &self.resource_owner) || expanded.contains(&owner.id) {
                continue;
            }
            let Some(owner_scope) = self.owned_streams.get(&owner.id).map(|row| row.owner_scope) else {
                continue;
            };
            let moves_outward = owner_scope != target && self.scope_descends_from(owner_scope, target);
            // An ancestor stream keeps its producer scopes and captures until it moves outward.
            if !moves_outward && !revisit {
                continue;
            }
            expanded.insert(owner.id);
            if moves_outward {
                self.owned_streams.get_mut(&owner.id).expect("live stream owner checked").owner_scope = target;
                self.forget_owned_resource(owner_scope, ResourceKind::Activity);
                self.register_owned_resource(target, ResourceKind::Activity);
            }
            let Some(script) = self.owned_streams.get(&owner.id)
                .and_then(|row| row.script.clone())
            else { continue; };
            let mut retained = ResourceTransferWorklist::default();
            let visit = script.try_visit_retained_values(&mut |value| {
                self.collect_retained_value(value, &mut retained);
            });
            match visit {
                Ok(crate::runtime::value::RetainedVisit::Visited) => {
                    for resource in retained.resources.drain(..) {
                        self.transfer_owned_host_resource(resource, target);
                    }
                    worklist.streams.extend(retained.streams);
                }
                Ok(crate::runtime::value::RetainedVisit::Busy) => {
                    self.pending_stream_captures.push(PendingStreamCapture {
                        owner,
                        target_scope: target,
                    });
                }
                Err(error) => {
                    if self.pending_stream_capture_error.is_none() {
                        self.pending_stream_capture_error = Some(error);
                    }
                }
            }
        }
    }

    pub(super) fn flush_pending_stream_captures(&mut self) -> Result<(), RuntimeError> {
        if let Some(error) = &self.pending_stream_capture_error {
            return Err(error.clone());
        }
        let pending = std::mem::take(&mut self.pending_stream_captures);
        for transfer in pending {
            let mut worklist = ResourceTransferWorklist::default();
            worklist.streams.push(StreamTransfer { owner: transfer.owner, revisit: true });
            self.apply_resource_transfer_worklist(worklist, transfer.target_scope);
        }
        if let Some(error) = &self.pending_stream_capture_error {
            Err(error.clone())
        } else if self.pending_stream_captures.is_empty() {
            Ok(())
        } else {
            Err(RuntimeError::new(
                "stream-capture-active",
                "a producer is active while its captured resources are being transferred",
            ))
        }
    }

    /// Transfer ownership of host resources through a lowered value.
    ///
    /// The lowered form is walked directly. Converting it to a `Value` first
    /// copies every container it holds, which turns an assignment of a large
    /// container into a copy of that container.
    fn transfer_owned_host_resources_in_lowered_value(
        &mut self,
        value: &LoweredValue,
        target_scope: u64,
    ) {
        if !self.may_own_below(target_scope) {
            return;
        }
        self.transfer_owned_host_resources_in_lowered_value_unchecked(value, target_scope);
    }

    /// Transfers resources when the caller already established that an owned
    /// scope descends from `target_scope`.
    fn transfer_owned_host_resources_in_lowered_value_unchecked(
        &mut self,
        value: &LoweredValue,
        target_scope: u64,
    ) {
        let mut worklist = ResourceTransferWorklist::default();
        self.collect_lowered_resources(value, &mut worklist);
        self.apply_resource_transfer_worklist(worklist, target_scope);
    }

    fn transfer_owned_host_resources_in_value(
        &mut self,
        value: &Value,
        target_scope: u64,
    ) {
        self.transfer_owned_host_resources_in_values(
            value.resource_reachable_values(),
            target_scope,
        );
    }

    #[cfg(test)]
    fn transfer_owned_host_resources_in_stream(&mut self, stream: &StreamValue, target_scope: u64) {
        if !self.may_own_below(target_scope) {
            return;
        }
        let mut worklist = ResourceTransferWorklist::default();
        self.collect_stream_resources(stream, &mut worklist);
        self.apply_resource_transfer_worklist(worklist, target_scope);
    }

    fn transfer_owned_host_resources_in_runtime_error(
        &mut self,
        error: &RuntimeError,
        target_scope: u64,
    ) {
        self.transfer_owned_host_resources_in_values(
            error.resource_reachable_values(),
            target_scope,
        );
    }

    fn transfer_owned_host_resources_in_values<'a>(
        &mut self,
        values: impl Iterator<Item = &'a Value>,
        target_scope: u64,
    ) {
        if !self.may_own_below(target_scope) {
            return;
        }
        let mut worklist = ResourceTransferWorklist::default();
        for value in values { self.collect_runtime_resources(value, &mut worklist); }
        self.apply_resource_transfer_worklist(worklist, target_scope);
    }

    fn cleanup_scope_process_handles(
        &mut self,
        scope_id: u64,
        primary: Result<Flow, RuntimeError>,
    ) -> Result<Flow, RuntimeError> {
        if self.signal_state.shutdown_force {
            return primary;
        }
        // Most scopes own no host handles; avoid two table scans on every exit.
        if self.owned_resource_count(scope_id, ResourceKind::Activity) == 0 {
            return primary;
        }
        let mut primary_failed = matches!(primary, Err(_) | Ok(Flow::Propagate(_)));
        let mut result = primary;
        let ids = self
            .process_handles
            .iter()
            .filter_map(|(id, live)| (live.owner_scope == scope_id).then_some(*id))
            .collect::<Vec<_>>();
        for id in ids {
            let Some(live) = self.take_process_handle(&id) else {
                continue;
            };
            let cleanup = if live.child.detached {
                release_to_reaper(live.child);
                Ok(())
            } else {
                cancel_managed(live.child, libc::SIGTERM, Duration::from_millis(150)).map(|_| ())
            };
            if let Err(error) = cleanup
                && !primary_failed
            {
                result = Err(RuntimeError::new(error.kind, error.message).with_span(live.span));
                primary_failed = true;
            }
        }
        self.cleanup_net_jobs(scope_id, result)
    }

    fn cancel_process_handles_for_signal(
        &mut self,
        signal: i32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let ids = self.process_handles.keys().copied().collect::<Vec<_>>();
        let mut first_error = None;
        for id in ids {
            let Some(live) = self.take_process_handle(&id) else {
                continue;
            };
            let cleanup = if live.child.detached {
                release_to_reaper(live.child);
                Ok(())
            } else {
                cancel_managed(live.child, signal, Duration::from_millis(150)).map(|_| ())
            };
            if let Err(error) = cleanup
                && first_error.is_none()
            {
                first_error = Some(RuntimeError::new(error.kind, error.message).with_span(span));
            }
        }
        if let Some(error) = first_error {
            Err(error)
        } else {
            Ok(())
        }
    }
}

impl CancellationPolicy for Evaluator {
    fn before_shared_stdio(&mut self) {
        self.flush_shared_stdio();
    }

    fn starts_next_stage(&mut self) -> bool {
        self.signal_ending_wait().is_none()
    }

    fn launch_canceled(&mut self) -> Option<i32> {
        let stage_stopped = self.stage_abandonment_pending();
        if stage_stopped {
            self.stage_stop_observed = true;
        }
        if self.due_within_deadline().is_some()
            || stage_stopped
            || self.test_cancel_request() != TestCancelRequest::None
        {
            return Some(libc::SIGTERM);
        }
        self.signal_ending_wait()
    }

    fn check_process_group(&mut self, group: ProcessGroup) -> CancellationDecision {
        self.track_process_group(group);
        // A foreground child that outlives a `within` deadline is stopped the
        // way an unhooked SIGTERM stops it; the checkpoint after it delivers
        // the timeout.
        let stage_stopped = self.stage_abandonment_pending();
        if stage_stopped {
            self.stage_stop_observed = true;
        }
        if self.due_within_deadline().is_some() || stage_stopped {
            return CancellationDecision::Forward(libc::SIGTERM);
        }
        match self.test_cancel_request() {
            TestCancelRequest::None => {}
            #[cfg(feature = "native-tests")]
            TestCancelRequest::Cancel => {
                self.signal_state.test_cancel_delivered = true;
                return CancellationDecision::Forward(libc::SIGTERM);
            }
            TestCancelRequest::Force => {
                self.kill_active_process_groups();
                return CancellationDecision::Escalate(libc::SIGTERM);
            }
        }
        let snapshot = signal_snapshot();
        if let Some(escalation) = snapshot.escalation {
            let primary = hook_signal_from_number(snapshot.primary.unwrap_or(escalation));
            let escalation = hook_signal_from_number(escalation);
            self.trace_signal_escalate(
                &primary,
                &escalation,
                self.signal_state.hook_span.unwrap_or_else(zero_span),
            );
            self.kill_active_process_groups();
            return CancellationDecision::Escalate(primary.number);
        }
        let Some(primary_number) = snapshot.primary else {
            return CancellationDecision::Continue;
        };
        let primary = hook_signal_from_number(primary_number);
        if self.signal_state.hook_running {
            if let Some(deadline) = self.signal_state.pre_cancel_deadline
                && Instant::now() >= deadline
            {
                self.forward_primary_to_active(
                    &primary,
                    self.signal_state.hook_span.unwrap_or_else(zero_span),
                );
            }
            return CancellationDecision::Continue;
        }
        if self.waits_outlive_primary() {
            return CancellationDecision::Continue;
        }
        if self.signal_hooks.contains_key(&primary.name) {
            if let Err(error) = self.service_pending_signal(zero_span()) {
                self.pending_traceback = Some(self.traceback_for_value(
                    error.span.unwrap_or_else(zero_span),
                    "signal.hook",
                    &Value::Error(Box::new(error.clone())),
                ));
            }
            if self.signal_state.primary_forwarded {
                return CancellationDecision::Forward(primary.number);
            }
            return CancellationDecision::Continue;
        }
        CancellationDecision::Forward(primary.number)
    }

    fn process_group_finished(&mut self, group: ProcessGroup) {
        self.untrack_process_group(group);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Flow {
    Continue(Value),
    Return(Value),
    Break(Option<Value>),
    ContinueLoop,
    Propagate(Propagation),
}

#[derive(Clone, Copy)]
struct TraceNesting {
    parent_event_id: Option<u64>,
    depth: u32,
}

#[derive(Clone, Copy)]
struct TraceFrame {
    event_id: u64,
    start_time_us: u64,
    started_at: Instant,
}

fn trace_api_id(kind: TraceKind, name: Option<&str>, payload: &TracePayload) -> Option<String> {
    match kind {
        TraceKind::CoreCall | TraceKind::CoreResult => name.map(|name| format!("core.{name}")),
        TraceKind::ModuleCall | TraceKind::ModuleResult => {
            name.map(|name| format!("module.{name}"))
        }
        TraceKind::MethodCall | TraceKind::MethodResult => {
            name.map(|name| format!("method.{name}"))
        }
        TraceKind::RunStart | TraceKind::RunEnd => Some("run".to_string()),
        TraceKind::SpawnStart | TraceKind::SpawnReady => Some("spawn".to_string()),
        TraceKind::WaitStart | TraceKind::WaitEnd => Some("wait".to_string()),
        TraceKind::SpawnCancel => Some("spawn.cancel".to_string()),
        TraceKind::NetJobAccepted => Some("module.net.start".to_string()),
        TraceKind::NetJobWait => Some("method.NetJob.wait".to_string()),
        TraceKind::NetJobCancel => Some("method.NetJob.cancel".to_string()),
        TraceKind::NetJobScheduled
        | TraceKind::NetTransportStarted
        | TraceKind::NetTransportCompleted
        | TraceKind::NetJobCleanup
        | TraceKind::NetJobShutdownCancel
        | TraceKind::NetRuntimeFailure => None,
        TraceKind::PipelineEnter
        | TraceKind::PipelineExit
        | TraceKind::PipelineSegmentStart
        | TraceKind::PipelineSegmentEnd => Some("run.pipeline".to_string()),
        TraceKind::StreamStageEnter | TraceKind::StreamStageExit => match payload {
            TracePayload::StreamStage { stage, .. } => Some(format!("stream.{stage}")),
            _ => name.map(|name| format!("stream.{name}")),
        },
        TraceKind::RetryAttempt => Some("retry.attempt".to_string()),
        TraceKind::CwdEnter | TraceKind::CwdExit => Some("core.cd".to_string()),
        _ => None,
    }
}

fn default_signal_status(signal: &HookSignal) -> u8 {
    if matches!(signal.number, libc::SIGINT | libc::SIGTERM) {
        3
    } else {
        (128 + signal.number).clamp(0, 255) as u8
    }
}

fn signal_hook_error(result: &Result<Flow, RuntimeError>) -> Option<TraceError> {
    match result {
        Err(error) if error.abort.is_none() => Some(TraceError::from_runtime_error(error)),
        Ok(Flow::Continue(Value::Result(ResultValue::Err(error)))) => {
            Some(TraceError::from_value(error))
        }
        Ok(Flow::Propagate(propagation)) => Some(TraceError::from_value(&propagation.error)),
        Ok(Flow::Return(_) | Flow::Break(_) | Flow::ContinueLoop) => {
            Some(TraceError::new("signal-hook", "invalid control flow"))
        }
        _ => None,
    }
}

pub fn apply_question(
    value: Value,
    question_span: Span,
    exe_path: String,
    frames: Vec<TracebackFrame>,
    trace_events: &mut Vec<TraceEvent>,
) -> EvalFlow {
    match value {
        Value::Result(ResultValue::Ok(value)) => EvalFlow::Value(*value),
        Value::Result(ResultValue::Err(error)) => {
            let error = *error;
            let kind = error.error_kind().unwrap_or("error").to_string();
            trace_events.push(
                TraceEvent::new(next_event_id(trace_events), TraceKind::ResultPropagate)
                    .with_span(question_span)
                    .with_timing(TraceTiming::new(Some(trace_epoch_us()), None))
                    .with_payload(TracePayload::ResultPropagate {
                        error: TraceError::caused_from_value(&error),
                        error_kind: kind.clone(),
                    }),
            );
            let trace_error = TraceError::from_propagated_value(&error);
            EvalFlow::Propagate(Propagation {
                error,
                traceback: Traceback {
                    failing_span: Some(question_span),
                    exe_path,
                    operation_kind: "result.propagate".to_string(),
                    error: trace_error,
                    frames,
                },
            })
        }
        other => EvalFlow::Propagate(Propagation {
            error: Value::Error(Box::new(
                RuntimeError::new(
                    "type-error",
                    format!("`?` expected Result, found {}", other.type_name()),
                )
                .with_span(question_span),
            )),
            traceback: Traceback {
                failing_span: Some(question_span),
                exe_path,
                operation_kind: "result.propagate".to_string(),
                error: TraceError::new("type-error", "`?` expected Result"),
                frames,
            },
        }),
    }
}

#[cfg(feature = "native-tests")]
fn display_value(value: &Value, span: Span) -> Result<String, RuntimeError> {
    let mut output = String::new();
    ValueView::Runtime(value).push_display(&mut output, span)?;
    Ok(output)
}

fn format_duration(millis: u64) -> String {
    if millis.is_multiple_of(3_600_000) {
        format!("{}h", millis / 3_600_000)
    } else if millis.is_multiple_of(60_000) {
        format!("{}m", millis / 60_000)
    } else if millis.is_multiple_of(1_000) {
        format!("{}s", millis / 1_000)
    } else {
        format!("{millis}ms")
    }
}

fn script_status_from_value(value: &Value, span: Span) -> Result<u8, RuntimeError> {
    match value {
        Value::Unit => Ok(0),
        Value::Int(status) => exit_status(*status, span),
        _ => Ok(0),
    }
}

fn exit_status(status: i64, span: Span) -> Result<u8, RuntimeError> {
    u8::try_from(status).map_err(|_| {
        RuntimeError::new(
            "exit-status",
            "script exit status must be an integer from 0 to 255",
        )
        .with_span(span)
    })
}

fn trace_epoch_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_micros().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn elapsed_micros(started_at: Instant) -> u64 {
    started_at.elapsed().as_micros().min(u64::MAX as u128) as u64
}

fn add_error_context(error: Value, context: ErrorContext) -> Value {
    let suffix = context.message.as_ref().map_or_else(
        || context.kind.clone(),
        |message| format!("{}: {message}", context.kind),
    );
    match error {
        Value::Error(mut error) => {
            if error.message.is_empty() {
                error.message = suffix;
            } else {
                error.message = format!("{} ({suffix})", error.message);
            }
            error.contexts.push(context);
            Value::Error(error)
        }
        Value::RunError(mut error) => {
            if error.message.is_empty() {
                error.message = suffix;
            } else {
                error.message = format!("{} ({suffix})", error.message);
            }
            error.contexts.push(context);
            Value::RunError(error)
        }
        other => other,
    }
}

fn trace_status(status: &ProcessStatus) -> TraceStatus {
    TraceStatus {
        success: status.success,
        kind: match status.kind {
            ProcessStatusKind::Exit => TraceStatusKind::Exit,
            ProcessStatusKind::Signal => TraceStatusKind::Signal,
            ProcessStatusKind::Exec => TraceStatusKind::Exec,
        },
        code: status.code,
    }
}

fn trace_env_overlay(env: &BTreeMap<Vec<u8>, Vec<u8>>) -> Vec<TraceEnv> {
    env.iter()
        .map(|(name, value)| TraceEnv {
            name: TraceArg::bytes(name.clone()),
            value: TraceArg::bytes(value.clone()),
        })
        .collect()
}

pub(crate) use crate::runtime::text_bytes::{
    contains_bytes as bytes_contains, find_bytes as bytes_find,
};

fn trace_segment_status(status: &ProcessSegmentStatus) -> TraceStatus {
    TraceStatus {
        success: status.success,
        kind: match status.kind {
            ProcessSegmentStatusKind::Exit => TraceStatusKind::Exit,
            ProcessSegmentStatusKind::Signal => TraceStatusKind::Signal,
            ProcessSegmentStatusKind::Exec => TraceStatusKind::Exec,
        },
        code: status.code,
    }
}

fn module_error(kind: &str, message: &str, span: Span) -> Value {
    Value::err(Value::Error(Box::new(
        RuntimeError::new(kind, message).with_span(span),
    )))
}

fn module_io_error(kind: &str, error: std::io::Error, span: Span) -> Value {
    Value::err(Value::Error(Box::new(
        RuntimeError::host(kind, &error).with_span(span),
    )))
}

fn runtime_error_from_value(value: Value, span: Span) -> RuntimeError {
    match value {
        Value::Error(mut error) => {
            if error.span.is_none() {
                error.span = Some(span);
            }
            *error
        }
        Value::RunError(error) => {
            let original = error.clone();
            let variant = error.variant_name().to_string();
            let symbols = crate::symbol::SymbolOwner::current().unwrap_or_default();
            let variant_name = symbols.intern(&variant);
            let facets = error.facets();
            let mut payload = error.payload();
            if let Some(errno) = error.errno {
                payload.insert("errno".into(), Value::Int(errno.into()));
            }
            RuntimeError::from_data(crate::runtime::value::RuntimeErrorData {
                family: "ProcessError".to_string(),
                variant,
                kind: error.kind,
                message: error.message,
                payload,
                facets,
                span: error.span.or(Some(span)),
                contexts: error.contexts,
                cause: error.cause,
                abort: None,
                within: None,
                propagated: false,
                propagated_run_error: Some(original),
                enclosing_result: false,
                root_refresh_fault: false,
                family_name: Name::PROCESS_ERROR,
                family_identity: Name::PROCESS_ERROR,
                variant_name,
                _symbols: symbols,
                stream_item_attribution: None,
            })
        }
        value => RuntimeError::new(
            "stream-stage-error",
            format!("stream stage failed with {}", value.type_name()),
        )
        .with_span(span),
    }
}

fn pathbuf_from_path_value(path: &PathValue) -> PathBuf {
    PathBuf::from(OsString::from_vec(path.bytes.clone()))
}

impl Evaluator {
    /// Look up a captured signature for a function exported by a dynamically
    /// loaded module. Module exports are always qualified by the module key.
    pub(super) fn lookup_module_export_signature(
        &self,
        function: crate::runtime::value::FunctionName,
    ) -> Option<&ModuleExportSignature> {
        self.module_export_signatures.get(&function)
    }

    /// Resolve a `PathValue` to the path handed to the kernel. A relative
    /// path stays relative while the evaluator's working directory is the
    /// process's own, so the kernel sees exactly what the program wrote
    /// (one `lstat` of the operand, no anchoring); otherwise it is anchored
    /// at the evaluator's working directory.
    pub(super) fn kernel_path(&self, path: &PathValue) -> PathBuf {
        let path = pathbuf_from_path_value(path);
        self.observe_impact_path(&path);
        if path.is_absolute() || PROCESS_CWD.get() == Some(&self.cwd) {
            path
        } else {
            self.cwd.join(path)
        }
    }

    /// Resolve a `PathValue` to a host filesystem path, anchoring relative
    /// paths at the evaluator's current working directory.
    pub(super) fn host_path(&self, path: &PathValue) -> PathBuf {
        let path = pathbuf_from_path_value(path);
        self.observe_impact_path(&path);
        if path.is_absolute() {
            path
        } else {
            self.cwd.join(path)
        }
    }

    fn observe_impact_path(&self, path: &std::path::Path) {
        #[cfg(feature = "native-tests")]
        if let Some(paths) = self.coverage.as_ref().and_then(|coverage| coverage.shared.impact.as_ref()) {
            let Ok(mut paths) = paths.lock() else { return };
            let Some(collected) = paths.as_mut() else { return };
            let absolute = if path.is_absolute() { path.to_path_buf() } else { self.cwd.join(path) };
            if !absolute.is_absolute() {
                *paths = None;
            } else if !collected.contains_key(&absolute) && collected.len() >= 4096 {
                *paths = None;
            } else if let Some(state) = ImpactPathState::sample(&absolute) {
                if let Some(previous) = collected.get(&absolute) {
                    if *previous != state { *paths = None; }
                } else {
                    collected.insert(absolute, state);
                }
            } else {
                *paths = None;
            }
        }
        #[cfg(not(feature = "native-tests"))]
        let _ = path;
    }

    #[inline]
    fn invalidate_impact_paths(&self) {
        #[cfg(feature = "native-tests")]
        if let Some(paths) = self.coverage.as_ref().and_then(|coverage| coverage.shared.impact.as_ref()) {
            if let Ok(mut paths) = paths.lock() {
                *paths = None;
            }
        }
    }
}

/// The process's working directory as seen by the first evaluator started
/// from it. The interpreter never changes the process directory (`cd` scopes
/// only move the evaluator's own), so this stays the kernel's view.
static PROCESS_CWD: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub(super) fn path_parent(path: &PathValue) -> Result<PathValue, RuntimeError> {
    let pathbuf = pathbuf_from_path_value(path);
    let parent = pathbuf.parent().unwrap_or_else(|| {
        if path.bytes.starts_with(b"/") {
            std::path::Path::new("/")
        } else {
            std::path::Path::new(".")
        }
    });
    if parent.as_os_str().is_empty() {
        PathValue::from_text(".")
    } else {
        path_value_from_pathbuf(parent.to_path_buf())
    }
}

fn path_component_bytes(path: &PathValue) -> &[u8] {
    let mut end = path.bytes.len();
    while end > 1 && path.bytes[end - 1] == b'/' {
        end -= 1;
    }
    let component_start = path.bytes[..end]
        .iter()
        .rposition(|byte| *byte == b'/')
        .map_or(0, |index| index + 1);
    &path.bytes[component_start..end]
}

pub(super) fn path_name_bytes(path: &PathValue) -> Vec<u8> {
    pathbuf_from_path_value(path)
        .file_name()
        .map(|name| name.as_bytes().to_vec())
        .unwrap_or_default()
}

pub(super) fn path_basename_bytes(path: &PathValue) -> Vec<u8> {
    if !path.bytes.is_empty() && path.bytes.iter().all(|byte| *byte == b'/') {
        b"/".to_vec()
    } else {
        path_component_bytes(path).to_vec()
    }
}

pub(super) fn path_extension_bytes(path: &PathValue) -> Option<Vec<u8>> {
    pathbuf_from_path_value(path)
        .extension()
        .map(|extension| extension.as_bytes().to_vec())
}

pub(super) fn path_text_field(path: &PathValue, name: &str) -> Result<String, RuntimeError> {
    Ok(match name {
        "name" => String::from_utf8_lossy(&path_name_bytes(path)).into_owned(),
        "basename" => String::from_utf8_lossy(&path_basename_bytes(path)).into_owned(),
        "ext" => path_extension_bytes(path)
            .map(|extension| String::from_utf8_lossy(&extension).into_owned())
            .unwrap_or_default(),
        _ => unreachable!("path text field"),
    })
}

pub(super) fn path_posix_dirname(path: &PathValue) -> Result<PathValue, RuntimeError> {
    if path.bytes.is_empty() {
        return PathValue::from_text(".");
    }

    let mut end = path.bytes.len();
    while end > 1 && path.bytes[end - 1] == b'/' {
        end -= 1;
    }
    if path.bytes[..end].iter().all(|byte| *byte == b'/') {
        return PathValue::from_text("/");
    }

    let Some(slash) = path.bytes[..end].iter().rposition(|byte| *byte == b'/') else {
        return PathValue::from_text(".");
    };
    let mut parent_end = slash;
    while parent_end > 1 && path.bytes[parent_end - 1] == b'/' {
        parent_end -= 1;
    }
    if parent_end == 0 {
        PathValue::from_text("/")
    } else {
        PathValue::new(path.bytes[..parent_end].to_vec())
    }
}

pub(super) fn path_posix_extension_bytes(path: &PathValue) -> Option<Vec<u8>> {
    let name = path_component_bytes(path);
    if name.len() < 2 {
        return None;
    }
    let dot = name[1..].iter().rposition(|byte| *byte == b'.')? + 1;
    Some(name[dot + 1..].to_vec())
}

pub(super) fn path_posix_extension(path: &PathValue) -> Option<String> {
    path_posix_extension_bytes(path)
        .map(|extension| String::from_utf8_lossy(&extension).into_owned())
}

pub(super) fn path_with_ext_bytes(path: &PathValue, ext: &[u8]) -> Result<PathValue, RuntimeError> {
    if ext.contains(&b'/') || ext.contains(&0) {
        return Err(RuntimeError::new(
            "path-extension",
            "path extensions cannot contain '/' or NUL",
        ));
    }
    let mut pathbuf = pathbuf_from_path_value(path);
    pathbuf.set_extension(OsStr::from_bytes(ext));
    path_value_from_pathbuf(pathbuf)
}

pub(super) fn path_with_ext(path: &PathValue, ext: &str) -> Result<PathValue, RuntimeError> {
    path_with_ext_bytes(path, ext.as_bytes())
}

fn initial_env() -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut env = BTreeMap::new();
    for (name, value) in std::env::vars_os() {
        let name = name.as_os_str().as_bytes().to_vec();
        if !route_witness::is_harness_control_env_name_bytes(&name) {
            env.insert(name, value.as_os_str().as_bytes().to_vec());
        }
    }
    env
}

fn check_env_name(name: &str, span: Span) -> Result<(), RuntimeError> {
    if valid_env_name(name) {
        Ok(())
    } else {
        Err(RuntimeError::new("env-name", "environment names must be identifiers").with_span(span))
    }
}

fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn path_value_from_pathbuf(path: PathBuf) -> Result<PathValue, RuntimeError> {
    PathValue::new(path_bytes(&path))
}

fn path_absolute_value(cwd: &std::path::Path, path: &PathValue) -> Result<PathValue, RuntimeError> {
    if path.bytes.starts_with(b"/") {
        return normalize_path_value(path);
    }
    path_value_from_pathbuf(cwd.to_path_buf())?
        .join_path(path)
        .and_then(|joined| normalize_path_value(&joined))
}

fn normalize_path_value(path: &PathValue) -> Result<PathValue, RuntimeError> {
    let absolute = path.bytes.starts_with(b"/");
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for part in path.bytes.split(|byte| *byte == b'/') {
        match part {
            b"" | b"." => {}
            b".." => {
                if parts.last().is_some_and(|part| part != b"..") {
                    parts.pop();
                } else if !absolute {
                    parts.push(part.to_vec());
                }
            }
            _ => parts.push(part.to_vec()),
        }
    }

    let mut bytes = Vec::new();
    if absolute {
        bytes.push(b'/');
    }
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            bytes.push(b'/');
        }
        bytes.extend_from_slice(part);
    }
    if bytes.is_empty() {
        bytes.extend_from_slice(b".");
    }
    PathValue::new(bytes)
}

fn expand_cli_raw_arguments(message: &str) -> Vec<u8> {
    let mut output = Vec::new();
    let mut rest = message;
    const PREFIX: &str = "\0gnu-raw-argument-";
    while let Some(start) = rest.find(PREFIX) {
        output.extend_from_slice(&rest.as_bytes()[..start]);
        let marker = &rest[start + PREFIX.len()..];
        let Some(end) = marker.find('\0') else {
            output.extend_from_slice(&rest.as_bytes()[start..]);
            return output;
        };
        let candidate = &marker[..end];
        let decoded = candidate.split_once('-').and_then(|(index, hex)| {
            if index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit()) || hex.is_empty() || hex.len() % 2 != 0 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok()).collect::<Option<Vec<_>>>()
        });
        if let Some(decoded) = decoded {
            output.extend_from_slice(&decoded);
        } else {
            output.extend_from_slice(&rest.as_bytes()[start..start + PREFIX.len() + end + 1]);
        }
        rest = &marker[end + 1..];
    }
    output.extend_from_slice(rest.as_bytes());
    output
}

#[cfg(test)]
mod cli_raw_diagnostic_tests {
    use super::expand_cli_raw_arguments;

    #[test]
    fn restores_only_complete_raw_markers() {
        assert_eq!(expand_cli_raw_arguments("a\0gnu-raw-argument-12-ff8061\0z"), b"a\xff\x80az");
        assert_eq!(expand_cli_raw_arguments("a\0gnu-raw-argument-x-ff\0z"), b"a\0gnu-raw-argument-x-ff\0z");
        assert_eq!(expand_cli_raw_arguments("a\0gnu-raw-argument-1-ff"), b"a\0gnu-raw-argument-1-ff");
    }
}

fn splice_to_argv(value: Value, span: Span) -> Result<Vec<Vec<u8>>, RuntimeError> {
    match value {
        Value::List(items) => items
            .into_iter()
            .map(|item| value_to_argv_bytes(item, span))
            .collect(),
        value => Err(RuntimeError::new(
            "splice-target",
            format!("`@` expected List, found {}", value.type_name()),
        )
        .with_span(span)),
    }
}

fn value_to_argv_bytes(value: Value, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let bytes = match value {
        Value::Str(value) => value.to_string().into_bytes(),
        Value::Path(path) => path.bytes,
        Value::Int(value) => value.to_string().into_bytes(),
        Value::Duration(value) => format_duration(value.millis).into_bytes(),
        Value::Bool(value) => value.to_string().into_bytes(),
        Value::Bytes(_) => {
            return Err(RuntimeError::new(
                "argv-conversion",
                "Bytes cannot convert to argv without explicit encoding",
            )
            .with_span(span));
        }
        Value::List(_) => {
            return Err(RuntimeError::new(
                "argv-conversion",
                "List cannot convert to argv without `@`",
            )
            .with_span(span));
        }
        value => {
            return Err(RuntimeError::new(
                "argv-conversion",
                format!("{} cannot convert to argv", value.type_name()),
            )
            .with_span(span));
        }
    };
    reject_nul(
        &bytes,
        "nul-argv",
        "argv items cannot contain NUL bytes",
        span,
    )?;
    Ok(bytes)
}

/// Separates the entries of a search-path environment value such as `PATH`.
const ENV_PATH_LIST_SEPARATOR: u8 = b':';

/// Joins the native bytes of path-list entries into one environment value.
/// An entry that contains the separator would read back as two entries, so
/// it is an error instead of a silent split.
fn join_env_path_list<'a>(
    entries: impl IntoIterator<Item = &'a [u8]>,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    let mut joined = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        if entry.contains(&ENV_PATH_LIST_SEPARATOR) {
            return Err(RuntimeError::new(
                "env-value",
                format!(
                    "environment path list entry {index} contains the separator `{}`",
                    char::from(ENV_PATH_LIST_SEPARATOR)
                ),
            )
            .with_span(span));
        }
        if index > 0 {
            joined.push(ENV_PATH_LIST_SEPARATOR);
        }
        joined.extend_from_slice(entry);
    }
    reject_nul(
        &joined,
        "env-value",
        "environment values cannot contain NUL",
        span,
    )?;
    Ok(joined)
}

/// The bytes of one environment value: a `List[Path]` joined as a search
/// path, and any other value as the argv item it would be.
fn value_to_env_bytes(value: Value, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let Value::List(items) = value else {
        return value_to_argv_bytes(value, span);
    };
    let mut entries = Vec::with_capacity(items.len());
    for item in &items {
        let Value::Path(path) = item else {
            return Err(RuntimeError::new(
                "env-value",
                format!(
                    "an environment list value must be a List[Path], found an item of type {}",
                    item.type_name()
                ),
            )
            .with_span(span));
        };
        entries.push(path.bytes.as_slice());
    }
    join_env_path_list(entries, span)
}

fn reject_nul(bytes: &[u8], kind: &str, message: &str, span: Span) -> Result<(), RuntimeError> {
    if bytes.contains(&0) {
        Err(RuntimeError::new(kind, message).with_span(span))
    } else {
        Ok(())
    }
}

/// A top-level `name OP= value`. Int and Duration operands take the shared
/// decisions through the adapters that the lowered routes use.
fn compound_assignment_value(
    op: AssignOp,
    left: Value,
    right: Value,
    span: Span,
) -> Result<Value, RuntimeError> {
    let binary = match op {
        AssignOp::Set => None,
        AssignOp::Add => Some(BinaryOp::Add),
        AssignOp::Sub => Some(BinaryOp::Sub),
        AssignOp::Mul => Some(BinaryOp::Mul),
        AssignOp::Div => Some(BinaryOp::Div),
        AssignOp::Rem => Some(BinaryOp::Rem),
    };
    let duration_operand = |value: &Value| match value {
        Value::Duration(value) => Some(crate::duration::DurationOperand::Millis(value.millis)),
        Value::Int(value) => Some(crate::duration::DurationOperand::Count(*value)),
        _ => None,
    };
    match (binary, left, right) {
        (Some(BinaryOp::Add), Value::List(left), Value::List(right)) => {
            let mut items = left;
            items.extend(right);
            Ok(Value::List(items))
        }
        (Some(BinaryOp::Add), Value::Str(left), Value::Str(right)) => {
            let mut text = left.to_string();
            text.push_str(&right);
            Ok(Value::Str(text.into()))
        }
        (Some(binary), Value::Int(left), Value::Int(right)) => {
            lowered_ops::checked_int_binary(binary, left, right, span).map(Value::Int)
        }
        (Some(binary), left, right)
            if matches!(left, Value::Duration(_)) || matches!(right, Value::Duration(_)) =>
        {
            let (Some(left_operand), Some(right_operand)) = (duration_operand(&left), duration_operand(&right)) else {
                return Err(compound_assignment_type_error(op, &left, &right, span));
            };
            Ok(match lowered_ops::checked_duration_binary(binary, left_operand, right_operand, span)? {
                crate::duration::DurationResult::Millis(millis) => Value::Duration(DurationValue { millis }),
                crate::duration::DurationResult::Count(count) => Value::Int(count),
            })
        }
        (Some(BinaryOp::Add), Value::Float(left), Value::Float(right)) => Ok(Value::Float(
            crate::runtime::value::FloatValue::new(left.0 + right.0),
        )),
        (Some(BinaryOp::Sub), Value::Float(left), Value::Float(right)) => Ok(Value::Float(
            crate::runtime::value::FloatValue::new(left.0 - right.0),
        )),
        (Some(BinaryOp::Mul), Value::Float(left), Value::Float(right)) => Ok(Value::Float(
            crate::runtime::value::FloatValue::new(left.0 * right.0),
        )),
        (Some(BinaryOp::Div), Value::Float(left), Value::Float(right)) => Ok(Value::Float(
            crate::runtime::value::FloatValue::new(left.0 / right.0),
        )),
        (_, left, right) => Err(compound_assignment_type_error(op, &left, &right, span)),
    }
}

fn compound_assignment_type_error(op: AssignOp, left: &Value, right: &Value, span: Span) -> RuntimeError {
    RuntimeError::new(
        "type-error",
        format!(
            "{} assignment cannot combine {} and {}",
            assign_op_runtime_text(op),
            left.type_name(),
            right.type_name()
        ),
    )
    .with_span(span)
}

fn assign_op_runtime_text(op: AssignOp) -> &'static str {
    match op {
        AssignOp::Set => "=",
        AssignOp::Add => "+=",
        AssignOp::Sub => "-=",
        AssignOp::Mul => "*=",
        AssignOp::Div => "/=",
        AssignOp::Rem => "%=",
    }
}

/// The `/`-separated components of a glob pattern, without empty ones.
fn glob_pattern_components(pattern: &str, span: Span) -> Result<Vec<Vec<u8>>, RuntimeError> {
    if pattern.contains('\0') {
        return Err(
            RuntimeError::new("glob-pattern", "glob patterns cannot contain NUL").with_span(span),
        );
    }
    Ok(pattern
        .as_bytes()
        .split(|byte| *byte == b'/')
        .filter(|component| !component.is_empty())
        .map(|component| component.to_vec())
        .collect())
}

/// `Path.glob` and `Path.rglob`: `pattern` expanded below `root` by the walk
/// that expands a glob literal below the working directory, so the two can
/// never match differently. `host_root` is `root` as the host resolves it;
/// every match is spelled as `root` followed by the components that matched.
/// `recursive` matches the pattern at any depth, as a leading `**` component
/// does.
fn expand_glob_below(
    host_root: &std::path::Path,
    root: &PathValue,
    pattern: &str,
    recursive: bool,
    span: Span,
) -> Result<Vec<Vec<u8>>, RuntimeError> {
    let mut components = glob_pattern_components(pattern, span)?;
    // A pattern that names its own root would silently ignore the receiver,
    // and one with no components names nothing to match.
    if pattern.starts_with('/') {
        return Err(RuntimeError::new(
            "glob-pattern",
            "glob pattern must be relative to the receiver",
        )
        .with_span(span));
    }
    if components.is_empty() {
        return Err(RuntimeError::new("glob-pattern", "glob pattern is empty").with_span(span));
    }
    if recursive {
        components.insert(0, b"**".to_vec());
    }
    let mut matches = Vec::new();
    expand_glob_components(host_root, &root.bytes, &components, 0, span, &mut matches)?;
    matches.sort_unstable();
    matches.dedup();
    Ok(matches)
}

fn expand_glob_pattern(
    cwd: &std::path::Path,
    pattern: &str,
    span: Span,
) -> Result<Vec<Vec<u8>>, RuntimeError> {
    let components = glob_pattern_components(pattern, span)?;
    let absolute = pattern.as_bytes().starts_with(b"/");
    if components.is_empty() {
        return Ok(Vec::new());
    }
    let host = if absolute {
        PathBuf::from("/")
    } else {
        cwd.to_path_buf()
    };
    let output = if absolute { b"/".to_vec() } else { Vec::new() };
    let mut matches = Vec::new();
    expand_glob_components(&host, &output, &components, 0, span, &mut matches)?;
    matches.sort_unstable();
    matches.dedup();
    Ok(matches)
}

fn expand_glob_components(
    host: &std::path::Path,
    output: &[u8],
    components: &[Vec<u8>],
    index: usize,
    span: Span,
    matches: &mut Vec<Vec<u8>>,
) -> Result<(), RuntimeError> {
    if index == components.len() {
        matches.push(if output.is_empty() {
            b".".to_vec()
        } else {
            output.to_vec()
        });
        return Ok(());
    }
    let component = &components[index];
    if component == b"**" {
        expand_glob_components(host, output, components, index + 1, span, matches)?;
        for entry in read_glob_dir(host, span)? {
            if entry.is_dir {
                let next_output = append_path_component(output, &entry.name);
                expand_glob_components(
                    &entry.host_path,
                    &next_output,
                    components,
                    index,
                    span,
                    matches,
                )?;
            }
        }
        return Ok(());
    }

    if component_has_glob_meta(component) {
        let include_hidden = component.starts_with(b".");
        for entry in read_glob_dir(host, span)? {
            if !include_hidden && entry.name.starts_with(b".") {
                continue;
            }
            if !glob_component_matches(component, &entry.name) {
                continue;
            }
            let next_output = append_path_component(output, &entry.name);
            if index + 1 == components.len() {
                matches.push(next_output);
            } else if entry.is_dir {
                expand_glob_components(
                    &entry.host_path,
                    &next_output,
                    components,
                    index + 1,
                    span,
                    matches,
                )?;
            }
        }
        return Ok(());
    }

    let next_host = host.join(OsString::from_vec(component.clone()));
    let next_output = append_path_component(output, component);
    if index + 1 == components.len() {
        if next_host.exists() {
            matches.push(next_output);
        }
        return Ok(());
    }
    if std::fs::metadata(&next_host)
        .map(|metadata| metadata.file_type().is_dir())
        .unwrap_or(false)
    {
        expand_glob_components(
            &next_host,
            &next_output,
            components,
            index + 1,
            span,
            matches,
        )?;
    }
    Ok(())
}

struct GlobDirEntry {
    name: Vec<u8>,
    host_path: PathBuf,
    is_dir: bool,
}

fn read_glob_dir(host: &std::path::Path, span: Span) -> Result<Vec<GlobDirEntry>, RuntimeError> {
    let read_dir = match std::fs::read_dir(host) {
        Ok(read_dir) => read_dir,
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Vec::new());
        }
        Err(error) => {
            return Err(RuntimeError::host("glob-read", &error).with_span(span));
        }
    };
    let mut entries = Vec::new();
    for entry in read_dir {
        let entry =
            entry.map_err(|error| RuntimeError::host("glob-read", &error).with_span(span))?;
        let host_path = entry.path();
        let metadata = match std::fs::symlink_metadata(&host_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(RuntimeError::host("glob-read", &error).with_span(span));
            }
        };
        entries.push(GlobDirEntry {
            name: entry.file_name().as_bytes().to_vec(),
            host_path,
            is_dir: metadata.file_type().is_dir(),
        });
    }
    entries.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

fn append_path_component(prefix: &[u8], component: &[u8]) -> Vec<u8> {
    if prefix.is_empty() {
        return component.to_vec();
    }
    let mut output = prefix.to_vec();
    if !output.ends_with(b"/") {
        output.push(b'/');
    }
    output.extend_from_slice(component);
    output
}

pub(crate) fn component_has_glob_meta(component: &[u8]) -> bool {
    component
        .iter()
        .any(|byte| matches!(byte, b'*' | b'?' | b'['))
}

pub(crate) fn glob_component_matches(pattern: &[u8], name: &[u8]) -> bool {
    glob_component_matches_inner(pattern, name)
}

fn glob_component_matches_inner(pattern: &[u8], name: &[u8]) -> bool {
    if pattern.is_empty() {
        return name.is_empty();
    }
    match pattern[0] {
        b'*' => {
            glob_component_matches_inner(&pattern[1..], name)
                || (!name.is_empty() && glob_component_matches_inner(pattern, &name[1..]))
        }
        b'?' => !name.is_empty() && glob_component_matches_inner(&pattern[1..], &name[1..]),
        b'[' => {
            let Some((matched, consumed)) = glob_class_matches(pattern, name.first().copied())
            else {
                return !name.is_empty()
                    && name[0] == b'['
                    && glob_component_matches_inner(&pattern[1..], &name[1..]);
            };
            matched
                && !name.is_empty()
                && glob_component_matches_inner(&pattern[consumed..], &name[1..])
        }
        byte => {
            !name.is_empty()
                && name[0] == byte
                && glob_component_matches_inner(&pattern[1..], &name[1..])
        }
    }
}

fn glob_class_matches(pattern: &[u8], candidate: Option<u8>) -> Option<(bool, usize)> {
    if pattern.first() != Some(&b'[') {
        return None;
    }
    let mut index = 1;
    let negated = matches!(pattern.get(index), Some(b'!' | b'^'));
    if negated {
        index += 1;
    }
    let candidate = candidate?;
    let mut matched = false;
    let mut saw_item = false;
    while index < pattern.len() {
        if pattern[index] == b']' && saw_item {
            return Some((if negated { !matched } else { matched }, index + 1));
        }
        saw_item = true;
        if index + 2 < pattern.len() && pattern[index + 1] == b'-' && pattern[index + 2] != b']' {
            let start = pattern[index];
            let end = pattern[index + 2];
            let (lo, hi) = if start <= end {
                (start, end)
            } else {
                (end, start)
            };
            if candidate >= lo && candidate <= hi {
                matched = true;
            }
            index += 3;
        } else {
            if candidate == pattern[index] {
                matched = true;
            }
            index += 1;
        }
    }
    None
}


fn runtime_diagnostic(span: Span, message: &str, code: DiagnosticCode) -> Diagnostic {
    crate::diagnostic::Diagnostic::error(message)
        .with_code(code)
        .with_label(crate::diagnostic::Label::primary(span, ""))
}

fn compact_build_diagnostic(error: indexed::IrBuildError, entry_source_id: SourceId) -> Diagnostic {
    let span = error.span.unwrap_or_else(|| Span::new(entry_source_id, 0, 0));
    let message = match error.detail.as_deref() {
        Some(detail) if error.construct == "full_ir_verification" => {
            format!("indexed IR could not encode `{}`: {detail}", error.construct)
        }
        Some(detail) => format!("this function cannot be compiled yet: {detail}"),
        None => format!("indexed IR could not encode `{}`", error.construct),
    };
    compact_lowerability_diagnostic(span, &message, DiagnosticCode::CompactIndexedBuild)
}

// A standalone top-level reveal is a checker directive. A nested one can
// obstruct preparation, but preparation still has to report failed builds.
fn compact_checker_only_build_diagnostic(
    error: indexed::IrBuildError,
    entry_source_id: SourceId,
    program: &ArenaProgram,
    allow_checker_only: bool,
) -> Diagnostic {
    let reveal = if allow_checker_only {
        error.span.and_then(|blocker| {
            let function_blocker = error.construct == "full_ir_function_blocker"
                && error.detail.as_deref() == Some("call `reveal_type`");
            let statement_blocker = matches!(
                error.construct,
                "top_level_boundary_blocker" | "module_top_level_boundary_blocker"
            );
            if !function_blocker && !statement_blocker {
                return None;
            }
            (0..program.arena.expr_tags.len()).find_map(|index| {
                let expr = ExprId::from_index(index);
                let span = program.arena.expr(expr).span;
                if span.source_id != blocker.source_id
                    || !compact_expr_is_reveal_type_call(program, expr)
                {
                    return None;
                }
                let ArenaExprKind::Call { callee, .. } = program.arena.expr(expr).kind else {
                    return None;
                };
                if function_blocker {
                    (program.arena.expr(callee).span == blocker).then_some(span)
                } else {
                    (blocker.start() <= span.start() && span.end() <= blocker.end()
                        && blocker != span)
                        .then_some(span)
                }
            })
        })
    } else {
        None
    };
    let diagnostic = compact_build_diagnostic(error, entry_source_id);
    let Some(reveal) = reveal else {
        return diagnostic;
    };
    let blocker = diagnostic.labels[0].span;
    // A statement blocker can have other unsupported constructs as well.
    // Keep the original failed-build code, location, and explanation.
    compact_lowerability_diagnostic(
        blocker,
        "cannot prepare code containing a nested `reveal_type`; use a standalone top-level call in `xsht check`",
        DiagnosticCode::CompactIndexedBuild,
    )
    .with_label(crate::diagnostic::Label::secondary(reveal, "checker-only directive"))
    .with_note(diagnostic.message)
}

fn compact_lowerability_diagnostic(span: Span, message: &str, code: DiagnosticCode) -> Diagnostic {
    crate::diagnostic::Diagnostic::error(message)
        .with_code(code)
        .with_label(crate::diagnostic::Label::primary(span, message))
}

fn script_main_path_argument(parameter: &Type, text: &str) -> Option<PathValue> {
    let parameter = match parameter.unvalidated() {
        Type::Optional(payload) => payload.unvalidated(),
        ty => ty,
    };
    (parameter == &Type::Path).then(|| PathValue::from_text(text).ok()).flatten()
}

fn compact_top_level_stmt_is_skippable(
    program: &ArenaProgram,
    id: StmtId,
    allow_checker_only: bool,
) -> bool {
    if compact_is_main_at_args_call(program, id) {
        return true;
    }
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Export(inner) => {
            compact_top_level_stmt_is_skippable(program, inner, allow_checker_only)
        }
        ArenaStmtKind::Use(use_id) => {
            compact_use_stmt_is_skippable(program, use_id, allow_checker_only)
        }
        ArenaStmtKind::Expr(expr)
            if allow_checker_only && compact_expr_is_reveal_type_call(program, expr) =>
        {
            true
        }
        ArenaStmtKind::TypeDef(_)
        | ArenaStmtKind::ErrorDef(_)
        | ArenaStmtKind::ProcDef(_)
        | ArenaStmtKind::CliMain(_)
        | ArenaStmtKind::PureDef(_)
        | ArenaStmtKind::StreamDef(_) => true,
        ArenaStmtKind::Const { .. }
        | ArenaStmtKind::Let { .. }
        | ArenaStmtKind::Var { .. }
        | ArenaStmtKind::Assign { .. }
        | ArenaStmtKind::SignalHook(_)
        | ArenaStmtKind::Return(_)
        | ArenaStmtKind::Yield(_)
        | ArenaStmtKind::YieldDelegate(_)
        | ArenaStmtKind::Defer(..)
        | ArenaStmtKind::If { .. }
        | ArenaStmtKind::While { .. }
        | ArenaStmtKind::For { .. }
        | ArenaStmtKind::Loop { .. }
        | ArenaStmtKind::Guard { .. }
        | ArenaStmtKind::Sugar { .. }
        | ArenaStmtKind::Assert { .. }
        | ArenaStmtKind::Break { .. }
        | ArenaStmtKind::Continue
        | ArenaStmtKind::Exit(_)
        | ArenaStmtKind::Expr(_)
        | ArenaStmtKind::Match { .. }
        | ArenaStmtKind::Command(_)
        | ArenaStmtKind::TailBareIdent(_) => false,
    }
}

fn compact_use_stmt_is_skippable(
    program: &ArenaProgram,
    id: crate::syntax::arena::UseStmtId,
    allow_checker_only: bool,
) -> bool {
    if allow_checker_only {
        return true;
    }
    let use_stmt = program.arena.use_stmt(id);
    if use_stmt.alias.is_some() || use_stmt.resolved.is_some() {
        return false;
    }
    let mut path = program.arena.names(use_stmt.path);
    let Some(name) = path.next() else {
        return false;
    };
    path.next().is_none() && api_spec().is_standard_module(&name.as_str())
}

fn compact_expr_is_reveal_type_call(program: &ArenaProgram, expr: ExprId) -> bool {
    let ArenaExprKind::Call { callee, .. } = program.arena.expr(expr).kind else {
        return false;
    };
    matches!(program.arena.expr(callee).kind, ArenaExprKind::Ident(name) if name == "reveal_type")
}

fn compact_reveal_type_call_span(
    program: &ArenaProgram,
    scope: &lower::CompactRootScope<'_>,
) -> Option<Span> {
    let source_ids = scope.source_ids(program);
    (0..program.arena.expr_tags.len()).find_map(|index| {
        let expr = ExprId::from_index(index);
        let span = program.arena.expr(expr).span;
        (source_ids.contains(&span.source_id) && compact_expr_is_reveal_type_call(program, expr))
            .then_some(span)
    })
}

fn compact_main_functions_lowered(program: &FullProgram, cli: Option<&SignatureCliRunPlan>) -> bool {
    let contains = |name| program.contains_function(LoweredFunctionKey::Name(name), CallableKind::Proc);
    match cli {
        None => contains(Name::intern("main")),
        Some(cli) => match cli.preparation {
            CliPreparationScope::Selected(selected) => selected.is_none_or(|index| cli.functions.get(index).copied().is_some_and(contains)),
            CliPreparationScope::Eager => cli.functions.iter().copied().all(contains),
        },
    }
}

fn compact_should_skip_auto_main_stmt(
    program: &ArenaProgram,
    root: &[StmtId],
    index: usize,
    auto_main_required: bool,
) -> bool {
    auto_main_required
        && root
            .get(index)
            .copied()
            .is_some_and(|stmt| compact_is_main_spliced_args_call(program, stmt))
        && root.len().checked_sub(1) == Some(index)
        && !compact_root_binds_name_before(program, root, index, Name::intern("args"))
}

fn compact_root_binds_name_before(
    program: &ArenaProgram,
    root: &[StmtId],
    index: usize,
    name: Name,
) -> bool {
    root.iter()
        .take(index)
        .copied()
        .any(|stmt| compact_stmt_binds_name(program, stmt, name))
}

fn compact_stmt_binds_name(program: &ArenaProgram, id: StmtId, name: Name) -> bool {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Export(inner) => compact_stmt_binds_name(program, inner, name),
        ArenaStmtKind::Let { target, .. }
        | ArenaStmtKind::Const { target, .. }
        | ArenaStmtKind::Var { target, .. } => {
            compact_binding_target_binds_name(program, target, name)
        }
        _ => false,
    }
}

fn compact_binding_target_binds_name(
    program: &ArenaProgram,
    id: crate::syntax::arena::BindingTargetId,
    name: Name,
) -> bool {
    match program.arena.binding_target(id).kind {
        crate::syntax::arena::ArenaBindingTargetKind::Name(binding) => binding == name,
        crate::syntax::arena::ArenaBindingTargetKind::Record { fields, .. } => program
            .arena
            .destructure_fields(fields)
            .iter()
            .any(|field| compact_binding_target_binds_name(program, field.target, name)),
    }
}

fn prepare_compact_main_invocation(
    indexed: &FullProgram, scheme: &TypeScheme, span: Span,
) -> Result<PreparedInvocationBindings, RuntimeError> {
    use crate::sema::constraints::{CallableApplicationScope, TypeConstraints};
    use crate::sema::types::{CallableParamType, TypedCallable};

    let callable = scheme.callable();
    if !callable.is_quantified() { return Ok(PreparedInvocationBindings::default()); }
    let invalid = || RuntimeError::new("type-error", "could not bind script argument types to proc main").with_span(span);
    let view = indexed.function_view(LoweredFunctionKey::Name(Name::intern("main")), CallableKind::Proc)
        .map_err(|error| RuntimeError::new("indexed-ir", error.message.clone()).with_span(span))?
        .ok_or_else(invalid)?;
    let mut constraints = TypeConstraints::default();
    let instance = constraints.instantiate_callable(callable, 1, span, CallableApplicationScope::Invocation)
        .map_err(|_| invalid())?;
    for (parameter, ty) in callable.params().iter().zip(&instance.params) {
        if constraints.resolve(ty).map_err(|_| invalid())?.contains_inference() {
            let domain = if parameter.rest { Type::List(Box::new(Type::Str)) } else { Type::Str };
            constraints.constrain_annotation(ty, &domain, span).map_err(|_| invalid())?;
        }
    }
    constraints.solve_callable_applications().map_err(|_| invalid())?;
    constraints.solve_sealed_operations().map_err(|_| invalid())?;
    constraints.solve_wrapper_operations().map_err(|_| invalid())?;
    constraints.finish_effect_constraints().map_err(|_| invalid())?;
    let expected = TypedCallable { kind: CallableKind::Proc, sig: CallableType {
        params: callable.params().iter().zip(&instance.params).map(|(parameter, ty)| {
            Ok(CallableParamType { name: parameter.name, ty: constraints.resolve(ty).map_err(|_| invalid())?,
                rest: parameter.rest, defaulted: parameter.defaulted })
        }).collect::<Result<_, RuntimeError>>()?,
        return_ty: Box::new(constraints.resolve(&instance.return_type).map_err(|_| invalid())?),
        effects: constraints.instantiate_effect_contract(scheme.effects(), &instance).map_err(|_| invalid())?,
    } };
    let evidence = constraints.resolve_call_instantiation(callable, &instance).map_err(|_| invalid())?;
    indexed.external_invocation(view.index(), &evidence, &expected)
        .map_err(|error| RuntimeError::new("indexed-ir", error.message.clone()).with_span(span))?
        .ok_or_else(invalid)
}

fn compact_root_proc_main_def(program: &ArenaProgram, id: StmtId) -> Option<crate::syntax::arena::FunctionDefId> {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Export(inner) => compact_root_proc_main_def(program, inner),
        ArenaStmtKind::ProcDef(def) => {
            let definition = program.arena.function_def(def);
            (!definition.test_declaration && definition.name == Name::intern("main")).then_some(def)
        }
        _ => None,
    }
}

fn compact_root_proc_main_exists(program: &ArenaProgram, id: StmtId) -> bool {
    compact_root_proc_main_def(program, id).is_some()
}

fn compact_root_proc_main_span(program: &ArenaProgram, id: StmtId) -> Option<Span> {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Export(inner) => compact_root_proc_main_span(program, inner),
        ArenaStmtKind::ProcDef(def)
            if !program.arena.function_def(def).test_declaration
                && program.arena.function_def(def).name == Name::intern("main") =>
        {
            Some(program.arena.stmt(id).span)
        }
        _ => None,
    }
}

fn compact_is_main_at_args_call(program: &ArenaProgram, id: StmtId) -> bool {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Expr(expr) => compact_is_main_at_args_expr(program, expr),
        _ => false,
    }
}

fn compact_is_main_spliced_args_call(program: &ArenaProgram, id: StmtId) -> bool {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Expr(expr) => compact_is_main_spliced_args_expr(program, expr),
        _ => false,
    }
}

fn compact_is_main_at_args_expr(program: &ArenaProgram, id: ExprId) -> bool {
    match program.arena.expr(id).kind {
        ArenaExprKind::Try(inner) => compact_is_main_at_args_expr(program, inner),
        ArenaExprKind::Call { callee, args } => {
            matches!(program.arena.expr(callee).kind, ArenaExprKind::Ident(name) if name == Name::intern("main"))
                && (program.arena.call_args(args).is_empty()
                    || matches!(
                        program.arena.call_args(args),
                        [arg] if compact_is_args_call_arg(program, arg)
                    ))
        }
        _ => false,
    }
}

fn compact_is_main_spliced_args_expr(program: &ArenaProgram, id: ExprId) -> bool {
    match program.arena.expr(id).kind {
        ArenaExprKind::Try(inner) => compact_is_main_spliced_args_expr(program, inner),
        ArenaExprKind::Call { callee, args } => {
            matches!(program.arena.expr(callee).kind, ArenaExprKind::Ident(name) if name == Name::intern("main"))
                && matches!(
                    program.arena.call_args(args),
                    [arg] if compact_is_spliced_args_call_arg(program, arg)
                )
        }
        _ => false,
    }
}

fn compact_is_args_call_arg(program: &ArenaProgram, arg: &ArenaCallArg) -> bool {
    let value = match arg.kind {
        ArenaCallArgKind::Positional(value) | ArenaCallArgKind::Splice { value, .. } => value,
        ArenaCallArgKind::Named { .. } | ArenaCallArgKind::NamedSpread { .. } => return false,
    };
    matches!(program.arena.expr(value).kind, ArenaExprKind::Ident(name) if name == Name::intern("args"))
}

fn compact_is_spliced_args_call_arg(program: &ArenaProgram, arg: &ArenaCallArg) -> bool {
    let ArenaCallArgKind::Splice { value, .. } = arg.kind else {
        return false;
    };
    matches!(program.arena.expr(value).kind, ArenaExprKind::Ident(name) if name == Name::intern("args"))
}

fn zero_span() -> Span {
    Span::new(crate::source::SourceId::new(0), 0, 0)
}

/// The parent-death signal of the calling thread, 0 when none is requested.
/// The kernel keeps it per thread and clears it in a new thread, so a script
/// would otherwise never see the signal its process inherited across exec.
#[cfg(target_os = "linux")]
fn inherited_parent_death_signal() -> libc::c_int {
    let mut signal: libc::c_int = 0;
    // PR_GET_PDEATHSIG (2) stores the signal through the pointer in arg2.
    if unsafe { libc::prctl(2, std::ptr::addr_of_mut!(signal) as libc::c_ulong, 0, 0, 0) } == -1 {
        return 0;
    }
    signal
}

#[cfg(not(target_os = "linux"))]
fn inherited_parent_death_signal() -> libc::c_int {
    0
}

/// Gives the evaluation thread the parent-death signal the process was started
/// with; the thread stands for the process, and exec carries its value on.
#[cfg(target_os = "linux")]
fn restore_parent_death_signal(signal: libc::c_int) {
    if signal != 0 {
        // PR_SET_PDEATHSIG (1). Failure leaves the cleared default.
        let _ = unsafe { libc::prctl(1, signal as libc::c_ulong, 0, 0, 0) };
    }
}

#[cfg(not(target_os = "linux"))]
fn restore_parent_death_signal(_signal: libc::c_int) {}

/// Darwin leaves a signal that arrives while every thread blocks it pending on
/// the main thread, and unblocking it on another thread never delivers it. A
/// daemon worker starts with its startup signals blocked and receives them that
/// way, so on macOS the script runs on the main thread when that stack is large
/// enough; the xsh executable links a main stack of that size.
#[cfg(target_os = "macos")]
fn main_thread_stack_holds(size: usize) -> bool {
    // SAFETY: both calls only read attributes of the calling thread.
    unsafe { libc::pthread_main_np() == 1 && libc::pthread_get_stacksize_np(libc::pthread_self()) >= size }
}

#[cfg(not(target_os = "macos"))]
fn main_thread_stack_holds(_size: usize) -> bool {
    false
}

fn run_eval<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    const EVAL_STACK_SIZE: usize = 12 * 1024 * 1024;
    let execute = || {
        // Measure allocation traffic on the thread that executes the script;
        // both calls are inert unless allocation counting is enabled.
        crate::mem_track::begin_stage();
        #[cfg(feature = "native-lex")]
        native_profile::bind_thread();
        let result = f();
        #[cfg(feature = "native-lex")]
        native_profile::unbind_thread();
        crate::mem_track::record_eval_traffic(crate::mem_track::end_stage());
        result
    };
    let stack_size = debug_test_eval_stack_size(EVAL_STACK_SIZE);
    if main_thread_stack_holds(stack_size) {
        return execute();
    }
    on_stack_of(stack_size, execute)
}

/// Runs `f` on a thread with `stack_size` bytes of stack that stands for the
/// process: it receives the process's signals and keeps the parent-death
/// signal the caller had.
pub(crate) fn on_stack_of<R: Send>(stack_size: usize, f: impl FnOnce() -> R + Send) -> R {
    let parent_death_signal = inherited_parent_death_signal();
    // Probe before the script's worker runs: the signal relay's behavior
    // depends on whether pending signals are process-wide (a Linux kernel) or
    // thread-private (XNU).
    #[cfg(target_os = "macos")]
    let _ = crate::runtime::process::pending_signals_are_shared();
    let work = std::sync::Mutex::new(Some(f));
    let progress = crate::runtime::process::WorkerProgress::for_this_thread();
    let execute = || {
        let _ending = progress.worker();
        let f = work.lock().expect("evaluation work lock").take()
            .expect("evaluation work runs once");
        restore_parent_death_signal(parent_death_signal);
        f()
    };
    std::thread::scope(|scope| {
        match std::thread::Builder::new()
            .stack_size(stack_size)
            .spawn_scoped(scope, execute)
        {
            Ok(worker) => {
                let routed = crate::runtime::process::SignalsRoutedToWorker::on_this_thread();
                routed
                    .join(worker, &progress)
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            }
            // A process limit may forbid creating a thread while still allowing
            // this process to execute its script and replace itself with exec.
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => execute(),
            Err(error) => panic!("spawn evaluation worker thread: {error}"),
        }
    })
}

/// The stack of a thread that evaluates a script: `default`, which is sized
/// for an optimized build.
///
/// Evaluation recurses once per level of expression nesting, and the parser
/// limits nesting to `MAX_NESTING_DEPTH`. An optimized build takes about
/// 63 KiB a level, so the deepest expression uses 8 MiB of the 12 MiB the
/// callers ask for. An unoptimized build takes about 620 KiB a level, 76 MiB
/// in all, and gets sixteen times the stack; the pages are only reserved
/// until they are touched.
fn debug_test_eval_stack_size(default: usize) -> usize {
    if cfg!(feature = "native-tests") && std::env::var_os("XSH_TEST_SMALL_EVAL_STACK").is_some() {
        8 * 1024 * 1024
    } else if cfg!(debug_assertions) {
        default * 16
    } else {
        default
    }
}

fn next_event_id(events: &[TraceEvent]) -> u64 {
    events.last().map_or(1, |event| event.event_id + 1)
}

#[derive(Clone, Debug)]
struct PreparedConstantValue<T = Arc<Type>>(LoweredValue, Option<Arc<PreparedConstantOrigin<T>>>);

#[derive(Clone, Debug)]
enum PreparedConstantOrigin<T> {
    Record { constructor: Option<T>, fields: BTreeMap<Name, Arc<PreparedConstantOrigin<T>>> },
    List(BTreeMap<usize, Arc<PreparedConstantOrigin<T>>>),
    Map(BTreeMap<MapKey, Arc<PreparedConstantOrigin<T>>>),
    Tag(BTreeMap<usize, Arc<PreparedConstantOrigin<T>>>),
}

fn map_key_matches_type(key: &MapKey, ty: &Type) -> bool {
    value_matches_static_type(ValueView::Key(key.as_ref()), ty)
}

/// A `within` limit as a duration literal reads: whole seconds when it is
/// one, milliseconds otherwise.
fn within_limit_text(limit: Duration) -> String {
    let millis = limit.as_millis();
    if millis.is_multiple_of(1000) {
        format!("{}s", millis / 1000)
    } else {
        format!("{millis}ms")
    }
}

#[cfg(test)]
mod compact_build_diagnostic_tests {
    use super::*;
    use crate::diagnostic::DiagnosticRenderer;

    #[test]
    fn build_errors_render_the_entry_fallback_and_preserve_explicit_sources() {
        let mut sources = SourceMap::new();
        let first = sources.add_file("first.xsh", "first()\n  first_again()\n");
        let second = sources.add_file("second.xsh", "second()\n");
        let explicit = Span::new(first, 10, 23);
        for (span, expected, location, other_location) in [
            (None, Span::new(second, 0, 0), "second.xsh:1:1", "first.xsh:1:1"),
            (Some(explicit), explicit, "first.xsh:2:3", "second.xsh:1:1"),
        ] {
            let error = indexed::IrBuildError {
                construct: "full_ir_verification", span,
                attempted_instructions: 0, committed_instructions: 0,
                detail: Some("invalid executable producer".into()),
            };
            let diagnostic = compact_build_diagnostic(error, second);
            assert_eq!(diagnostic.code, Some(DiagnosticCode::CompactIndexedBuild));
            assert_eq!(diagnostic.labels[0].span, expected);
            let rendered = DiagnosticRenderer::new().render(&[diagnostic], &sources);
            assert!(rendered.contains(location), "{rendered}");
            assert!(!rendered.contains(other_location), "{rendered}");
            assert!(rendered.contains("invalid executable producer"), "{rendered}");
        }
    }
}

#[cfg(test)]
mod path_with_extension_tests {
    use super::{
        PathValue, path_basename_bytes, path_extension_bytes, path_name_bytes,
        path_posix_extension, path_posix_extension_bytes, path_text_field, path_with_ext,
        path_with_ext_bytes,
    };

    fn path(bytes: &[u8]) -> PathValue {
        PathValue::new(bytes.to_vec()).unwrap()
    }

    #[test]
    fn extension_separators_and_nul_are_rejected_and_empty_removes() {
        let path = PathValue::new(b"dir/file.txt".to_vec()).unwrap();
        assert_eq!(path_with_ext(&path, "/../..").unwrap_err().kind, "path-extension");
        assert_eq!(path_with_ext(&path, "a\0b").unwrap_err().kind, "path-extension");
        assert_eq!(path_with_ext(&path, "").unwrap().bytes, b"dir/file");
        assert_eq!(path_with_ext(&path, "bin").unwrap().bytes, b"dir/file.bin");
        assert_eq!(path_with_ext_bytes(&path, b"/../..").unwrap_err().kind, "path-extension");
        assert_eq!(path_with_ext_bytes(&path, b"a\0b").unwrap_err().kind, "path-extension");
        assert_eq!(path_with_ext_bytes(&path, b"").unwrap().bytes, b"dir/file");
        assert_eq!(path_with_ext_bytes(&path, b"bin").unwrap().bytes, b"dir/file.bin");
        assert_eq!(path_with_ext_bytes(&path, b"t\xffr").unwrap().bytes, b"dir/file.t\xffr");
    }

    #[test]
    fn byte_helpers_preserve_raw_components_and_agree_with_text_fields() {
        let raw = path(b"dir/name\xff.tar\xfe");
        assert_eq!(path_name_bytes(&raw), b"name\xff.tar\xfe");
        assert_eq!(path_basename_bytes(&raw), b"name\xff.tar\xfe");
        assert_eq!(path_extension_bytes(&raw), Some(b"tar\xfe".to_vec()));
        assert_eq!(path_posix_extension_bytes(&raw), Some(b"tar\xfe".to_vec()));
        assert_eq!(
            path_with_ext_bytes(&raw, b"gz").unwrap().bytes,
            b"dir/name\xff.gz"
        );

        for bytes in [
            &b"foo"[..],
            b"foo.",
            b".hidden",
            b"a.tar.gz",
            b"/",
            b"//",
            b"dir/",
            b"dir//file",
            b"",
        ] {
            let path = self::path(bytes);
            assert_eq!(
                path_text_field(&path, "name").unwrap(),
                String::from_utf8_lossy(&path_name_bytes(&path)),
                "name {bytes:?}"
            );
            assert_eq!(
                path_text_field(&path, "basename").unwrap(),
                String::from_utf8_lossy(&path_basename_bytes(&path)),
                "basename {bytes:?}"
            );
            assert_eq!(
                path_text_field(&path, "ext").unwrap(),
                path_extension_bytes(&path)
                    .map(|ext| String::from_utf8_lossy(&ext).into_owned())
                    .unwrap_or_default(),
                "ext {bytes:?}"
            );
            assert_eq!(
                path_posix_extension(&path),
                path_posix_extension_bytes(&path)
                    .map(|ext| String::from_utf8_lossy(&ext).into_owned()),
                "ext_or {bytes:?}"
            );
            let with_ext = path_with_ext(&path, "x").unwrap().bytes;
            let with_bytes = path_with_ext_bytes(&path, b"x").unwrap().bytes;
            assert_eq!(with_ext, with_bytes, "with_ext {bytes:?}");
        }
    }
}

#[cfg(test)]
mod frame_scheduler_marker_tests {
    use super::force_frames_from_marker;
    use std::ffi::OsStr;

    #[test]
    fn internal_frame_marker_accepts_only_the_reserved_enabled_value() {
        assert!(!force_frames_from_marker(None));
        assert!(force_frames_from_marker(Some(OsStr::new("1"))));
        assert!(std::panic::catch_unwind(|| {
            force_frames_from_marker(Some(OsStr::new("enabled")))
        })
        .is_err());
    }
}

#[cfg(test)]
mod runtime_env_route_witness_tests {
    use super::RuntimeEnv;
    use std::collections::BTreeMap;

    #[test]
    fn route_witness_prefix_environment_names_are_ordinary_entries() {
        let name = b"XSH_INTERNAL_TEST_FORCE_FRAMES_ROUTE_WITNESS_TEST".to_vec();
        let value = b"ordinary-value".to_vec();
        let env = RuntimeEnv::from_snapshot(BTreeMap::from([(name.clone(), value.clone())]));
        assert_eq!(env.get_owned(&name), Some(value));
    }

    #[test]
    fn exact_harness_control_names_are_removed_after_environment_overlays() {
        let control_names = [
            b"XSHT_INTERNAL_ROUTE_WITNESS_TEST_ID".to_vec(),
            b"XSHT_INTERNAL_ROUTE_WITNESS_OUTPUT_DIR".to_vec(),
            b"XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER".to_vec(),
        ];
        let ordinary_name = b"XSHT_INTERNAL_ROUTE_WITNESS_EXTRA".to_vec();
        let mut env = RuntimeEnv::from_snapshot(
            control_names
                .iter()
                .cloned()
                .map(|name| (name, b"hidden".to_vec()))
                .chain([(ordinary_name.clone(), b"visible".to_vec())])
                .collect(),
        );
        env.remove_harness_control_env();
        for name in control_names {
            assert_eq!(env.get_owned(&name), None);
        }
        assert_eq!(env.get_owned(&ordinary_name), Some(b"visible".to_vec()));
    }

    #[test]
    fn cloned_environment_shares_its_entries_until_one_side_writes() {
        let name = b"XSH_TEST_SHARED_NAME".to_vec();
        let mut original = RuntimeEnv::from_snapshot(BTreeMap::from([(name.clone(), b"before".to_vec())]));
        let mut copy = original.clone();
        let shared = |left: &RuntimeEnv, right: &RuntimeEnv| match (&left.values, &right.values) {
            (Some(left), Some(right)) => std::sync::Arc::ptr_eq(left, right),
            _ => false,
        };
        assert!(shared(&original, &copy));
        assert_eq!(copy.snapshot().get(&name), Some(&b"before".to_vec()));
        assert_eq!(copy.snapshot_clone().len(), 1);
        assert!(shared(&original, &copy), "reading must not copy the entries");

        copy.insert(name.clone(), b"after".to_vec());
        assert!(!shared(&original, &copy));
        assert_eq!(original.get_owned(&name), Some(b"before".to_vec()));
        assert_eq!(copy.get_owned(&name), Some(b"after".to_vec()));

        original.insert(b"XSH_TEST_OTHER_NAME".to_vec(), b"x".to_vec());
        assert_eq!(copy.get_owned(b"XSH_TEST_OTHER_NAME"), None);
        assert_eq!(copy.into_snapshot().len(), 1);
    }
}

#[cfg(test)]
mod capture_transfer_tests {
    use super::*;
    use crate::runtime::value::{ScriptStream, ScriptStreamState, ScriptStreamStep};

    struct CancellationCounter {
        cancellations: Arc<std::sync::atomic::AtomicUsize>,
        finished: bool,
    }

    impl ScriptStream for CancellationCounter {
        fn finished(&self) -> bool { self.finished }

        fn poll(
            &mut self,
            _evaluator: &mut Evaluator,
            _span: Span,
        ) -> Result<ScriptStreamStep, RuntimeError> {
            Ok(ScriptStreamStep::Yielded(Value::Unit))
        }

        fn validate_item(&self, _value: &Value, _span: Span) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn visit_retained_values(
            &self,
            _visitor: &mut dyn for<'a> FnMut(RetainedValueRef<'a>),
        ) {
        }

        fn delegated_finished(&mut self) {}

        fn take_delegated(
            &mut self,
        ) -> (Option<ScriptStreamState>, Vec<u64>, Option<ScopedProducerContext>) {
            (None, Vec::new(), None)
        }

        fn cancel(&mut self, _evaluator: &mut Evaluator, _span: Span) -> Result<(), RuntimeError> {
            if !self.finished {
                self.finished = true;
                self.cancellations
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Ok(())
        }
    }

    #[test]
    fn unrelated_call_prunes_binding_after_last_lease_drops() {
        let source = "pure inner() -> Int { 1 }\npure outer() -> Int { inner() }\n";
        let mut sources = crate::source::SourceMap::new();
        let source_id = sources.add_file("lease-release.xsh", source);
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let name = parsed.arena.symbol_owner().with_current(|| Name::intern("outer"));
        let program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), source_id).unwrap();
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        evaluator.indexed_program = Some(Arc::new(program));
        let namespace = u64::MAX;
        let lease = evaluator.retain_binding_namespace(namespace);
        let value: Arc<str> = Arc::from("retained binding");
        let weak = Arc::downgrade(&value);
        let identity = RuntimeBindingIdentity { namespace, name: Arc::from("binding"), source: Arc::from(""), start: 0, len: 0, owner: None };
        Arc::make_mut(&mut evaluator.binding_values).insert(identity, Binding { revision: 0, value: LoweredValue::Str(value), mutable: false });
        evaluator.prune_binding_values();
        assert!(weak.upgrade().is_some());
        drop(lease);
        evaluator.call_indexed_direct(LoweredFunctionKey::Name(name), CallableKind::Pure, &[], Span::new(source_id, 0, 0)).unwrap().unwrap();
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn dropped_stream_state_remains_available_for_scope_cleanup() {
        let mut evaluator = Evaluator::new(Vec::new());
        let owner_scope = evaluator.enter_owned_host_scope();
        let cancellations = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let state = ScriptStreamState::new(CancellationCounter {
            cancellations: Arc::clone(&cancellations),
            finished: false,
        });
        let mut stream = StreamValue::from_script(state.clone());
        evaluator.register_returned_stream(&mut stream, zero_span()).unwrap();
        let owner_id = stream.owner().unwrap().id;

        assert_eq!(evaluator.stream_next(&mut stream, zero_span()).unwrap(), Some(Value::Unit));
        drop(state);
        drop(stream);
        assert_eq!(cancellations.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(evaluator.owned_streams.contains_key(&owner_id));

        evaluator.exit_owned_host_scope(owner_scope).unwrap();

        assert_eq!(cancellations.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!evaluator.owned_streams.contains_key(&owner_id));
    }

    struct DropProbeStream {
        drops: Arc<std::sync::atomic::AtomicUsize>,
        captured: Arc<std::sync::Mutex<Option<StreamValue>>>,
    }

    impl Drop for DropProbeStream {
        fn drop(&mut self) {
            self.drops
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl ScriptStream for DropProbeStream {
        fn finished(&self) -> bool {
            false
        }

        fn poll(
            &mut self,
            _evaluator: &mut Evaluator,
            _span: Span,
        ) -> Result<ScriptStreamStep, RuntimeError> {
            Ok(ScriptStreamStep::Finished)
        }

        fn validate_item(&self, _value: &Value, _span: Span) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn visit_retained_values(
            &self,
            visitor: &mut dyn for<'a> FnMut(RetainedValueRef<'a>),
        ) {
            if let Some(stream) = self.captured.lock().expect("test stream holder").as_ref() {
                visitor(RetainedValueRef::Stream(stream));
            }
        }

        fn delegated_finished(&mut self) {}

        fn take_delegated(
            &mut self,
        ) -> (Option<ScriptStreamState>, Vec<u64>, Option<ScopedProducerContext>) {
            (None, Vec::new(), None)
        }

        fn cancel(&mut self, _evaluator: &mut Evaluator, _span: Span) -> Result<(), RuntimeError> {
            Ok(())
        }
    }

    fn producer_capture_evaluator() -> (Evaluator, LoweredFunctionKey, Span, u64) {
        let source = String::from(
            "stream hold_stream(source: Stream[Unit]) -> Stream[Int] { yield 1 }\n",
        );
        let mut sources = crate::source::SourceMap::new();
        let source_id = sources.add_file("stream-capture-lifecycle.xsh", &source);
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(source_id, &source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let declarations = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
        let function = parsed
            .arena
            .symbol_owner()
            .with_current(|| Name::intern("hold_stream"));
        let sources = Arc::new(sources);
        let program = FullBuilder::build_compact(
            &parsed.arena,
            &declarations,
            &source,
            Arc::clone(&sources),
            source_id,
        )
        .expect("stream function lowers");
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*sources).clone());
        evaluator.indexed_program = Some(Arc::new(program));
        let owner_scope = evaluator.enter_owned_host_scope();
        (
            evaluator,
            LoweredFunctionKey::Name(function),
            Span::new(source_id, 0, 0),
            owner_scope,
        )
    }

    fn stream_with_captured_drop_probe(
        evaluator: &mut Evaluator,
        function: LoweredFunctionKey,
        span: Span,
        drops: &Arc<std::sync::atomic::AtomicUsize>,
    ) -> (StreamValue, ScriptStreamState) {
        let captured = Arc::new(std::sync::Mutex::new(None));
        let source = StreamValue::from_script(ScriptStreamState::new(DropProbeStream {
            drops: Arc::clone(drops),
            captured: Arc::clone(&captured),
        }));
        let args = [Value::Stream(Box::new(source))];
        let value = evaluator
            .call_indexed_direct(function, CallableKind::Stream, &args, span)
            .expect("prepared stream function")
            .expect("stream producer call succeeds");
        drop(args);
        let Value::Stream(stream) = value else {
            panic!("stream producer call returned {value:?}");
        };
        let state = stream.script().expect("script producer state").clone();
        *captured.lock().expect("test stream holder") = Some((*stream).clone());
        (*stream, state)
    }

    #[test]
    fn unstarted_producer_drops_bound_captures_at_scope_exit() {
        let (mut evaluator, function, span, owner_scope) = producer_capture_evaluator();
        let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (_stream, state) =
            stream_with_captured_drop_probe(&mut evaluator, function, span, &drops);

        assert_eq!(drops.load(std::sync::atomic::Ordering::SeqCst), 0);
        evaluator.exit_owned_host_scope(owner_scope).unwrap();
        assert!(state.lock(span).unwrap().finished());
        assert_eq!(drops.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn started_producer_drops_bound_captures_when_cancelled() {
        let (mut evaluator, function, span, owner_scope) = producer_capture_evaluator();
        let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (mut stream, state) =
            stream_with_captured_drop_probe(&mut evaluator, function, span, &drops);

        assert_eq!(
            evaluator.stream_next(&mut stream, span).unwrap(),
            Some(Value::Int(1))
        );
        assert_eq!(drops.load(std::sync::atomic::Ordering::SeqCst), 0);
        evaluator.exit_owned_host_scope(owner_scope).unwrap();
        assert!(state.lock(span).unwrap().finished());
        assert_eq!(drops.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    struct RetainedStreamProducer {
        retained: Option<StreamValue>,
        self_stream: Option<Arc<std::sync::Mutex<Option<StreamValue>>>>,
        retained_value: Option<Value>,
        poll_error: bool,
        transfer_target: Option<u64>,
        expected_retained_scope: Option<u64>,
        expected_pending: Option<usize>,
        expected_cancel_pending: Option<usize>,
        expected_capability_scope: Option<(usize, u64)>,
    }

    impl ScriptStream for RetainedStreamProducer {
        fn finished(&self) -> bool { false }

        fn poll(
            &mut self,
            evaluator: &mut Evaluator,
            _span: Span,
        ) -> Result<ScriptStreamStep, RuntimeError> {
            if let (Some(self_stream), Some(target)) = (&self.self_stream, self.transfer_target) {
                let stream = self_stream.lock().expect("test stream holder");
                evaluator.transfer_owned_host_resources_in_stream(
                    stream.as_ref().expect("test stream is registered"),
                    target,
                );
                if let (Some(retained), Some(expected_scope)) =
                    (&self.retained, self.expected_retained_scope)
                {
                    let id = retained.owner().expect("retained stream owner").id;
                    assert_eq!(evaluator.owned_streams[&id].owner_scope, expected_scope);
                }
                if let Some(expected_pending) = self.expected_pending {
                    assert_eq!(evaluator.pending_stream_captures.len(), expected_pending);
                }
            }
            if self.poll_error {
                return Err(RuntimeError::new("test-producer", "producer poll failed"));
            }
            Ok(ScriptStreamStep::Yielded(Value::Unit))
        }

        fn validate_item(&self, _value: &Value, _span: Span) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn visit_retained_values(
            &self,
            visitor: &mut dyn for<'a> FnMut(RetainedValueRef<'a>),
        ) {
            if let Some(stream) = &self.retained {
                visitor(RetainedValueRef::Stream(stream));
            }
            if let Some(value) = &self.retained_value {
                visitor(RetainedValueRef::Runtime(value));
            }
            if let Some(self_stream) = &self.self_stream {
                let stream = self_stream.lock().expect("test stream holder");
                if let Some(stream) = stream.as_ref() {
                    visitor(RetainedValueRef::Stream(stream));
                }
            }
        }

        fn delegated_finished(&mut self) {}

        fn take_delegated(
            &mut self,
        ) -> (Option<ScriptStreamState>, Vec<u64>, Option<ScopedProducerContext>) {
            (None, Vec::new(), None)
        }

        fn cancel(&mut self, evaluator: &mut Evaluator, _span: Span) -> Result<(), RuntimeError> {
            if let Some(expected_pending) = self.expected_cancel_pending {
                assert_eq!(evaluator.pending_stream_captures.len(), expected_pending);
            }
            if let Some((capability_index, expected_scope)) = self.expected_capability_scope {
                assert_eq!(
                    evaluator.host_capabilities[&capability_index].owner_scope,
                    expected_scope
                );
            }
            Ok(())
        }
    }

    #[test]
    fn active_capture_busy_flushes_before_error_cancellation() {
        let mut evaluator = Evaluator::new(Vec::new());
        let root_scope = evaluator.current_scope_id();
        let child_scope = evaluator.enter_owned_host_scope();
        let temp_root = tempfile::tempdir().unwrap();
        let root_id = evaluator.push_host_capability(HostCapability::Root(Box::new(
            FsRootHandle::TempDir(crate::modules::fs::TempRoot::adopt(temp_root.keep()).unwrap()),
        )));
        let root_value = Value::FsRoot(FsRootValue {
            id: root_id,
            owner: Arc::clone(&evaluator.resource_owner),
        });

        let inner_state = ScriptStreamState::new(RetainedStreamProducer {
            retained: None,
            self_stream: None,
            retained_value: Some(root_value),
            poll_error: false,
            transfer_target: None,
            expected_retained_scope: None,
            expected_pending: None,
            expected_cancel_pending: None,
            expected_capability_scope: None,
        });
        let mut inner = StreamValue::from_script(inner_state);
        evaluator.register_returned_stream(&mut inner, zero_span()).unwrap();
        let inner_id = inner.owner().expect("registered stream owner").id;

        let self_stream = Arc::new(std::sync::Mutex::new(None));
        let outer_state = ScriptStreamState::new(RetainedStreamProducer {
            retained: Some(inner),
            self_stream: Some(Arc::clone(&self_stream)),
            retained_value: None,
            poll_error: true,
            transfer_target: Some(root_scope),
            expected_retained_scope: Some(child_scope),
            expected_pending: Some(1),
            expected_cancel_pending: Some(0),
            expected_capability_scope: Some((0, root_scope)),
        });
        let mut outer = StreamValue::from_script(outer_state.clone());
        evaluator.register_returned_stream(&mut outer, zero_span()).unwrap();
        let outer_id = outer.owner().expect("registered stream owner").id;
        *self_stream.lock().expect("test stream holder") = Some(outer.clone());

        assert_eq!(
            evaluator.stream_next(&mut outer, zero_span()).unwrap_err().kind,
            "test-producer"
        );
        assert_eq!(evaluator.owned_streams[&outer_id].owner_scope, root_scope);
        assert!(evaluator.pending_stream_captures.is_empty());
        assert_eq!(evaluator.owned_streams[&inner_id].owner_scope, root_scope);
        assert_eq!(evaluator.host_capabilities[&0].owner_scope, root_scope);
        *self_stream.lock().expect("test stream holder") = None;
        evaluator.exit_owned_host_scope(child_scope).unwrap();
        assert!(!evaluator.owned_scope_parents.contains_key(&child_scope));
    }

    #[test]
    fn scope_parent_table_tracks_nested_detached_and_reparented_scopes() {
        let mut evaluator = Evaluator::new(Vec::new());
        let root = evaluator.current_scope_id();
        let outer = evaluator.enter_owned_host_scope();
        let producer = evaluator.enter_owned_host_scope();
        let nested = evaluator.enter_owned_host_scope();
        assert_eq!(evaluator.owned_scope_parents.get(&outer), Some(&root));
        assert_eq!(evaluator.owned_scope_parents.get(&producer), Some(&outer));
        assert_eq!(evaluator.owned_scope_parents.get(&nested), Some(&producer));
        evaluator.detach_owned_host_scopes(2);
        let consumer = evaluator.enter_owned_host_scope();
        assert_eq!(evaluator.owned_scope_parents.get(&producer), Some(&outer));
        evaluator.reattach_owned_host_scopes(&[producer, nested]);
        assert_eq!(evaluator.owned_scope_parents.get(&producer), Some(&consumer));
        assert_eq!(evaluator.owned_scope_parents.get(&nested), Some(&producer));
        assert_eq!(evaluator.owned_scope_parents.depth(root), 0);
        assert_eq!(evaluator.owned_scope_parents.depth(outer), 1);
        assert_eq!(evaluator.owned_scope_parents.depth(consumer), 2);
        assert_eq!(evaluator.owned_scope_parents.depth(producer), 3);
        assert_eq!(evaluator.owned_scope_parents.depth(nested), 4);
        assert!(evaluator.scope_descends_from(nested, outer));
        assert!(evaluator.scope_descends_from(nested, consumer));
        assert!(evaluator.scope_descends_from(producer, outer));
        assert!(!evaluator.scope_descends_from(consumer, nested));
        assert!(!evaluator.scope_descends_from(outer, nested));
        assert!(evaluator.scope_descends_from(outer, root));
        evaluator.exit_owned_host_scope(nested).unwrap();
        evaluator.detach_owned_host_scopes(1);
        evaluator.exit_owned_host_scope(consumer).unwrap();
        assert!(!evaluator.owned_scope_parents.contains_key(&consumer));
        assert!(!evaluator.owned_scope_parents.contains_key(&nested));
        assert!(evaluator.owned_scope_parents.contains_key(&producer));
        evaluator.reattach_owned_host_scopes(&[producer]);
        evaluator.exit_owned_host_scope(producer).unwrap();
        evaluator.exit_owned_host_scope(outer).unwrap();
        assert!(!evaluator.owned_scope_parents.contains_key(&producer));
        assert!(!evaluator.owned_scope_parents.contains_key(&outer));
        assert_eq!(evaluator.current_scope_id(), root);
    }

    #[test]
    fn may_own_below_follows_owned_scopes_through_reparenting() {
        let mut evaluator = Evaluator::new(Vec::new());
        let root = evaluator.current_scope_id();
        let outer = evaluator.enter_owned_host_scope();
        let producer = evaluator.enter_owned_host_scope();
        let nested = evaluator.enter_owned_host_scope();
        assert!(!evaluator.may_own_below(outer));
        evaluator.register_owned_resource(nested, ResourceKind::Activity);
        // An owner below the target counts; one at the target does not.
        assert!(evaluator.may_own_below(producer));
        assert!(evaluator.may_own_below(outer));
        assert!(evaluator.may_own_below(root));
        assert!(!evaluator.may_own_below(nested));
        // A suspended scope owns nothing below a consumer until it is reparented there.
        evaluator.detach_owned_host_scopes(2);
        let consumer = evaluator.enter_owned_host_scope();
        assert!(!evaluator.may_own_below(consumer));
        evaluator.reattach_owned_host_scopes(&[producer, nested]);
        assert!(evaluator.may_own_below(consumer));
        assert!(evaluator.may_own_below(outer));
        evaluator.forget_owned_resource(nested, ResourceKind::Activity);
        assert!(!evaluator.may_own_below(consumer));
        assert!(!evaluator.may_own_below(outer));
        evaluator.exit_owned_host_scope(nested).unwrap();
        evaluator.detach_owned_host_scopes(1);
        evaluator.exit_owned_host_scope(consumer).unwrap();
        evaluator.reattach_owned_host_scopes(&[producer]);
        evaluator.exit_owned_host_scope(producer).unwrap();
        evaluator.exit_owned_host_scope(outer).unwrap();
        assert_eq!(evaluator.current_scope_id(), root);
    }

    #[test]
    fn active_ancestor_stream_capture_does_not_queue_a_revisit() {
        let mut evaluator = Evaluator::new(Vec::new());
        let root_scope = evaluator.current_scope_id();
        let self_stream = Arc::new(std::sync::Mutex::new(None));
        let outer_state = ScriptStreamState::new(RetainedStreamProducer {
            retained: None,
            self_stream: Some(Arc::clone(&self_stream)),
            retained_value: None,
            poll_error: false,
            transfer_target: Some(root_scope),
            expected_retained_scope: None,
            expected_pending: Some(0),
            expected_cancel_pending: None,
            expected_capability_scope: None,
        });
        let mut outer = StreamValue::from_script(outer_state);
        evaluator.register_returned_stream(&mut outer, zero_span()).unwrap();

        let child_scope = evaluator.enter_owned_host_scope();
        let inner_state = ScriptStreamState::new(RetainedStreamProducer {
            retained: Some(outer.clone()),
            self_stream: None,
            retained_value: None,
            poll_error: false,
            transfer_target: None,
            expected_retained_scope: None,
            expected_pending: None,
            expected_cancel_pending: None,
            expected_capability_scope: None,
        });
        let mut inner = StreamValue::from_script(inner_state);
        evaluator.register_returned_stream(&mut inner, zero_span()).unwrap();
        let inner_id = inner.owner().expect("registered stream owner").id;
        *self_stream.lock().expect("test stream holder") = Some(inner);

        assert_eq!(evaluator.stream_next(&mut outer, zero_span()).unwrap(), Some(Value::Unit));
        assert_eq!(evaluator.owned_streams[&inner_id].owner_scope, root_scope);
        assert!(evaluator.pending_stream_captures.is_empty());
        *self_stream.lock().expect("test stream holder") = None;
        evaluator.exit_owned_host_scope(child_scope).unwrap();
    }

    #[test]
    fn inactive_stream_owner_does_not_hide_local_prefix_resources() {
        fn temp_root_value(evaluator: &mut Evaluator) -> (usize, Value) {
            let temp = tempfile::tempdir().unwrap();
            let id = evaluator.push_host_capability(HostCapability::Root(Box::new(
                FsRootHandle::TempDir(crate::modules::fs::TempRoot::adopt(temp.keep()).unwrap()),
            )));
            let value = Value::FsRoot(FsRootValue {
                id,
                owner: Arc::clone(&evaluator.resource_owner),
            });
            ((id - 1) as usize, value)
        }

        let mut evaluator = Evaluator::new(Vec::new());
        let root_scope = evaluator.current_scope_id();
        let child_scope = evaluator.enter_owned_host_scope();
        let (foreign_capability, foreign_prefix) = temp_root_value(&mut evaluator);
        let (foreign_capture_capability, foreign_capture) = temp_root_value(&mut evaluator);
        let (missing_capability, missing_prefix) = temp_root_value(&mut evaluator);

        let mut foreign_evaluator = Evaluator::new(Vec::new());
        let foreign_state = ScriptStreamState::new(RetainedStreamProducer {
            retained: None,
            self_stream: None,
            retained_value: Some(foreign_capture),
            poll_error: false,
            transfer_target: None,
            expected_retained_scope: None,
            expected_pending: None,
            expected_cancel_pending: None,
            expected_capability_scope: None,
        });
        let mut foreign_stream = StreamValue::from_script(foreign_state);
        foreign_stream.items.push(crate::runtime::value::StreamItem {
            value: foreign_prefix,
            index: 0,
            source_span: None,
        });
        foreign_evaluator
            .register_returned_stream(&mut foreign_stream, zero_span())
            .unwrap();
        let foreign_owner = foreign_stream.owner().unwrap().clone();
        let foreign_scope = foreign_evaluator.owned_streams[&foreign_owner.id].owner_scope;
        evaluator.transfer_owned_host_resources_in_stream(&foreign_stream, root_scope);
        assert_eq!(
            evaluator.host_capabilities[&foreign_capability].owner_scope,
            root_scope
        );
        assert_eq!(foreign_evaluator.owned_streams[&foreign_owner.id].owner_scope, foreign_scope);
        assert_eq!(
            evaluator.host_capabilities[&foreign_capture_capability].owner_scope,
            child_scope
        );

        let mut missing_stream = StreamValue::from_values(vec![missing_prefix]);
        missing_stream.owner = Some(crate::runtime::value::StreamOwner {
            id: u64::MAX,
            evaluator: Arc::clone(&evaluator.resource_owner),
        });
        evaluator.transfer_owned_host_resources_in_stream(&missing_stream, root_scope);
        assert_eq!(
            evaluator.host_capabilities[&missing_capability].owner_scope,
            root_scope
        );
        assert_eq!(missing_stream.owner().unwrap().id, u64::MAX);
        assert_eq!(evaluator.current_scope_id(), child_scope);
        evaluator.exit_owned_host_scope(child_scope).unwrap();
    }

    #[test]
    fn closed_capabilities_leave_no_entry_and_no_reusable_identity() {
        use crate::modules::net_socket::NetSocket;
        let mut evaluator = Evaluator::new(Vec::new());
        let scope = evaluator.current_scope_id();
        let open = |evaluator: &mut Evaluator| {
            let socket = std::net::UdpSocket::bind(("127.0.0.1", 0)).unwrap();
            evaluator.push_host_capability(HostCapability::Socket(NetSocket::Udp(socket))) as usize - 1
        };
        let kept = open(&mut evaluator);
        let mut closed = BTreeSet::new();
        for _ in 0..1000 {
            let index = open(&mut evaluator);
            assert!(evaluator.take_host_capability(index).is_some());
            assert!(closed.insert(index), "identity {index} was given out twice");
            assert_eq!(evaluator.host_capabilities.len(), 1);
        }
        let fresh = open(&mut evaluator);
        for index in closed {
            assert!(evaluator.take_host_capability(index).is_none());
        }
        assert!(evaluator.host_capabilities.keys().eq([&kept, &fresh]));
        evaluator.release_owned_capabilities(scope);
        assert!(evaluator.host_capabilities.is_empty());
    }

    #[test]
    fn busy_capture_cleanup_closes_scope_and_releases_capabilities() {
        let mut evaluator = Evaluator::new(Vec::new());
        let root_scope = evaluator.current_scope_id();
        let child_scope = evaluator.enter_owned_host_scope();
        let temp = tempfile::tempdir().unwrap();
        let root_id = evaluator.push_host_capability(HostCapability::Root(Box::new(
            FsRootHandle::TempDir(crate::modules::fs::TempRoot::adopt(temp.keep()).unwrap()),
        )));
        let retained_root = Value::FsRoot(FsRootValue {
            id: root_id,
            owner: Arc::clone(&evaluator.resource_owner),
        });
        let mut stream = StreamValue::from_script(ScriptStreamState::new(
            RetainedStreamProducer {
                retained: None,
                self_stream: None,
                retained_value: Some(retained_root),
                poll_error: false,
                transfer_target: None,
                expected_retained_scope: None,
                expected_pending: None,
                expected_cancel_pending: None,
                expected_capability_scope: None,
            },
        ));
        evaluator.register_returned_stream(&mut stream, zero_span()).unwrap();
        let owner_id = stream.owner().unwrap().id;
        let state = stream.script().unwrap().clone();
        let guard = state.lock(zero_span()).unwrap();
        evaluator.transfer_owned_host_resources_in_stream(&stream, root_scope);
        assert_eq!(evaluator.pending_stream_captures.len(), 1);

        let error = evaluator
            .exit_owned_host_scope(child_scope)
            .expect_err("an active capture cannot be reconciled during scope exit");

        assert_eq!(error.kind, "stream-capture-active");
        assert_eq!(evaluator.current_scope_id(), root_scope);
        assert!(!evaluator.owned_scope_parents.contains_key(&child_scope));
        assert!(!evaluator.host_capabilities.contains_key(&0));
        assert_eq!(evaluator.owned_streams[&owner_id].owner_scope, root_scope);
        drop(guard);
        assert!(evaluator.finish_owned_resources().is_none());
        assert!(!evaluator.owned_streams.contains_key(&owner_id));
    }

    #[test]
    fn poisoned_capture_visit_fails_scope_exit_without_leaking_scope_resources() {
        let mut evaluator = Evaluator::new(Vec::new());
        let root_scope = evaluator.current_scope_id();
        let child_scope = evaluator.enter_owned_host_scope();
        let temp = tempfile::tempdir().unwrap();
        let root_id = evaluator.push_host_capability(HostCapability::Root(Box::new(
            FsRootHandle::TempDir(crate::modules::fs::TempRoot::adopt(temp.keep()).unwrap()),
        )));
        let root_value = Value::FsRoot(FsRootValue {
            id: root_id,
            owner: Arc::clone(&evaluator.resource_owner),
        });
        let state = ScriptStreamState::new(RetainedStreamProducer {
            retained: None,
            self_stream: None,
            retained_value: Some(root_value),
            poll_error: false,
            transfer_target: None,
            expected_retained_scope: None,
            expected_pending: None,
            expected_cancel_pending: None,
            expected_capability_scope: None,
        });
        let poisoned = state.clone();
        assert!(std::thread::spawn(move || {
            let _guard = poisoned.lock(zero_span()).unwrap();
            panic!("poison producer state for cleanup regression");
        })
        .join()
        .is_err());
        let mut stream = StreamValue::from_script(state);
        evaluator.register_returned_stream(&mut stream, zero_span()).unwrap();

        evaluator.transfer_owned_host_resources_in_stream(&stream, root_scope);
        let error = evaluator
            .exit_owned_host_scope(child_scope)
            .expect_err("a poisoned capture visit must fail cleanup");
        assert_eq!(error.kind, "stream-state");
        assert_eq!(evaluator.current_scope_id(), root_scope);
        assert!(!evaluator.owned_scope_parents.contains_key(&child_scope));
        assert!(!evaluator.host_capabilities.contains_key(&0));
        assert!(!evaluator.owned_scope_counts.contains_key(&child_scope));
    }
}

#[cfg(test)]
mod interruption_checkpoint_tests {
    use super::*;

    #[test]
    fn abandonment_precedes_due_deadline_at_the_checkpoint_span() {
        run_eval(|| {
            let mut evaluator = Evaluator::new(Vec::new());
            let span = Span::new(SourceId::new(0), 11, 19);
            let deadline = evaluator.open_within_deadline(Duration::ZERO, span);
            evaluator.stage_abandoned = Some(Arc::new(std::sync::atomic::AtomicBool::new(true)));

            let error = evaluator.stage_checkpoint(span).expect_err("stage abandonment wins");
            assert_eq!(error.kind, "canceled");
            assert_eq!(error.message, "the parallel stage that started this worker was stopped");
            assert_eq!(error.span, Some(span));
            assert!(evaluator.stage_abandon_delivered);
            assert!(evaluator.stage_stop_observed);
            assert!(!evaluator.within_deadlines[0].delivered);

            let error = evaluator.stage_checkpoint(span).expect_err("deadline is still due");
            assert_eq!(error.kind, "within-deadline");
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
        });
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn deadline_precedes_test_cancel_and_force_aborts_cleanup() {
        run_eval(|| {
            let mut evaluator = Evaluator::new(Vec::new());
            let span = Span::new(SourceId::new(0), 21, 27);
            let cancellation = TestCancellation::default();
            cancellation.cancel();
            evaluator.test_cancellation = Some(cancellation.clone());
            let deadline = evaluator.open_within_deadline(Duration::ZERO, span);

            let error = evaluator.stage_checkpoint(span).expect_err("deadline wins");
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            assert!(!evaluator.signal_state.test_cancel_delivered);
            evaluator.close_within_deadline(deadline);

            let error = evaluator.stage_checkpoint(span).expect_err("test cancellation remains pending");
            assert_eq!(error.kind, "canceled");
            assert_eq!(error.message, "the test harness canceled this test");
            assert_eq!(error.span, Some(span));

            evaluator.cleanup_depth = 1;
            cancellation.force();
            let error = evaluator.stage_checkpoint(span).expect_err("forced cancellation ends cleanup");
            let abort = error.abort.expect("forced shutdown abort");
            assert_eq!(abort.status, 3);
            assert!(abort.force && abort.shutdown);
            assert_eq!(error.span, Some(span));
        });
    }

    #[test]
    fn recorded_signal_retains_shutdown_status_and_allows_normal_cleanup() {
        run_eval(|| {
            let mut evaluator = Evaluator::new(Vec::new());
            let span = Span::new(SourceId::new(0), 31, 39);
            // Exercise the post-snapshot handler without changing process-wide
            // signal atomics while other Rust tests may be running.
            evaluator.service_recorded_signal(libc::SIGTERM, None, span)
                .expect("unhooked primary sets shutdown state");
            let error = evaluator.shutdown_abort(span).expect_err("ordinary work stops");
            let abort = error.abort.expect("shutdown abort");
            assert_eq!(abort.status, 3);
            assert!(!abort.force && abort.shutdown);
            assert_eq!(error.span, Some(span));
            evaluator.cleanup_depth = 1;
            evaluator.shutdown_abort(span).expect("ordinary cleanup continues");
        });
    }
}

#[cfg(test)]
mod coverage_trace_aggregation_tests {
    use super::*;

    #[test]
    fn coverage_aggregates_call_events_by_site() {
        run_eval(|| {
            let source = "pure bump(value: Int) -> Int { value + 1 }\n\
var total = 0\n\
let data = b\"01234567\"\n\
for i in range(300) {\n\
  total += bytes.unpack_be(data.slice(0, 8), 4)?\n\
  total += bump(i)\n\
  let label = f\"{i}\"\n\
  total += label.byte_len()\n\
}\n\
let paired = [1, 2, 3] |> par-map(jobs: 2) { |n| bump(n) }\n\
assert paired == [2, 3, 4]\n\
assert total > 0\n";
            let mut sources = crate::source::SourceMap::new();
            let source_id = sources.add_file("coverage-aggregation.xsh", source);
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let declarations = crate::sema::check::Checker::check_compact_declarations(
                &parsed.arena,
                &sources,
                source_id,
            );
            assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
            let program = Arc::new(
                FullBuilder::build_compact(
                    &parsed.arena,
                    &declarations,
                    source,
                    Arc::new(sources.clone()),
                    source_id,
                )
                .expect("coverage fixture passes IR verification"),
            );
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources)
                .with_coverage_tracing();
            evaluator.indexed_program = Some(Arc::clone(&program));
            for step in 0..program.driver_step_count().unwrap() {
                evaluator
                    .eval_indexed_driver_step(step, Span::at(source_id, 0))
                    .expect("driver step")
                    .expect("driver step evaluates");
            }
            let events = evaluator.take_trace_events();
            let trace_sites = events
                .iter()
                .filter(|event| !matches!(event.kind, TraceKind::CoverageBranch | TraceKind::CoverageStatement))
                .count();
            assert!(
                trace_sites <= 64,
                "coverage retained {trace_sites} trace events for 300 loop iterations"
            );
            let pure_hits: u64 = events.iter().filter_map(|event| {
                if event.kind != TraceKind::PureEnter || event.name.as_deref() != Some("bump") { return None; }
                match &event.payload { TracePayload::Coverage { count, outcome: None } => Some(*count), _ => None }
            }).sum();
            assert_eq!(pure_hits, 303);
            let label_hits: u64 = events
                .iter()
                .filter_map(|event| {
                    if event.kind != TraceKind::CoverageStatement {
                        return None;
                    }
                    let TracePayload::Coverage { count, outcome: None } = &event.payload else {
                        return None;
                    };
                    let text = evaluator.sources.span_text(event.source_span?)?;
                    (text.trim() == "let label = f\"{i}\"").then_some(*count)
                })
                .sum();
            assert_eq!(label_hits, 300);
        });
    }
}

#[cfg(test)]
mod lowered_value_layout_tests {
    use super::{DenseList, LoweredValue};

    #[test]
    fn dense_lists_keep_lowered_values_at_thirty_two_bytes() {
        assert_eq!(std::mem::size_of::<LoweredValue>(), 32);
        assert!(std::mem::size_of::<DenseList>() <= std::mem::size_of::<LoweredValue>());
    }

    #[test]
    fn dense_bools_share_their_bitmap_and_copy_only_on_mutation() {
        let items: Vec<LoweredValue> = (0..64).map(|index| LoweredValue::Bool(index % 2 == 0)).collect();
        let mut dense = DenseList::from_list_items(items).expect("a bool list is dense");
        assert!(matches!(dense, DenseList::Bools(_)));
        assert_eq!(dense.len(), 64);
        assert_eq!(dense.retained_bytes(), 8);
        assert!(dense.has_bool());
        assert!(!dense.has_int());
        assert!(!dense.has_null());
        assert_eq!(dense.get(0), Some(LoweredValue::Bool(true)));
        assert_eq!(dense.get(1), Some(LoweredValue::Bool(false)));
        assert_eq!(dense.get(64), None);

        let snapshot = dense.clone();
        assert!(dense.shares_backing(&snapshot));
        dense.assign(1, &LoweredValue::Bool(true)).unwrap();
        assert!(!dense.shares_backing(&snapshot));
        assert_eq!(snapshot.get(1), Some(LoweredValue::Bool(false)));
        assert_eq!(dense.get(1), Some(LoweredValue::Bool(true)));

        dense.push_scalar(LoweredValue::Bool(true)).unwrap();
        assert_eq!(dense.len(), 65);
        assert_eq!(dense.retained_bytes(), 16);
        assert_eq!(dense.get(64), Some(LoweredValue::Bool(true)));
        assert_eq!(dense.push_scalar(LoweredValue::Int(1)), Err(LoweredValue::Int(1)));
        assert_eq!(dense.assign(0, &LoweredValue::Bool(false)), Ok(()));
        assert_eq!(dense.assign(0, &LoweredValue::Null), Err(()));

        let slice = dense.slice(1, 65);
        assert!(matches!(slice, DenseList::Bools(_)));
        assert_eq!(slice.len(), 64);
        assert_eq!(slice.get(0), Some(LoweredValue::Bool(true)));
        assert_eq!(slice.get(63), Some(LoweredValue::Bool(true)));
        assert_eq!(slice.retained_bytes(), 8);

        assert!(DenseList::from_list_items(vec![LoweredValue::Bool(true), LoweredValue::Int(1)]).is_err());
        assert!(matches!(
            DenseList::from_list_items(vec![LoweredValue::Bool(true); 16]).unwrap(),
            DenseList::Bools(values) if values.len() == 16
        ));
    }
}

#[cfg(test)]
mod shared_tag_value_tests {
    use super::{LoweredTagFields, LoweredTagValue, LoweredValue, Name};
    use std::sync::Arc;

    fn tag(name: &str, fields: Vec<LoweredValue>) -> LoweredValue {
        LoweredValue::Tag(Arc::new(LoweredTagValue {
            type_name: Name::intern("Ast"),
            name: Arc::from(name),
            fields: LoweredTagFields::from_vec(fields),
            wire: None,
        }))
    }

    #[test]
    fn recursive_tag_binding_shares_its_subtree_without_cloning_it() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut node = tag("Atom", vec![LoweredValue::Str(Arc::from("a"))]);
            for _ in 0..400 {
                node = tag("Binary", vec![node, LoweredValue::Int(1)]);
            }
            let (root_pointer, child_pointer) = match &node {
                LoweredValue::Tag(root) => {
                    let LoweredValue::Tag(child) = &root.fields[0] else {
                        unreachable!("left-deep chain child is a tag")
                    };
                    (Arc::as_ptr(root), Arc::as_ptr(child))
                }
                _ => unreachable!("built node is a tag"),
            };
            let bound = node.clone();
            let (original_root, bound_root) = match (&node, &bound) {
                (LoweredValue::Tag(original), LoweredValue::Tag(bound)) => (original, bound),
                _ => unreachable!("bound value is a tag"),
            };
            assert!(Arc::ptr_eq(original_root, bound_root));
            assert_eq!(Arc::as_ptr(bound_root), root_pointer);
            assert_eq!(Arc::strong_count(bound_root), 2);
            let LoweredValue::Tag(bound_child) = &bound_root.fields[0] else {
                unreachable!("bound child is a tag")
            };
            assert_eq!(Arc::as_ptr(bound_child), child_pointer);
            // Cloning the root must not walk the tree: the child keeps one owner.
            assert_eq!(Arc::strong_count(bound_child), 1);
            assert_eq!(node, bound);
        });
    }

    #[test]
    fn mutating_a_bound_tag_subtree_leaves_the_original_unchanged() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let original = tag(
                "Binary",
                vec![tag("Atom", vec![LoweredValue::Int(1)]), LoweredValue::Int(9)],
            );
            let mut bound = original.clone();
            let (LoweredValue::Tag(original_root), LoweredValue::Tag(bound_root)) =
                (&original, &bound)
            else {
                unreachable!("built values are tags")
            };
            assert!(Arc::ptr_eq(original_root, bound_root));
            bound.visit_children_mut(
                &mut |child| {
                    if let LoweredValue::Tag(tag) = child {
                        Arc::make_mut(tag).fields[0] = LoweredValue::Int(2);
                    }
                },
                &mut |_| {},
            );
            let (LoweredValue::Tag(original_root), LoweredValue::Tag(bound_root)) =
                (&original, &bound)
            else {
                unreachable!("built values are tags")
            };
            assert!(!Arc::ptr_eq(original_root, bound_root));
            assert_eq!(
                original_root.fields[0],
                tag("Atom", vec![LoweredValue::Int(1)])
            );
            assert_eq!(
                bound_root.fields[0],
                tag("Atom", vec![LoweredValue::Int(2)])
            );
            assert_eq!(original_root.fields[1], LoweredValue::Int(9));
            assert_eq!(bound_root.fields[1], LoweredValue::Int(9));
        });
    }
}
