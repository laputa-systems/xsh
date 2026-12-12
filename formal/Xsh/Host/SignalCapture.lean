/-!
Section 12.2 of the reference: evaluator-owned signal capture, the daemon
launcher, and process-group spawning.

**Capture.** `unix.signal_setup(signals)` installs capture for the named
signals (`Capture.setup`) before it unblocks those inherited from a daemon
launcher. It rejects `KILL`, `STOP` and `CHLD` and any number outside
`1..63` with an `invalid-signal` error, and a second active capture with
`unix-signal`. Repeated names count once. `unix.take_signals()` drains the
pending set (`Capture.take`): each captured signal that arrived since the last
drain appears once, in setup order, so distinct kinds are kept and repeats
coalesce. Without capture it returns `Err` with kind `unix-signal`. Capture
restores the previous dispositions and the thread signal mask when the
evaluator ends.

Capture, `unix.daemon_start` and entry-script signal hooks cannot be
combined (`combinable`); daemon-start rejects hooks before it spawns a child
or replaces a handler.

**Daemon start.** `unix.daemon_start(command, signals)` starts a fresh worker
with inherited stdio, the command's environment and cwd, and the existing
process group and session. Until the worker writes a readiness byte to the
inherited `NOTIFY_FD` writer or exits, it forwards captured signals to the
worker. Its result (`DaemonResult`) is `null` only after readiness, which
transfers ownership to the service policy; otherwise it is the worker's
actual exit status. It observes and reaps only its worker, and before
spawning rejects a `CHLD` action that discards child statuses (`ignore` or
`SA_NOCLDWAIT`). A worker duplicates the readiness descriptor with
`unix.duplicate_fd`, closes the inherited original before running commands,
and acknowledges only after its initialization and session changes succeed.

**Process groups.** `unix.spawn_process_group` starts its child in a new
process group of its own; with `new_session: true` it calls `setsid`, so the
child leads a new session and group whose IDs are its PID (`Placement`).
`unix.spawn_with_tty` always starts a new session. Descendants stay in that
session unless they leave it. The process-group spawners reject an ignored
`CHLD` or `SA_NOCLDWAIT` before launch when the command has a CPU limit;
`unix.spawn_logged_process_group` requires retained child status for every
command. Setup keeps exact child identities until success hands the PIDs to
the caller; a setup failure tries to terminate and reap owned children, and a
cleanup failure goes with the primary error.

Signal numbers are Linux's.
-/

namespace Xsh.Host.SignalCapture

/-- Why `unix.signal_setup` refuses a signal: `invalid-signal`. -/
def capturable (number : Nat) : Bool :=
  1 ≤ number && number < 64 && !([9, 19, 17].contains number)

/-- Installed capture: the signals in setup order, each once, and the pending set. -/
structure Capture where
  signals : List Nat
  pending : List Nat := []
  deriving Repr

/-- Add signals to capture in order, each once, or the first one refused. -/
def setupFrom (signals : List Nat) : List Nat → Except Nat (List Nat)
  | [] => .ok signals
  | number :: rest =>
    if capturable number then
      setupFrom (if signals.contains number then signals else signals ++ [number]) rest
    else .error number

/-- `unix.signal_setup`: install capture for these signal numbers, or the first one refused. -/
def Capture.setup (numbers : List Nat) : Except Nat Capture :=
  (setupFrom [] numbers).map fun signals => { signals }

/-- A captured signal arrives. Signals that are not captured do not reach capture. -/
def Capture.arrive (capture : Capture) (number : Nat) : Capture :=
  if capture.signals.contains number then { capture with pending := number :: capture.pending }
  else capture

/-- `unix.take_signals()`: the pending signals in setup order, and capture with nothing pending. -/
def Capture.take (capture : Capture) : List Nat × Capture :=
  (capture.signals.filter capture.pending.contains, { capture with pending := [] })

/-- Whether two of hooks, capture and daemon start may be used in one run. -/
inductive Mechanism where
  | hooks | capture | daemonStart
  deriving DecidableEq, Repr

def combinable (first second : Mechanism) : Bool := first == second

/-- The result of `unix.daemon_start` once it returns `Ok`. -/
inductive DaemonResult where
  /-- The worker signalled readiness; the service policy owns it now. -/
  | ready
  /-- The worker exited before readiness with this status. -/
  | exitedBeforeReady (status : Nat)
  deriving DecidableEq, Repr

/-- `null` exactly after readiness. -/
def DaemonResult.isNull : DaemonResult → Bool
  | .ready => true
  | .exitedBeforeReady _ => false

/-- Where a spawned child's process group and session are. -/
structure Placement where
  pid : Nat
  group : Nat
  session : Nat
  newSession : Bool
  deriving DecidableEq, Repr

/-- `unix.spawn_process_group`: a group of its own, and with `new_session` a
session of its own as well. `session` is the caller's when no new session starts. -/
def spawnProcessGroup (pid callerSession : Nat) (newSession : Bool) : Placement :=
  { pid, group := pid, session := if newSession then pid else callerSession, newSession }

theorem own_group (pid session : Nat) (newSession : Bool) :
    (spawnProcessGroup pid session newSession).group = pid := rfl

theorem new_session_ids_are_pid (pid session : Nat) :
    let placement := spawnProcessGroup pid session true
    placement.group = pid ∧ placement.session = pid ∧ placement.newSession = true :=
  ⟨rfl, rfl, rfl⟩

theorem uncatchable_and_child_not_capturable :
    capturable 9 = false ∧ capturable 19 = false ∧ capturable 17 = false := by decide

theorem setupFrom_ok_iff (signals numbers : List Nat) :
    (∃ result, setupFrom signals numbers = .ok result) ↔ ∀ number ∈ numbers, capturable number := by
  induction numbers generalizing signals with
  | nil => simp [setupFrom]
  | cons number rest ih =>
    simp only [setupFrom]
    split
    · rename_i ok; simp [ih, ok]
    · rename_i refused; simp [refused]

/-- Setup succeeds exactly when every named signal can be captured. -/
theorem setup_ok_iff (numbers : List Nat) :
    (∃ capture, Capture.setup numbers = .ok capture) ↔ ∀ number ∈ numbers, capturable number := by
  rw [← setupFrom_ok_iff [] numbers]
  constructor
  · rintro ⟨capture, h⟩
    unfold Capture.setup at h
    cases hs : setupFrom [] numbers with
    | error e => simp [hs, Except.map] at h
    | ok signals => exact ⟨signals, rfl⟩
  · rintro ⟨signals, h⟩
    exact ⟨{ signals }, by simp [Capture.setup, h, Except.map]⟩

theorem setupFrom_nodup (signals numbers result : List Nat) (nodup : signals.Nodup)
    (h : setupFrom signals numbers = .ok result) : result.Nodup := by
  induction numbers generalizing signals with
  | nil => simp [setupFrom] at h; exact h ▸ nodup
  | cons number rest ih =>
    simp only [setupFrom] at h
    split at h
    · apply ih _ _ h
      split
      · exact nodup
      · rename_i absent
        simp at absent
        exact List.nodup_append.mpr ⟨nodup, by simp, by simp; intro a ha he; exact absent (he ▸ ha)⟩
    · simp at h

/-- Repeated names count once. -/
theorem setup_counts_each_once (numbers : List Nat) (capture : Capture)
    (h : Capture.setup numbers = .ok capture) : capture.signals.Nodup := by
  unfold Capture.setup at h
  cases hs : setupFrom [] numbers with
  | error e => simp [hs, Except.map] at h
  | ok signals =>
    simp [hs, Except.map] at h
    subst h
    exact setupFrom_nodup [] numbers signals .nil hs

theorem take_has_no_repeats (capture : Capture) (nodup : capture.signals.Nodup) :
    (capture.take.1).Nodup :=
  nodup.filter _

theorem take_only_captured (capture : Capture) :
    ∀ number ∈ capture.take.1, number ∈ capture.signals := by
  intro number h
  exact (List.mem_filter.mp h).1

theorem take_drains (capture : Capture) : (capture.take.2.take).1 = [] := by
  simp [Capture.take]

/-- Every captured signal that arrived is drained by the next take. -/
theorem take_keeps_arrivals (capture : Capture) (number : Nat)
    (captured : number ∈ capture.signals) : number ∈ (capture.arrive number).take.1 := by
  simp [Capture.arrive, Capture.take, captured]

theorem only_one_mechanism (first second : Mechanism) (different : first ≠ second) :
    combinable first second = false := by
  simp [combinable, different]

theorem daemon_null_only_after_ready (result : DaemonResult) :
    result.isNull = true ↔ result = .ready := by
  cases result <;> simp [DaemonResult.isNull]

end Xsh.Host.SignalCapture
