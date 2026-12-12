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
3. A check ties the implementation to the definitions. For syntax this is the
   parser corpus (`docs/TESTING.md`, Grammar proofs). For semantics it is the
   conformance ledger in `coverage.json`.
4. The section's prose is deleted from `docs/templates/SPEC.md`, with its
   snippets under `docs/snippets/spec/`, and every link to it is pointed at
   the Lean module. Examples that the prose carried become corpus or test
   inputs.

The last pull request deletes `docs/SPEC.md`, its template and its generation.

## Done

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

1. **The rest of section 2.** Literal values: what a number, duration or size
   literal stands for (connecting `lexNumber` to `Values/FloatLiterals`,
   `Values/IntegerOps` and `Values/DurationOps`), the parts of an f-string
   (`{{`, width specs, the dollar-sign rules), block layout of triple-quoted
   strings, and the path, glob, environment and regex literal rules. Also the
   documentation-block rules of 2.2, the nesting limit and diagnostic
   rendering of 2.1, and the reserved and contextual names of 2.3 and 2.4.
   Needs: a corpus of decoded literal values from the Rust parser.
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
   assignability (5.2), narrowing (5.4) and union types (4.12).
   Needs: a checker corpus that records the Rust checker's verdicts.
4. **Values and expressions (4.2 to 4.5, 6.2 to 6.11).** `Semantics/CoreEval`,
   `Values/` and `Proofs/Core` already cite most of these. Fill the gaps:
   comprehensions (6.5) and conversion (6.11).
   Needs: conformance cases for each expression form.
5. **Statements and results (8).** `Semantics/CoreControl`, `Results/` and the
   cleanup modules in `Core/` cover propagation, `defer`, `try` and `exit`.
   Fill `assert` (8.2), `??` (8.4) and the error model (4.10).
6. **Functions and effects (9).** Parameters, producers and callable aliases
   build on `Semantics/CoreControl`; effects (9.6) on the lattice and solver
   in `Effects/`.
7. **Host-facing sections (10 to 14).** Commands, run forms, signals, streams
   and JSON, stated over an abstract host trace (`Semantics/BaseMachine`,
   `Semantics/BaseHostTrace`, `Semantics/Argv`, `Json/`), not over a real
   operating system.
   Needs: a trace corpus recorded from the runtime.

## What is not language definition

Some sections are guidance, rationale or tool documentation, not rules a proof
can check. They leave `SPEC.md` too, but they go to the documents that already
hold that kind of text, not to Lean:

- 1 Design, 13.6 Guidance and 18 Not in XSH go to `docs/DESIGN.md`.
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
| `docs/CORE.md` | No, hand prose | The core commands' native tests in `core/tests/`, plus Lean laws where a rule is one (terminal restore order) | When each rule it states has a test or a law |
| `docs/ssh.md` | No, hand prose | Its security rules (host key before credential, the threat model's limits) as `oxish-client` tests and a Lean protocol state machine | When each rule has a test; the threat model may stay as rationale |
| `docs/SYSTEM-REPORT.md`, `docs/BTOP.md` | No, hand prose | The JSON v1 report as a schema in code with a round-trip test; the applets' native tests | When the schema and tests exist |
| `docs/XSHT.md` | No, hand prose | `xsht help` for each command | When everything it states is in `xsht help` |

These documents define nothing and stay prose: `docs/DESIGN.md` (rationale; it
will point at the Lean, not at `SPEC.md`), `docs/ARCHITECTURE.md`,
`docs/DEVELOPMENT.md`, `docs/TESTING.md`, `docs/RELENG.md`, `docs/roadmap.md`,
`docs/SYNTAX-AUDIT.md`, `docs/PERFORMANCE-INFERENCE.md`, and the teaching
pages (`docs/user-tour.md`, `docs/getting-started.md`, `docs/agent-context.md`,
`docs/python-porting-guide.md`).
