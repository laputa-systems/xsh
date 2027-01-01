/-! Generated from `src/trace.rs` and `crates/xsh-registry/src/errors.rs`.
Do not edit: change the Rust definition and run the ignored test
`trace::lean::tests::write_lean_runtime_codes`.

The codes that a script or a trace consumer sees: trace event kinds, process
status kinds, traceback frame kinds, retry stop reasons, error facets and the
built-in error families. Their spellings are data; the wording of messages and
tracebacks is not a contract. `CodeFacts.lean` states facts about them. -/

namespace Xsh.Runtime

/-- The kind of a trace event (`TraceKind`). -/
inductive TraceKind where
  | scriptEnter
  | scriptExit
  | procEnter
  | procExit
  | pureEnter
  | pureExit
  | coreCall
  | coreResult
  | moduleCall
  | moduleResult
  | methodCall
  | methodResult
  | runStart
  | runEnd
  | spawnStart
  | spawnReady
  | waitStart
  | waitEnd
  | spawnCancel
  | netJobAccepted
  | netJobScheduled
  | netTransportStarted
  | netTransportCompleted
  | netJobWait
  | netJobCancel
  | netJobCleanup
  | netJobShutdownCancel
  | netRuntimeFailure
  | pipelineEnter
  | pipelineExit
  | pipelineSegmentStart
  | pipelineSegmentEnd
  | redirectionSetup
  | streamEnter
  | streamExit
  | streamStageEnter
  | streamStageExit
  | streamItemError
  | parallelJobStart
  | parallelJobEnd
  | parallelCancel
  | retryAttempt
  | cwdEnter
  | cwdExit
  | signalReceived
  | signalHookEnter
  | signalHookExit
  | signalForward
  | signalEscalate
  | resultPropagate
  | runtimeError
  | coverageStatement
  | coverageBranch
  deriving DecidableEq, Repr, Inhabited

def TraceKind.all : List TraceKind :=
  [.scriptEnter, .scriptExit, .procEnter, .procExit, .pureEnter, .pureExit, .coreCall, .coreResult, .moduleCall, .moduleResult, .methodCall, .methodResult, .runStart, .runEnd, .spawnStart, .spawnReady, .waitStart, .waitEnd, .spawnCancel, .netJobAccepted, .netJobScheduled, .netTransportStarted, .netTransportCompleted, .netJobWait, .netJobCancel, .netJobCleanup, .netJobShutdownCancel, .netRuntimeFailure, .pipelineEnter, .pipelineExit, .pipelineSegmentStart, .pipelineSegmentEnd, .redirectionSetup, .streamEnter, .streamExit, .streamStageEnter, .streamStageExit, .streamItemError, .parallelJobStart, .parallelJobEnd, .parallelCancel, .retryAttempt, .cwdEnter, .cwdExit, .signalReceived, .signalHookEnter, .signalHookExit, .signalForward, .signalEscalate, .resultPropagate, .runtimeError, .coverageStatement, .coverageBranch]

/-- The spelling of the code. -/
def TraceKind.spelling : TraceKind → String
  | .scriptEnter => "script.enter"
  | .scriptExit => "script.exit"
  | .procEnter => "proc.enter"
  | .procExit => "proc.exit"
  | .pureEnter => "pure.enter"
  | .pureExit => "pure.exit"
  | .coreCall => "core.call"
  | .coreResult => "core.result"
  | .moduleCall => "module.call"
  | .moduleResult => "module.result"
  | .methodCall => "method.call"
  | .methodResult => "method.result"
  | .runStart => "run.start"
  | .runEnd => "run.end"
  | .spawnStart => "spawn.start"
  | .spawnReady => "spawn.ready"
  | .waitStart => "wait.start"
  | .waitEnd => "wait.end"
  | .spawnCancel => "spawn.cancel"
  | .netJobAccepted => "net.job.accepted"
  | .netJobScheduled => "net.job.scheduled"
  | .netTransportStarted => "net.transport.started"
  | .netTransportCompleted => "net.transport.completed"
  | .netJobWait => "net.job.wait"
  | .netJobCancel => "net.job.cancel"
  | .netJobCleanup => "net.job.cleanup"
  | .netJobShutdownCancel => "net.job.shutdown_cancel"
  | .netRuntimeFailure => "net.runtime.failure"
  | .pipelineEnter => "pipeline.enter"
  | .pipelineExit => "pipeline.exit"
  | .pipelineSegmentStart => "pipeline.segment.start"
  | .pipelineSegmentEnd => "pipeline.segment.end"
  | .redirectionSetup => "redirection.setup"
  | .streamEnter => "stream.enter"
  | .streamExit => "stream.exit"
  | .streamStageEnter => "stream.stage.enter"
  | .streamStageExit => "stream.stage.exit"
  | .streamItemError => "stream.item.error"
  | .parallelJobStart => "parallel.job.start"
  | .parallelJobEnd => "parallel.job.end"
  | .parallelCancel => "parallel.cancel"
  | .retryAttempt => "retry.attempt"
  | .cwdEnter => "cwd.enter"
  | .cwdExit => "cwd.exit"
  | .signalReceived => "signal.received"
  | .signalHookEnter => "signal.hook.enter"
  | .signalHookExit => "signal.hook.exit"
  | .signalForward => "signal.forward"
  | .signalEscalate => "signal.escalate"
  | .resultPropagate => "result.propagate"
  | .runtimeError => "runtime.error"
  | .coverageStatement => "coverage.statement"
  | .coverageBranch => "coverage.branch"

/-- How a traced process finished (`TraceStatusKind`). -/
inductive TraceStatusKind where
  | exit
  | signal
  | exec
  deriving DecidableEq, Repr, Inhabited

def TraceStatusKind.all : List TraceStatusKind :=
  [.exit, .signal, .exec]

/-- The spelling of the code. -/
def TraceStatusKind.spelling : TraceStatusKind → String
  | .exit => "exit"
  | .signal => "signal"
  | .exec => "exec"

/-- The kind of function a traceback frame runs (`TracebackFrameKind`). -/
inductive TracebackFrameKind where
  | proc
  | pure
  | stream
  deriving DecidableEq, Repr, Inhabited

def TracebackFrameKind.all : List TracebackFrameKind :=
  [.proc, .pure, .stream]

/-- The spelling of the code. -/
def TracebackFrameKind.spelling : TracebackFrameKind → String
  | .proc => "proc"
  | .pure => "pure"
  | .stream => "stream"

/-- Why a retry region finished after its last attempt (`RetryStopReason`). -/
inductive RetryStopReason where
  | success
  | nonmatching
  | exhausted
  deriving DecidableEq, Repr, Inhabited

def RetryStopReason.all : List RetryStopReason :=
  [.success, .nonmatching, .exhausted]

/-- The spelling of the code. -/
def RetryStopReason.spelling : RetryStopReason → String
  | .success => "success"
  | .nonmatching => "nonmatching"
  | .exhausted => "exhausted"

/-- The built-in error facets that `is Facet` patterns name (`ErrorFacet`). -/
inductive ErrorFacet where
  | notFound
  | permissionDenied
  | nonzeroExit
  | signal
  | timeout
  | canceled
  | captureLimit
  | invalidData
  | hostIo
  | processFailure
  | missingExport
  | mismatchedExport
  | unexpectedExport
  | wouldBlock
  deriving DecidableEq, Repr, Inhabited

def ErrorFacet.all : List ErrorFacet :=
  [.notFound, .permissionDenied, .nonzeroExit, .signal, .timeout, .canceled, .captureLimit, .invalidData, .hostIo, .processFailure, .missingExport, .mismatchedExport, .unexpectedExport, .wouldBlock]

/-- The spelling of the code. -/
def ErrorFacet.spelling : ErrorFacet → String
  | .notFound => "NotFound"
  | .permissionDenied => "PermissionDenied"
  | .nonzeroExit => "NonzeroExit"
  | .signal => "Signal"
  | .timeout => "Timeout"
  | .canceled => "Canceled"
  | .captureLimit => "CaptureLimit"
  | .invalidData => "InvalidData"
  | .hostIo => "HostIo"
  | .processFailure => "ProcessFailure"
  | .missingExport => "MissingExport"
  | .mismatchedExport => "MismatchedExport"
  | .unexpectedExport => "UnexpectedExport"
  | .wouldBlock => "WouldBlock"

/-- The OS error kinds that carry a facet other than `HostIo`; every other
OS error kind carries `HostIo`. The first element is the Rust `io::ErrorKind`. -/
def hostIoFacets : List (String × ErrorFacet) :=
  [("NotFound", .notFound), ("PermissionDenied", .permissionDenied), ("TimedOut", .timeout), ("InvalidData", .invalidData)]

/-- The facets that a failed module contract check raises. -/
def contractCheckFacets : List ErrorFacet :=
  [.missingExport, .mismatchedExport, .unexpectedExport]

/-- The facets added by specific host operations. -/
def hostOperationFacets : List ErrorFacet :=
  [.wouldBlock]

/-- A variant of a built-in error family and the facets it implements. -/
structure ErrorVariant where
  name : String
  facets : List ErrorFacet
  deriving DecidableEq, Repr

/-- A built-in error family: its name, its payload field names and its
variants. -/
structure ErrorFamily where
  name : String
  fields : List String
  variants : List ErrorVariant
  deriving DecidableEq, Repr

/-- The built-in error families. -/
def builtinErrorFamilies : List ErrorFamily := [
  { name := "ProcessError"
    fields := ["message", "status"]
    variants := [
      { name := "NotFound", facets := [.notFound] },
      { name := "PermissionDenied", facets := [.permissionDenied] },
      { name := "NonzeroExit", facets := [.nonzeroExit] },
      { name := "UnexpectedExit", facets := [.processFailure] },
      { name := "Signal", facets := [.signal] },
      { name := "Timeout", facets := [.timeout] },
      { name := "Canceled", facets := [.canceled] },
      { name := "CaptureLimit", facets := [.captureLimit] },
      { name := "InvalidUtf8", facets := [.invalidData] },
      { name := "PipelineFailure", facets := [.processFailure] },
      { name := "ExecFailure", facets := [.processFailure] },
      { name := "Spawn", facets := [.processFailure] },
      { name := "Io", facets := [.hostIo] },
      { name := "Redirection", facets := [.hostIo] },
      { name := "InvalidTarget", facets := [.invalidData] },
      { name := "Unknown", facets := [] }] },
  { name := "NetError"
    fields := ["message", "status"]
    variants := [
      { name := "Hardware", facets := [] },
      { name := "Dns", facets := [] },
      { name := "Connect", facets := [] },
      { name := "ConnectTimeout", facets := [.timeout] },
      { name := "Timeout", facets := [.timeout] },
      { name := "Tls", facets := [] },
      { name := "Certificate", facets := [] },
      { name := "TrustStore", facets := [] },
      { name := "Credentials", facets := [] },
      { name := "EmptyReply", facets := [] },
      { name := "Status", facets := [] },
      { name := "Redirect", facets := [] },
      { name := "Unsupported", facets := [] },
      { name := "Write", facets := [.hostIo] },
      { name := "Io", facets := [] },
      { name := "MalformedHead", facets := [] },
      { name := "HeadTooLarge", facets := [] },
      { name := "MalformedUrl", facets := [] },
      { name := "Other", facets := [] }] },
  { name := "AssertionError"
    fields := ["message"]
    variants := [
      { name := "Failed", facets := [] }] },
  { name := "CodecError"
    fields := ["message", "format", "input_path", "line", "column", "offset", "value_path"]
    variants := [
      { name := "Syntax", facets := [.invalidData] },
      { name := "Encoding", facets := [.invalidData] },
      { name := "Schema", facets := [.invalidData] },
      { name := "UnsupportedFormat", facets := [] },
      { name := "UnsupportedValue", facets := [] },
      { name := "Overflow", facets := [.invalidData] },
      { name := "DuplicateKey", facets := [.invalidData] },
      { name := "Limit", facets := [.captureLimit] },
      { name := "Options", facets := [] }] },
  { name := "ArchiveError"
    fields := ["message", "format", "entry", "offset"]
    variants := [
      { name := "Open", facets := [.notFound, .permissionDenied, .timeout, .invalidData, .hostIo] },
      { name := "Io", facets := [.notFound, .permissionDenied, .timeout, .invalidData, .hostIo] },
      { name := "Corrupt", facets := [.invalidData] },
      { name := "Truncated", facets := [.invalidData] },
      { name := "Unsupported", facets := [] },
      { name := "NeedsSeek", facets := [] },
      { name := "Unsafe", facets := [.invalidData] },
      { name := "Collision", facets := [] },
      { name := "Limit", facets := [.captureLimit] },
      { name := "Canceled", facets := [.canceled] },
      { name := "Options", facets := [] }] },
  { name := "SshError"
    fields := ["message", "certainty"]
    variants := [
      { name := "Options", facets := [.invalidData] },
      { name := "HostKeyMismatch", facets := [] },
      { name := "HostKeyUnknown", facets := [] },
      { name := "HostKeyRevoked", facets := [] },
      { name := "HostKeyInvalid", facets := [] },
      { name := "TrustMaterial", facets := [.invalidData] },
      { name := "Algorithm", facets := [] },
      { name := "Hardware", facets := [] },
      { name := "Key", facets := [.invalidData] },
      { name := "Authentication", facets := [.permissionDenied] },
      { name := "Rejected", facets := [] },
      { name := "Channel", facets := [] },
      { name := "Protocol", facets := [] },
      { name := "Transport", facets := [] },
      { name := "Timeout", facets := [.timeout] },
      { name := "Canceled", facets := [.canceled] },
      { name := "OutputLimit", facets := [.captureLimit] },
      { name := "Unusable", facets := [] },
      { name := "Busy", facets := [] },
      { name := "Session", facets := [] },
      { name := "Local", facets := [.notFound, .permissionDenied, .timeout, .invalidData, .hostIo] },
      { name := "Disabled", facets := [] }] },
  { name := "SqliteError"
    fields := ["message", "operation", "code", "extended_code"]
    variants := [
      { name := "InvalidArgument", facets := [.invalidData] },
      { name := "Closed", facets := [] },
      { name := "Busy", facets := [] },
      { name := "Constraint", facets := [] },
      { name := "Open", facets := [.hostIo] },
      { name := "InvalidData", facets := [.invalidData] },
      { name := "Canceled", facets := [.canceled] },
      { name := "Limit", facets := [.captureLimit] },
      { name := "Engine", facets := [.hostIo] },
      { name := "Newer", facets := [] }] },
  { name := "HvError"
    fields := ["message", "operation", "code"]
    variants := [
      { name := "Denied", facets := [.permissionDenied] },
      { name := "Unsupported", facets := [] },
      { name := "Invalid", facets := [.invalidData] },
      { name := "Busy", facets := [] },
      { name := "Closed", facets := [] },
      { name := "Host", facets := [.hostIo] }] }]

end Xsh.Runtime
