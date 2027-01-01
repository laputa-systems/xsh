import Xsh.Effects.Lexical

/-!
The API-to-effect table: the effects that a standard-library call
`module.function(...)` and a method call require of their caller. This module
is the definition. `scripts/ExportEffects.lean` writes the Rust copy,
`src/syntax/effects/table.rs`, which the checker reads, and the Cargo test
`syntax::effects::tests::rust_effect_table_is_generated_from_the_lean_definition`
renders that copy back to Lean and fails when it differs from the rows here.

A nonpure module overload takes the effects of the first row that applies.
A missing row is not permission. A row lists modules, the functions it covers
(all of them, or the named ones), and whether it holds only when the program
is checked for Linux. A pure registry overload explicitly requires no module
effects; the registry, not this table, records overload purity.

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
  | fsFile
  | sharedMap
  | nonEmpty
  | relPath
  | set
  | sqliteDb
  | tcpListener
  | tcpConnection
  | udpSocket
  | httpStream
  | http2Connection
  deriving DecidableEq, Repr

/-- One row of the method-call table. -/
structure MethodRow where
  receivers : List MethodReceiver
  impureOnly : Bool
  effects : EffectSet
  deriving DecidableEq

/-- Empty nonpure rows explicitly carry no direct host effects. In particular,
a test-local bookkeeping operation does not touch the host, and a stream or
callback argument's own effects are not a fixed effect of its consumer. -/
def moduleCallRows : List ModuleCallRow := [
  { modules := ["fs", "sqlite", "archive", "compression", "fat", "diff", "elf", "patch", "user", "group", "module"],
    functions := .any, linuxOnly := false, effects := [.fs] },
  { modules := ["bytes"],
    functions := .named ["resize", "read_at", "write_at", "zero_at", "copy", "copy_file"],
    linuxOnly := false, effects := [.fs] },
  { modules := ["io"], functions := .any, linuxOnly := false, effects := [.io] },
  { modules := ["tui"], functions := .named ["read_secret"], linuxOnly := false, effects := [.io] },
  { modules := ["net"], functions := .named ["validate_root_bundle", "parse_request_head", "parse_url"], linuxOnly := false, effects := [] },
  { modules := ["net", "dns"], functions := .any, linuxOnly := false, effects := [.net] },
  { modules := ["env", "random"], functions := .any, linuxOnly := false, effects := [.env] },
  { modules := ["crypto"], functions := .named ["sae_p256_start"], linuxOnly := false, effects := [.env] },
  { modules := ["cpu"], functions := .named ["count"], linuxOnly := false, effects := [.env] },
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
  { modules := ["unix"], functions := .named ["connect_stream", "listen_stream", "accept_stream", "read_fd", "write_fd", "write_all_fd", "notify_ready", "poll_fds"],
    linuxOnly := false, effects := [.process, .net] },
  { modules := ["process", "unix", "linux", "darwin"], functions := .any, linuxOnly := false, effects := [.process] },
  { modules := ["codec"], functions := .named ["read", "read_as", "read_all", "write"], linuxOnly := false,
    effects := [.fs] },
  { modules := ["json", "yaml", "toml", "ini", "csv"], functions := .named ["read", "write"], linuxOnly := false,
    effects := [.fs] },
  { modules := ["json"], functions := .named ["write_lines"], linuxOnly := false, effects := [.fs] },
  { modules := ["mime"], functions := .named ["lookup_ext", "lookup_path"], linuxOnly := false, effects := [.fs] },
  { modules := ["path"], functions := .named ["absolute", "resolve"], linuxOnly := false, effects := [.fs] },
  { modules := ["hash"], functions := .named ["digest_file", "checksum", "md5", "sha1", "sha256", "sha512", "verify_file"],
    linuxOnly := false, effects := [.fs] },
  { modules := ["hash"], functions := .named ["digest_stdin", "checksum_stdin"], linuxOnly := false, effects := [.io] },
  { modules := ["ssh"], functions := .named ["connect", "connect_all", "exec"], linuxOnly := false, effects := [.fs, .net] },
  { modules := ["ssh"], functions := .named ["close"], linuxOnly := false, effects := [.net] },
  { modules := ["ssh"], functions := .named ["info"], linuxOnly := false, effects := [] },
  { modules := ["test"], functions := .named ["temp_dir", "temp_file", "linux_fake", "unix_fake"],
    linuxOnly := false, effects := [.fs] },
  { modules := ["test"], functions := .named ["run_script", "run_xsh", "run_xsht_trace", "expect"],
    linuxOnly := false, effects := [.fs, .process] },
  { modules := ["test"], functions := .named ["timeout", "temp_path", "mock", "calls"],
    linuxOnly := false, effects := [] },
  { modules := ["hash"], functions := .named ["digest_stream"], linuxOnly := false, effects := [] },
  { modules := ["utils"], functions := .named ["cache"], linuxOnly := false, effects := [] }
]

def methodRows : List MethodRow := [
  { receivers := [.path], impureOnly := true, effects := [.fs] },
  { receivers := [.envPathList], impureOnly := false, effects := [.env] },
  { receivers := [.processHandle], impureOnly := false, effects := [.process] },
  { receivers := [.netJob, .tcpListener, .tcpConnection, .udpSocket, .httpStream, .http2Connection], impureOnly := false, effects := [.net] },
  { receivers := [.fsRoot, .fsFile, .sharedMap, .sqliteDb], impureOnly := false, effects := [.fs] }
]

/-- Whether a row's function list covers `function`. -/
def Functions.covers : Functions → String → Bool
  | .any, _ => true
  | .named names, function => names.contains function

/-- Whether a module-call row applies to `module.function` on `platform`. -/
def ModuleCallRow.applies (row : ModuleCallRow) (platform : Platform) (module function : String) : Bool :=
  row.modules.contains module && row.functions.covers function &&
    (!row.linuxOnly || platform == .linux)

/-- The effects of the first row of `rows` that applies, if classified. -/
def firstModuleCallEffects (rows : List ModuleCallRow) (platform : Platform)
    (module function : String) : Option EffectSet :=
  (rows.find? (·.applies platform module function)).map (·.effects)

/-- The effects of a registered overload, if classified. -/
def moduleCallEffects (platform : Platform) (module function : String)
    (pure : Bool := false) : Option EffectSet :=
  if pure then some [] else firstModuleCallEffects moduleCallRows platform module function

/-- Whether a method row applies to a method of `receiver` that is `pure` or not. -/
def MethodRow.applies (row : MethodRow) (receiver : MethodReceiver) (pure : Bool) : Bool :=
  row.receivers.contains receiver && (!row.impureOnly || !pure)

/-- The effects of a registered method, if classified. -/
def methodEffects (receiver : MethodReceiver) (pure : Bool) : Option EffectSet :=
  match methodRows.find? (·.applies receiver pure) with
  | some row => some row.effects
  | none => if pure then some [] else none

/-- Attach a supplied lexical source label to each requirement of a call. -/
def obligationsFor (required : EffectSet) (source : Expr) : List EffectObligation :=
  required.map fun effect => ⟨source, effect⟩

private def permitsClassified (context : LexicalContext) (source : Expr) : Option EffectSet → Prop
  | some effects => permitsObligations context (obligationsFor effects source)
  | none => False

/-- Whether a lexical context permits every requirement of a classified call. -/
def permitsModuleCall (platform : Platform) (context : LexicalContext) (source : Expr)
    (module function : String) : Prop :=
  permitsClassified context source (moduleCallEffects platform module function)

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
    moduleCallEffects platform "fs" "read_text" = some [.fs] := by
  cases platform <;> decide +kernel

theorem run_requires_process (platform : Platform) :
    moduleCallEffects platform "process" "run" = some [.process] := by
  cases platform <;> decide +kernel

theorem time_now_requires_time (platform : Platform) :
    moduleCallEffects platform "time" "now" = some [.time] ∧
      moduleCallEffects platform "time" "seconds" = some [] := by
  cases platform <;> decide +kernel

theorem socket_connect_requires_process_and_network (platform : Platform) :
    moduleCallEffects platform "linux" "connect" = some [.process, .net] ∧
      moduleCallEffects platform "unix" "connect_stream" = some [.process, .net] ∧
      moduleCallEffects platform "linux" "link_up" = some [.process, .net] := by
  cases platform <;> decide +kernel

theorem print_requires_no_effects (platform : Platform) :
    moduleCallEffects platform "json" "encode" true = some [] ∧
      moduleCallEffects platform "process" "command_argv" = some [] ∧
      moduleCallEffects platform "net" "validate_root_bundle" = some [] ∧
      moduleCallEffects platform "strings" "trim" true = some [] := by
  cases platform <;> decide +kernel

/-- The rows that the old prose table of SPEC 9.6 left out or stated wrongly. -/
theorem host_reading_modules_require_filesystem (platform : Platform) :
    moduleCallEffects platform "random" "int" = some [.env] ∧
      moduleCallEffects platform "sqlite" "open" = some [.fs] ∧
      moduleCallEffects platform "compression" "gzip" = some [.fs] ∧
      moduleCallEffects platform "fat" "read" = some [.fs] ∧
      moduleCallEffects platform "elf" "read" = some [.fs] ∧
      moduleCallEffects platform "codec" "read_as" = some [.fs] ∧
      moduleCallEffects platform "codec" "decode" true = some [] ∧
      moduleCallEffects platform "yaml" "write" = some [.fs] ∧
      moduleCallEffects platform "yaml" "parse" true = some [] ∧
      moduleCallEffects platform "mime" "lookup_path" = some [.fs] ∧
      moduleCallEffects platform "mime" "lookup" true = some [] ∧
      moduleCallEffects platform "path" "resolve" = some [.fs] ∧
      moduleCallEffects platform "hash" "verify_file" = some [.fs] ∧
      moduleCallEffects platform "hash" "sha256" true = some [] := by
  cases platform <;> decide +kernel

/-- `unix.uptime_seconds` reads the filesystem only when checked for Linux. -/
theorem uptime_depends_on_the_platform :
    moduleCallEffects .linux "unix" "uptime_seconds" = some [.fs] ∧
      moduleCallEffects .other "unix" "uptime_seconds" = some [.process] ∧
      moduleCallEffects .other "linux" "sample" = some [.fs] := by
  decide +kernel

theorem file_backed_bytes_require_filesystem (platform : Platform) :
    moduleCallEffects platform "bytes" "write_at" = some [.fs] ∧
      moduleCallEffects platform "bytes" "concat" true = some [] ∧
      moduleCallEffects platform "tui" "read_secret" = some [.io] ∧
      moduleCallEffects platform "tui" "clear" true = some [] := by
  cases platform <;> decide +kernel

theorem method_effects_follow_the_receiver :
    methodEffects .path false = some [.fs] ∧ methodEffects .path true = some [] ∧
      methodEffects .relPath true = some [] ∧ methodEffects .envPathList true = some [.env] ∧
      methodEffects .processHandle true = some [.process] ∧ methodEffects .netJob false = some [.net] ∧
      methodEffects .fsRoot true = some [.fs] ∧ methodEffects .fsFile false = some [.fs] ∧
      methodEffects .sharedMap false = some [.fs] ∧ methodEffects .sqliteDb false = some [.fs] ∧
      methodEffects .tcpListener true = some [.net] ∧ methodEffects .tcpConnection true = some [.net] ∧
      methodEffects .udpSocket true = some [.net] ∧ methodEffects .httpStream true = some [.net] ∧
      methodEffects .http2Connection true = some [.net] ∧
      methodEffects .str false = none := by
  decide +kernel

theorem registered_overloads_distinguish_absent_and_empty (platform : Platform) :
    moduleCallEffects platform "cpu" "count" = some [.env] ∧
    moduleCallEffects platform "path" "absolute" = some [.fs] ∧
    moduleCallEffects platform "hash" "sha256" = some [.fs] ∧
    moduleCallEffects platform "hash" "sha256" true = some [] ∧
    moduleCallEffects platform "test" "run_script" = some [.fs, .process] ∧
    moduleCallEffects platform "test" "calls" = some [] ∧
    moduleCallEffects platform "test" "unclassified" = none := by
  cases platform <;> decide +kernel

theorem unclassified_call_has_no_permission (platform : Platform) (source : Expr) :
    ¬ permitsModuleCall platform ioBoundContext source "test" "unclassified" := by
  cases platform <;>
  simp [permitsModuleCall, permitsClassified, moduleCallEffects, firstModuleCallEffects,
    moduleCallRows, ModuleCallRow.applies, Functions.covers]

theorem io_bound_permits_run (platform : Platform) (source : Expr) :
    permitsModuleCall platform ioBoundContext source "process" "run" := by
  cases platform <;>
  simp [permitsModuleCall, permitsClassified, ioBoundContext, obligationsFor, moduleCallEffects, firstModuleCallEffects,
    moduleCallRows, ModuleCallRow.applies, Functions.covers, permitsObligations, permits,
    clauseCovers, ioCovers, blockedBy]

theorem without_net_rejects_socket_connect (platform : Platform) (source : Expr) :
    ¬ permitsModuleCall platform withoutNetContext source "linux" "connect" := by
  cases platform <;>
  simp [permitsModuleCall, permitsClassified, withoutNetContext, obligationsFor, moduleCallEffects, firstModuleCallEffects,
    moduleCallRows, ModuleCallRow.applies, Functions.covers, permitsObligations, permits,
    clauseCovers, ioCovers, blockedBy, withoutBlocks]

theorem file_read_fs_to_process_mutation_changes_permission (source : Expr) :
    permitsClassified fileSystemBoundContext source
        (firstModuleCallEffects moduleCallRows .linux "fs" "read_text") ∧
      ¬ permitsClassified fileSystemBoundContext source
        (firstModuleCallEffects rowsWithFsAsProcess .linux "fs" "read_text") := by
  have table : firstModuleCallEffects moduleCallRows .linux "fs" "read_text" = some [.fs] := by decide +kernel
  have mutated : firstModuleCallEffects rowsWithFsAsProcess .linux "fs" "read_text" = some [.process] := by
    decide +kernel
  rw [table, mutated]
  simp [permitsClassified, fileSystemBoundContext, obligationsFor, permitsObligations, permits, clauseCovers, ioCovers,
    blockedBy]

theorem socket_connect_dropped_net_mutation_changes_permission (source : Expr) :
    ¬ permitsClassified processBoundContext source
        (firstModuleCallEffects moduleCallRows .linux "linux" "connect") ∧
      permitsClassified processBoundContext source
        (firstModuleCallEffects rowsWithoutSocketNet .linux "linux" "connect") := by
  have table : firstModuleCallEffects moduleCallRows .linux "linux" "connect" = some [.process, .net] := by
    decide +kernel
  have mutated : firstModuleCallEffects rowsWithoutSocketNet .linux "linux" "connect" = some [.process] := by
    decide +kernel
  rw [table, mutated]
  simp [permitsClassified, processBoundContext, obligationsFor, permitsObligations, permits, clauseCovers, ioCovers,
    blockedBy]

end Xsh.Semantics.Effects.Api
