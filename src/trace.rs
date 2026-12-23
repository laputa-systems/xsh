//! Structured trace events and traceback data for `libxsh` consumers.
//!
//! This is the supported data tier: event identity, relationships, source
//! spans, payloads, statuses, and errors are emitted here. CLI formatting,
//! normalization, terminal tables, and syscall presentation belong to `xsht`.

#![allow(clippy::single_call_fn)]

mod error_causes;
#[cfg(test)]
mod lean;
pub use error_causes::{ERROR_CAUSE_DEPTH_LIMIT, TraceErrorDetail};

use crate::source::{SourceMap, Span};
use crate::symbol::NameText;
use std::fmt::Write as _;

/// Structured trace and traceback data exposed by `libxsh`.
///
/// Trace renderers and syscall presentation are owned by `xsht`.
pub mod model {
    pub use super::{
        TraceArg, TraceEnv, TraceError, TraceErrorDetail, TraceEvent, TraceKind, TracePayload,
        TraceStatus, TraceStatusKind, TraceTiming, Traceback, TracebackFrame, TracebackFrameKind,
        TracebackName, TracebackRenderer,
    };
}

/// Defines a code enum: its variants, `ALL` in declaration order, and the
/// spelling that `as_str` gives each variant.
///
/// These spellings are what trace consumers read. `trace::lean` renders them
/// into `formal/Xsh/Runtime/Codes.lean`, and a test fails when that file
/// differs, so one table states each code.
macro_rules! code_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $($variant:ident => $spelling:literal,)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        $vis enum $name {
            $($variant,)+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The spelling of the code in trace output.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $spelling,)+
                }
            }
        }
    };
}

/// One node of the runtime graph that tracing records.
///
/// An event has an id, a parent id, a depth, a kind, a source span when one
/// is available, a name and timing. Argv, environment overlays and statuses
/// are structured fields, never reconstructed shell strings. Network events
/// carry only ids, timing, status, sizes and error kinds, never bodies,
/// headers, queries or credentials. Trace output is separate from script
/// stdout. This describes the current data; the event set and the payload
/// fields are not a language contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceEvent {
    pub event_id: u64,
    pub parent_event_id: Option<u64>,
    pub depth: u32,
    pub kind: TraceKind,
    pub source_span: Option<Span>,
    pub definition_span: Option<Span>,
    pub name: Option<String>,
    pub api_id: Option<String>,
    pub timing: TraceTiming,
    pub payload: TracePayload,
}

impl TraceEvent {
    pub fn new(event_id: u64, kind: TraceKind) -> Self {
        Self {
            event_id,
            parent_event_id: None,
            depth: 0,
            kind,
            source_span: None,
            definition_span: None,
            name: None,
            api_id: None,
            timing: TraceTiming::default(),
            payload: TracePayload::None,
        }
    }

    pub fn with_parent(mut self, parent_event_id: u64, depth: u32) -> Self {
        self.parent_event_id = Some(parent_event_id);
        self.depth = depth;
        self
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.source_span = Some(span);
        self
    }

    pub fn with_definition_span(mut self, span: Span) -> Self {
        self.definition_span = Some(span);
        self
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn with_api_id(mut self, api_id: impl Into<String>) -> Self {
        self.api_id = Some(api_id.into());
        self
    }

    pub fn with_timing(mut self, timing: TraceTiming) -> Self {
        self.timing = timing;
        self
    }

    pub fn with_payload(mut self, payload: TracePayload) -> Self {
        self.payload = payload;
        self
    }
}

code_enum! {
    /// The kind of a trace event.
    ///
    /// The kinds cover script, `proc` and `pure` entry and exit, core, module
    /// and method calls, `run` start and end, spawn, wait and cancel (with
    /// handle ids), network jobs, pipelines and redirections, `cwd` scopes,
    /// stream stages and parallel jobs, retry attempts, signal receipt, hooks,
    /// forwarding and escalation, result propagation, runtime errors and
    /// coverage counts.
    #[derive(Hash)]
    pub enum TraceKind {
        ScriptEnter => "script.enter",
        ScriptExit => "script.exit",
        ProcEnter => "proc.enter",
        ProcExit => "proc.exit",
        PureEnter => "pure.enter",
        PureExit => "pure.exit",
        CoreCall => "core.call",
        CoreResult => "core.result",
        ModuleCall => "module.call",
        ModuleResult => "module.result",
        MethodCall => "method.call",
        MethodResult => "method.result",
        RunStart => "run.start",
        RunEnd => "run.end",
        SpawnStart => "spawn.start",
        SpawnReady => "spawn.ready",
        WaitStart => "wait.start",
        WaitEnd => "wait.end",
        SpawnCancel => "spawn.cancel",
        NetJobAccepted => "net.job.accepted",
        NetJobScheduled => "net.job.scheduled",
        NetTransportStarted => "net.transport.started",
        NetTransportCompleted => "net.transport.completed",
        NetJobWait => "net.job.wait",
        NetJobCancel => "net.job.cancel",
        NetJobCleanup => "net.job.cleanup",
        NetJobShutdownCancel => "net.job.shutdown_cancel",
        NetRuntimeFailure => "net.runtime.failure",
        PipelineEnter => "pipeline.enter",
        PipelineExit => "pipeline.exit",
        PipelineSegmentStart => "pipeline.segment.start",
        PipelineSegmentEnd => "pipeline.segment.end",
        RedirectionSetup => "redirection.setup",
        StreamEnter => "stream.enter",
        StreamExit => "stream.exit",
        StreamStageEnter => "stream.stage.enter",
        StreamStageExit => "stream.stage.exit",
        StreamItemError => "stream.item.error",
        ParallelJobStart => "parallel.job.start",
        ParallelJobEnd => "parallel.job.end",
        ParallelCancel => "parallel.cancel",
        RetryAttempt => "retry.attempt",
        CwdEnter => "cwd.enter",
        CwdExit => "cwd.exit",
        SignalReceived => "signal.received",
        SignalHookEnter => "signal.hook.enter",
        SignalHookExit => "signal.hook.exit",
        SignalForward => "signal.forward",
        SignalEscalate => "signal.escalate",
        ResultPropagate => "result.propagate",
        RuntimeError => "runtime.error",
        CoverageStatement => "coverage.statement",
        CoverageBranch => "coverage.branch",
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TraceTiming {
    pub start_time_us: Option<u64>,
    pub duration_us: Option<u64>,
}

impl TraceTiming {
    pub const fn new(start_time_us: Option<u64>, duration_us: Option<u64>) -> Self {
        Self {
            start_time_us,
            duration_us,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TracePayload {
    None,
    Coverage { count: u64, outcome: Option<String> },
    Core {
        argv: Vec<TraceArg>,
    },
    RunStart {
        target: TraceArg,
        argv: Vec<TraceArg>,
        cwd: TraceArg,
        env: Vec<TraceEnv>,
    },
    RunEnd {
        pid: Option<u32>,
        status: Option<TraceStatus>,
        error: Option<TraceError>,
    },
    SpawnStart {
        handle_id: Option<u64>,
        target: TraceArg,
        argv: Vec<TraceArg>,
        cwd: TraceArg,
        env: Vec<TraceEnv>,
        detached: bool,
    },
    SpawnReady {
        handle_id: u64,
        pid: Option<u32>,
    },
    WaitStart {
        handle_ids: Vec<u64>,
    },
    WaitEnd {
        handle_id: Option<u64>,
        pid: Option<u32>,
        status: Option<TraceStatus>,
        error: Option<TraceError>,
    },
    SpawnCancel {
        handle_id: u64,
        pid: Option<u32>,
        signal: String,
        kill_after_ms: u64,
        error: Option<TraceError>,
    },
    NetJob {
        job_id: u64,
        reserved_response_bytes: u64,
        completed_response_bytes: usize,
        accepted_at_us: Option<u64>,
        transport_started_at_us: Option<u64>,
        completed_at_us: Option<u64>,
        queue_duration_us: Option<u64>,
        transport_duration_us: Option<u64>,
        status: Option<i64>,
        terminal_error_kind: Option<String>,
        error: Option<TraceError>,
    },
    PipelineEnd {
        status: Option<TraceStatus>,
        error: Option<TraceError>,
    },
    PipelineSegmentStart {
        index: usize,
        target: TraceArg,
        argv: Vec<TraceArg>,
        cwd: TraceArg,
        env: Vec<TraceEnv>,
    },
    PipelineSegmentEnd {
        index: usize,
        pid: Option<u32>,
        status: Option<TraceStatus>,
        error: Option<TraceError>,
    },
    Redirection {
        op: String,
        target: Option<TraceArg>,
        fd: Option<i32>,
        error: Option<TraceError>,
    },
    StreamStage {
        stage: String,
        item_count: Option<usize>,
        error: Option<TraceError>,
    },
    StreamItem {
        stage: String,
        item_index: usize,
        error: Option<TraceError>,
    },
    ParallelJob {
        stage: String,
        item_index: usize,
        error: Option<TraceError>,
    },
    RetryAttempt {
        attempt: usize,
        max_attempts: usize,
        next_delay_ms: Option<u64>,
        error: Option<TraceError>,
        selected: Option<bool>,
        stop_reason: Option<RetryStopReason>,
    },
    Cwd {
        previous: TraceArg,
        current: TraceArg,
    },
    Signal {
        signal_name: String,
        signal_number: i32,
        phase: String,
        matching_hook: bool,
        forwarded: bool,
        pre_cancel_ms: Option<u64>,
        escalation_signal_name: Option<String>,
        escalation_signal_number: Option<i32>,
        hook_error: Option<TraceError>,
    },
    ResultPropagate {
        error_kind: String,
        error: Option<TraceError>,
    },
    RuntimeError {
        error: TraceError,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceArg {
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceEnv {
    pub name: TraceArg,
    pub value: TraceArg,
}

impl TraceArg {
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
        }
    }

    pub fn text(text: impl AsRef<str>) -> Self {
        Self {
            bytes: text.as_ref().as_bytes().to_vec(),
        }
    }

    pub fn quoted(&self) -> String {
        quote_bytes(&self.bytes)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceStatus {
    pub success: bool,
    pub kind: TraceStatusKind,
    pub code: Option<i32>,
}

code_enum! {
    /// How a process finished: it exited, a signal ended it, or it could not
    /// be executed.
    pub enum TraceStatusKind {
        Exit => "exit",
        Signal => "signal",
        Exec => "exec",
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceError {
    pub kind: String,
    pub message: String,
    pub detail: Option<TraceErrorDetail>,
    pub causes: Vec<TraceErrorDetail>,
    pub causes_truncated: bool,
}

impl TraceError {
    pub fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            detail: None,
            causes: Vec::new(),
            causes_truncated: false,
        }
    }
}

/// The report of a runtime failure or a top-level `Err`.
///
/// It holds the failing span, the error with its context and cause chain,
/// the user call path with call sites, the runtime executable and, for a
/// process failure, the structured status. Internal operation names stay in
/// structured traces. A traceback describes only the failure it reports.
///
/// The failing span is the form that propagates: the `?` with its operand, a
/// propagating condition, an `as` conversion, a propagating statement, or the
/// deferred call that failed. It lies in the function that holds the form,
/// and the call that reached that function is the last frame. An error that
/// a function returns with `return Err(...)` or `fail` has propagated nowhere
/// yet, so its traceback starts at the caller's form.
///
/// An `Err` that each caller propagates again directly with `?` keeps the
/// span and call path of the `?` that first propagated it. Once a caller
/// handles the `Err` instead (matches, binds or tests it, takes the fallback
/// of `??`, or matches it in a value `match`), the next statement, call or
/// `?` operand discards that record, and a later failure reports its own
/// span and call path. A record is kept only for the error it was made for:
/// an `Err` that replaces a handled one inside the same operand or statement,
/// as in `(f() ?? Err(other))?`, starts its traceback at the `?` that
/// propagates it, even when the two errors have the same kind and message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Traceback {
    pub failing_span: Option<Span>,
    pub exe_path: String,
    pub operation_kind: String,
    pub error: TraceError,
    pub frames: Vec<TracebackFrame>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TracebackFrame {
    pub kind: TracebackFrameKind,
    pub name: TracebackName,
    pub definition_span: Option<Span>,
    pub call_span: Option<Span>,
}

/// How a traceback frame names the function it is running.
///
/// A call is far more common than a traceback, so the frame keeps the function's
/// symbol handles and renders the display name only when a traceback is built or
/// printed; storing a `String` here would allocate on every call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TracebackName {
    /// A program function: a qualified name when it was called qualified. The
    /// text handles are captured while the call runs, because a symbol's text is
    /// only available while it is still interned, and rendering them costs
    /// nothing until a traceback asks for the display name.
    Function {
        module: Option<NameText>,
        name: NameText,
    },
    /// A name that is not a program function (a host callback, an applet).
    Rendered(String),
}

impl TracebackName {
    /// The display name, rendered the way the runtime spells functions.
    pub fn text(&self) -> String {
        match self {
            Self::Function {
                module: Some(module),
                name,
            } => format!("{module}.{name}"),
            Self::Function { module: None, name } => name.to_string(),
            Self::Rendered(text) => text.clone(),
        }
    }
}

code_enum! {
    /// The kind of function a traceback frame runs.
    pub enum TracebackFrameKind {
        Proc => "proc",
        Pure => "pure",
        Stream => "stream",
    }
}

/// Renders a [`Traceback`] as the text a failed script prints on stderr.
///
/// The first line starts with `err:`. A process exit failure gives a compact
/// summary such as ``err: `tar` exited 1``; other failures keep their error
/// variant and message. The runtime executable follows, then the cause
/// chain, the failing span and the call path. Child output keeps its normal
/// streaming and redirection. The wording is not a contract.
#[derive(Clone, Debug, Default)]
pub struct TracebackRenderer;

impl TracebackRenderer {
    pub fn new() -> Self {
        Self
    }

    pub fn render(&self, traceback: &Traceback, sources: &SourceMap) -> String {
        let mut output = String::new();
        output.push_str("err: ");
        if let Some(detail) = &traceback.error.detail {
            render_error_detail(detail, sources, &mut output);
        } else if matches!(
            traceback.error.kind.as_str(),
            "nonzero-exit" | "unexpected-exit" | "pipeline-failure"
        ) {
            output.push_str(&traceback.error.message.replacen(
                " exited with status ",
                " exited ",
                1,
            ));
        } else {
            output.push_str(&traceback.error.kind);
            if !traceback.error.message.is_empty()
                && traceback.error.message != traceback.error.kind
            {
                output.push_str(": ");
                output.push_str(&traceback.error.message);
            }
        }
        output.push('\n');
        if !traceback.exe_path.is_empty() {
            output.push_str("executable: ");
            output.push_str(&traceback.exe_path);
            output.push('\n');
        }
        for cause in &traceback.error.causes {
            output.push_str("caused by: ");
            render_error_detail(cause, sources, &mut output);
            output.push('\n');
        }
        if traceback.error.causes_truncated {
            output.push_str("cause chain truncated\n");
        }

        if let Some(span) = traceback.failing_span {
            output.push_str("at ");
            render_span_text(span, sources, &mut output);
            output.push('\n');
        }

        if !traceback.frames.is_empty() {
            output.push_str("call path:\n");
            for (index, frame) in traceback.frames.iter().enumerate() {
                let _ = write!(
                    output,
                    "  {}. {} {}",
                    index + 1,
                    frame.kind.as_str(),
                    frame.name.text()
                );
                if let Some(span) = frame.call_span.or(frame.definition_span) {
                    output.push_str(" at ");
                    render_span_text(span, sources, &mut output);
                }
                output.push('\n');
            }
        }

        output
    }
}

fn quote_error_text(text: &str) -> String {
    format!("{text:?}")
}

fn render_error_detail(detail: &TraceErrorDetail, sources: &SourceMap, output: &mut String) {
    let _ = write!(
        output,
        "{}.{}: {}",
        detail.family.escape_default(),
        detail.variant.escape_default(),
        quote_error_text(&detail.message)
    );
    if let Some(status) = &detail.status {
        let _ = write!(output, " [{}", status.kind.as_str());
        if let Some(code) = status.code {
            let _ = write!(output, " {code}");
        }
        output.push(']');
    }
    if let Some(span) = detail.span {
        output.push_str(" at ");
        render_error_span(span, sources, output);
    }
    for context in &detail.contexts {
        let _ = write!(output, " context {}", quote_error_text(&context.kind));
        if let Some(message) = &context.message {
            let _ = write!(output, ": {}", quote_error_text(message));
        }
        if let Some(span) = context.span {
            output.push_str(" at ");
            render_error_span(span, sources, output);
        }
    }
}

fn render_error_span(span: Span, sources: &SourceMap, output: &mut String) {
    let mut location = String::new();
    render_span_text(span, sources, &mut location);
    let mut characters = location.chars();
    let mut location: String = characters.by_ref().take(4096).collect();
    if characters.next().is_some() {
        location.push('…');
    }
    output.push_str(&quote_error_text(&location));
}

fn render_span_text(span: Span, sources: &SourceMap, output: &mut String) {
    let Some(start) = sources.location(span.source_id, span.start()) else {
        let _ = write!(
            output,
            "<source:{}:{}..{}>",
            span.source_id.raw(),
            span.start(),
            span.end()
        );
        return;
    };
    let Some(end) = sources.location(span.source_id, span.end()) else {
        let _ = write!(output, "{}:{}:{}", start.file, start.line, start.column);
        return;
    };
    let _ = write!(
        output,
        "{}:{}:{}-{}:{}",
        start.file, start.line, start.column, end.line, end.column
    );
}
fn quote_bytes(bytes: &[u8]) -> String {
    let mut output = String::from("b\"");
    for &byte in bytes {
        match byte {
            b'\\' => output.push_str("\\\\"),
            b'"' => output.push_str("\\\""),
            b'\n' => output.push_str("\\n"),
            b'\r' => output.push_str("\\r"),
            b'\t' => output.push_str("\\t"),
            0x20..=0x7e => output.push(byte as char),
            _ => {
                let _ = write!(output, "\\x{byte:02x}");
            }
        }
    }
    output.push('"');
    output
}

code_enum! {
    /// Why a retry region finished after its most recent attempt.
    pub enum RetryStopReason {
        Success => "success",
        Nonmatching => "nonmatching",
        Exhausted => "exhausted",
    }
}
