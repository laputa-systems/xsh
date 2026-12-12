/-!
The abstract host trace that sections 10 to 14 of the XSH reference are stated
over. A run of a script is observed at its boundary with the host: the
programs it starts and how they end, the signals it receives and forwards,
the directories it enters, the stream stages it runs, and the bytes and exit
status of the run itself. Nothing here models an operating system; a rule of
the language is a predicate on these observations or a function that computes
one of them from the values the program gave.

`formal/corpus/host/` holds observations recorded from the runtime, one case
per line; `scripts/HostTraceCorpus.lean` decodes them into `Observation` and
checks each against the definitions of its section.
-/

namespace Xsh.Host

/-- Bytes as the host sees them: argv items, environment entries, paths, output. -/
abbrev Bytes := List UInt8

/-- The UTF-8 bytes of a text. -/
def utf8 (text : String) : Bytes := text.toUTF8.toList

/-- How a child process ended, as `waitpid` reports it. -/
inductive ChildStatus where
  /-- The child called `exit` with this code. -/
  | exited (code : Nat)
  /-- A signal ended the child. -/
  | signaled (signal : Nat)
  /-- The child never ran: the target could not be found, accessed or executed. -/
  | notExecuted
  deriving DecidableEq, Repr

/-- One environment entry handed to a child, as bytes. -/
structure EnvEntry where
  name : Bytes
  value : Bytes
  deriving DecidableEq, Repr

/-- What XSH asks the host to start: the resolved request of one `run` segment or `spawn`. -/
structure Launch where
  /-- The target as written or spliced (11.1); also what the child sees as `argv[0]`. -/
  target : Bytes
  /-- The vector the child receives, `argv[0]` first. -/
  argv : List Bytes
  cwd : Bytes
  /-- The overlay on the evaluator environment, in the order XSH applies it. -/
  env : List EnvEntry
  deriving DecidableEq, Repr

/-- Events at the boundary between a run and its host, in the order they happen. -/
inductive Event where
  | runStart (launch : Launch)
  /-- A `run` form ended. `error` is the `ProcessError` variant or runtime kind, if any. -/
  | runEnd (status : Option ChildStatus) (error : Option String)
  | spawnStart (handle : Nat) (launch : Launch) (detached : Bool)
  | waitEnd (handle : Option Nat) (status : Option ChildStatus) (error : Option String)
  | spawnCancel (handle : Nat)
  | pipelineEnter (segments : Nat)
  | pipelineSegmentStart (index : Nat) (launch : Launch)
  | pipelineSegmentEnd (index : Nat) (status : Option ChildStatus)
  | pipelineExit (error : Option String)
  | cwdEnter (path : Bytes)
  | cwdExit (path : Bytes)
  | signalReceived (signal : String)
  | signalHookEnter (signal : String)
  | signalHookExit (signal : String)
  | signalForward (signal : String)
  | signalEscalate
  | streamEnter
  | streamExit
  | streamStageEnter (stage : String)
  | streamStageExit (stage : String)
  | runtimeError (kind : String)
  /-- An event of a kind no section reads yet, kept by name. -/
  | other (kind : String)
  deriving DecidableEq, Repr

/-- Everything recorded about one run of one case. -/
structure Observation where
  events : List Event
  stdout : Bytes
  stderr : Bytes
  exitCode : Nat
  /-- The diagnostic codes the run reported, in order, such as `check.argv-conversion`. -/
  diagnostics : List String
  deriving Repr

/-- The launches of a trace, in order: every `run` segment and `spawn`. -/
def launches : List Event → List Launch
  | [] => []
  | .runStart launch :: rest => launch :: launches rest
  | .spawnStart _ launch _ :: rest => launch :: launches rest
  | .pipelineSegmentStart _ launch :: rest => launch :: launches rest
  | _ :: rest => launches rest

theorem launches_append (before after : List Event) :
    launches (before ++ after) = launches before ++ launches after := by
  induction before with
  | nil => rfl
  | cons event rest ih => cases event <;> simp [launches, ih]

end Xsh.Host
