# Moving the language definition into Lean

Principle: nothing in XSH is defined in prose. Every normative rule (syntax,
types, semantics, the behavior of the tools and the interactive shell) is
codified: a Lean definition, or a table in code that a test ties to the
implementation. Prose can be read in more than one way, and nothing checks it.
Prose stays only where it defines nothing: rationale and teaching.
Generated markdown is not the goal either; agents and people read the
Lean and the code.

The end state has no `docs/SPEC.md`, generated or not. The section order below
gets there; [Other normative documents](#other-normative-documents) covers the
rest of `docs/`.

## How one section moves

The move goes one section at a time. One pull request moves one section (or a
few small ones), and it does all of this:

1. Lean definitions state the section's rules. Where Rust holds a table that
   the implementation reads (the grammar, the operator table, the keyword
   list), the table is defined in Lean and the Rust copy is generated from it,
   with a test that fails on drift.
2. Lean theorems state the facts that the prose promised (for example, that
   every rule is reachable, or that a recognizer accepts only sentences).
3. A check ties the implementation to the definitions, and CI runs it. For
   syntax this is the lexer and parser corpora (`docs/TESTING.md`, Grammar
   proofs), checked by the `lean-corpora` job. For semantics it is the
   conformance ledger in `coverage.json`, or a Lean corpus committed under
   `corpora/` that a `production_matches_lean_*` Rust test reads and that
   `scripts/check-corpora.sh` regenerates in the formal job.
4. The section's prose is deleted from `docs/templates/SPEC.md`, with its
   snippets under `docs/snippets/spec/`, and every link to it is pointed at
   the Lean module. Examples that the prose carried become corpus or test
   inputs.

The last pull request deletes `docs/SPEC.md`, its template and its generation.

## Done

- Parts of 9.2 and 9.3, ordinary invocation: `Xsh/Calls/OrdinaryInvocation.lean`
  gives fixed positional and named slots, default selection, and the types and
  values of selected completion modes. The Lean-generated
  `corpora/OrdinaryInvocationCases.txt` is checked by the Rust parser/checker
  and runtime. This covers direct calls with concrete signatures and the
  checked formal-data versus Result completion distinction.
- Part of 9.3, application provenance: `Xsh/Calls/ApplicationProvenance.lean`
  infers the unary callback requirements and return source of a restricted
  body with a value formal, immutable aliases, and agreeing branches. The
  Lean-generated `corpora/ApplicationProvenanceCases.txt` compares the checked
  scheme relationships and independent client types, followed by native replay.
  Recursive inference, mixed-source joins, effectful error normalization,
  and general callable inference remain separate.
- Parts of 6.3 and 9.2, variadic layouts: `Xsh/Calls/VariadicLayout.lean`
  binds checked positional lists and finite named records to fixed and rest
  slots, using the existing argument-order model to select default events.
  `corpora/VariadicLayoutCases.txt` compares direct call diagnostics and types
  and replays values and evaluation traces. Inferred splice relationships
  across callable schemes and effect joins are separate.
- Parts of 8.8 and 9.3, ordinary return and capture joins:
  `Xsh/Results/OrdinaryJoins.lean` joins nominal domains, models plain and
  application completions, and distinguishes a captured failure from a Result
  preserved as success data. The generated corpus checks inferred types,
  nominal error values and authored callable boundaries. The quantified mixed
  fragment checks plain scalar callbacks and base-`Error` Result callbacks,
  including the unselected branch, returned success, and preserved nominal
  failure. The ordinary one-plain-branch/one-callback slice also checks nominal error
  domains and two independent instantiations of the same forwarder. General
  effect joins and recursive mixed completion remain separate.
- Parts of 8.5 and 9.3, contextual Result construction and normalization:
  `Xsh/Results/ContextualConstruction.lean` selects the present Result
  context, projects constructor types from resolved evidence, and models
  error conversion at an inferred ordinary proc's outer Error boundary.
  `corpora/ContextualResultCases.txt` compares constructor and call types,
  checks named-order inference examples, and replays values and messages.
  General constraint solving and mixed inferred Result applications outside
  the ordinary-join fragment remain separate.

- **Statement and value position (8.1).** `Xsh/Typing/StatementPosition.lean`
  defines consumption in each position. The Lean-emitted statement-position
  corpus compares the judgment with checker diagnostics and the script runner.
- **Concrete result-control checks (parts of 8.2–8.4).**
  `Xsh/Typing/ResultControl.lean` covers assertion operands, fallback payloads
  and handlers, and explicit propagation with checked types and context. The
  generated corpus compares diagnostics and inferred expression types.
- **Ordinary result-control execution (parts of 8.2–8.4).**
  `Xsh/Proofs/Core/ResultControl.lean` relates the Core evaluator to assertion
  evaluation order, lazy fallback, and explicit propagation into capture and
  Result return. Parser-exported spec cases replay selected outcomes and local
  write traces in the native runtime.
- **Concrete guards and ordinary loop targets (part of 8.6).**
  `Xsh/Typing/GuardControl.lean` checks guard operands, bindings, fallthrough
  and local transfers. `Xsh/Proofs/Core/GuardControl.lean` covers wrapper
  selection, binding and loop completion. The checker corpus and native spec
  cases compare concrete diagnostics, types, and runtime observations.
- **Bounded ordinary iteration (part of 8.6).**
  `Xsh/Typing/OrdinaryIteration.lean` checks concrete list sources, their
  Result wrappers and direct range calls. `Xsh/Iteration/CountedRange.lean`
  defines the finite range sequence. Parser-exported cases replay item order,
  source and bound evaluation, snapshot stability, and ordinary outcomes.
- **Finite conditions and remaining ordinary snapshots (part of 8.6).**
  `Xsh/Iteration/FiniteControl.lean` specifies Status truth and Map, Str, and
  Bytes item types. The new corpora compare checker verdicts and native
  snapshots, including signed and text key order, present null values,
  Unicode scalars, unsigned octets and Result propagation. The Status replay
  supplies synthetic exit values to ordinary checked functions while keeping
  status acquisition outside the fragment.
- **Ordinary nested scopes (parts of 8.7–8.8).**
  `Xsh/Proofs/Core/OrdinaryScopes.lean` relates context annotation to capture
  and proves that retry uses the frame of an already-unwound attempt.
  Parser-exported spec cases replay cleanup order, retry triggered by a
  cleanup failure, and nested Result data. `corpora/OrdinaryScopeCases.txt`
  compares the final nominal errors, messages, and context order in production.
  The replay uses unfiltered zero-delay retries; selector and timed behavior
  remain separate.
- **Producer and callback effect sites (parts of 9.5–9.6).**
  `Xsh/Effects/ProducerCallback.lean` specializes one finite callback contract
  and separates the checked creation clause from a possible error at pull.
  `corpora/ProducerCallbackCases.txt` compares exact effect denials and source
  sites and runs accepted in-memory programs. The creation-effect probes use
  a synthetic clause on an arithmetic proc.
- **Quantified nested rows and fixed recursion (parts of 9.2–9.3).**
  `Xsh/Calls/QuantifiedRows.lean` relates nested field requirements to record
  lookup and models fixed decreasing calls that forward the same row and,
  for an ordinary proc, wrap a selected scalar in its Result type.
  `corpora/QuantifiedRowCases.txt` replays concrete accepted types,
  diagnostics, and values. The checker also compares peer substitutions,
  open inner and outer row tails, and independent closed clients.
  General recursive constraint solving and opaque dispatch remain separate.
- **Ordinary Result diagnostics (parts of 8.5, 8.8, and 9.3).**
  `Xsh/Results/Diagnostics.lean` describes Result method framing, nested
  region ranges on escaping nominal errors, and the written public Result
  diagnostic. The generated corpus compares the checker's exact highlight
  and fix insertion ranges and the runtime's ordered context frames,
  nominal payload, and cause. The span fragment takes ranges from source
  syntax; the older Core evaluator keeps its span-free abstraction.
- **Name positions and bare paths (2.3, 2.4, 2.6).** `NamesAndPaths.lean`
  defines binding and label token classes, the operand path diagnostic, and
  the shadow and alias checks given a scope and a resolved module. The
  names-and-paths corpus compares small parser and checker examples.
  Contextual words use the existing productions and lookaheads.
- **Optional construction and membership** (part of 4.6). `Xsh/Typing/Optional.lean`
  proves constructor idempotence and the membership rule for a union with null.
  The typing corpus checks ordinary guarded-result construction and assignability.
  Nullable-local inference stays in 4.6.

- **Grammar** (was Appendix A, the keyword list of 2.3, the operator table of
  6.1 and 6.2). `Xsh/Syntax/Grammar/Productions.lean` is the definition: the
  165 productions and the binary-operator table. `scripts/ExportGrammar.lean`
  writes `src/syntax/grammar/productions.rs` and `operators.rs` from it, and a
  Cargo test renders that Rust data back to Lean and fails CI when it differs.
  `docs/reference/grammar.md`, its generation and Appendix A are deleted.
  `Tokens.lean` holds the token classes and keywords, generated from the lexer.
  `Language.lean` defines which token lists are sentences, including grouped
  mode and the extended-BNF forms. `Lookahead.lean` defines the lookaheads;
  the Rust grammar implements them by hand, the corpus compares the two at
  every position, and a digest of the Rust code makes CI flag a change.
  `Recognizer.lean` is an executable recognizer, and `recognize_sound` proves
  that it accepts only sentences. `WellFormed.lean` proves that the grammar is
  closed and every rule is reachable, and states the operator table's
  precedence and associativity facts. The corpus compares the recognizer with
  the hand-written Rust parser on every top-level part of the repository's
  sources.
- **Lexer** (was the lexical rules of 2.1 to 2.6: line ends, comments,
  identifiers, the keyword list, which lines continue, the `\` continuation,
  escapes and the spelling of numbers, durations and sizes).
  `Xsh/Syntax/Grammar/Lexer.lean` defines `lex`, from a source's bytes to
  tokens with spans, line continuations and diagnostics, including the
  interpolation scans and their nesting limit, and `lexGrammarTokens`, the
  stream that the grammar reads. The Rust lexer implements it by hand. The
  lexer corpus compares the two on every repository source, mutated windows
  of each, every pair of representative tokens and edge cases, and a digest
  of the Rust code makes CI flag a change.
- **Design, stream guidance and what XSH leaves out** (was 1 Design, 13.6
  Guidance and 18 Not in XSH). These were rationale, not rules, so they moved
  to `docs/DESIGN.md` (Purpose, Using streams well, Leave these out) and point
  at the Lean modules and code that define each rule. The foreign spellings
  that 18 named are pinned by `tests/xsh/mistakes.xsh`.
- **Argv conversion and exit statuses** (were 11.4 and 12.3).
  `Xsh/Host/Trace.lean` is the abstract host trace that sections 10 to 14 are
  stated over. `Xsh/Host/Argv.lean` defines how values become argv items and
  the command vector of a run form; `Xsh/Host/ExitStatus.lean` defines the
  exit statuses and that a failure takes precedence over a chosen status. The
  host trace corpus (`formal/corpus/host/`, recorded from the runtime by
  `record.xsh`) checks both against the runtime.
- **Cancellation and signal hooks** (12.1 and 12.2).
  `Xsh/Host/SignalNames.lean` defines hook names and placement.
  `Xsh/Host/SignalShutdown.lean` models shutdown checkpoints, hook outcomes,
  and cleanup disposition separately from exit status.
  `Xsh/Host/SignalCapture.lean` models signal capture and selected daemon
  and process-group interfaces. The SPEC links these models alongside its
  operational rules. Pure Lean checks cover status and cleanup precedence.
- **Union admissibility and selection** (4.12). `Xsh/Typing/Union.lean` and
  `Xsh/Validation/Core/Union.lean` define admissibility and first-member
  selection. The typing corpus checks admissibility and static selection.
- **Assignability** (was 5.2). `Xsh/Typing/Assignability.lean` defines
  `fits`, `stored`, `invariant`, `returnFits`, `signatureFits` and the module
  contract rules `contractReturnFits`, `contractParameterFits`,
  `contractSignatureFits` and `exportFits`, transcribed from the checker in
  `src/sema/types.rs`, and proves that `fits` is reflexive and that each
  validated type fits its base. The typing corpus `corpus/typing.json` holds
  the checker's verdict on every pair of types it compares while it checks
  the repository's sources, and on every pair of a set of generated types; the
  `typing-corpus` executable checks `fits` against it in CI, and a Cargo test
  (`typing_corpus_is_current`) fails when the checker answers a committed pair
  differently. Left out of the corpus until the Lean types can express them:
  `SqliteDb`, which `PrimitiveType` lacks (4.1), and a statically imported
  module held to a module contract, where the checker instantiates
  generalized exports by the module's origin, which the Lean module type does
  not carry (4.9). A pure callable's effects are not part of the Lean type;
  the corpus has pure callables whose recorded effects are unknown, and none
  of their verdicts depends on them.
- **Literal text** (was the string rules of 2.6: f-string braces and
  restrictions, the `${` rule, block layout of triple-quoted strings, and the
  path, environment and regex text rules).
  `Xsh/Syntax/Grammar/Literal.lean` defines `readLiteral`, from a quoted
  token to its text, bytes, environment name or f-string parts, with
  diagnostics. The Rust parser implements it by hand. The lexer corpus
  compares the two on every quoted literal of its sources and on literal edge
  cases, and a digest of the Rust code makes CI flag a change.
- **Number literals and width specs** (was the size rule of 2.6, the width
  spec rules of 2.6 and the size range rule of 4.2).
  `Xsh/Syntax/Grammar/NumberLiteral.lean` defines `readNumber`, from a number
  token to its `Int`, byte count, binary64 or milliseconds, or the check
  diagnostic of one out of range, reusing `Values/IntegerOps`,
  `Values/DurationOps` and `Values/FloatLiterals`, and `splitWidthSpec` and
  `parseWidthSpec`, from an f-string part to its width spec. The Rust parser
  and checker implement them by hand. The lexer corpus compares the two on
  every number token and f-string part of its sources and on edge cases, and
  a digest of the Rust code makes CI flag a change.
- **Diagnostic positions and documentation blocks** (was the span, line,
  column and excerpt rules of 2.1 and the documentation-block rules of 2.2).
  `Xsh/Syntax/Diagnostic/Render.lean` defines `location`, `machineSpan`, the
  excerpt window and the plain rendering of a diagnostic, and proves that the
  excerpt and marker lines fit in 160 scalar values. The Rust renderer
  implements it by hand; the diagnostic corpus compares the two on the
  diagnostics of every repository source, of mutated windows and of edge
  cases, and on labels drawn from every token and line of the repository.
  `Xsh/Syntax/Grammar/DocBlocks.lean` defines the documentation blocks, what
  they document and their diagnostics, over `lex` and the parser's top-level
  statements. The Rust parser and checker implement it by hand; the lexer
  corpus compares the two. Digests of the Rust code make CI flag a change.

- **Durations** (was 4.3, except that Float scaling and `%` are type
  errors, a checker rule). `formal/tests/spec/durations.xsh` holds a case for
  every rule: literal units, arithmetic, comparison, compound assignment,
  each operator's error and `time.millis`/`time.seconds`. The spec-case
  pipeline (`formal/README.md`, Spec cases) has Lean compute each result
  (`Values/DurationOps`, `Semantics/CoreEval`, `Semantics/SpecMachine`) and
  writes `tests/xsh/spec/durations.xsh`, which the native job runs against
  the runtime; the `formal` job fails when that file is stale.
- **Sugar forms** (was the "means exactly" blocks of 8.6 and 8.7: `when`,
  `unless`, `guard ... else`, `for i, x in`, `fail`, `wait until` and
  `atomically replace`). `Xsh/Syntax/Sugar.lean` defines each form by a total
  expansion to a core `Statement`, mirroring the Rust `expand_*` functions,
  and a renderer that prints a statement as `xsht desugar` does. Its golden
  cases prove `render (expand surface) = text` by `decide +kernel`; a test in
  `crates/xsht` reads them and fails when `xsht desugar` of a case's source
  prints anything else, and a digest of the Rust expansions makes CI flag a
  change. The spec snippets the blocks showed are deleted; their programs are
  inputs of `crates/xsht/src/sugar_expansion_tests.rs`.
- **Effect table** (was the effect table of 9.6 and its `bytes` and socket
  rows). `Xsh/Effects/ApiClassification.lean` defines which effects a
  standard-library call and a method call require (`moduleCallRows`,
  `methodRows`), including the Linux-only rows. `scripts/ExportEffects.lean`
  writes `src/syntax/effects/table.rs`, which the checker reads, and a Cargo
  test renders it back to Lean and fails CI when it differs. The effects of
  language forms (`run`, `spawn`, `exit`, `cd`, delayed `retry`, `wait until`,
  propagation) are still prose in 9.6.
- **Effect rules** (was the clause, inference and `without` rules of 9.6).
  `Xsh/Effects/Bounds.lean` (`scopedCheck`) defines the clause and `without`
  bounds and `Xsh/Effects/JointSolver.lean` the inferred summaries.
  `scripts/EffectSolverCases.lean` writes `corpora/EffectSolverCases.txt`, 400
  generated effect graphs with their solution and 4,032 bound checks; the
  formal job regenerates it and fails when it differs, and the Cargo tests in
  `src/sema/check/effect_solver_conformance.rs` replay it against
  `EffectGraph::solve_with_external` and the checker. Which callees are unknown
  or unrestricted is still prose in 9.6.
- **Standard modules** (was section 15, with its SQLite part, its list of
  contracts and 15.1 `template`). The API data in `crates/xsh-registry` is
  the definition: each module, function and method has a summary and a
  contract, which `xsht api` prints, and the template language is the
  contract of `template.render`. Each rule that the section stated is in that
  data, and `crates/xsh-registry/tests/standard_module_contracts.rs` fails
  when a contract loses one. The section's examples are API examples in
  `docs/snippets/api/`.
- **Runtime errors and traces** (was section 16). `Xsh/Runtime/Codes.lean`
  holds the codes as data: the trace event kinds, process status kinds,
  traceback frame kinds and retry stop reasons of `src/trace.rs`, and the
  error facets and built-in error families of
  `crates/xsh-registry/src/errors.rs`. The Rust tables are the source; the
  module is generated from them, and a Cargo test fails CI when it is stale.
  `CodeFacts.lean` proves the code lists complete, their spellings distinct
  and every facet backed by a built-in source. The wording of messages and
  tracebacks is not a contract: what trace events carry and which span a
  traceback reports are described on `TraceEvent` and `Traceback` in
  `src/trace.rs`, and the `xsht trace` options are in `xsht help trace`.
- **Native tests** (was section 17). The rules are API data in
  `crates/xsh-registry`, which `xsht api` prints: the test-file shape and
  test declarations are the contract of the `core.native-tests` language
  reference, how a test runs (setup once per file, a fresh evaluator per
  test, pass, fail and skip) is the contract of the `test` module, and the
  `test` functions carry their own rules, including the fixture and replay
  formats of `test.linux_fake` and `test.unix_fake`. `TestContext` lists its
  fields. `crates/xsh-registry/tests/standard_module_contracts.rs` fails when
  one of them loses a rule. The rules were checked against the code as they
  moved, and the old prose was wrong in places (a test file's setup runs
  once per file, not before each test; the fakes reach the host for more
  entries than it said). The declaration syntax is `test_declaration` in
  `Productions.lean`, which the grammar corpus checks on every test file.
  How to write and run tests is in `docs/TESTING.md`, and the section's
  example is the API example `docs/snippets/api/native-tests.xsh`.

## Proposed order

Each step depends on the steps before it.

1. **The rest of section 2.** The nesting limit of 2.1 remains.
   Step 2 supplies binding sites and scopes (including record destructuring),
   resolves module calls through a bound `error`, and identifies declarations
   that collide with builtin error families. The `$name` rule of
   f-strings is a check over bindings and moves with step 2, and the
   documentation-block rules, which read the parser's top-level statements,
   move onto its syntax trees then.
2. **Programs, modules and bindings (3, 7).** Extend the recognizer to build
   `Xsh.Syntax.Core` trees and prove it builds a tree only for a sentence.
   The parser's remaining context rules go here too: the one `_` hole of a
   value pipeline call (`parse.pipeline-hole`) and the `,` that ends a
   statement in a `match` arm or `with` binding.
   Name resolution builds on `Syntax/Foundation/ResolvedIdentity`; script
   entry and `main` (3.1, 3.2) build on `Semantics/CoreControl`.
   Needs: a tree-building parser in Lean and a corpus of parse trees.
3. **Types (4.1, 4.6 to 4.13, 5).** `Typing/Core`, `Typing/Connected` and
   `Validation/Core` hold judgments for fragments. Make one judgment the
   definition per section, starting with the sections that have none:
   narrowing (5.4) and union types (4.12). Assignability (5.2) is done, and
   its typing corpus is where the other sections' checker verdicts go.
   Needs: a checker corpus that records the Rust checker's verdicts.
4. **Values and expressions (4.2 to 4.5, 6.2 to 6.11).** `Semantics/CoreEval`,
   `Values/` and `Proofs/Core` already cite most of these. Fill the gaps:
   comprehensions (6.5) and conversion (6.11).
   Needs: conformance cases for each expression form.
5. **Statements and results (8).** `Semantics/CoreControl`, `Results/` and the
   cleanup modules in `Core/` cover propagation, `defer`, `try` and `exit`.
   Fill assertion report details (8.2), the remaining fallback and
   propagation refinements (8.3–8.4), and the wider error model (4.10).
6. **Functions and effects (9).** Parameters, producers and callable aliases
   build on `Semantics/CoreControl`; effects (9.6) on the lattice and solver
   in `Effects/`. Remaining conformance includes general quantified storage
   and recursive constraint solving, generalized producer provenance,
   multi-callback and opaque contracts, and resource-owning consumers.
7. **Host-facing sections (10 to 14).** Commands, run forms, signals, streams
   and JSON, stated over an abstract host trace (`Semantics/BaseMachine`,
   `Semantics/BaseHostTrace`, `Semantics/Argv`, `Json/`), not over a real
   operating system.
   Needs: a trace corpus recorded from the runtime.

## What is not language definition

Some sections are guidance, rationale or tool documentation, not rules a proof
can check. They leave `SPEC.md` too, but they go to the documents that already
hold that kind of text, not to Lean:

- 15 Standard modules is deleted; its rules are the API data that `xsht api`
  prints (see [Done](#done)).
- 16 Runtime errors and traces is done (see [Done](#done)): the codes are
  Lean data, and the trace and traceback rules are described on the Rust
  types.
- 17 Native tests is done (see [Done](#done)): its rules are API data and
  `docs/TESTING.md` teaches the rest.

## Other normative documents

Each document below defines behavior today. For each: whether it is generated
now, what its codified source is or should be, and when it can be deleted.

| Document | Generated now? | Codified source | Delete when |
| --- | --- | --- | --- |
| `docs/SPEC.md` | Yes, from prose in `docs/templates/SPEC.md` | Lean, section by section (this plan) | The last section has moved |
| `docs/reference/grammar.md` | Deleted | `formal/Xsh/Syntax/Grammar/Productions.lean` | Done |
| `docs/reference/stdlib.md` | Deleted | `crates/xsh-registry` signatures; `xsht api` answers queries | Done. Types of the signatures become Lean data with step 3 |
| `docs/reference/cli.md` | Deleted | The Rust command definitions; `xsht help` | Done |
| `docs/reference/lints.md` | Deleted | The lint catalogue in `crates/xsht`; `xsht lint --list` | Done |
| `docs/SPEC-INTERACTIVE.md` | No, hand prose | Lean over an abstract terminal trace: the `xshi` line language reuses the Lean lexer and grammar; editing and history become a state machine | After steps 1 and 2, when its sections have moved |
| `docs/XSHT-FMT.md` | No, hand prose | Formatter laws (idempotence, parse and lint preservation) as Lean statements over syntax trees, checked by the existing `lint_format_invariance` tests | After step 2 gives Lean syntax trees |
| `docs/CORE.md` | Deleted | Each applet's `--help` and `##` doc comments, checked by its native tests in `core/tests/` | Done |
| `docs/ssh.md` | No, hand prose | Its security rules (host key before credential, the threat model's limits) as `oxish-client` tests and a Lean protocol state machine | When each rule has a test; the threat model may stay as rationale |
| `docs/SYSTEM-REPORT.md`, `docs/BTOP.md` | Deleted | `system-report --help` and `btop --help`; the JSON v1 schema with its constants and doc comments in `core/lib/system_report.xsh`; the native tests in `tests/xsh/system-report.xsh` and `core/tests/test-btop-*.xsh` | Done |
| `docs/XSHT.md` | Deleted | `xsht help COMMAND` sections and `xsht help config` (`crates/xsht/src/help_text.rs`), tied to the code by `crates/xsht` tests; Rust doc comments on `CheckedCallableContract` | Done |

These documents define nothing and stay prose: `docs/DESIGN.md` (rationale; it
will point at the Lean, not at `SPEC.md`), `docs/ARCHITECTURE.md`,
`docs/DEVELOPMENT.md`, `docs/TESTING.md`, `docs/RELENG.md`, `docs/roadmap.md`,
`docs/SYNTAX-AUDIT.md`, `docs/PERFORMANCE-INFERENCE.md`, and the teaching
pages (`docs/user-tour.md`, `docs/getting-started.md`, `docs/agent-context.md`,
`docs/shell-porting-guide.md`, `docs/python-porting-guide.md`,
`docs/python-porting-cases.md`, `docs/typescript-porting-guide.md`).
