import Xsh.Effects.Lexical

/-!
The API-to-effect table: the effects that a standard-library call
`module.function(...)` and a method call require of their caller. This module
is the definition. `scripts/ExportEffects.lean` writes the Rust copy,
`src/syntax/effects/table.rs`, which the checker reads, and the Cargo test
`syntax::effects::tests::rust_effect_table_is_generated_from_the_lean_definition`
renders that copy back to Lean and fails when it differs from the rows here.

A module call takes the effects of the first row that applies to it, and none
when no row applies. A row lists modules, the functions it covers (all of
them, or the named ones), and whether it holds only when the program is
checked for Linux. A pure registry overload requires nothing whatever the
row says; the registry, not this table, records purity.

Raw descriptors and address families do not prove that a socket stays local,
so the generic socket and descriptor calls of `linux` and `unix` require both
`process` and `net`. Dedicated netlink operations stay `process` only.

A method call takes the effects of the first method row whose receivers
include the receiver; a row marked impure only applies to an impure method.
A `Path` method that is not pure reaches the filesystem, and that is the only
way a `Path` method is impure.

The requirements are checked with the lexical permission model of
`Xsh.Effects.Lexical`. The table is a static claim of the checker: it does
not sandbox a host operation.
-/

namespace Xsh.Semantics.Effects.Api

open Xsh.Syntax Xsh.Semantics.Effects

/-- The host a program is checked for. A few rows hold only on Linux. -/
inductive Platform where
  | linux
  | other
  deriving DecidableEq, Repr

/-- The functions of a module that a row covers. -/
inductive Functions where
  | any
  | named (names : List String)
  deriving DecidableEq, Repr

/-- One row of the module-call table. -/
structure ModuleCallRow where
  modules : List String
  functions : Functions
  linuxOnly : Bool
  effects : EffectSet
  deriving DecidableEq

/-- The receivers of method calls, in the order of the registry's
`MethodReceiver`. -/
inductive MethodReceiver where
  | pathConstructor
  | result
  | envPathList
  | path
  | int
  | float
  | list
  | map
  | record
  | stream
  | str
  | bytes
  | status
  | digest
  | fsTree
  | regex
  | processHandle
  | netJob
  | fsRoot
  | nonEmpty
  | relPath
  | set
  | sqliteDb
  | tcpListener
  | tcpConnection
  | udpSocket
  | httpStream
  deriving DecidableEq, Repr

/-- One row of the method-call table. -/
structure MethodRow where
  receivers : List MethodReceiver
  impureOnly : Bool
  effects : EffectSet
  deriving DecidableEq

def moduleCallRows : List ModuleCallRow := [
  { modules := ["fs", "sqlite", "archive", "compression", "fat", "diff", "elf", "patch", "user", "group", "module"],
    functions := .any, linuxOnly := false, effects := [.fs] },
  { modules := ["bytes"],
    functions := .named ["resize", "read_at", "write_at", "zero_at", "copy", "copy_file"],
    linuxOnly := false, effects := [.fs] },
  { modules := ["io"], functions := .any, linuxOnly := false, effects := [.io] },
  { modules := ["tui"], functions := .named ["read_secret"], linuxOnly := false, effects := [.io] },
  { modules := ["net"], functions := .named ["validate_root_bundle", "parse_request_head"], linuxOnly := false, effects := [] },
  { modules := ["net", "dns"], functions := .any, linuxOnly := false, effects := [.net] },
  { modules := ["env", "random"], functions := .any, linuxOnly := false, effects := [.env] },
  { modules := ["error"], functions := .any, linuxOnly := false, effects := [.error] },
  { modules := ["time"], functions := .named ["millis", "seconds"], linuxOnly := false, effects := [] },
  { modules := ["time"], functions := .any, linuxOnly := false, effects := [.time] },
  { modules := ["system"],
    functions := .named ["parse_long_double", "format_long_double", "long_double_precision"],
    linuxOnly := false, effects := [] },
  { modules := ["system"], functions := .any, linuxOnly := false, effects := [.env] },
  { modules := ["applet"], functions := .any, linuxOnly := false, effects := [.process] },
  { modules := ["process", "unix", "linux"], functions := .named ["command_argv", "argv_words"],
    linuxOnly := false, effects := [] },
  { modules := ["linux"], functions := .named ["sample"], linuxOnly := false, effects := [.fs] },
  { modules := ["unix"], functions := .named ["uptime_seconds"], linuxOnly := true, effects := [.fs] },
  { modules := ["linux"],
    functions := .named ["socket", "connect", "bind", "listen", "accept", "sendto", "recvfrom", "link_up",
      "link_down", "set_ipv4_address", "flush_ipv4_addresses", "add_default_ipv4_route",
      "del_default_ipv4_route"],
    linuxOnly := false, effects := [.process, .net] },
  { modules := ["unix"], functions := .named ["connect_stream", "read_fd", "write_fd", "write_all_fd", "notify_ready", "poll_fds"],
    linuxOnly := false, effects := [.process, .net] },
  { modules := ["process", "unix", "linux"], functions := .any, linuxOnly := false, effects := [.process] },
  { modules := ["codec"], functions := .named ["read", "read_as", "read_all", "write"], linuxOnly := false,
    effects := [.fs] },
  { modules := ["json", "yaml", "toml", "ini", "csv"], functions := .named ["read", "write"], linuxOnly := false,
    effects := [.fs] },
  { modules := ["mime"], functions := .named ["lookup_ext", "lookup_path"], linuxOnly := false, effects := [.fs] },
  { modules := ["path"], functions := .named ["resolve"], linuxOnly := false, effects := [.fs] },
  { modules := ["hash"], functions := .named ["verify_file"], linuxOnly := false, effects := [.fs] }
]

def methodRows : List MethodRow := [
  { receivers := [.path], impureOnly := true, effects := [.fs] },
  { receivers := [.envPathList], impureOnly := false, effects := [.env] },
  { receivers := [.processHandle], impureOnly := false, effects := [.process] },
  { receivers := [.netJob, .tcpListener, .tcpConnection, .udpSocket, .httpStream], impureOnly := false, effects := [.net] },
  { receivers := [.fsRoot, .sqliteDb], impureOnly := false, effects := [.fs] }
]

/-- Whether a row's function list covers `function`. -/
def Functions.covers : Functions → String → Bool
  | .any, _ => true
  | .named names, function => names.contains function

/-- Whether a module-call row applies to `module.function` on `platform`. -/
def ModuleCallRow.applies (row : ModuleCallRow) (platform : Platform) (module function : String) : Bool :=
  row.modules.contains module && row.functions.covers function &&
    (!row.linuxOnly || platform == .linux)

/-- The effects of the first row of `rows` that applies, or none. -/
def firstModuleCallEffects (rows : List ModuleCallRow) (platform : Platform)
    (module function : String) : EffectSet :=
  match rows.find? (·.applies platform module function) with
  | some row => row.effects
  | none => []

/-- The effects a call of `module.function` requires on `platform`. -/
def moduleCallEffects (platform : Platform) (module function : String) : EffectSet :=
  firstModuleCallEffects moduleCallRows platform module function

/-- Whether a method row applies to a method of `receiver` that is `pure` or not. -/
def MethodRow.applies (row : MethodRow) (receiver : MethodReceiver) (pure : Bool) : Bool :=
  row.receivers.contains receiver && (!row.impureOnly || !pure)

/-- The effects a method call on `receiver` requires. -/
def methodEffects (receiver : MethodReceiver) (pure : Bool) : EffectSet :=
  match methodRows.find? (·.applies receiver pure) with
  | some row => row.effects
  | none => []

/-- Attach a supplied lexical source label to each requirement of a call. -/
def obligationsFor (required : EffectSet) (source : Expr) : List EffectObligation :=
  required.map fun effect => ⟨source, effect⟩

/-- Whether a lexical context permits every requirement of `module.function`. -/
def permitsModuleCall (platform : Platform) (context : LexicalContext) (source : Expr)
    (module function : String) : Prop :=
  permitsObligations context (obligationsFor (moduleCallEffects platform module function) source)

private def ioBoundContext : LexicalContext :=
  ⟨[.io], []⟩

private def withoutNetContext : LexicalContext :=
  ⟨[.io], [.net]⟩

private def fileSystemBoundContext : LexicalContext :=
  ⟨[.fs], []⟩

private def processBoundContext : LexicalContext :=
  ⟨[.process], []⟩

/-- A deliberate mutation: the table with filesystem reads charged to `process`. -/
def rowsWithFsAsProcess : List ModuleCallRow :=
  moduleCallRows.map fun row =>
    if row.modules.contains "fs" then { row with effects := [.process] } else row

/-- A deliberate mutation: the table without `net` on the Linux socket calls. -/
def rowsWithoutSocketNet : List ModuleCallRow :=
  moduleCallRows.map fun row =>
    if row.modules == ["linux"] && row.effects == [.process, .net] then { row with effects := [.process] } else row

theorem file_read_requires_filesystem (platform : Platform) :
    moduleCallEffects platform "fs" "read_text" = [.fs] := by
  cases platform <;> decide +kernel

theorem run_requires_process (platform : Platform) :
    moduleCallEffects platform "process" "run" = [.process] := by
  cases platform <;> decide +kernel

theorem time_now_requires_time (platform : Platform) :
    moduleCallEffects platform "time" "now" = [.time] ∧
      moduleCallEffects platform "time" "seconds" = [] := by
  cases platform <;> decide +kernel

theorem socket_connect_requires_process_and_network (platform : Platform) :
    moduleCallEffects platform "linux" "connect" = [.process, .net] ∧
      moduleCallEffects platform "unix" "connect_stream" = [.process, .net] ∧
      moduleCallEffects platform "linux" "link_up" = [.process, .net] := by
  cases platform <;> decide +kernel

theorem print_requires_no_effects (platform : Platform) :
    moduleCallEffects platform "json" "encode" = [] ∧
      moduleCallEffects platform "process" "command_argv" = [] ∧
      moduleCallEffects platform "net" "validate_root_bundle" = [] ∧
      moduleCallEffects platform "strings" "trim" = [] := by
  cases platform <;> decide +kernel

/-- The rows that the old prose table of SPEC 9.6 left out or stated wrongly. -/
theorem host_reading_modules_require_filesystem (platform : Platform) :
    moduleCallEffects platform "random" "int" = [.env] ∧
      moduleCallEffects platform "sqlite" "open" = [.fs] ∧
      moduleCallEffects platform "compression" "gzip" = [.fs] ∧
      moduleCallEffects platform "fat" "read" = [.fs] ∧
      moduleCallEffects platform "elf" "read" = [.fs] ∧
      moduleCallEffects platform "codec" "read_as" = [.fs] ∧
      moduleCallEffects platform "codec" "decode" = [] ∧
      moduleCallEffects platform "yaml" "write" = [.fs] ∧
      moduleCallEffects platform "yaml" "parse" = [] ∧
      moduleCallEffects platform "mime" "lookup_path" = [.fs] ∧
      moduleCallEffects platform "mime" "lookup" = [] ∧
      moduleCallEffects platform "path" "resolve" = [.fs] ∧
      moduleCallEffects platform "hash" "verify_file" = [.fs] ∧
      moduleCallEffects platform "hash" "sha256" = [] := by
  cases platform <;> decide +kernel

/-- `unix.uptime_seconds` reads the filesystem only when checked for Linux. -/
theorem uptime_depends_on_the_platform :
    moduleCallEffects .linux "unix" "uptime_seconds" = [.fs] ∧
      moduleCallEffects .other "unix" "uptime_seconds" = [.process] ∧
      moduleCallEffects .other "linux" "sample" = [.fs] := by
  decide +kernel

theorem file_backed_bytes_require_filesystem (platform : Platform) :
    moduleCallEffects platform "bytes" "write_at" = [.fs] ∧
      moduleCallEffects platform "bytes" "concat" = [] ∧
      moduleCallEffects platform "tui" "read_secret" = [.io] ∧
      moduleCallEffects platform "tui" "clear" = [] := by
  cases platform <;> decide +kernel

theorem method_effects_follow_the_receiver :
    methodEffects .path false = [.fs] ∧ methodEffects .path true = [] ∧
      methodEffects .relPath false = [] ∧ methodEffects .envPathList true = [.env] ∧
      methodEffects .processHandle true = [.process] ∧ methodEffects .netJob false = [.net] ∧
      methodEffects .fsRoot true = [.fs] ∧ methodEffects .sqliteDb false = [.fs] ∧
      methodEffects .tcpListener true = [.net] ∧ methodEffects .tcpConnection true = [.net] ∧
      methodEffects .udpSocket true = [.net] ∧ methodEffects .httpStream true = [.net] ∧
      methodEffects .str false = [] := by
  decide +kernel

theorem io_bound_permits_run (platform : Platform) (source : Expr) :
    permitsModuleCall platform ioBoundContext source "process" "run" := by
  cases platform <;>
  simp [permitsModuleCall, ioBoundContext, obligationsFor, moduleCallEffects, firstModuleCallEffects,
    moduleCallRows, ModuleCallRow.applies, Functions.covers, permitsObligations, permits,
    clauseCovers, ioCovers, blockedBy]

theorem without_net_rejects_socket_connect (platform : Platform) (source : Expr) :
    ¬ permitsModuleCall platform withoutNetContext source "linux" "connect" := by
  cases platform <;>
  simp [permitsModuleCall, withoutNetContext, obligationsFor, moduleCallEffects, firstModuleCallEffects,
    moduleCallRows, ModuleCallRow.applies, Functions.covers, permitsObligations, permits,
    clauseCovers, ioCovers, blockedBy, withoutBlocks]

theorem file_read_fs_to_process_mutation_changes_permission (source : Expr) :
    permitsObligations fileSystemBoundContext
        (obligationsFor (firstModuleCallEffects moduleCallRows .linux "fs" "read_text") source) ∧
      ¬ permitsObligations fileSystemBoundContext
        (obligationsFor (firstModuleCallEffects rowsWithFsAsProcess .linux "fs" "read_text") source) := by
  have table : firstModuleCallEffects moduleCallRows .linux "fs" "read_text" = [.fs] := by decide +kernel
  have mutated : firstModuleCallEffects rowsWithFsAsProcess .linux "fs" "read_text" = [.process] := by
    decide +kernel
  rw [table, mutated]
  simp [fileSystemBoundContext, obligationsFor, permitsObligations, permits, clauseCovers, ioCovers,
    blockedBy]

theorem socket_connect_dropped_net_mutation_changes_permission (source : Expr) :
    ¬ permitsObligations processBoundContext
        (obligationsFor (firstModuleCallEffects moduleCallRows .linux "linux" "connect") source) ∧
      permitsObligations processBoundContext
        (obligationsFor (firstModuleCallEffects rowsWithoutSocketNet .linux "linux" "connect") source) := by
  have table : firstModuleCallEffects moduleCallRows .linux "linux" "connect" = [.process, .net] := by
    decide +kernel
  have mutated : firstModuleCallEffects rowsWithoutSocketNet .linux "linux" "connect" = [.process] := by
    decide +kernel
  rw [table, mutated]
  simp [processBoundContext, obligationsFor, permitsObligations, permits, clauseCovers, ioCovers,
    blockedBy]

end Xsh.Semantics.Effects.Api
