# XSH design notes

The Lean definitions under `formal/Xsh/` and the code own the language contract;
[`SPEC.md`](SPEC.md) holds the rules that have not moved there yet
([plan](../formal/SPEC-PLAN.md)). This page records design principles and the
reasons behind syntax choices. It defines nothing: when it disagrees with the
Lean, the code or the SPEC, they win.

## Purpose

Make systems programming as immediate as shell scripting, with behavior explicit
and checkable enough to reason about before execution. The aim is not the fewest
characters or a replacement for every general-purpose language. It is fewer
independent assumptions that must hold for an operation to be correct.

Structured data and structured operating-system state belong in the same
programming model. Paths retain native bytes; processes, streams, resources and
host observations should not become text merely to pass between XSH components.
Keep presentation at command boundaries and reuse the underlying typed operations
in scripts, services and interactive tools. External programs remain legitimate
interoperability boundaries, not failures of the design.

XSH is a language for system glue: scripts that orchestrate processes, files,
paths, byte streams, structured data and host state. It keeps the shell's
composition model and replaces its semantics. Each principle below names where
the rule it motivates is defined.

- **Explicit boundaries.** Nothing should cross into a subprocess, the
  filesystem or the environment without a visible form, so a reader can find
  every host interaction by looking. `run` starts a process, `@xs` splices a
  list into argv, `${expr}` interpolates one value into one command word, and
  `?` propagates an error; command words are never split, globbed or expanded.
  Argv expansion is `formal/Xsh/Semantics/Argv.lean`; the lexer is
  `formal/Xsh/Syntax/Grammar/Lexer.lean` and `src/syntax/lexer.rs`.
- **Types without ceremony.** Every value has a type, but writing types should
  pay for itself. Locals infer their types; annotations belong at module,
  function and data boundaries, where they document an interface. The checker
  is `src/sema/`, its judgments are under `formal/Xsh/Typing/`, and the
  inference contract is [Inference evidence](PERFORMANCE-INFERENCE.md).
- **Results, not exceptions.** Fallibility belongs in a signature, and a
  failure should leave a function only through a form visible at the site:
  `?`, `assert`, `fail`, a failing `run`, a failing `value as T`, or a `Result`
  in a control position. A `Result` anywhere else is data. Propagation is
  `formal/Xsh/Results/Propagation.lean`; statements and conditions are
  `formal/Xsh/Semantics/CoreControl.lean`.
- **Effects are tracked.** A pure function cannot touch the host, and a proc's
  host effects are inferred, so a declared clause is a checked upper bound
  rather than a promise. The effect lattice and solver are under
  `formal/Xsh/Effects/` (`Lattice.lean`, `Solver.lean`, `Bounds.lean`); the
  checker side is `src/sema/effects.rs`.
- **Predictable execution.** Evaluation order is source order, and the only
  concurrency units are host processes and bounded stream stages: no futures,
  asynchronous callbacks, event loops or green threads. Argument order is
  `formal/Xsh/Calls/ArgumentOrder.lean`, store threading through expressions is
  `formal/Xsh/Proofs/Core/Threading.lean`, and stream stages are
  lowered in `src/runtime/eval/lower/pipeline.rs`.
- **Methods first.** Operations on a value are methods (`xs.len()`,
  `p.read_text()`), so completion and search start from the value. Module
  functions exist where there is no natural receiver, such as `map.empty()` or
  `regex.compile(...)`. The API data is `crates/xsh-registry` (`xsht api`).
- **Greppable.** No sigil changes meaning by context and nothing converts
  implicitly, so a call to `f` is found by searching for `f(`. The tokens and
  productions are `formal/Xsh/Syntax/Grammar/Tokens.lean` and
  `formal/Xsh/Syntax/Grammar/Productions.lean`; see also
  [Make syntax searchable](#make-syntax-searchable).
- **Traceable.** Every run can produce a structured trace of processes, scopes,
  calls and failures anchored to source spans, so a failure is explained by
  data rather than by rerunning with prints. The trace is `src/trace.rs`; the
  host boundary it records is `formal/Xsh/Semantics/BaseHostTrace.lean`.

## Keep three responsibility layers

These are responsibility boundaries, not a demand for new crates or a rewrite.
[Architecture](ARCHITECTURE.md) maps their current implementation.

| Layer | Owns | Must not absorb |
|---|---|---|
| Language core | Types, values, control flow, effects, errors and resource/ownership semantics | Per-command policy or a new type system for each data format. |
| Systems substrate | Minimal trustworthy process, filesystem, stream, authority and structured-data boundaries | Entire utilities disguised as host intrinsics. |
| XSH userspace | Commands, shared libraries, administration, services, diagnostics and applications | Duplicate host guarantees or render-and-reparse protocols between native components. |

Grow the userspace predominantly in XSH. Stabilize and simplify the layers
beneath it; a language capable of implementing coreutils need not put all of
coreutils into its runtime. A missing host primitive should serve a concrete
consumer and remain narrow enough to reuse. Existing architecture rules govern
measured native acceleration. Mature external engines can be the right boundary
for cryptography, clock discipline or storage repair; purity is not a substitute
for reliability.

## Prefer architectural subtraction

> The quality of a systems language is measured not by how much complexity it
> can express, but by how much complexity it makes unnecessary.

Preserve useful capability while removing duplicated responsibilities, mandatory
intermediate representations, hidden conversions and independently maintained
copies of the same invariant. Less code is not sufficient if it hides semantics,
weakens validation or creates a surprising fallback. Conversely, a small explicit
adapter can be better than a clever universal abstraction.

For a substantial addition, identify its real consumer, the machinery it removes,
the existing owner of each invariant, and the smallest boundary that must change.
Show a before/after workflow and the failure behavior, not just a feature count.
Prefer two consumers sharing an ordinary XSH library to two commands growing
special compiler/runtime paths. Keep checked facts authoritative across checking,
lowering and execution rather than making every stage solve the same question.
Keep independent verifier authentication and validation at trust boundaries;
those are not duplicate responsibilities to delete. Distinct representations
with distinct proof/execution contracts can be necessary. Remove gratuitous
translation, not the separation that makes a boundary checkable.

Structured-data codecs should project into the existing value/schema model and
report representation limits explicitly. They do not each earn a schema language,
validator or coercion rule. The completed Deser cutover is an example
of this direction: seven codecs, direct language values, limited host-tooling
DOM use and explicit lexical conversions. This philosophy neither expands that
inventory nor reopens that cutover.

Do not add a framework, daemon, public abstraction or new syntax solely to unify
hypothetical future consumers. Retire superseded paths when a migration is
proved; retain necessary compatibility only as an explicit contract. Architectural
subtraction is a review criterion for each delivery, not authority for an
unbounded repository-wide rewrite.

### XSH-38: Network observation subtraction

Commit `23c31d12f` removed `linux.interfaces` and `linux.routes` after
`net_state` already consumed `linux.network_dump`. The table compares the
commit with its parent. Parent paths and line numbers refer to `23c31d12f^`;
other references refer to `23c31d12f`.

| Responsibility | Before and after |
|---|---|
| First-party ownership | Host projection and fake implementations retired: `src/modules/linux/real/netlink.rs:647` and `:659`, and `src/runtime/eval/lowered_run/module_linux.rs:1244` and `:1285` (parent). The existing dump remains (`src/modules/linux/real/netlink.rs:559`). `git show --stat 23c31d12f` reports 22 files, 67 insertions and 575 deletions, including tests and docs; this is change volume, not a complexity score. |
| Runtime operations | Two `RuntimeOp` variants and registry signatures were deleted; `LinuxNetworkDump` remains (`crates/xsh-registry/src/runtime_op.rs`, `crates/xsh-registry/src/signature/modules.rs:2603`). `git diff --numstat 23c31d12f^ 23c31d12f` reports registry `runtime_op.rs` 0 added and 2 deleted, and `signature/modules.rs` 2 added and 35 deleted. |
| Representations and conversions | Three registry record types and the Rust interface and route record projections disappeared (`crates/xsh-registry/src/records.rs:719`, `:727`, `:740` and `src/modules/linux/real/netlink.rs:676`, `:725`, parent). The dump and typed `net_state.State` remain (`core/lib/net_state.xsh:70`, `:321`); the existing userspace projection retains its own conversion. |
| Invariants and tests | The old projections separately rejected relevant dump issues (`src/modules/linux/real/netlink.rs:494`, `:649`, `:661`, parent). `net_state` still checks relevant issues (`core/lib/net_state.xsh:287`, `:291`). Registry and verification boundaries remain; overlap alone does not make them removable. Projection-specific host tests were deleted (`src/modules/linux/real/netlink.rs:1584`, `:1628`, parent); dump and live observation tests remain (`tests/xsh/stdlib/linux_net.xsh:435`, `:459`, `:846`). |
| Documentation and crates | Five generated reference lines and five registry documentation lines were removed (`git diff --numstat` for `docs/reference/stdlib.md` and `crates/xsh-registry/src/signature/docs.rs`). No Cargo manifest or lockfile changed in the commit; `rustix` and `rustc-hash` remain in `Cargo.toml`. No crate removal is claimed. |
| Consumer | `core/ip.xsh:42`, `:62`, `:74` observes and renders routes through `net_state`; `core/ifdown.xsh:337` uses the same observation. `core/tests/test-ip.xsh:66` exercises observed links. |
| Product cost | Release `xsh` binary size at the parent and commit: not measured. Startup, build time, memory and dependency transitive cost: not measured. Two clean release builds were not undertaken for this documentation evaluation. |

The concrete subtraction is the two Rust projections, operations, record
contracts and fakes. The existing dump, userspace conversion and their checks
still own the observation boundary.

### Persistence boundaries

The `sqlite` standard module provides database transactions through a small
host adapter. Filesystem publication, external effects, recovery, and early
boot still need their own coordination.

A per-user cache of verified prepared programs lets an unchanged script skip
checking and lowering on later runs, which matters most for short commands
over large module closures. It does not change failure semantics: every
module build error is still reported where and when it was before. A cached
program is untrusted input. It is sealed with a checksum, keyed by the runtime
build, the exact source closure and its import resolution, and verified in
full before it runs. Fresh-source preparation still has to get faster; the
cache does not replace that work, and performance baselines measure it with
the cache off.

## Earn trust at the host boundary

Conceptual coherence, expressive coverage, implementation economy and operational
trustworthiness are separate questions. Broad APIs or elegant types do not prove
the last two. Review dependency/build/startup cost, steady-state memory and
performance alongside the responsibilities and representations removed.

Effects describe host interaction; they are not an OS sandbox or a grant of
access to particular paths. A typed path is not race-free pathname confinement.
A process number is not stable ownership. Atomic visibility is not crash
durability. Specify and test the actual boundary rather than borrowing a stronger
claim from the language's surface.

A default should mean what the host's own tools mean by the name. `Path.exists`
follows links as `test -e` does, and one argument asks about the entry itself. A
rooted check still reports a link its root refuses to follow as an error, because
a refusal is information and not absence. One record shape describes every
`NetResponse`, with `truncated` in it; a second type for cut bodies was rejected.

Keep pure policy and narrow host operations separable so deterministic fixtures,
failure injection and reduced replays can explain a real failure. Pair these with
actual OS/VM tests for partial writes, filesystem races, process identity,
cancellation, clock discontinuities and resource cleanup. Mock agreement is not
host conformance; a formal model is not proof that the Rust/native adapter
implements it. State exact proof scope, unsupported behavior and unverified
platforms. Use existing gates and respect paused campaigns rather than creating
another verification framework.

The stable endpoint is an unsurprising core and substrate supporting an expansive
userspace. New capability earns its place when doing the right thing needs less
machinery without acquiring a new category of surprises.

## Choose forms readers can infer

Prefer a short keyword form when it has one obvious meaning.

```xsh
return cached when cached != null
continue unless entry.kind == "file"
guard ready else { return }
```

A reader should be able to guess what the form does and search for it later.
A sugar form must expand mechanically to existing forms with the same
evaluation order, effects, and failures. A form that needs a new runtime
concept is core.

`guard let NAME = EXPR else { ... }` stays core because it declares a binding
in the enclosing block. `tempdir NAME at PATH { ... }` also stays core: it
extends the existing `tempdir` scope and preserves its result behavior.

`with NAME = VALUE { ... }` is a core resource scope. It releases the resource
on every exit and returns a failed release as the scope's `Result`. The
language has no user-defined resource protocol; adding a trait system for this
form would be broader than the feature needs.

## Give each concept one spelling

Two spellings for one operation split the corpus and make code reviews debate
style. When a better spelling replaces an old one, make the old one a check-time
error whose diagnostic shows the rewritten line; do not leave it as a lint.

The [syntax audit](SYNTAX-AUDIT.md) removed these spellings, each now an error
that names its survivor:

- command-style calls of standard APIs (`json.write out.json $x`); write the
  call with typed arguments (C01)
- set literals and comprehensions, `{"a", "b"}` and `{x for x in xs}`; write
  `set.from([...])` (C02)
- `repeat N times { }`; write `for _ in range(N) { }` (C03)
- the unguarded `_ =>` match arm; write `else =>` (C04)
- `guard COND else fail MSG`; write `guard COND else { fail MSG }` (C05)
- `fail MSG because CAUSE`; return an `Err` that carries the cause (C06)
- bare path literals in expression position, `/usr/bin/cc` and `./out`; write
  `p"/usr/bin/cc"` (C10)
- the `$?` last-status expression (C07)
- `cli NAME(...)` for any name but `main` (C08)
- `error NAME { ... }`; write `error NAME = A | B` (C09)
- quoted record labels that are identifiers, `{"type": v}`; write `{type: v}`
  (C11)
- the `prefer-method` rewrites of functions that no longer exist (C12)
- `with N = V { } else { |e| ... }`; capture the initializers with `try` and
  `match` the result (D06)
- `process.command { ... }` builder blocks; write `process.command_argv(...)`
  (D07)
- ordering chains, `a < b < c`; write `a < b and b < c`, binding a middle
  operand that is not a name or a literal first (D10)
- `cd PATH { }` and `env A=B { }`; write the call spelling `cd (p"...") { }`
  and `env ({A: "B"}) { }` (D13)
- `until`, `every`, `backoff`, `atomically`, and `within` as names: they are
  reserved, so the forms they head need no rule to tell them from a binding
  (D03)

Keep sigils' meanings fixed: `$` and `${...}` interpolate command words, `@`
splices argv, and `?` propagates a result. Do not reuse a sigil or add delimiter
noise to work around a conflict. If no clear spelling exists, record the
problem in `work/tickets/` and wait.

## Reserve every word a form needs

A word is reserved everywhere or nowhere; the reserved list is in
[SPEC 2.3](SPEC.md#23-keywords). A form that needs a word nobody can spell as a
name gets that word reserved, and a form that cannot be written without a
contextual word is redesigned.

The contextual words that remain are the one documented exception. Reserving
the clause words of `fail`, `exit`, `without`, `tempdir NAME at`, `ctx`,
`replace`, `as`, `on`, `collect`, `nominal`, `exact`, and `optional` would
rename hundreds of bindings or collide with common names, and the stage names
after `|>` (`map`, `first`, `count`, `min`, `sort`, and the rest) cannot be
reserved without new syntax. `repeat` and `times` stay contextual only so that
the removed `repeat N times { }` is reported with its `for` loop. Do not add a
contextual word: reserve it, or leave the form out.

## Make syntax searchable

Use a shared stem for related forms, such as `defer` and `errdefer`. Keep API
and stage names such as `par-map` and `sort-by` as their only spellings. Prefer
a keyword or method name over punctuation or word order that gives search no
stable term.

## Require corpus evidence

Measure repetition in this repository and Laputa before proposing syntax. Show
a real before-and-after example and estimate how many sites the form removes.
A form that saves only a few lines or renames an existing idiom does not earn a
keyword.

## Ship migration with syntax

A new form ships with a lint for the old shape. Add an autofix when the rewrite
provably preserves behavior. Otherwise, have the lint explain the manual
rewrite.

## Using streams well

This is advice for fast and predictable pipelines, not a rule; stages are
lowered in `src/runtime/eval/lower/pipeline.rs` and run under
`src/runtime/eval/lowered_run/indexed_run/`, and `xsht api` lists them.
Measurements behind it are in [`dev/performance/`](../dev/performance/README.md).

- Recursive walks follow filesystem order, which is not sorted. Add
  `|> sort-by .path` when order matters, including before `take` or `first`.
- For per-key counts or sums, use `reduce-by` or `count { key }`. `group-by`
  keeps every item.
- `par-map` pays for coordination; use it for heavy independent items such as
  hashing or running processes. Plain `map` is faster for cheap work.
- Binding a pipeline with `let` materializes it. Laziness and early stopping
  apply only when the pipeline is consumed in place by `for` or a terminal.
- Put `take` before `par-map` when a producer must stop early.
- When finishing one item decides what starts next, as in a dependency graph,
  push ready items to a queue and loop over `queue |> par-map`: a work list
  refills a worker as soon as it is free, where repeated list `par-map`
  batches wait for their slowest item.
- When one bad item must not stop the rest, use `par-map(settle: true)` and
  match each `Result`. `try` inside the callback does not capture a runtime
  failure.
- Prefer builtin methods inside stage blocks to small helper functions; each
  user call has a cost per item.

## Leave these out

These are deliberately absent, and a proposal to add one needs to overturn the
reason it was left out:

- shell-string execution, `eval`, implicit word splitting, implicit globbing,
  tilde and brace expansion (they defeat explicit boundaries);
- truthiness and implicit conversions between strings, numbers and Booleans
  (they defeat greppability and checking);
- exceptions and `try`/`catch` (failures are `Result` data);
- futures, `await`, asynchronous callbacks and event loops. A work list
  (`src/runtime/eval/lowered_run/indexed_run/work_list.rs`) runs callbacks on a
  bounded pool for one `for` loop and hands each result to its body; nothing
  runs outside that loop;
- higher-rank callable contracts and expression-level type arguments.
  Inferred rank-1 callables support direct calls and checked values with a
  finite family of actual targets ([Inference evidence](PERFORMANCE-INFERENCE.md));
- first-class command blocks and script-level job control;
- tagged JSON;
- one `$` interpolation for every string. Shell, Dockerfile or GraphQL text
  without a raw prefix would insert an XSH value silently, and a plain string
  could no longer stand for a `Path`, whose bytes the author wrote. Reopen if
  failed programs often confuse `$name` with `{name}`; 12 of 409 did;
- an optional-returning map lookup. An optional has one layer, so a missing key
  and a stored `null` would look the same. Write `m.get(k) ?? null`, which drops
  the reason for every failure, not only a missing key. Reopen if optionals gain
  a second layer or that form is found hiding failures that mattered;
- trailing blocks passed to library functions. Five real programs got little or
  no shorter with them, and a `return Ok(x)` inside a transaction block would
  roll back silently. Export a function that takes a named callback, or use
  `defer` and `with`. Reopen for a fleet library whose items form a real tree
  without names;
- scoped handlers for the built-in host effects. Rewritten with them, three real
  Stuff programs lost no machinery; `test.mock` and functions passed in a record
  already cover tests. A dry run by handler is unsafe, because an operation
  without a clause still reaches the host. Reopen with a consumer that handlers
  make smaller at the same coverage.

Spellings borrowed from shells and Python that have an XSH equivalent
(`elif`, `function`/`def`, `local x=1`, `x++`, `c ? a : b`, `[ -f x ]`,
`} catch`) are reported as `parse.foreign-syntax` with the XSH form, and `'...'`
strings and `$(...)` substitutions as `lex.unexpected-character`. The codes are
in `src/diagnostic/code.rs`, and `tests/xsh/mistakes.xsh` pins each spelling's
diagnostic and suggested fix.
