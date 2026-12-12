import Xsh.Host.Trace

/-!
Section 10.3 of the reference: `print`, `eprint`, the `io` writers and the
`io` stdin readers.

`print` writes its arguments separated by single spaces plus a newline to
stdout, and `eprint` does the same on stderr (`printBytes`). They take the
displayable scalars of `Shown`: `Str`, `Int`, `UInt`, `Float`, `Duration`,
`Bool`, `Path` and Str-backed enum values, which print as their wire strings.
A `Path` displays its text without normalizing or resolving. Any other value
is a check failure (`check.display-conversion`). Neither needs an effect.

Script stdout and stderr are byte streams. `io.write_stdout` and
`io.write_stderr` write UTF-8 text with no newline; `io.write_stdout_bytes` and
`io.write_stderr_bytes` write bytes exactly. Script output is buffered, and
`xsh` writes the buffered output of a stream out before a child that shares
the stream starts or is waited on, before a `--flush` write (which goes
straight to the inherited stream), at `io.flush_stderr()` and at the end of the
run. `render_is_program_order` proves that each stream then carries the
script's writes and the children's output in program order, whether the
stream is a terminal, a pipe or a file.

The stdin readers share the descriptor's cursor and never read ahead
(`stdinLine_never_reads_ahead`, `Read`): what one reader leaves is what the
next reader, or an inherited child, gets.
-/

namespace Xsh.Host.CommandOutput

open Xsh.Host

/-! ## `print` and `eprint` -/

/-- A displayable value as `print` sees it. -/
inductive Shown where
  | str (text : String)
  | int (value : Int)
  | uint (value : Nat)
  /-- A `Float` or `Duration`, as its display text (`4.4`, `4.9` and `4.2` define
  that text). -/
  | displayed (text : String)
  | bool (value : Bool)
  /-- A `Path`'s text, unnormalized. -/
  | path (text : String)
  /-- A Str-backed enum value: its wire string. -/
  | wire (text : String)
  deriving DecidableEq, Repr

/-- The display text of one value. -/
def Shown.text : Shown → String
  | .str value => value
  | .int value => toString value
  | .uint value => toString value
  | .displayed value => value
  | .bool value => if value then "true" else "false"
  | .path value => value
  | .wire value => value

/-- The bytes `print` or `eprint` writes for its arguments. -/
def printBytes (arguments : List Shown) : Bytes :=
  utf8 (" ".intercalate (arguments.map Shown.text) ++ "\n")

theorem print_nothing_is_newline : printBytes [] = utf8 "\n" := rfl

theorem print_one_value (value : Shown) : printBytes [value] = utf8 (value.text ++ "\n") := by
  simp [printBytes, String.intercalate_singleton]

/-! ## Buffered output and program order -/

/-- The script's two output streams. -/
inductive Stream where
  | stdout
  | stderr
  deriving DecidableEq, Repr

/-- Something that reaches stdout or stderr, in program order. -/
inductive Write where
  /-- A script write: `print`, `eprint` or an `io` writer. With `flush`, the
  write goes straight to the inherited stream (`print --flush`,
  `io.flush_stderr()` after a write). -/
  | script (stream : Stream) (bytes : Bytes) (flush : Bool)
  /-- Output of a child process that shares the stream. -/
  | child (stream : Stream) (bytes : Bytes)
  deriving DecidableEq, Repr

/-- Bytes per stream. -/
structure Streams where
  stdout : Bytes := []
  stderr : Bytes := []
  deriving DecidableEq, Repr

def Streams.get (streams : Streams) : Stream → Bytes
  | .stdout => streams.stdout
  | .stderr => streams.stderr

def Streams.append (streams : Streams) (stream : Stream) (bytes : Bytes) : Streams :=
  match stream with
  | .stdout => { streams with stdout := streams.stdout ++ bytes }
  | .stderr => { streams with stderr := streams.stderr ++ bytes }

/-- What has reached each host stream, and what the script still buffers. -/
structure Buffered where
  written : Streams := {}
  pending : Streams := {}
  deriving DecidableEq, Repr

/-- Write a stream's buffered output out. -/
def Buffered.drain (state : Buffered) (stream : Stream) : Buffered :=
  match stream with
  | .stdout => ⟨state.written.append .stdout state.pending.stdout, { state.pending with stdout := [] }⟩
  | .stderr => ⟨state.written.append .stderr state.pending.stderr, { state.pending with stderr := [] }⟩

/-- One write. A buffered script write waits in `pending`; anything that goes
straight to the host stream first writes that stream's buffer out. -/
def Buffered.step (state : Buffered) : Write → Buffered
  | .script stream bytes false => { state with pending := state.pending.append stream bytes }
  | .script stream bytes true =>
    let drained := state.drain stream
    { drained with written := drained.written.append stream bytes }
  | .child stream bytes =>
    let drained := state.drain stream
    { drained with written := drained.written.append stream bytes }

/-- The bytes each host stream carries when the run ends: every write applied,
then the buffers written out. -/
def render (writes : List Write) : Streams :=
  let final := writes.foldl Buffered.step {}
  ((final.drain .stdout).drain .stderr).written

/-- The bytes of one write on one stream. -/
def Write.on (write : Write) (stream : Stream) : Bytes :=
  match write with
  | .script target bytes _ | .child target bytes => if target = stream then bytes else []

/-- The writes to one stream, concatenated in program order. -/
def programOrder (writes : List Write) (stream : Stream) : Bytes :=
  (writes.map (·.on stream)).flatten

private theorem step_invariant (state : Buffered) (write : Write) (stream : Stream) :
    (state.step write).written.get stream ++ (state.step write).pending.get stream =
      state.written.get stream ++ state.pending.get stream ++ write.on stream := by
  cases write with
  | script target bytes flush =>
    cases flush <;> cases target <;> cases stream <;>
      simp [Buffered.step, Buffered.drain, Streams.append, Streams.get, Write.on]
  | child target bytes =>
    cases target <;> cases stream <;>
      simp [Buffered.step, Buffered.drain, Streams.append, Streams.get, Write.on]

private theorem fold_invariant (writes : List Write) (state : Buffered) (stream : Stream) :
    (writes.foldl Buffered.step state).written.get stream ++
        (writes.foldl Buffered.step state).pending.get stream =
      state.written.get stream ++ state.pending.get stream ++ programOrder writes stream := by
  induction writes generalizing state with
  | nil => simp [programOrder]
  | cons write rest ih =>
    simp only [List.foldl_cons, ih, step_invariant, programOrder, List.map_cons, List.flatten_cons,
      List.append_assoc]

/-- Each stream carries the script's writes and its children's output in
program order. -/
theorem render_is_program_order (writes : List Write) (stream : Stream) :
    (render writes).get stream = programOrder writes stream := by
  have h := fold_invariant writes {} stream
  simp only [Streams.get] at h
  cases stream <;>
    simp [render, Buffered.drain, Streams.append, Streams.get] at h ⊢ <;> exact h

/-- Buffering never moves bytes from one stream to the other. -/
theorem streams_are_separate (writes : List Write) :
    (render writes).stdout = programOrder writes .stdout ∧
      (render writes).stderr = programOrder writes .stderr :=
  ⟨render_is_program_order writes .stdout, render_is_program_order writes .stderr⟩

/-! ## Stdin -/

/-- `io.stdin_read(max_bytes)` on input `input` may return `taken` and leave
`rest`: the count is positive, at most `max_bytes` bytes come back, they are
the next bytes, and only end of input gives an empty result. An invalid count
fails without consuming input. -/
def Read (maxBytes : Nat) (input taken rest : Bytes) : Prop :=
  0 < maxBytes ∧ taken.length ≤ maxBytes ∧ taken ++ rest = input ∧ (taken = [] → input = [])

/-- `io.stdin_line()`: the bytes up to the first LF, without the LF and
without a CR right before it, and the input after the LF. End of input gives
an empty line. Decoding the line as UTF-8 (and failing on invalid UTF-8) is
the caller's step. -/
def stdinLine (input : Bytes) : Bytes × Bytes :=
  let line := input.takeWhile (· != 10)
  match input.dropWhile (· != 10) with
  | [] => (line, [])
  | _ :: rest => (if line.getLast? = some 13 then line.dropLast else line, rest)

/-- What `stdinLine` consumed, with its line ending. -/
def lineConsumed (input : Bytes) : Bytes :=
  let line := input.takeWhile (· != 10)
  match input.dropWhile (· != 10) with
  | [] => line
  | _ :: _ => line ++ [10]

theorem stdinLine_never_reads_ahead (input : Bytes) :
    lineConsumed input ++ (stdinLine input).2 = input := by
  have whole : input.takeWhile (· != 10) ++ input.dropWhile (· != 10) = input :=
    List.takeWhile_append_dropWhile
  unfold lineConsumed stdinLine
  cases hd : input.dropWhile (· != 10) with
  | nil => simpa [hd] using whole
  | cons head rest =>
    have head10 : head = 10 := by
      have := List.head_dropWhile_not (fun b : UInt8 => b != 10) (l := input) (by simp [hd])
      simpa [hd] using this
    subst head10
    simpa [hd] using whole

theorem stdinLine_at_end_of_input : stdinLine [] = ([], []) := rfl

theorem read_never_reads_ahead (maxBytes : Nat) (input taken rest : Bytes)
    (read : Read maxBytes input taken rest) : taken ++ rest = input := read.2.2.1

theorem read_at_most (maxBytes : Nat) (input taken rest : Bytes)
    (read : Read maxBytes input taken rest) : taken.length ≤ maxBytes := read.2.1

/-- Taking the first `maxBytes` bytes is one allowed read. -/
theorem take_is_a_read (maxBytes : Nat) (input : Bytes) (positive : 0 < maxBytes) :
    Read maxBytes input (input.take maxBytes) (input.drop maxBytes) := by
  refine ⟨positive, List.length_take_le _ _, List.take_append_drop _ _, ?_⟩
  intro empty
  cases input with
  | nil => rfl
  | cons head rest =>
    cases maxBytes with
    | zero => omega
    | succ n => simp at empty

end Xsh.Host.CommandOutput
