import Xsh.Host.Process

/-!
Sections 11.5 and 11.6 of the reference: capture, pipelines, redirections and
environment overlays.

`Form.captures` is which of the child's streams a form keeps; every other
stream is inherited. A captured buffer may hold `captureLimit` bytes; a
longer one terminates the child and fails with `CaptureLimit`
(`limitFailure`). `decode` is what a capture does with the bytes: `--text`
checks UTF-8 and `--bytes` checks nothing, and neither changes a byte, so
output keeps its trailing newline (`decode_keeps_bytes`). `consume` is what
the consumer of a process stream sees: the rows the child produced, then the
completion check, or a cancel when it stops early.

`pipelineAccepted` is the form rule of a byte pipeline
(`check.pipeline-capture`): only the first segment names a form other than
plain `run` or `run.status`, a capturing head takes plain `run` segments
only, and `run.stream` heads no pipeline. A capturing pipeline captures the
last segment's stdout (`stdoutSegment`) and, for `run.capture`, every
segment's stderr. Whether it fails is 11.2's `unsuccessful`.

`Redirect` is a redirection: an output channel with a mode and a target, or
stdin from a path or exact bytes. `write` is what an output redirection
leaves in its file, `validTarget` which targets are allowed, and `overlay`
the child's environment under `NAME=value` words, which never changes the
evaluator's own.

`formal/corpus/host/cases/processes/` holds the cases the runtime is checked
against (`scripts/HostTrace/Processes.lean`).
-/

namespace Xsh.Host.Process

open Xsh.Host

/-- A child's standard streams. -/
inductive Channel where
  | stdin
  | stdout
  | stderr
  deriving DecidableEq, Repr

/-- The streams a run form captures; the child inherits the others. -/
def Form.captures : Form → List Channel
  | .run | .status => []
  | .text | .bytes | .streamText | .streamBytes => [.stdout]
  | .captureText | .captureBytes => [.stdout, .stderr]

/-- Whether the child inherits a stream from XSH. -/
def Form.inherits (form : Form) (channel : Channel) : Bool :=
  !form.captures.contains channel

/-- The largest captured buffer, in bytes: 16 MiB. -/
def captureLimit : Nat := 16 * 1024 * 1024

/-- The failure a capture ends with when a captured buffer grew to `sizes`. -/
def limitFailure (sizes : List Nat) : Option Failure :=
  if sizes.any (fun size => decide (captureLimit < size)) then some .captureLimit else none

/-- Whether bytes are UTF-8. -/
def validUtf8 (bytes : Bytes) : Bool :=
  (String.fromUTF8? ⟨bytes.toArray⟩).isSome

/-- What a capture does with the bytes it read: `--text` checks UTF-8, `--bytes`
checks nothing. -/
def decode (text : Bool) (bytes : Bytes) : Except Failure Bytes :=
  if text && !validUtf8 bytes then .error .decoding else .ok bytes

/-- A form's decoding: the text forms check UTF-8. -/
def Form.decode (form : Form) (bytes : Bytes) : Except Failure Bytes :=
  Process.decode form.decodesText bytes

/-- What the consumer of a process stream sees. -/
inductive Pull where
  | row (line : Bytes)
  /-- The completion check failed after every row was consumed. -/
  | failed (error : ProcessError)
  | finished
  /-- The consumer stopped early: the child is canceled and reaped. -/
  | canceled
  deriving DecidableEq, Repr

/-- A stream whose child produced `rows` and whose completion check gives
`completion`, consumed to the end (`none`) or for `wanted` rows at most. -/
def consume (rows : List Bytes) (completion : Option ProcessError) : Option Nat → List Pull
  | some wanted =>
    if wanted < rows.length then (rows.take wanted).map .row ++ [.canceled]
    else rows.map .row ++ [completion.elim .finished .failed]
  | none => rows.map .row ++ [completion.elim .finished .failed]

/-- Whether a timed `run.stream` can start: it needs the host to keep child exit
statuses, so it fails with `HostIo` while `SIGCHLD` is ignored or
`SA_NOCLDWAIT` is set. -/
def timedStreamStarts (sigchldIgnored noCldWait : Bool) : Bool :=
  !sigchldIgnored && !noCldWait

/-- The form rule of a byte pipeline, given each segment's form
(`check.pipeline-capture` when it fails). -/
def pipelineAccepted : List Form → Bool
  | [] => false
  | [_] => true
  | head :: rest =>
    !(head == .streamText || head == .streamBytes) &&
      rest.all fun form => if head.capturing then form == .run else form == .run || form == .status

/-- The segment whose stdout a capturing pipeline of `count` segments captures. -/
def stdoutSegment (count : Nat) : Nat := count - 1

/-- Whether a capturing pipeline's head captures every segment's stderr. -/
def Form.capturesEveryStderr (form : Form) : Bool := form.captures.contains .stderr

/-- How an output redirection opens its file. -/
inductive Mode where
  /-- `>`, `2>` -/
  | truncate
  /-- `>>`, `2>>` -/
  | append
  deriving DecidableEq, Repr

/-- Where an output redirection goes. -/
inductive Target where
  | path (bytes : Bytes)
  /-- `>& n` -/
  | fd (n : Int)
  deriving DecidableEq, Repr

/-- Where stdin comes from. A `Str` is a path. -/
inductive Source where
  | path (bytes : Bytes)
  /-- `< $bytes`: sent exactly, with no temporary file; empty bytes close stdin at once. -/
  | bytes (data : Bytes)
  deriving DecidableEq, Repr

inductive Redirect where
  | output (channel : Channel) (mode : Mode) (target : Target)
  | input (source : Source)
  deriving DecidableEq, Repr

/-- Whether a redirection target is allowed: a path without NUL or a
non-negative descriptor. -/
def validTarget : Target → Bool
  | .path bytes => !bytes.contains 0
  | .fd n => decide (0 ≤ n)

/-- What a file holds after a child wrote `written` to it through an output
redirection, when it held `before`. -/
def write (mode : Mode) (before written : Bytes) : Bytes :=
  match mode with
  | .truncate => written
  | .append => before ++ written

/-- What a child reads on stdin from a source, given the files' contents. -/
def stdinOf (files : Bytes → Bytes) : Source → Bytes
  | .path path => files path
  | .bytes data => data

/-- The value of a name in an environment, the last entry winning. -/
def lookupEnv (entries : List EnvEntry) (name : Bytes) : Option Bytes :=
  (entries.reverse.find? (·.name == name)).map (·.value)

/-- The child's environment: the evaluator's with the overlay applied in order.
The evaluator's own environment is not changed. -/
def overlay (parent words : List EnvEntry) : List EnvEntry := parent ++ words

theorem decode_keeps_bytes (text : Bool) (bytes output : Bytes)
    (decoded : decode text bytes = .ok output) : output = bytes := by
  unfold decode at decoded
  split at decoded <;> simp_all

theorem bytes_decodes_nothing (bytes : Bytes) : decode false bytes = .ok bytes := by
  simp [decode]

theorem text_rejects_invalid_utf8 (bytes : Bytes) (invalid : validUtf8 bytes = false) :
    decode true bytes = .error .decoding := by
  simp [decode, invalid]

theorem only_capture_takes_stderr (form : Form) :
    form.captures.contains .stderr = true ↔ form = .captureText ∨ form = .captureBytes := by
  cases form <;> decide

theorem status_forms_capture_nothing (channel : Channel) :
    Form.run.inherits channel = true ∧ Form.status.inherits channel = true := by
  cases channel <;> decide

theorem within_limit_never_fails (sizes : List Nat) (within : ∀ size ∈ sizes, size ≤ captureLimit) :
    limitFailure sizes = none := by
  unfold limitFailure
  have : sizes.any (fun size => decide (captureLimit < size)) = false := by
    rw [List.any_eq_false]
    intro size member
    simpa using within size member
  simp [this]

theorem over_limit_fails (sizes : List Nat) (size : Nat) (member : size ∈ sizes)
    (over : captureLimit < size) : limitFailure sizes = some .captureLimit := by
  unfold limitFailure
  have : sizes.any (fun size => decide (captureLimit < size)) = true :=
    List.any_eq_true.mpr ⟨size, member, by simpa using over⟩
  simp [this]

theorem completion_failure_follows_every_row (rows : List Bytes) (error : ProcessError) :
    consume rows (some error) none = rows.map .row ++ [.failed error] := by
  simp [consume]

theorem early_stop_cancels (rows : List Bytes) (completion : Option ProcessError) (wanted : Nat)
    (early : wanted < rows.length) :
    consume rows completion (some wanted) = (rows.take wanted).map .row ++ [.canceled] := by
  simp [consume, early]

theorem early_stop_never_checks_completion (rows : List Bytes) (error : ProcessError)
    (wanted : Nat) (early : wanted < rows.length) :
    .failed error ∉ consume rows (some error) (some wanted) := by
  simp only [consume, early, ite_true, List.mem_append, List.mem_singleton, reduceCtorEq, or_false]
  intro member
  obtain ⟨_, _, wrong⟩ := List.mem_map.mp member
  cases wrong

theorem stream_never_heads_a_pipeline (rest : List Form) (nonempty : rest ≠ []) :
    pipelineAccepted (.streamText :: rest) = false ∧ pipelineAccepted (.streamBytes :: rest) = false := by
  cases rest with
  | nil => exact absurd rfl nonempty
  | cons _ _ => simp [pipelineAccepted]

theorem capturing_head_takes_plain_run (head : Form) (rest : List Form) (capturing : head.capturing = true)
    (accepted : pipelineAccepted (head :: rest) = true) : ∀ form ∈ rest, form = .run := by
  intro form member
  cases rest with
  | nil => simp at member
  | cons next more =>
    simp only [pipelineAccepted, capturing, Bool.and_eq_true, List.all_eq_true, ite_true] at accepted
    simpa using accepted.2 form member

theorem later_segments_name_run_or_status (head : Form) (rest : List Form)
    (accepted : pipelineAccepted (head :: rest) = true) :
    ∀ form ∈ rest, form = .run ∨ form = .status := by
  intro form member
  cases rest with
  | nil => simp at member
  | cons next more =>
    simp only [pipelineAccepted, Bool.and_eq_true, List.all_eq_true] at accepted
    have := accepted.2 form member
    split at this <;> simp_all

theorem append_keeps_what_was_there (before written : Bytes) :
    (write .append before written).take before.length = before := by
  simp [write]

theorem truncate_keeps_only_the_output (before written : Bytes) :
    write .truncate before written = written := rfl

theorem stdin_bytes_are_exact (files : Bytes → Bytes) (data : Bytes) :
    stdinOf files (.bytes data) = data := rfl

theorem negative_descriptor_is_rejected (n : Int) (negative : n < 0) :
    validTarget (.fd n) = false := by
  simp [validTarget]
  omega

theorem overlay_wins (parent words : List EnvEntry) (name value : Bytes)
    (set : lookupEnv words name = some value) : lookupEnv (overlay parent words) name = some value := by
  unfold lookupEnv overlay at *
  rw [List.reverse_append, List.find?_append]
  cases found : words.reverse.find? (·.name == name) with
  | none => simp [found] at set
  | some entry => simp_all

theorem overlay_keeps_unset_names (parent words : List EnvEntry) (name : Bytes)
    (unset : lookupEnv words name = none) : lookupEnv (overlay parent words) name = lookupEnv parent name := by
  unfold lookupEnv overlay at *
  rw [List.reverse_append, List.find?_append]
  cases found : words.reverse.find? (·.name == name) with
  | none => simp
  | some entry => simp [found] at unset

end Xsh.Host.Process
