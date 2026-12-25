# XSH formal project

This maintenance project uses the Lean release named in
[`lean-toolchain`](lean-toolchain). CI installs its official archive, which
[`lean-sources.lock.json`](lean-sources.lock.json) pins by size and SHA-256 in
the format of Buildlib's source locks.
Cargo builds and XSH products do not depend on Lean. [`Xsh.lean`](Xsh.lean)
imports mathematical models of selected XSH behavior. A `SPEC_PROVED` theorem
proves a property of its Lean definitions; it does not establish correspondence
with XSH source, indexed IR, Rust runtime, or host behavior.

[`coverage.json`](coverage.json) is the authority for coverage. It records
the frozen source commit and tree. A universal obligation is planned or
closed. A row closes only when its theorem covers the whole frozen core for
that obligation; it then names a public theorem in a module reachable from
`Xsh` that is not a fragment root, and the axiom audit rejects a closed root
that is absent, not a theorem, or outside the project modules. Read the
`universal_theorems` rows for the current closed obligations. A module that
holds a closed root needs no fragment row. The fragment roots below close no
obligation; each row's boundary names its
limits. The finite Rust-conformance ledger holds only the named tests that ran
against binaries built from that commit. Each case is evidence for its own test
only. The `artifact_certificates` list holds `ARTIFACT_CERTIFIED` records, one
per kernel-checked certificate: the artifact kind, the Lean definitions that
hold the artifact's bytes, the certificate theorem, its supporting and
rejection theorems, the proposition, and what it does not show. A certificate
proves a closed proposition about those bytes; it is not a fragment root and
closes no universal obligation. The fixed source/IR corpus, semantic scenario
suite, and replay runner have not been introduced. The ledger's bridge cases are
the fourteen named arithmetic and facts tests; other private bridge fixtures
are not conformance cases.

## Grammar

[`Xsh/Syntax/Grammar/`](Xsh/Syntax/Grammar) defines the XSH grammar.
`Productions.lean` is the definition: the productions and the operator table.
`scripts/ExportGrammar.lean` writes the Rust grammar data that the parser and
its tests read from it, and a Cargo test fails when that data drifts.
`Lexer.lean` defines the lexer and the token stream that the grammar reads; the
Rust lexer implements them by hand, the lexer corpus compares the two on every
source of the repository and on mutated copies and edge cases, and a recorded
digest of the Rust code makes a Cargo test fail when that code changes.
`Literal.lean` defines what a quoted literal stands for: the text, bytes,
environment name or f-string parts and the diagnostics; the lexer corpus
compares it with the Rust parser on the same sources, under its own digest.
`NumberLiteral.lean` defines what a number, duration or size literal stands
for, reusing `Values/IntegerOps`, `Values/DurationOps` and
`Values/FloatLiterals`, and how an f-string part's width spec is read; the
lexer corpus compares it with the Rust parser on the same sources, under its
own digest.
`NamesAndPaths.lean` defines binding and label positions, standard-module
shadowing, the resolved-import alias check and the bare-path diagnostic.
Its focused corpus uses the Rust parser, loader and checker.
`DocBlocks.lean` defines the `##!` and `##` documentation blocks, what they
document and their diagnostics; the lexer corpus compares it with the Rust
parser and checker, under its own digest.
[`Xsh/Syntax/Diagnostic/Render.lean`](Xsh/Syntax/Diagnostic/Render.lean)
defines the lines and columns of spans and the human rendering of a
diagnostic with its source excerpts, and proves that an excerpt line and its
marker line fit in 160 scalar values; the diagnostic corpus compares it with
the Rust renderer, under its own digest.
`Tokens.lean` is generated from the lexer's token kinds; do not edit it. `Lookahead.lean` defines
the lookaheads; the Rust grammar implements them by hand, the corpus checks
the two at every position, and a recorded digest of the Rust code makes a
Cargo test fail when that code changes. `Language.lean`
defines the sentences, `Recognizer.lean` proves its recognizer sound
(`recognize_sound`), and `WellFormed.lean` proves that the grammar is closed and
reachable and states the operator table's precedence facts.
`docs/TESTING.md` (Grammar proofs) has the commands that write the Rust data,
regenerate the token module, compare the recognizer with the parser,
compare the Lean lexer with the Rust lexer and compare the Lean diagnostic
rendering with the Rust renderer.
[`SPEC-PLAN.md`](SPEC-PLAN.md) orders the rest of the reference.

## Assignability

[`Xsh/Typing/Assignability.lean`](Xsh/Typing/Assignability.lean) defines which
type a value may stand where another is expected (`fits`, with `stored`,
`invariant`, the callable rules and the module contract rules), transcribed
from the checker in `src/sema/types.rs`. The checker implements it by hand.
[`corpus/typing.json`](corpus/typing.json) holds the checker's verdict on
every pair of types it compares while it checks the repository's sources and
on every pair of a set of generated types; the encoding is described in
`src/sema/types/typing_corpus.rs`. Build and run the check from the
repository root:

```sh
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build typing-corpus
.work/formal-build/bin/typing-corpus formal/corpus/typing.json
```

It exits 0 when every verdict agrees. The Cargo test
`typing_corpus_is_current` fails when the checker answers a committed pair
differently; `XSH_WRITE_TYPING_CORPUS=1 cargo test -p xsh --lib
typing_corpus_is_current` rewrites the corpus.

## Effect table

[`Xsh/Effects/ApiClassification.lean`](Xsh/Effects/ApiClassification.lean)
defines which effects a standard-library call and a method call require
(`moduleCallRows`, `methodRows`). After changing it, build the module and run
`scripts/ExportEffects.lean` from the repository root to write
`src/syntax/effects/table.rs`; the Cargo test
`syntax::effects::tests::rust_effect_table_is_generated_from_the_lean_definition`
fails while the two differ.

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/ExportEffects.lean
```

## Effect solver corpus

[`scripts/EffectSolverCases.lean`](scripts/EffectSolverCases.lean) writes
[`corpora/EffectSolverCases.txt`](corpora/EffectSolverCases.txt) from
[`Xsh/Effects/JointSolver.lean`](Xsh/Effects/JointSolver.lean) and
[`Xsh/Effects/Bounds.lean`](Xsh/Effects/Bounds.lean): 400 effect graphs from a
fixed seed with each declaration's known effects and unknown chain, and the
`scopedCheck` verdict for 4,032 calls under caller clauses and `without`
paths. The formal CI job regenerates it and fails when the committed copy
differs. The Cargo tests in `src/sema/check/effect_solver_conformance.rs`
replay every row against `EffectGraph::solve_with_external` and the checker.
After changing either model, regenerate the corpus:

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/EffectSolverCases.lean > formal/corpora/EffectSolverCases.txt
```

## Payload stores

[`Xsh/IR/PayloadStore.lean`](Xsh/IR/PayloadStore.lean) states which store an
unchecked read of a verified program indexes: the store of the payload being
read, whatever execution reads it, with a proof flag that only a verified
store gives. `execution_store_rule_is_unsound` shows the read outside a table
that the execution's own store would allow. A raw id carries no store, so
`named_rows_open_in_their_store` asks the caller for an execution of the store
that named it; the model shows why, and no Rust test covers every caller.

[`scripts/PayloadStoreCases.lean`](scripts/PayloadStoreCases.lean) writes
[`corpora/PayloadStoreCases.txt`](corpora/PayloadStoreCases.txt), all 168
opens and reads over a long and a short store.
`production_matches_lean_payload_store` replays them on two compiled programs
through `instruction_id`, `pattern`, `block_id` and the instruction decoders,
and checks that each read the model calls undefined, which it cannot run, is
outside the table.

## Runtime codes

[`Xsh/Runtime/Codes.lean`](Xsh/Runtime/Codes.lean) holds the codes that a
script or a trace consumer sees: the trace event kinds, process status kinds,
traceback frame kinds and retry stop reasons of `src/trace.rs`, and the error
facets and built-in error families (variants and the facets each implements)
of `crates/xsh-registry/src/errors.rs`. The Rust tables are the source, and
the module is generated from them; do not edit it. The Cargo test
`trace::lean::tests::lean_runtime_codes_are_generated_from_the_rust_tables`
fails when it is stale. `CodeFacts.lean` proves that each code list is
complete and its spellings are distinct, and that every facet has a built-in
source. The wording of error messages and tracebacks is not a contract;
`TraceEvent` and `Traceback` in `src/trace.rs` describe what traces and
tracebacks hold. `docs/TESTING.md` (Grammar proofs) has the command that
regenerates the module.

### Checking a candidate arithmetic translation

After building the Lean project, run the private checker from the repository root.

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/CheckTranslation.lean source.json facts.json raw-ir.json expected.json
```

Supply an `xsh-source-v1` document, an `xsh-checked-facts-v1` document and
the vertical `xsh-raw-ir-v1` document for that source. Supply the expected
calls from the test scenario independently of the candidate. The last file
is the ordered JSON array of observation records in the raw-IR format.
For example, this scenario calls function 1 with integers 12 and 9 and
expects it to return 3.

```json
[{"function":"00000001","arguments":["000000000000000c","0000000000000009"],"outcome":"value","detail":"0000000000000003"}]
```

Exit 0 prints `{"verdict":"accepted"}`. The checked facts and modeled
translation agree on the admitted source, and the recorded calls match the
scenario in order, arguments and outcome. Exit 1 prints `rejected` with the
first failed check. Inspect the named document, facts, translation or
observation sequence. Unsupported source and IR forms also take this exit.
Exit 2 reports a usage or file error. Pass four readable UTF-8 files of at
most 65,536 bytes each. Run with `--help` for the invocation.

The theorem `checked_submission_matches_scenario` connects every accepted
submission to `certified_facts_match_certified_ir` and the independent
observation records.
A run provides empirical evidence for the four files. A kernel-certified
artifact needs a theorem about those exact bytes. The calls fixture has a
positive scenario and an omitted-call control in
[`scripts/TranslationSubmissionCases.lean`](scripts/TranslationSubmissionCases.lean).
Actual Rust execution and the whole-core CERT-SOUND obligation remain open.

The vertical raw-IR exchange carries the string pool and canonical record-label
table under `integer-calls-conditional-local-fixture-v4`. The record-local source
and raw-IR pair is certified for four recorded calls, including division by zero
and an unread overflowing entry. The Lean admission and lowering theorems cover
one immutable, nonempty integer-field record local in a one-parameter `Int`
function, with entry values over the parameter and literals and a return over
those atoms and fields of that local. Fields have distinct non-keyword names;
spreads, updates, nested records, other statements, and calls of record-local
functions are outside this shape. The pair certifies the identified documents;
Rust execution is observed in finite bridge tests, not modelled.

Record construction and projection stay in the independent
[`BaseMachine`](Xsh/Semantics/BaseMachine.lean). Scalarizing fields in both
readers could make source and IR agree through the same projection mistake.
The machine's integer-record tag describes an exact ordered field shape;
relating it to Core membership's record-width rule remains separate work.
Record entries use canonical positions in the exported `names` table, and
field reads use the `strings` table. Both tables carry spellings rather than
process-local interner words. The bridge's
`record_local_labels_are_canonical_across_interner_states` test checks that
unrelated interning leaves the exported document unchanged.

The [record-local pair certificate](Xsh/Conformance/Vertical/RecordLocalPairCertificate.lean)
rejects its entry-order mutation through exact lowering even though the
recorded fixture results agree. That mutation does not demonstrate a semantic
ordering difference. Record facts remain a separate extension. Supporting
`IntFieldSlot` reads requires those facts because Rust selects that row form
from checker type facts. Callers of record-local functions must retain
projection as a machine step when their admitted shape is extended.

[`IR/Raw/Structure.lean`](Xsh/IR/Raw/Structure.lean) models the structural
`xsh-raw-ir-v1` document of an indexed store (scope `indexed-store-structure-v1`):
instruction, pattern, stage, value and driver tables with their tags named by
ordinal, payload words, blocks, functions, function metadata, parameters,
captures, strings, bytes, locations, copy pools, driver programs and the counts
of the semantic pools. The payload shape of every tag, the closed domains and the
resource-transferring instructions in [`IR/Raw/Schema.lean`](Xsh/IR/Raw/Schema.lean)
are generated from the Rust schema macros and codecs by a test-only exporter; the
width of each closed enumeration is the number of words its codec decodes. A Rust
test requires the generated text and the exported documents in
[`IR/Raw/Exported.lean`](Xsh/IR/Raw/Exported.lean) and
[`IR/Raw/ExportedFeatures.lean`](Xsh/IR/Raw/ExportedFeatures.lean) to match.
`document_decode_iff` shows that decoding is exactly the inverse of encoding on
documents whose rows have their declared arity. Raw-IR documents hold whole
programs, so `decodeDocumentCodes` parses them without the 64 KiB limit of the
other exchange documents, and the Rust raw-IR decoder does the same.
`decode_encode` sets `simp` `maxSteps` to 4000000 because its goal unfolds all 47
document fields at once.

[`IR/Raw/Spec.lean`](Xsh/IR/Raw/Spec.lean) states structural well-formedness,
`Spec.WellFormed`, without the checker. It imports only the document and shape
types and has no fuel, job list, scope, owner segment or budget. Each payload is a
sentence of its tag's shape grammar over the words of the table, and the rules
follow the raw-IR plan: exact tags, payload widths, one-based identities and the
`u32::MAX` sentinel, ranges, pools, patterns and stages entered at descending
indexes, owners and blocks, driver programs and steps, locations, and single
ownership of every claimed entry. [`IR/Raw/Agreement.lean`](Xsh/IR/Raw/Agreement.lean)
proves `verify_iff_wellFormed`: for every `Regular` schema the structural checker
accepts exactly the documents that satisfy `Spec.WellFormed`. A regular schema has
distinct tag ordinals and recursive shape names, and its recursive shapes reach no
pattern, stage, text pattern or recursion inside a block. `rawSchema_regular`
holds by evaluation, so `verify_rawSchema_iff` holds for the generated schema.
`budget_suffices` shows that the entry budget `(patterns + stages + 1) * (words + 1)`
is enough for every payload that fits with any fuel; a schema that recurs inside a
block can need more, which is why the theorem requires regularity. `verify_iff`
relates the Bool checker to its own Prop transcription `StructuralWF`, and
`fitFuel_mono` shows that more fuel never changes an accepted payload. These are
fragment roots about the Lean model.

The model enforces these rules of Rust's `FullVerifier`: function metadata with
zero reserved bytes, defined flags and a callable kind; parameter flags below 8 and
capture slots and binding identities inside the owning function; a present
location on every driver step; resource-transfer marks only on the eight
transferring instructions; every instruction read by its owner, every block read
only by its owner and every owned block read; every driver program except the
root imported once, never the root; driver slot rows with zero reserved bytes,
defined flags, a slot below the step's slot count, the temporary and definition
constraints and distinct slots and names within a step; writer identities in range;
regions that partition each program's steps in order; sync rows that are exactly
each region's shared slot names in increasing order, with their type and read and
write flags; and every step, region, slot, writer and sync row owned exactly once. The model is also stricter than Rust on
properties of how the builder emits IR, which real exported programs satisfy and
Rust does not check:

- an operand precedes the instruction that reads it;
- every pattern and stage row is read;
- block and parameter reserved bytes are zero;
- an unowned block is read at most once, and a value reads only unowned blocks;
- a `Use` step imports a program whose steps all come before it, which also rules
  out driver-program cycles;
- every driver step is checked, also when the document has no driver root;
- the decoder requires the document fields in the exported order.

Rust accepts documents that break these, so each is a retained difference, not a
Rust rule. The model does not check the semantic tables (types, signatures,
schemes, prepared values, validations, slot type facts, checked call targets and
binding-identity contents), the semantic content of driver writers (payload names,
binding-identity owners and locations, and the slot a writer names), the effect
words of driver steps, regions and programs, source spans, or which runtime
operations a program may use.

[`IR/Raw/Certificate.lean`](Xsh/IR/Raw/Certificate.lean) certifies the exported
points fixture and rejects 27 changes to it; the changes are listed in the
`artifact.raw-ir-structure` record. [`IR/Raw/FeaturesCertificate.lean`](Xsh/IR/Raw/FeaturesCertificate.lean)
certifies the export of `tests/fixtures/raw-ir-features.xsh`, which imports a
module and has patterns with a text pattern, a pipeline stage, prepared values and a
`Use` step, and rejects 13 changes to it, listed with the rules each breaks in the
`artifact.raw-ir-features` record. Among them, exchanging two pattern rows with
the words that name them breaks only the descending-pattern rule, while the
pattern-cycle and driver-program-cycle witnesses each break several rules. An imported module is named by its canonical path, so the
exporter replaces the checkout directory with `/xsh` in that document. These
theorems set `maxRecDepth` to 10000 locally because the kernel evaluates the whole
document. The model is structural only: nothing here shows that Rust's
`FullVerifier` makes the same decisions beyond these documents, or that the IR
executes correctly. No obligation id names the raw-IR structure work, and these
results close no obligation. They supersede the earlier synthetic four-tag
decoder model.

The independent base machine models integer-field record construction in source
order and field reads through named bindings. Its proofs cover preservation,
termination, and exclusion of record shape faults for well-formed executions;
these results do not establish source lowering or Rust correspondence.

The shared data foundation in [`Core/Types.lean`](Xsh/Core/Types.lean) and
[`Core/Values.lean`](Xsh/Core/Values.lean) represents the non-recovery type
families and raw value candidates. It reuses the existing scalar and integer
validation domains. Its kinded substitutions preserve callable metadata and
module contracts. Values retain raw Float bits, typed semantic references,
recursive error causes and nominal identity. The data laws do not establish
admissibility, complete type membership, execution safety or Rust conformance;
the fragment machines have not yet migrated to this foundation.

[`Core/Membership.lean`](Xsh/Core/Membership.lean) defines membership for the
represented value-type families, with row, export and union judgments. It
retains the environment-path list view, exact and open exports, and semantic
nominal provenance. [`Core/MembershipDecision.lean`](Xsh/Core/MembershipDecision.lean)
constructs a terminating decision and proves its result agrees with those
judgments. Retained stream and callable contracts are explicit predicates with
caller-supplied decisions. The model controls cover acceptance and rejection;
they are not Rust conformance evidence. Type admissibility, valid semantic
worlds, establishing and preserving the retained contracts, and integration
with source and execution remain open. TYPE-MEMBER is still planned.

[`Core/SymbolicEffects.lean`](Xsh/Core/SymbolicEffects.lean) represents finite
symbolic effect expressions with an arbitrary number of parameters and a mask
for each parameter. Exact inclusion and permission coverage are proved
equivalent to their judgments for every assignment. Only direct permissions
receive `io` closure; variable masks retain exact membership. Substitution agrees
with replacing assignments and preserves both relations for known replacements.
Unknown contracts propagate through each live substituted dependency and remain
distinct from a known empty contract. An erased error-only dependency gives a
counterexample to unconditional capture/substitution commutation with unknown
replacements. These are laws of the model: a false comparison witnesses an
assignment that fails, not an immediate Rust predicate rejection. Source
extraction, agreement with the Rust predicate decision, source effect
instantiation, inference integration and execution correspondence remain open.
`EFF-LATTICE` proves the finite effect-set lattice and exact `io` implication
closure for the Lean model only; it does not prove Rust extraction, diagnostics
or runtime effects. The recursive summary solver is described below.

[`Effects/InPlace.lean`](Xsh/Effects/InPlace.lean) initializes each declaration
with its direct effects and propagates one call edge at a time into the current
state. For any finite graph, complete passes reach the synchronous solver's
least solution by its existing iteration bound. Each pass may visit
declarations in a different order or revisit an edge. A complete pass that
changes no fact already has the least solution. The facts include finite
effects and the presence of an unknown dependency.

[`Effects/DiagnosticChain.lean`](Xsh/Effects/DiagnosticChain.lean) tracks the
names reported for an unknown dependency. Each internal summary edge prepends
its callee's name. Given direct diagnostic chains, complete edge passes select
the shortest reachable chain and break equal-length ties lexicographically.
Every selected chain comes from a route in the graph. After at most one pass
per declaration the answer is independent of visit order, and an earlier
unchanged pass already has that answer. Chain presence agrees with the finite
solver’s unknown bit when the direct seeds agree and contract-reading edges
point to declarations with explicit contracts. Rust graph construction, external
summaries, symbolic specialization and diagnostic rendering remain open.

[`Effects/Specialization.lean`](Xsh/Effects/Specialization.lean) checks one
call edge with symbolic effect arguments. Each nonempty parameter mask requires
a successful lookup. An explicitly unknown argument contributes a diagnostic
while the callee's direct effects and its other known arguments still
contribute effects. Folding the arguments in any complete order gives the same
known coefficients and diagnostic, including repeated visits. Error capture
removes only the error effect. An internal call prepends the callee's name to
the diagnostic, and an external call preserves its chain.

[`Effects/RecursiveSymbolic.lean`](Xsh/Effects/RecursiveSymbolic.lean)
propagates the known effects of recursive calls across declaration-specific
parameter scopes. Its graph also accepts fixed external summaries and explicit
declared contracts. A complete pass visits each call at least once. Any
sequence of complete passes reaches the least closed set of direct effects
and parameter masks by a finite bound, regardless of visit order. An earlier
unchanged pass gives the same solution. The proof covers these known
contributions even when a call has unknown arguments.

[`Effects/JointSolver.lean`](Xsh/Effects/JointSolver.lean) closes `EFF-SOLVE`
for the mathematical inference problem. Its inputs are a finite call graph,
direct effects and unknown reasons, declaration-specific parameter scopes, and
a checked substitution for each edge. The least solution satisfies independent
rules for direct and inherited effects, parameter masks, captured errors, and
inherited or newly introduced unknown reasons. Complete passes reach that
solution by a finite bound. An earlier unchanged pass yields the same answer.
The bound counts possible diagnostic chains and serves as a termination proof.
The implementation stops on an unchanged pass. The selected unknown diagnostic
has a finite derivation from a direct reason, an imported diagnostic or an
active unknown argument. Local calls prepend the callee to that derivation.
The solver returns the shortest such chain and breaks ties lexicographically.
It returns no diagnostic exactly when there is no derivation. Source locations
and known-effect clause violations remain outside this theorem.

A checked example introduces an unknown reason on the second pass while
retaining a time effect. Removing the forwarding edge changes both results.
[`Effects/JointReindex.lean`](Xsh/Effects/JointReindex.lean) proves that a
bijection on declaration identities transports the full solution, including
diagnostic names, across any complete visit schedules. `EFF-ORDER` remains
open for source declaration and import reordering: the frontend must establish
that the resulting graphs preserve the same declarations, calls, and parameter
bindings. Graph extraction, Rust refinement and runtime effect semantics have
separate proof boundaries.

[`Effects/CaptureRoutes.lean`](Xsh/Effects/CaptureRoutes.lean) characterizes
each known effect bit in the solved graph by a finite route through direct,
declared, imported, propagated and substituted contributions. Retagging call
edges for error capture preserves every non-error bit when the direct seeds
agree on that bit. If every outgoing call at a declaration captures errors,
its solved error bits equal its direct error bits. A captured call keeps the
same unknown reason while removing its known error contribution. These claims
assume the graph and direct seeds already represent the source; they do not
establish Rust graph extraction, diagnostic order, or source-level module
reordering. They do not close EFF-ORDER.

[`Effects/ModuleOrder.lean`](Xsh/Effects/ModuleOrder.lean) models the
dependency-first publication of module summaries. Each module reads its named
imports from previously published results. Permuting those imports or choosing
another complete dependency-first traversal preserves every module's result.
A file can construct its scoped effect graph from the imported summaries and
publish exports from its least solution. This assumes resolved import keys
and leaves source name resolution and graph construction open.

[`Effects/SourceOrder.lean`](Xsh/Effects/SourceOrder.lean) derives local
declarations, exported declarations and import aliases from top-level XSH
statements. For an unambiguous bundle and fixed module search results,
permuting those statements preserves the declaration and owning module of
each static local or qualified call. Complete module publications that read
these targets and their imported summaries consequently agree. The theorem
starts with calls already classified as static. Body elaboration, lexical
shadowing and Rust name-table correspondence remain open.

[`Effects/Bounds.lean`](Xsh/Effects/Bounds.lean) proves `EFF-BOUNDS` for
symbolic calls at classified lexical sites. A call is unconditionally
permitted exactly when its declaration clause and every enclosing valid
`without` region permit it under every parameter assignment. A generic call
can satisfy a residual constraint after specialization. A restricted site
rejects unknown and unrestricted calls. Nested regions accumulate exclusions
for their body and reject `without error`.

The proof checks a declared upper bound against the least recursive body
summary and each specialized call contribution. Callers read the declared
promise even when the body needs fewer effects. The theorem takes the lexical
path and scoped graph as input. Building them from source, classifying native
operations, and proving the provenance of delayed work have separate obligations.

[`Core/EffectPredicates.lean`](Xsh/Core/EffectPredicates.lean) models the
three-result decision for equality, inclusion, permission coverage and exclusion
over arbitrary parameter scopes. Known inclusion and coverage are accepted
exactly when their judgments hold under every assignment. A known rejection
has a semantic counterexample. Exclusion distinguishes universally safe,
universally prohibited and varying assignments. Equality acceptance is sound;
a redundant coefficient witnesses unresolved equality despite all-assignment
agreement. Unknown contracts retain their separate policy cases. Predicate
exclusion uses inverse permission coverage, including explicit error masks;
lexical-guard admissibility remains independent. Model controls exercise all
decisions and outcomes, symbolic `io` masks and error capture. The manual
production comparison covers all closed-mask pairs, all single-parameter mask
pairs and selected multi-parameter cases in a seventeen-parameter scope. Its
133,888 rows exercise all three outcomes of every predicate. The Rust consumer
constructs production contracts and calls `EffectPredicate::satisfaction`.
This finite comparison is separate from the frozen conformance ledger. General
source binding, inference integration and execution correspondence remain open.
These component proofs close no universal obligation.

[`Core/DeadlinePolicy.lean`](Xsh/Core/DeadlinePolicy.lean) proves selection
for arbitrary finite related states: a host-time order is represented by natural
monotonic ticks preserving and reflecting order, and the state relation maps
each host deadline in order, preserving identity, metadata and delivery state.
Under that assumption the selected scope is undelivered and expired, has the
earliest deadline, and precedes every equally early eligible scope; a selection
exists exactly when an eligible scope exists. Eligibility persists as supplied
ticks advance. The model also proves its delivery, close, finish, rearm, shield
and restore equations. These are model proofs, conditional on the relation and
clock abstraction; they do not prove that Rust or the host clock satisfies them.

The production selector receives borrowed deadlines and an explicit `Instant`.
A finite conformance comparison calls that function and Lean's `choose` for all
2,925 inputs with zero to three scopes, ticks zero through three, both delivery
flags, and observation ticks zero through four. Inputs embed ticks as nanoseconds
after one common epoch and retain duplicate identities. Strict decoding and
unique-input accounting reject unsupported, missing or repeated cases. Rust
tests also check identity and order through rearming, cleanup shielding,
restoration and closing with supplied instants. Both the top-level driver and
suspended frame runner enter a deferred action by saving its outer deadlines
and increasing cleanup depth. Leaving the action restores the saved deadlines
and decreases the depth. A nested-action test checks that ordinary shutdown
waits for the outermost cleanup and forced shutdown reaches the inner action.
These are test evidence, not
universal Rust refinement. Clock domain and unit correspondence, representable
instants and checked deadline addition, identity allocation, checkpoints, error
construction and resource execution remain host or implementation obligations.
CTRL-DEADLINE stays planned; no universal obligation is closed.

Shared type terms now carry an effect-parameter scope separately from type
variables. Callable policies retain symbolic effect bounds and keep pure,
procedure and producer kinds distinct. Type substitution preserves that scope;
effect substitution can change it. One traversal implements both operations.
Their general commutation law transforms the type replacements when applying
the effect substitution. Known effect substitution agrees with interpreting
the bound under the substituted assignment; unknown replacements propagate
through live dependencies. The existing membership decision uses zero effect
parameters and no type variables. Model controls check nested callable policies,
defaulted labels, error capture and unknown replacements. Type admissibility,
source binding, retained-contract authentication and machine integration remain
open. These data and substitution laws close no full-core obligation.

[`Core/ReferenceValidity.lean`](Xsh/Core/ReferenceValidity.lean) enumerates the
references carried by every shared value family, including nested error causes,
module exports and process-status segments. A supplied policy decides which
references are retained. [`Core/Store.lean`](Xsh/Core/Store.lean) instantiates the
existing typed-cell API with that policy and the shared membership judgment.
A write succeeds exactly for a mutable present cell whose candidate satisfies
both checks. An unretained reference rejects the write without changing any cell.
The proofs quantify over the shared value domain. Controls exercise every
reference kind, nested payloads and real store acceptance and rejection.
This is not a proof of reference ownership, liveness, heap closure, contract
authentication, type admissibility, machine integration or Rust conformance.
Those obligations remain open. TYPE-MEMBER remains planned.

[`Semantics/CoreWorld.lean`](Xsh/Semantics/CoreWorld.lean) is the semantic
foundation interface. Its types and values are the Core types and values, its
store is the Core store guarded by reference retention and Core membership, and
its environments resolve names through binders to activation cells. Assignment
and declaration return a committed store, a `type-error` failure with the old
store, or an internal fault for a missing, immutable or occupied cell. `try`
recovery catches only catchable failures and propagates `type-error`.
[`Semantics/Connected/CoreEmbedding.lean`](Xsh/Semantics/Connected/CoreEmbedding.lean)
embeds the connected machine's runtime types and values into Core, and a
connected value with a connected type is a Core member of that type's image.
The callable contract decision is noncomputable and uses classical proposition
decidability. The connected store in
[`Semantics/Connected/Store.lean`](Xsh/Semantics/Connected/Store.lean) is
guarded by `StoreTyped`: every cell stores the Core typing
(`CoreWorld.HasType`) of its embedded value at the embedded type, together with
the connected typing the machine's lemmas pull back from that stored proof.
The guard admits exactly the connected members, so connected steps are
unchanged.
[`Semantics/Connected/CoreBridge.lean`](Xsh/Semantics/Connected/CoreBridge.lean)
adds checker monotypes and shows that an accepted connected write commits in
the corresponding Core store from the stored Core typing. Connected nominal
types over non-record bases, and row or argument sorts, have no Core image.
Core record membership is wider than the connected check, so a connected
rejection is not a Core rejection. The bridge is a fragment root, not a
full-core obligation.

[`Semantics/Connected/AuthenticatedCore.lean`](Xsh/Semantics/Connected/AuthenticatedCore.lean)
uses the same structural embedding proof with a function-table-authenticated
membership world. Every connected value with a connected type, a Core type
image and the machine's callable invariant is a member of that image in the
authenticated world. This includes nested records, results and nominal
records, instantiated functions and ordinary builtin functions.
[`Semantics/Connected/AuthenticatedMembership.lean`](Xsh/Semantics/Connected/AuthenticatedMembership.lean)
extends this to every representable typed store cell after every typed connected
execution. Bindings, assignments and function entry check each instantiated
callable carried in records, results and nominal values against the function
table before committing to the store. User-defined function signatures are
recomputed from their scheme and captured instantiation; builtin signatures
must have their corresponding shape. Every machine execution preserves the
check for every stored value when the initial store satisfies it. A checked
top-level user function is a member in the authenticated world when its
captured substitution is well sorted and its signature has a Core image.
The check does not authenticate scheme values or uninstantiated callables.
[`Semantics/Connected/AuthenticatedSourceMembership.lean`](Xsh/Semantics/Connected/AuthenticatedSourceMembership.lean)
applies that result to an invocation derived from admitted source and a
function built from its scoped checked facts. For every successful runtime
instantiation, [`SourceEntryCertificate.lean`](Xsh/Semantics/Connected/SourceEntryCertificate.lean)
derives sorted substitutions, parameter and result runtime types, typed nodes,
unique parameter and local binders, compatible propagation, and grounding for
typed reads of parameters in any unique scope containing them. A structural
proof over node typing also shows that local binders are disjoint from the
incoming parameter scope, including inside branches and value blocks. The
resulting membership theorem requires grounding of the whole generated body
under a well-sorted proof-only extension of the runtime substitution. An
accepted function with a value block that always returns leaves the block's
completion type unconstrained, so identity-only grounding fails even for a
successful runtime instantiation. A canonical sorted proof-only extension closes
every substituted monotype and every type of a typed node while preserving the
built body's typing, parameter types and propagation checks. A structural proof
through nested expressions, branches and statements constructs the whole-body
machine certificate exactly when a finite scan finds ordinary binding kinds and
closed storage types under the actual runtime substitution. The source
membership theorem uses that scan for every successful instantiation; the
scoped source fixture satisfies it for all of its instantiations. A further
structural proof replaces that universal condition with one sufficient syntax
check on the generated body: binding kinds are ordinary and binding initializers
contain no function return. That check passes for the scoped source fixture.
[`SourceInitializerSyntax.lean`](Xsh/Conformance/Connected/SourceInitializerSyntax.lean)
proves a related syntax invariant for every function in an admitted source unit,
including nested statement-level effect regions.
[`SourceGeneratedMembership.lean`](Xsh/Semantics/Connected/SourceGeneratedMembership.lean)
proves that the generator preserves this invariant and that every scoped entry
built from an admitted source passes the generated-body check. The public
membership theorem therefore needs no additional grounding, scan, or initializer
check premise for such entries. The same source-built entry also supports an
invocation with arbitrary runtime arguments that are typed and authenticated
against its function table, including nested structured and callable values.
A further theorem permits a whole function table when every user-function entry
comes from a successful scoped build of the admitted unit; builtin entries may
also be present. [`SourceTableConstruction.lean`](Xsh/Semantics/Connected/SourceTableConstruction.lean)
constructs such a table from successful scoped builds and checks each entry's
decoded declaration ID against the facts target and source name and body site.
The general constructor permits partial or repeated plans. The
[`CompleteSourceTable.lean`](Xsh/Semantics/Connected/CompleteSourceTable.lean)
constructor instead requires exactly one plan for each exported body row, checks
unique declaration IDs and rejects builtin collisions. It proves every such row
has an entry with matching source and facts identity, and composes that table
with execution membership. The checked producer exports generic body rows rather
than every source function: its Rust-backed projection document has two
functions and one generic body. [`MixedProjectionExecution.lean`](Xsh/Semantics/Connected/MixedProjectionExecution.lean)
connects that admitted projection source and its decoded generic call facts to a
checked monomorphic caller expression in a populated global scope. Its concrete
connected-machine execution evaluates the record argument, calls the generic
callee, returns `7`, and preserves stored instantiated-function contracts.
[`SourceCallerExecution.lean`](Xsh/Semantics/Connected/SourceCallerExecution.lean)
decodes the checker-produced caller signature and call-site evidence, validates
the admitted caller body and declared result, and constructs the caller.
[`SourceFieldTable.lean`](Xsh/Semantics/Connected/SourceFieldTable.lean) also
generates the generic callee from its source and checks its field and qualified
body facts. It constructs both table entries and the initial stored scheme,
checks coverage of the two admitted functions, and executes the resulting
machine while preserving stored instantiated-function contracts.
[`SourceFieldMembership.lean`](Xsh/Semantics/Connected/SourceFieldMembership.lean)
proves authenticated Core membership for every representable value in its
initial and final stores. The stored generic scheme is authenticated against
the constructed table; its Core embedding is the procedure class. The caller
constructor supports a no-argument function with one literal-argument call;
the field constructor takes a checked field body and derivation. Scoped entry
construction does not yet accept the nested call or populated globals. General monomorphic body
construction, whole-program table completeness and Rust loading remain open. The general membership theorems
assume runtime argument values and do not derive them by evaluating source argument expressions. Scoped builds
still use an empty global scope. Source acceptance is unchanged. Full Rust execution
correspondence remains open.
Scheme-function values embed as the procedure class, so
Core membership at that class does not authenticate their scheme; the separate
machine invariant carries that information. The underlying generic store guard
still uses the original bridge world; the connected machine transitions apply
the additional check. Streams, full source grounding and Rust correspondence
remain open. TYPE-MEMBER remains planned.

The `environments_and_typed_stores` fragment root is in
[`Proofs/Core/Env.lean`](Xsh/Proofs/Core/Env.lean). It quantifies over every
Core world, type and value: lexical and activation resolution, captures, the
lookup chain, the stored-member invariant, assignment and declaration
acceptance and effects, and `type-error` failures that keep the store and
escape `try`. Only whole-cell assignment is modelled; field and index path
writes, compound assignment and patterns are not. Cleanup during the unwind belongs to the control machine and is
not modelled here. The witnesses accept a `UInt` write, reject `-1` with the
store unchanged, keep NaN Float bits, and detect a store without its guard and
a mutated binder.

The `store_writing_forms` fragment root is in
[`Proofs/Core/Writes.lean`](Xsh/Proofs/Core/Writes.lean), over the forms of
[`Semantics/CoreWrites.lean`](Xsh/Semantics/CoreWrites.lean). It is stated on
the CoreWorld API over resolved targets with selectors and the right side
already evaluated, so it does not close BASE-ENV, which needs a meaning over
`Statement`, `AssignTarget` and `BindingTarget` syntax.

- `let`/`var` with a `BindingTarget` is `declareTarget`. SPEC 7: "all fields
  are selected before any name becomes visible"; the declaration commits every
  cell or none, and `_` binds nothing. `..` (`hasRest`) is ignored because
  records are width-compatible, which matches Rust.
- `target sel… op= right` is `assignStatement` and `assignPath`. Selectors
  evaluate in path order, and a negative key into `Map[UInt, V]` fails with the
  catchable schema error at its own selector, before any later selector and the
  right side run, as Rust does. The update
  then commits on the store the right side left, re-checks the whole cell, and
  a compound operator reads the target at commit (SPEC 7). An index outside
  the list, a missing key under a deeper selector or a compound operator, and
  an operator failure are runtime failures that `try` does not capture
  (SPEC 8.8). A `=` write to a missing key inserts in key order (SPEC 4.5). A
  field write on a filesystem entry publishes the entry's field record, which
  follows Rust; the SPEC does not say. A key write into a record held in a
  `Map[Str, V]` cell publishes a key-sorted map, and inserting into a
  key-sorted map keeps it sorted. A present, mutable member cell with a typed
  path never reaches an internal fault, a well-typed destructuring never
  reaches `malformedTarget`, and a field write through a nominal type, which the checker
  rejects (`check.assign-target`), is not a typed path. The operator meanings
  and the runtime error values are parameters; Rust's write path raises
  `missing-field` for a missing key. BASE-STEP owes the instantiation of
  `Operate`, including that list `+` is `concatenate` (SPEC 4.5), which
  VAL-STORE's `+=` clauses take as a premise.
- `e"NAME" = value` is `setEnvironment`; a NUL value is the uncaught
  `nul-argv` failure of argv conversion (SPEC 10.5, 11.4).
- `unwind` runs the cleanups of a block in reverse order of registration on
  the store the failure left; an earlier failure stays primary and, after a
  committed body, the first cleanup failure becomes primary; `try` catches only
  raised errors.

The witnesses commit a field write and read it back, reject a negative `UInt`
field, show that out-of-range indices, `/=` by zero and a missing key under
`+=` are not caught, that a negative `Map[UInt, V]` key fails at its own selector before
a later selector writes the store, that a missing key is inserted in key order,
that `{b, a}` held in a `Map[Str, Int]` cell takes `"c"` as `a, b, c`, that `x += e` reads
`x` after `e` while `x = x + e` reads it first, that an entry field write and
a record-in-map key write publish values, and that the last registered
cleanup runs first. Mutants that each falsify a conjunct: counting a negative
index from the end, defaulting a missing key, appending an inserted key, a
non-atomic destructuring, and a cleanup failure that replaces the primary one.

The `syntax_directed_store_writes` fragment root is in
[`Proofs/Core/Statements.lean`](Xsh/Proofs/Core/Statements.lean), over
[`Semantics/CoreStatements.lean`](Xsh/Semantics/CoreStatements.lean). It gives
the store-write meaning of `let`, `var` and `const` (also under `export`) and
of assignment over the frozen core's `Statement`, `BindingTarget` and
`AssignTarget` syntax. A declaration evaluates its initializer, resolves its
target to cells and checker types, commits through `declareTarget`, and binds
each name so that `Environment.cellOf` resolves it to its cell; a well-typed
destructuring never reaches `malformedTarget`. An assignment resolves its root
through `cellOf` and runs `assignStatement` on its flattened selector path, so
every `store_writing_forms` fact applies; `e"NAME" = value` converts the value
and sets the overlay. A block runs in a new lexical scope and leaving it
restores name resolution. The oracles are the name table's spellings,
BASE-STEP's expression and index evaluation, the checker's binder, cell and
type for each declared name, and argv conversion (SPEC 11.4). The witness runs
`var n: UInt = 0; n = 5; n = -1` as a block: the last write is a `type-error`
that keeps `5`, and after the block `n` no longer resolves; a block without
its scope exit still resolves `n`. BASE-ENV stays planned: `for`, `guard let`,
`match`, `if let` and `while let` bindings, comprehension and `retry` targets,
`with`, resource and `tempdir` scope bindings, parameter binding at call,
`use` aliases, declaration names and captures have no meaning here.

Three fragment roots cover the expression evaluator in
[`Semantics/CoreEval.lean`](Xsh/Semantics/CoreEval.lean):
`covered_expression_evaluation` in [`Proofs/Core/Eval.lean`](Xsh/Proofs/Core/Eval.lean),
`preservation` in [`Proofs/Core/EvalTyping.lean`](Xsh/Proofs/Core/EvalTyping.lean)
over the typing judgment in [`Typing/Core/Expressions.lean`](Xsh/Typing/Core/Expressions.lean),
and `evaluated_store_writes` in [`Proofs/Core/EvalStatements.lean`](Xsh/Proofs/Core/EvalStatements.lean).
The evaluator is fuel-bounded and covers `Syntax.Core` literals, names (locals,
then `Environment.cellOf` and the store), list and named-field record
literals, field reads, list, map and record indexing, `not` and negation,
short-circuit `and` and `or`, the Int, Float, Duration, Str and Bool operators
(with both `Duration * Int` and `Int * Duration`), list `+`, `if`/`else`, and
positional calls of let-free functions. A negative literal index is evaluated
by BASE-NUM negation and counts from the end of a `List` only, so `-0` is `0`
and a map receives the negative key (SPEC 6.6). A function body evaluates in
the environment the function was defined in. Operands and arguments evaluate
once, left to right. A finished result is the same at every larger fuel.
Every value is a member of the type the typing judgment gives, in a typing
context whose names hold members and with every function typed at its
signature in a context its own defining environment satisfies; the judgment is defined from the SPEC 6.2 operator table, not from
the evaluator. Every failure is a runtime failure, which `try` propagates
(SPEC 8.8), or the raised error of a `Result[Bool]` condition's `Err` in an
`if` expression, which `try` catches (SPEC 8.3). Operator results are BASE-NUM's `ArithmeticMeaning`,
`FloatMeaning` under the context's `NaNPolicy`, `ComparisonMeaning`, IEEE
equality, `IntegerExact` and `NegationMeaning`, the `DurationOps` results, and
list `concatenate`. `evaluated_store_writes` answers BASE-ENV's
`Oracles.evaluate` and `Operate` with the evaluator: declarations commit the
evaluated value or fail with its failure, a well-typed initializer never
reaches `malformedTarget`, and `+=` on lists is `concatenate`, discharging the
`store_writing_forms` deferral for that `Operate`. The witnesses give
`division-by-zero`, `integer-overflow`, `index-out-of-range`, `missing-field`
and `missing-key`, each propagated by `try`, and give `[7, 8][-0]` as `7`,
`m[-1]` as the `-1` entry, and `2 * 1s` as `2s`. Mutants each falsify a claim:
`(1 / 0) + [][0]` with the right operand first reports `index-out-of-range`, a
strict `and` fails on `false and [][0]`, the remainder BASE-NUM rejects gives
`0` for the minimum `Int` `% -1`, reading a negative literal as a positive
distance fails on `-0` and reads `m[1]`, and running a body in the caller's
environment makes `let x = 1; fn f() { x }; { let x = 2; f() }` give `2`
rather than `1`. BASE-STEP
stays planned. Method calls (so `IntToFloatMeaning`, `ToIntMeaning` and
`BitsetMeaning`), UInt arithmetic, `?`, `try` and raised failures, `??`, `in`,
sets, guarded `?.` and `?[]`, slices, map literals, record spread, shorthand,
computed and path fields, comprehensions, pipelines, closures, named, spread
and splice arguments and defaults, collection equality, host requests and the
`Map[UInt]` key Schema failure have no meaning here.

The `statement_control` fragment root is in
[`Proofs/Core/Control.lean`](Xsh/Proofs/Core/Control.lean), over the statement
machine in [`Semantics/CoreControl.lean`](Xsh/Semantics/CoreControl.lean). The
machine runs `let`, `var` and `const`, name and field-path assignment,
environment assignment, expression and bare-block statements, `if`/`else` and
`if let`, `while` and `while let`, `for` over a `List`, `loop`, `break`,
`continue`, `match` with literal, binding, wildcard, record and list patterns
and guards, `return`, `assert` and sugar through its expansion. A block function
body runs in its defining environment with its tail expression as its value.
Each block, branch, iteration and arm is a scope: leaving it restores the
environment and locals and drops the cells allocated inside it. Outcomes are
normal completion, `break`, `continue`, `return` with a value, a failure (raised,
runtime or type error, so `try` captures exactly the raised ones, SPEC 8.8), an
internal fault, stuck, unsupported, and out of fuel. The root proves that a
finished block or statement list is the same at every fuel, that every outcome
keeps the cells it started with at their types, that blocks and control
statements restore their scope and so keep a frame consistent with any typing
context it satisfied, that `while false` completes unchanged, that a loop ends
normally on `break` while a block passes it on, that `return` skips the rest
of a block and leaves a `for` loop, and that pattern captures and `for`
targets bind cells that resolve in the bound body. `if let` and `while let`
use the new `Expr.patternCondition`, mirroring `ArenaExprKind::PatternCondition`;
a pattern that cannot fail is an optional binding that rejects `null`. The
witnesses show that shadowing restores after a block, that a `for` variable
does not resolve after the loop, that `continue` skips the rest of the body
but advances, that a nested `break` ends only the inner loop, and that
`return` leaves a loop and a block function body. Three mutants are rejected:
a `for` that leaks its variable, a `break` that ends two loops, and a `return`
that only breaks. BASE-STEP and BASE-ENV stay planned: `Status` conditions,
`for` over streams, maps, strings and bytes, `break` with a value, `return`
without one, index-selector assignment, `defer`, `errdefer` and cleanup,
`guard let`, `with`, resource and `tempdir` scopes, `yield`, `exit`,
declarations, commands, and alternation, alias, constructor, type and text
patterns have no meaning here.

The `deferred_cleanup` fragment root, also in
[`Proofs/Core/Control.lean`](Xsh/Proofs/Core/Control.lean), covers SPEC 8.7.
`defer` and `errdefer` register their action, newest first, with the names it
resolves; leaving a block runs the pending actions on normal completion,
`break`, `continue`, `return` and failure, newest first and each once, on the
store the block left. An `errdefer` runs only when the block leaves with an
error: a failure, an `Err` returned through it, or one of its own later
actions failing. A failing action is a cleanup failure: an earlier failure
stays primary and the cleanup failure is reported, and otherwise the first
cleanup failure becomes primary and is never replaced. Each call runs in its
own activation, a declared name's cell being its binder in that activation, so
a recursive block body gets fresh cells; the callee cannot write its caller's
cells, and its cells end with the call. The witnesses compute `sum(2) = 3`
through a body that declares `var acc`, run a loop body's `defer` once per
iteration and on `break`, return `1` from `var x = 1; defer { x = 2 }; return x`
before the defer sets `x`, skip an `errdefer` on a normal exit and run it on a
failure, run two defers newest first, and keep the original failure primary
over a cleanup failure. Five mutants are rejected: calls sharing the caller's
activation, registration-order unwinding, skipping defers on `break`, running
`errdefer` on success, and a cleanup failure masking the original one.

The `error_handling` fragment root, in the same module, covers the error core
of SPEC 8. `?` and a conversion unwrap `Ok` and raise the error of `Err`, which
is the raised class together with failed assertions and the `Map[UInt]` key
`Schema` failure; a statement-position `Err` fails its statement. `try { ... }`
is a value block whose raised failure becomes `Err` and whose completion is
`Ok` of its tail; runtime and type failures, `return`, `break` and `continue`
pass through it, and because the failure leaves the `try` body, that body's
`errdefer` runs while the block containing the `try` continues. A value
block's tail is its value, so an `Err` tail leaves it normally and its
`errdefer` is not due. Each `retry` attempt is a value block: a raised failure
the `on` filter selects runs the attempt's defers, takes the next delay as an
observation in `Frame.waited`, and runs again, and the result is `Ok` of the
first success or `Err` of the last failure. A block function body has a
return kind: a `Result` function returns a raised failure, a primary cleanup
failure included, as its `Err` and wraps plain values in `Ok`, and any other
function fails the call. The witnesses show `?` skipping the rest of a `try`
body and running its `errdefer`, `try` capturing a failed assertion but not an
`index-out-of-range`, a three-attempt `retry` running its attempt `errdefer`
twice, a cleanup failure reaching a `Result` function's caller as `Err` and a
plain function's caller as a call failure that `try` captures, and a tail
`Err` running a function's `errdefer` but not a value block's. Four mutants
are rejected: a `try` that captures runtime failures, a tail `Err` treated as
a normal exit, a `retry` that skips attempt defers, and a `Result` function's
cleanup failure escaping as a call failure.

### BASE-ENV and BASE-STEP gap list

`xsh-lean.md` closes BASE-ENV and BASE-STEP "only when their theorems hold for
the frozen core's syntax, values and host request families"; BASE-STEP also
needs every numeric step result to meet the BASE-NUM meanings, including
`IntToFloatMeaning`, `ToIntMeaning` and `BitsetMeaning`. This list is every core
form the expression evaluator and statement machine still leave
`.unsupported` (P: pure, E: needs clocks, processes, the filesystem or the host
environment).

Statements:

- every stage but value calls, argument-free `where`, `map`, `flat-map` and `tee`,
  `drop(n)`, `enumerate`, `sort`, `sort-by`, `batch(count:)`, `unique-by`,
  `group-by`, `repeat(n)` and `zip(other)`, a `take(n)` after them, and
  a closing `count()`, `collect()`, `sum()`, `first()`, `last()`, `min()`,
  `max()`, `any`, `all`, `fold`, `reduce`, `each`, `count { key }` or
  `reduce-by`, and a `Stream[T]` from anything but a producer (E)
- `use` aliases, which need module loading (E)
- `cli main` declarations, which need the host argument model (E)
- `with` resource scopes, signal hooks and command statements (E)

Expressions:

- regex patterns outside the `Values.Regex` subset (the `x` and `u` flags,
  look-around, backreferences, `\b{...}`
  boundaries, POSIX and negated Perl classes inside brackets) and invalid
  ones, whose `regex.compile` `Err` the model does not tell apart (P);
  `regex.compile` of a pattern in the subset is `Ok` of it, and a regex
  literal in the subset (literals and escapes, hex code points included,
  `.`, bracket and ASCII Perl classes, ranges with escaped ends, `^`, `$`,
  `\A`, `\z`, `\b`, `\<`, `\>`, groups, named groups, alternation, greedy
  and lazy repetition, and the `i`, `m`, `s`, `U` and `R` flags and `-u`, a flag
  group's flags holding to the end of its group and `i` folding each class
  span's ASCII letters once, as regex-lite does) evaluates, and its `matches`, `find`,
  `captures` and `replace(with:)` follow a leftmost-first backtracking
  matcher, byte offsets and Rust's empty-match iteration and `$` expansion,
  as the binary gives for a battery of fifteen patterns and the flag,
  escape and class cases of `regex_flag_witness`; a path literal is the path of its text with its
  escapes decoded as a string's are (`decodeEscapes`), as the binary reads
  `p"a\tb"` and `p"\u{e9}/\\"`, text that is not valid UTF-8 being a lexical
  error
- equality of filesystem entries, commands and the owner-less streams
  `fs.ls` builds, which compare by their buffered items (P)
- methods other than the numeric, list, map, set, record and `Bytes`
  methods, the `Path` and `Digest` methods, and the text
  methods `byte_len`, `count_chars`, `is_empty`, `starts_with`, `ends_with`,
  `reverse`, `split`, `wrap`, `base64_decode`, `base32_decode`, `find`, `replace`, `lines`, `trim`,
  `words`, `fields`, `count_words`, `count_lines`, `squeeze`, `delete`,
  `translate`, `byte_at`, `byte_slice`, the integer parse methods,
  `parse_float`, `lower` and `upper` (P)
- `within` scopes (E), `tempdir` (E),
  `spawn`, `wait`, run forms, pipelines and stream stages and their callbacks
  (E).

The frozen parser rejects `$?` with `parse.last-status`. Scripts bind the
`Status` returned by `run.status` to inspect a command result.


Writes and values: stream declarations, which need the stream model (E);
leading-dot variants whose expected type comes from anything but an annotated
binding, a declared result's tail or a `return` in the body's statements, a
parameter's annotation, or a value `if` or `match` branch, value block tail, `List[T]`
element, `Map[K, V]` brace value, annotated record-schema field, or `Ok(...)`
or `Result[T, E]` `Err(...)` payload under one of those, or the other operand
of `==` and `!=` (P).

Binders: declared types still come from the resolution oracle (P); the
resolution pass is tied to the machine for statements and statement lists
(`statement_resolution`), for pattern captures and comprehension targets
(`capture_resolution`, with capture names from `pattern_names`), for
function bodies (`body_resolution`) and, from `runScript`, for the scopes at
each top-level function's declaration (`hoisted_scopes`,
`script_body_resolution`); that every closure a call finds is one hoisting
or a declaration bound holds by the machine's construction, not a theorem
(P).

The `resolution_and_captures` fragment root adds the syntax-directed
resolution pass (`staticResolve`, `staticUses`, `staticCaptures`), the
`Represents` link between the machine's lexical environment and the pass's
scopes, and writable captures: a call of a local function returns with the
caller's cells as the callee left them, and the callee may
write a caller-held cell only when it is one of the closure's captured mutable
cells (SPEC 9.2). Its witnesses are a counter closure, a write that reaches the
captured cell rather than the call site's shadowing one, and the pass on a
straight-line program; the mutants lose the write or write the call site's
cell.

Set literals, set comprehensions and comparison chains are rejected by the
parser (`parse.set-literal`, `parse.comparison-chain`), so the syntax model has
no form for them.

The `structural_equality_and_membership` fragment root, in
[`Proofs/Core/Equality.lean`](Xsh/Proofs/Core/Equality.lean), gives `==`,
`!=`, `in`, `not in` and the set operators their meaning on every operand
pair (SPEC 4.5, 6.2, owner decision 1). `==` is the structural equality
`valueEqual`: Floats compare by IEEE value at every depth, list items pairwise,
map entries and record fields by key whatever their order, set elements as
sets, `Ok` and `Err` payloads structurally, variants by declaration, name
and payload (a `Fault(1)` of another enum is unequal), errors by every
field of their data with payloads and causes compared structurally, callables
by kind and runtime identity, process, network-job, filesystem-root,
filesystem-lock and SSH-session handles by runtime identity, and a `null`
equals only `null`. As the verification binary gives `true`, `false` and
`false` for `Probe.Bad(value: 0.0) == Probe.Bad(value: -0.0)`, two `Bad`s
holding NaN, and `Bad` against `Other`, and `true false` for a callable
against itself and against another declaration, so do the witnesses; the
binary compared error payloads by raw bits until the fix that made a payload's
Float compare by IEEE value.
`in` is substring containment in a `Str`, byte containment in `Bytes`, an equal
item in a `List`, a `Path` entry of `env.PATH`, key presence in a `Map` (a key
whose value is `null` is present), an element of a `Set`, a `Str` label of
a record, and a `Str` or `Path` in the display text of a `Path`, here its
bytes when they are valid UTF-8. `|`, `&` and `-` give the distinct elements of the union,
intersection and difference, and two sets with the same elements are equal
however they were built. Its witnesses agree with what the verification
binary prints for the same programs: `[1.0, -0.0] == [1.0, 0.0]`,
`[nan] == [nan]` and `nan in [nan]` are `true`, `false` and `false`; an `Int?`
holding 3 is not `null`; `{b: 1, a: 2} == {a: 2, b: 1}`; a `null`-valued map
key is present; and `s | t`, `s & t` and `s - t` for `s = set.from([3, 1, 2])`
and `t = set.from([2, 4])` are `[1,2,3,4]`, `[2]` and `[1,3]`. The mutants it
rejects are raw-bit Float equality, record equality in written field order,
membership that requires a non-`null` map value, and a union that
concatenates its operands, variant equality by name alone, error payloads
compared by raw bits, and callable equality by kind alone. Streams compare
by runtime identity, as handles do, as the binary's `true false` for a
producer's stream with itself and with a second call's shows; filesystem
entries and commands are not compared; process errors compare
every field, their status field by field (`processErrorEqual`), as the
binary's `true false` for an error with itself and two runs' errors shows;
modules
compare by their exports whatever module they are, as the binary's `true
false true` for one module twice, different exports and another module with
the same exports shows, process
statuses compare field by field with each segment's process by runtime
identity (`statusEqual`), as the binary's `false false true` for two runs of
`true`, a run of `false` and a status with itself shows, a `Path`'s display text for membership is its bytes decoded lossily
(`LossyUtf8`, one U+FFFD per maximal ill-formed subsequence, as Rust's
`from_utf8_lossy`), and String containment is stated on
code points. The set order is map key order only if `keyBefore` is a total
order, and that is not proved.

The `match_values` fragment root, in
[`Proofs/Core/MatchValues.lean`](Xsh/Proofs/Core/MatchValues.lean), adds
`match` as an expression (SPEC 6.8). The subject is evaluated once and the
arms are tried in order: a failing pattern or guard passes to the next arm,
and the first arm that selects the subject gives its body's value in a scope
holding the pattern's captures, which do not resolve after the match. A match
with no such arm, statement or expression, fails with the runtime
`match-no-arm`, which `try` does not capture; before this root the statement
machine was stuck there. Its witnesses follow the verification binary: a
holding guard selects its arm, a failing one falls through to `else`, a
block body gives its tail, and a statement `match` over `3` with only a `1`
arm exits 3 with `match-no-arm`. The mutants it rejects ignore guards or bind
the captures in the enclosing scope. Exhaustiveness belongs to the checker
and is not modelled.

The `slices_and_guarded_hops` fragment root, in
[`Proofs/Core/Slices.lean`](Xsh/Proofs/Core/Slices.lean), adds slices
(SPEC 6.6) and the guarded `?.field`, `?[index]` and `?[low..high]`
(SPEC 6.7). A slice of a `List`, a `Str` by Unicode scalar values or `Bytes`
by bytes is a contiguous run of it; a negative bound counts from the end,
both bounds are clamped into the value, an omitted bound is its start or end,
and an end before the start gives an empty value. A guarded operation on a
`null` receiver is `null` without evaluating its index or bounds, a `Result`
receiver propagates as `?` does, and any other receiver runs the ordinary
operation. Its witnesses follow the verification binary: `xs[-3..]`,
`xs[2..1]`, `xs[-10..10]` and `xs[..-1]`, `"aé🦀"[1..3]` as `é🦀`,
`"hello"[..-1]` as `hell`, `b"abcdef"[2..5]`, and `null` receivers whose index
is a division by zero. The mutants it rejects evaluate the index before
testing the receiver, or read a negative start as zero. A guarded method call
is outside the model, as methods are.

The `brace_literals` fragment root, in
[`Proofs/Core/Records.lean`](Xsh/Proofs/Core/Records.lean), adds record
spread, shorthand, computed and path fields (SPEC 6.4). A brace literal with
a computed key is a map, its constant labels `Str` keys; otherwise it is a
record. Entries evaluate once in source order, a computed key before its
value; a later field or spread replaces an earlier field of that label; and a
path entry replaces the existing nested field it names and adds none. Its
witnesses follow the verification binary's output for `{...defaults,
...overrides}`, `{...defaults, jobs: 9}`, a functional update of
`build.flags.debug`, and `{[ext]: 1, other: 2}` and `{[ext]: 1, [ext]: 5}`. The
mutants it rejects evaluate a computed key's value first or let earlier
fields win. The checker's spread and update rules are not modelled.

The `control_conditions` fragment root, in
[`Proofs/Core/Conditions.lean`](Xsh/Proofs/Core/Conditions.lean), adds the
control positions of a condition (SPEC 8.3). An `if` or `while` condition,
and each operand of `!`, `and` and `or` within one, gives the `Bool` of a
`Result[Bool]`'s `Ok` and raises its `Err`'s error as `?` would; `and` with a
false left operand and `or` with a true one skip the right operand, which
then cannot fail. Its witnesses follow the verification binary on
`ok(false) and bad()`, `ok(true) or bad()`, `! ok(false)`,
`while ok(i < 2)` and an `Err` reached through `ok(true) and bad()`. The
mutants it rejects test both operands before combining them, or accept only
plain `Bool` operands. A value `if`, in both evaluators, tests each condition
the same way, through `controlValue` in the machine and `controlCondition` in
`CoreEval.evaluate`, which agree on every `Evaluable` condition: as the
verification binary gives `7 8` and then the `Err` for `if ok(true)`,
`if ok(false)` and `if bad()`, `Err` for `if ok_true() and !bad()` in a
`Result` proc and `1` for `if ok_true() and ok_true()`, so do the witnesses.
Before, a value `if` tested only the whole condition, so `Ok(true) and
Ok(false)` was stuck; that mutant is rejected.

The `require_expression` fragment root, in
[`Proofs/Core/Requires.lean`](Xsh/Proofs/Core/Requires.lean), connects the
machine's `value.require(T)` to the validation model (SPEC 5.3). The value is
evaluated once and given to `Require.requireValue` with the `keep` field
policy, on the machine's membership world and contract decisions, for the
checker's `T`. So the closed VAL-REQUIRE theorem `recursive_require` applies
to what the machine gives: each `Ok` is a member of `T`, and each `Err` is
the schema error of the conversion's failure. The witnesses give
`7.require(Int)` as `Ok(7)` and `"x".require(Int)` as a schema error, and
reject a `.require` that passes its value through. A contextual `.require()`
in an annotated binding takes its target from the annotation: its `Result`
value type, or under `.require()?` the annotation itself, as each `?` peels
one `Result` layer. As the binary gives the schema `Err` for
`let v: Result[Int] = "x".require()` and `7` for `let w: Int = 7.require()?`,
so do the witnesses. A function's declared result is likewise the target of
its body's tail and of each `return` (`expectBody`), as the binary's
`err`, `ok 7`, `7` and `err` for the four declared-result forms show. A
`return` nested in the body's `if`, `while`, `for`, `loop`, `match` and
`guard` statements, or in a value block or `if` or `match` branch of a
binding or expression statement (`expectReturnsIn`), takes the declared
result too (`expectReturn`), as the binary does for
`let x = if c { return .Red } else { 1 }` and `let y = { return .Green }`, and a
parameter's default takes its annotation (`expectDefaults`). Other
expected positions need the checker's expected type and are not modelled.

The `collection_methods` fragment root, in
[`Proofs/Core/Collections.lean`](Xsh/Proofs/Core/Collections.lean), adds the
list, map and set methods (SPEC 4.5): `len` and `is_empty` on all three; a
list's `push`, `extend`, `get`, `to_set` and a `Str` list's `join`; a map's
`keys` and `values` in key order, `set` as the ordered upsert, `remove` and
`get`; and a set's `add`, `remove` and `to_list`. The receiver evaluates
first, then each argument once in written order. `get` gives `Ok` of the
element or value, or the `Err` of the index or key it misses, whose message
the machine's error oracle supplies (`list index N is out of bounds`, kind
`index-out-of-bounds`, and `map-missing` in the binary). The witnesses follow
the binary's printed results for those methods on a three-element list, a
two-key map, a two-element set and `["a", "b"].join`, with literal values
the witness table can spell; the mutant appends a new map key instead of
placing it in key order, which the binary's `{"0":7,"a":1,"b":2}` rules out.
The same root covers `Map.push` on a map of lists, a record's `keys` (sorted,
as the binary prints `["a","b"]` for `{b: 1, a: 2}`) and `get`, and the
`Bytes` methods `len`, `is_empty`, `byte_at`, `starts_with`, `ends_with`,
`slice`, `chunks`, `lines`, `count_lines`, ASCII `lower`, `trim` on ASCII
data and `utf8`, from the runtime's `src/runtime/eval/lowered_ops.rs` and
`src/modules/bytes.rs`. `slice` and `chunks` fail with the runtime
`bytes-slice` and `bytes-chunks` in the runtime's check order, and a `utf8`
`Err` names the first invalid byte; the witnesses carry each message.

The `text_methods` fragment root, in the same file, adds the `Str` methods
whose meaning does not depend on Unicode case or whitespace tables:
`byte_len` and `count_chars` (UTF-8 bytes and scalar values), `is_empty`,
`starts_with`, `ends_with`, `reverse`, `split` at a separator (an empty one
giving each character; a `maxsplit` limit splits at most that many times and
keeps the rest as the last piece, a negative one splitting everywhere),
`lower` and `upper` (Rust's `str::to_lowercase` and `str::to_uppercase`
through `Values.CaseText`, over `Values.CaseTables`, which
`formal/scripts/case-tables` generates from the pinned toolchain's own case
data: `cargo run -q --release > ../../Xsh/Values/CaseTables.lean` in that
directory reproduces it byte for byte; a final `Σ` lowercases to `ς`, and
`ß` uppercases to `SS`, as the binary prints),
`parse_float` (`Ok` of `FloatLiterals.parseFloatText`'s bits, or the
`parse-float` `Err` with `expected number` when nothing but padding and `_`
remains and ``invalid float `text` `` otherwise, as the binary prints them),
`base64_decode` and `base32_decode` (the text's bytes without ASCII
whitespace, base32 upper-cased, decoded padded when they hold a `=` and
unpadded otherwise, an `Ok` of the bytes or the `invalid-base64` or
`invalid-base32` `Err` with the failure and position the binary's
`data-encoding` decoder reports: length, symbol, padding length or non-zero
trailing bits), the `Bytes` encoders `base64` and `base32` (padded),
`Bytes.strings(min_len)` (the printable ASCII runs at least `min_len`, by
default four, bytes long), `Bytes.compare` (the first difference's one-based
position, line and two bytes, `-1` past an end), `Bytes.dump(format)` (the
canonical, `hex-u8` and `octal-u8` layouts, byte for byte as the binary
prints them), and the `bytes-strings` and `bytes-dump` runtime failures, `Bytes.trim` of
data that is not all ASCII (whole UTF-8 encoded Unicode `White_Space`
characters from each end, stopping at any other byte, an invalid one
included, while all-ASCII data keeps a vertical tab),
the `Path` methods `bytes`, `basename` and `dirname` (POSIX, through the
`Paths.Fields` model), `ext_or(fallback)` (the bytes after the last dot that
does not begin the final name), `normalize` (through the `Paths.Normalize`
model: `..` cancels a name, stays at the front of a relative path and is
dropped above the root) and `display`, and the `std::path` methods through
the `Paths.StdComponents` model of Rust's components with their byte spans:
`components`, `name`, `ext`, `with_ext` (cut at the end of the file stem in
the original bytes), `parent` (the original bytes up to the previous
component, `/` or `.` when there is none), component-wise `starts_with` and
`ends_with`, `strip_prefix` (`Ok` of the remaining bytes, or the `path-prefix`
`Err` for an empty prefix, a mismatch or a remainder that is not a `RelPath`)
and `relative_to` (the path itself on a mismatch); a text result decodes the
bytes lossily as the binary does (a method call reaches the `Path`, `Digest`
and `Regex` methods by name, which it did not before: such calls had stayed
unsupported in the machine, their witnesses calling the method functions
directly); the `Bytes` digests `md5`, `sha1`, `sha256`
and `sha512` (`Values.Digests`, the RFC 1321 and FIPS 180-4 algorithms over
`Nat` words, checked against the standard vectors and the binary) and the
`Digest` methods `hex` and `base64`,
`wrap(width)` (each line's words packed greedily with single spaces into lines
of at most `width` characters, a longer word cut, an empty last line after a
final newline, and a width below one the runtime `text-wrap` failure, which
`try` does not catch, as in the binary), `find` (the byte offset of a needle at or after a
byte `start`, or `null`), `replace(from, with: to)` (every non-overlapping
occurrence, an empty pattern before each character and at the end) and
`lines` (`\r\n` and a final newline handled as the binary does). `trim`,
`words`, `fields` and `count_words` use exactly the Unicode `White_Space`
characters, the set Rust's `char::is_whitespace` tests, written out in
`isUnicodeWhitespace`; `fields` with a delimiter drops empty pieces, and
`count_lines` counts `lines`. The witnesses include the ideographic space,
no-break space, `U+0085` and the line separator, and the mutant trims with
Lean's ASCII `Char.isWhitespace`. `squeeze`, `delete` and `translate` work
on characters (`translate` deletes a character whose position is past the
target's end); `byte_at` gives a byte or `null`; and `byte_slice` gives the
clamped byte range as text, or the runtime `text-byte-slice` failure for a
negative offset or length, an offset past the end, or ends off a UTF-8
character boundary, which `try` does not capture. Its witnesses carry each of
the binary's four failure messages, and the mutant rounds a misaligned end
down. `parse_int`, `parse_int_decimal`, `parse_uint` and `parse_uint_positive`
follow the runtime's `src/modules/text.rs` exactly: `parse_int` trims, removes
one leading `-` and then one `+`, a base prefix and every `_`, and parses the
rest with Rust's `i64::from_str_radix`, so `-9223372036854775808` is invalid
because its magnitude is. The witnesses are the binary's table for fifteen
inputs under all four methods. A text
method applies to a `Str` receiver and a collection method to a list, map or
set, through one dispatch, `valueMethodCall`. The root proves that a reported
`find` offset starts an occurrence of the needle. The witnesses follow the
binary's output on "héllo wörld" and the edge cases it prints, and the mutant
counts characters for `byte_len`.

The `leading_dot_variants` fragment root, in
[`Proofs/Core/Variants.lean`](Xsh/Proofs/Core/Variants.lean), adds the
leading-dot variant `.Name` and `.Name(args)` (SPEC 5.5) as the syntax form
`dotVariant`. The same `expectTarget` rewrite that targets a contextual
`.require()` gives it the enum its expected type names, `T?` selecting from
`T`, in an annotated binding, in a declared result's tail and each `return`,
also one nested in the body's statements, in an annotated parameter's default,
and in the argument that fills an annotated parameter
(`expectArguments`: positional arguments fill the non-rest parameters in
order, a named one the parameter it names, and after a splice positions are
not known). Arguments give a contextual `.require()` its target the same way;
the binary prints `blue mix err ok 7` for `show(.Blue, 1)`,
`show(k: 2, c: .Mix(3))`, `take("x".require())` and `take(r: 7.require())`,
and so do the witnesses. An expected type also reaches each branch of a value
`if` or `match`, a value block's tail, each element of an expected `List[T]`,
each named or computed value of a brace literal under an expected
`Map[K, V]`, and the payload of `Ok(...)` under an expected `Result[T]`, as
the binary's `true` for those forms shows. A brace literal under an annotation that names
a record schema gives each named field's value the schema field's type
(`expectTarget` through `expectSchemaFields`), as the binary's `true true` for
`let p: P = { c: .Red, n: 1 }` and `{ n: 2, c: .Green }` shows, and field
types that name other schemas expand in turn, as do the elements of an
annotated `List[T]`, as the binary resolves `{ inner: { c: .Red } }` and
`[{ c: .Green }]`. A record schema is one more case of the expected type, so
it reaches every expected position: a declared result's tail and `return`s,
nested ones included, and the arguments of annotated parameters expand
the same way, as the binary resolves
`proc f() -> P { { c: .Red } }`, a `return` in an `if` statement or a
binding's value block, and `h({ c: .Green })`. A record or error
variant constructor's field types are the expected types of the arguments
that fill them (`fieldParameters`, `payloadParameters` through
`expectArguments`), as the binary resolves `P(c: .Red, n: 1)`, `P(.Green, 2)`
and `Bad.Paint(c: .Green)`, and a value `if` branch, an `Ok` payload and a
map value, as the binary resolves `if true { { c: .Warn } } else { ... }`,
`Ok({ c: .Warn })` and `{ k: { c: .Warn } }` under `P`, `Result[P]` and
`Map[Str, P]`. The other operand of `==` or `!=` targets a leading-dot name on
either side when it evaluates to an enum's variant, and `null` there compares
unequal, as the binary prints `true true true false` for `a == .Red`,
`a != .Green`, `.Red == a` and `o == .Red` with `o: Color? = null`; the
model reads the operand's value where the checker reads its type, which
agrees for every program the checker accepts. The syntax now writes `Result[T, E]` as `TypeExpr.resultWith`,
whose error type is the expected type of an `Err(...)` payload; a leading-dot
name no enum declares is then the family's constructor `E.Name(...)`, as the
binary prints `Fetch.Offline` for an annotated `Err(.Offline())` and for
`fail .Offline()` and `return Err(.Timeout())` in a function declared
`-> Result[Int, Fetch]`, and under `Result[T]` it stays untargeted. The selected variant is the declared one, under the enum's
declaration identity, with its payload arguments evaluated once in order. A
leading-dot name with no expected type stays unsupported, as the binary
rejects it with `check.inferred-variant`, and one whose expected enum lacks
the variant does not evaluate. Its witnesses follow the verification binary,
which prints `true` for the annotated, optional, payload, tail and `return`
forms over one enum, for a `return .Red` inside an `if`, a `for` and a
`match` arm, and for defaults `.Red` and `.Green`; the mutants leave the variant untargeted or select it
from an enum that does not declare it. Constructor names are unique across a
program's enums (`check.duplicate-name`), so the variant's name finds its
declaration.

The `error_contexts` fragment root, in
[`Proofs/Core/Contexts.lean`](Xsh/Proofs/Core/Contexts.lean), adds
`ctx description { body }` (SPEC 8.8). The description is evaluated once and
the body runs as a value block. A raised or runtime failure that leaves the
body gains one context frame with the description, after the body's cleanup,
and keeps its family, variant, message, payload and earlier contexts; a value
the block gives, an `Err` included, is data and is not annotated. The
verification binary agrees: a schema error that `?` propagates out of a `ctx`
body reports `(ctx: outer step)`, and so does an index out of range, while a
`fail`, which returns its `Err`, is not annotated. The witnesses check a
propagated error and an `Err` value, and reject a `ctx` that annotates data.
The frame's span is not modelled.

The `exported_declarations` fragment root, in
[`Proofs/Core/Exports.lean`](Xsh/Proofs/Core/Exports.lean), runs `export` in a
script (SPEC 3.1, 3.3): an exported declaration runs, hoists and declares
names in the resolution pass exactly as the declaration it wraps, so an
exported `proc` or `pure` is hoisted with the script's other functions. The
verification binary prints `3` for an exported `pure` called above its
declaration and `14` for `twice(seven)` over an exported `let`; the witnesses
check both shapes and reject a script that does not hoist an exported
function. A module's export interface and loading are not modelled.

Function values travel as the verification binary's do. Nested declarations
are rejected (`check.nested-declaration`), so every callable is a hoisted
top-level function, and each call's closure table holds its caller's, so a
function value passed to, returned from or stored by another function is
found where it is called: `apply(twice, 7)`, `pick()(7)` and
`apply([twice][0], 7)` all give `14` (`function_values_travel`), where the
binary prints `14 8 2` for its three variants of these shapes. A callee table
holding only what its declaration saw cannot find the later `twice`. The
machine's `callableCell` oracle must map each callable identity back to its
declaration's cell; the witness world has one callable identity.

The `numeric_methods` fragment root, in
[`Proofs/Core/NumericMethods.lean`](Xsh/Proofs/Core/NumericMethods.lean),
gives the machine the numeric method calls whose values BASE-NUM describes
(SPEC 4.2, 4.3, 6.3). The receiver evaluates first, then the arguments in
order; `.float()` is `IntToFloatMeaning`'s conversion, `.floor()`, `.ceil()`
and `.round()` are `Ok` of the `ToIntMeaning` result under their bounds or
`Err` of the conversion error, and `.bit_and`, `.bit_or` and `.clear_bits` are
`BitsetMeaning`'s result, a negative operand failing with the runtime
`integer-bitset` that `try` does not capture; `.parse_float()` is `Ok` of
`parseFloatText`'s reading or `Err` of the parse error. Its witnesses follow the
verification binary's `true 3 -3 2 3`, `true` and bitset results, with Float
literals read by `decimalFloat`, and reject magnitude bitsets and ties-to-even
rounding.

The `environment_reads` fragment root, in
[`Proofs/Core/EnvironmentReads.lean`](Xsh/Proofs/Core/EnvironmentReads.lean),
adds `e"NAME"` (SPEC 10.5). A read takes the variable as the script's
assignments leave it, else as the process started with it, which the machine
reads from its finite `hostVariables` input; it is `Ok` of the text
when the bytes are UTF-8, `Err` of `invalid-utf8` when they are not, and `Err`
of `env-missing` when the variable is unset. The environment is evaluator
state, not a binding: a call now starts with its caller's assignments and its
caller continues with the call's, and `e"NAME" = value` runs inside a call,
where it was unsupported before. The witnesses follow the verification
binary on a script that reads an unset variable, assigns it in a called
`proc` and reads it back, assigns it at the top, and reads a preset and a
non-UTF-8 variable (`true`, `set-in-proc`, `top preset`, `true`); a call with
its own empty environment is rejected. An omitted argument evaluates in the
declaration's lexical scope with the caller's environment, working directory,
stream table and consumers. The default-argument witness checks a call with
a constant default and another whose default reads a caller-set variable. In
both cases, the modeled reads agree with the verification binary.

`env.PATH` reads the `PATH` value the same way, empty when unset, and
splits it at every `:` as Rust's `split_paths` does on Unix
(`environmentPaths`): the binary finds `p"b"` and `p""` in it with
`PATH=a::b`, and `p""` with `PATH` unset, and so do the witnesses.
`env.get(name)` reads as `e"NAME"` does with a computed name, and
`env.get_or(name, fallback)` gives `Ok` of the fallback only when the variable
is unset, an undecodable value staying the `invalid-utf8` `Err`, as the
binary prints for the preset, unset and non-UTF-8 variables. `env.bool`,
`env.int` and `env.path` give their fallback (`false`, `0` and the empty
path by default) only when the variable is unset; `bool` reads trimmed,
ASCII-lowercased `1`, `true`, `yes` or `on` as `true` and other text as
`false`, `int` reads a trimmed Rust `i64` or gives the `env-int` `Err`, and
`path` takes the bytes; a name that is empty or holds NUL or `=` is the
`env-name` `Err` for every reader, as the binary prints for each case.
`env.path_list(name)` splits a variable as `env.PATH` does, and
`env.path_entries(name)` gives `{empty, index, path, raw}` records, an empty
entry's path being `.`; both are the unset `Err` for an unset variable.
The model derives named reads and enumeration from the same finite host
environment and active overrides. The snapshot contains each visible byte
name once, in ascending order. `env.entries()` preserves both byte fields.
`env.list()` checks each name then its value for valid UTF-8. `env.PATH.prepend(path)`,
`append(path)` and `pop()` rewrite `PATH` with the entries joined by `:` as
Rust's `join_paths` does (`writePaths`), an entry holding `:` being the
runtime `invalid-path` failure, as the binary prints `z:a:b`, `z:a:b:y`, `y`
and `z:a:b` for edits of `PATH=a:b` and pops an empty entry from an unset
`PATH`.

The `environment_scopes` root, in the same module, adds `env (overlay) { ... }`
(SPEC 10.4): the overlay's fields convert as argv items and are set in order,
the body runs as a value block, and the scope gives `Ok` of its tail; a NUL
value is the scope's own `Err`; and however the body ends, its frame returns
to the enclosing environment. Assignments made in the scope end with it.
Consumer writes made outside a suspended producer's scope survive. The
witnesses follow the verification
binary's `inner`, `true true` and `true`, and reject a scope that keeps its
overrides. The root also adds `cd (target) { ... }`: a `Path`, or a `Str`'s
UTF-8 bytes, joins onto the current directory as Rust's `PathBuf::join` does,
without normalizing; the body runs as a value block there, giving `Ok` of its
tail, and the scope's frame returns with the directory it entered with
however the body ends, calls and stream consumers running in the caller's
directory; a `Str` holding NUL is the `nul-path` `Err`, and a target the host
has no directory at is the machine's `directoryError`, the host's `cwd` error
or `cwd-not-directory`. `fs.cwd()` gives `Ok` of the current directory, the
machine's `startDirectory` outside any scope. The witnesses follow the
binary's `PROBE/sub`, `PROBE/sub/..`, `PROBE`, missing-directory `Err` and `/`,
and reject a normalizing join. `within` scopes are not modelled.

The `script_exit` fragment root, in
[`Proofs/Core/Exits.lean`](Xsh/Proofs/Core/Exits.lean), adds `exit status`
(SPEC 8.9) as the machine outcome `exited`. The status is evaluated once and
must be from 0 to 255, else the runtime `exit-status` fails; the exit leaves
every scope through its deferred actions, `errdefer` among them only for a
nonzero status or after a cleanup failure; a cleanup failure is reported and
the exit stays primary; `try` does not capture it; and a call's `exit` ends
its caller. The verification binary prints `errdefer f`, `defer f`, `defer top`
and exits 3 for an `exit 3` inside `try`, runs only `defer f` for `exit 0`,
runs an `errdefer` after a failing `defer` and still exits 0, and fails an
out-of-range status with `exit-status`; the witnesses check each, with a
counter the actions add to, and reject a `try` that captures the exit.

The [statement cases](Xsh/Proofs/Core/StatementCases.lean) pair source
scripts with syntax trees. The kernel checks each tree's exit status and final
counter. The Rust test `production_matches_lean_statement_cases` runs the
paired sources through the script runner. It registers a printing defer first
so the counter is observed after the script's other cleanup. The corpus also
pins the Rust source spans for final status conversion, postfix propagation,
and deferred-action selection with BLAKE3. These checks cover the named
examples. Source-to-tree correspondence is by inspection.

The `retry_backoff` root, in the same module, adds `retry backoff first..cap
within limit` (SPEC 8.8). Its three durations evaluate once, in order, and the
form runs as a written list of the delays it takes: the schedule is `first`,
then twice the delay before, never longer than `cap`, and a delay is taken
only if it would end within `limit` of the first attempt's start. The clock
is the machine input `retryClock`, the milliseconds since the first attempt
began at the end of each attempt, a host observation the machine does not
produce. With attempts that take no time and `100ms..250ms within 1s` the
witness waits `100`, `200`, `250` and `250` milliseconds and ends with the
fifth attempt's `Err`; an uncapped schedule is rejected. A zero `first` is
outside the model, and the delays are observed, not slept.

The `stream_producers` fragment root, in
[`Proofs/Core/Producers.lean`](Xsh/Proofs/Core/Producers.lean), adds stream
producers consumed by a `for` loop (SPEC 9.5). A `stream` declaration is
hoisted as a `producer` closure; a `for` loop whose iterable calls one runs
the producer with the loop pushed on the frame's `consumers`, which calls
carry; each `yield` runs the loop's body on the item in the loop's own scope,
sharing the store and environment variables, then resumes the producer. The
body runs in the loop's working directory and the producer resumes in its
own, as the binary prints the loop's directory in the body of a loop over a
producer that yields from inside `cd (p"sub")`, and `PROBE/sub` for each item
it yields. A producer that yields from inside an `env` scope keeps that
scope's overrides between pulls. The consuming loop sees its own environment
and can update it while the producer is suspended. The next pull restores
the producer's private scopes above the updated consumer environment. For
arbitrary private scopes the theorem assumes the loop returns at its original
scope depth. A two-yield witness checks the consumer's write during the
first pause, the private value on the second yield and the updated value
after the producer leaves its scope. A body that completes or continues resumes it; one that breaks, returns or
fails stops it as the `consumed` outcome, which unwinds the producer's scopes
running its `defer`s but not its `errdefer`s, passes its `try`s, and then
leaves the loop as the body did. The verification binary prints `yield 0`,
`got 0`, `yield 1`, `got 1`, `producer defer`, `1` for a loop that breaks after
two items and three `yield`s, `producer defer`, `2` for a loop that returns;
the witnesses check both orders with a trace list and reject running the
producer to its end before the loop. `yield @list` yields each item in turn
and stops when the loop does: as the binary prints `before`, `got 7`,
`got 8`, `producer defer` for a loop that breaks at the second delegated item
and runs the rest after the delegation when the loop does not, so do the
witnesses. A producer call anywhere else creates a `Stream` value without
running the body, its arguments evaluated at the call: the frame's `streams`
table, which calls share, holds it as pending until a `for` loop or a `yield @`
consumes it, and a consumed stream yields nothing again, as streams are
one-pass. As the binary prints `created`, `yield 0`, `got 0`, `producer defer`
and nothing for a second loop over a stored stream, and pulls `yield
@count(2)` on demand inside another producer, closing it before its parent
goes on, so do the witnesses; a stream that restarts on each loop is rejected.
`.collect()` on a pending stream runs its producer with a sink consumer that
appends each yielded item to the stream's entry in the table, then gives the
gathered list and closes the stream; on a consumed stream it gives `[]`. As
the binary prints `created`, a `yield` per item, `producer defer`, the items
and `[]` for two `.collect()`s of one stored stream, so does the witness,
which also gathers a delegated list's items in turn and rejects a
`.collect()` that restarts the producer. Inside a `collect` block a loop over
a producer gathers into a stream table entry: each run of the body continues
the list the run before it left, and the loop takes it back when the producer
has run. The machine before this lost every item, as the producer's frame did
not carry the body's list; as the binary prints `[0,1]` and `[0]` for
`collect { for x in count(2) { yield x } }` without and with a `break`, so do
the witnesses. A comprehension whose `for` qualifier is a pending stream pulls
it the same way, the loop's body yielding the rest of the comprehension for
each item: as the binary prints `[7]` for `[x * 7 for x in count(2) if x > 0]`,
so does the witness, and a second comprehension over the consumed stream
gives `[]`.

### PAR-BOUND scheduler

[`ParMap.lean`](Xsh/Proofs/Core/ParMap.lean) models item starts, independent
completions, stopping an item, and an external give-up. Each item has a given
outcome for an ordinary completion and for a stage stop. Starts claim distinct
in-range indices, require a free worker and cannot follow a stop flag. A
failure sets the failure flag; a non-error control exit stops further starts
without stopping the other items. A worker may finish independently after a
failure and before it acts on the stop. An external give-up prevents new
starts and ordinary completions, and stopped items are recorded separately.
The first external reason is retained. A return requires no running items and,
in the absence of a stop, all inputs to have started.

`par_bound` proves the bound at every reachable state, accounts for every
started item at return, and proves ordered `List.map` results on normal
completion. Otherwise, absent external give-up, the selected record is the
earliest input index with an independently completed failure or control exit;
its outcome equals that item's ordinary callback outcome. A stopped item cannot
decide. External give-up returns its reason after drain. The theorem ranges
over arbitrary finite interleavings admitted by the transitions; a terminal
schedule and eventual completion or stopping of its started items are
assumptions, not claims about OS fairness. The model makes no data-race or
Rust refinement claim and does not model callback state or process cleanup.

`settle` models `par-map(settle: true)`: a failure the item owns becomes the
value `.error`, and `contained` marks an `exit`, an enclosing deadline and a
shutdown as failures it does not own. `par_settle` applies `par_bound` to the
settled callback. When every item gives a value or fails on its own, a stage
that is not given up returns one result for every input in input order, and no
failure an item owns ever decides the stage. Like `par_bound`, it does not
model the worker's evaluator or the failed item's cleanup; the native tests in
`tests/xsh/par-map-settle.xsh` cover those.

The `Witness` theorems give finite conformance evidence, not a universal
implementation proof. `l1_returned_values` matches the L1 fixture's mapped
values and its `take(2)` on one and two workers. `claim_order_values` and
`claim_failure_selected` match the ordering and failure cases in
`tests/xsh/par-map-claim.xsh`. Their reachable traces use dynamic claims.
Both claim tests passed on the available `xsht-mg` binary, whose build
revision was not verified.
`independent_failures_selected` and `external_selected` exercise selection
and cancellation in the model. The write-count observations in the L1 fixture
are not modeled by these witnesses.

### Profiling erasure (L3)

[`Profile.lean`](Xsh/Proofs/Core/Profile.lean) models semantic observations and
per-task profiler events. `profile_erasure` proves that erasing profiler events
preserves semantic state for the same observations and schedule.
`profile_accounting` proves the frame subtraction bounds and, after all frames
exit, the serial path equation with non-worker child totals. Worker merges
cannot change serial paths or the parent stack. Overlapping regions do not
change the modeled profiler state.

`profile_single_active` partitions any interval in which a frame remains on the
stack into its active time, its blocked time, and time in children. It assigns
active ticks to the top frame and relates them to exclusive path totals.
`profile_incomplete_reported` proves that dropped counts never decrease and
that a complete report excludes open frames at finish and incomplete merged
workers.

The clock is monotone. A non-overlapping opaque event advances the clock while
its frame is on top, so its interval lies inside that frame and is disjoint from
children. `Nat` addition models saturating additions without u64 saturation.
The path accounting comparison applies to captures within the Rust evaluator's
call-path limit. Rust tests exercise omitted paths and worker merges at the limit.
The model omits per-site accumulators, allocation counters, stage timing, and a
Rust refinement proof. Blocked path totals and active-work counters are ghost
accounting state, as are each frame's recorded child durations. Worker merge
inputs carry the worker's dropped count, open frame count, and nonempty paths.
The model does not prove their provenance.

[`ProfileCases.lean`](scripts/ProfileCases.lean) emits deterministic event
traces and model results for a focused production comparison. The Rust test
runs the profiler's enter, exit, opaque and worker-merge transitions using
supplied timestamps, then compares site calls and inclusive, exclusive and
blocked time, path calls and inclusive and exclusive time, dropped counts and
open frames. The cases cover nested waits, overlapping regions, repeated worker
merges, unfinished workers and parent frames, and time-counter saturation.
The site totals are an observer computed from the model's frames and worker
states; they are not a new invariant of `Profile.lean`. The boundary cases seed
time totals near `u64::MAX` and project natural-number sums through `min`;
other counters and clocks stay in range, and sites and paths fit their runtime
identifiers. Allocation and stage data are outside this comparison. These finite
checks are evidence about the selected traces, not a universal Rust refinement.

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/ProfileCases.lean > "$TMPDIR/profile-cases.txt"
XSH_PROFILE_CASES="$TMPDIR/profile-cases.txt" cargo test --locked --profile verification -p xsh --lib -- --exact runtime::eval::profile::tests::production_matches_lean_profile_transitions
```
After building from the repository root, replay the module in a fresh kernel
environment with:

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" leanchecker --fresh Xsh.Proofs.Core.Profile
```

### L1 binary probes

The fixtures `formal/tests/fixtures/l1-*.xsh` and their adjacent `.xsh.out`
files record finite conformance evidence against the L1 verification binary.
`l1-stream` is the `stream_value_witness` trace in
[`Producers.lean`](Xsh/Proofs/Core/Producers.lean); `l1-unconsumed` is
`unconsumed_stream_witness`. `l1-scopes` is `l1_scoped_defer_witness` in
[`EnvironmentReads.lean`](Xsh/Proofs/Core/EnvironmentReads.lean). The
`l1-cleanup` body precedes actions 2 and 0 in `l1_normal_cleanup_witness` in
[`CleanupOrder.lean`](Xsh/Core/CleanupOrder.lean); the middle errdefer is not
due on normal exit. These examples are finite evidence, not universal
refinement of the binary.

`l1-par-map` records the historical L1 binary's called-procedure disagreement:
the single-worker run retained three writes and the two-worker run lost them.
The current runtime rejects an attempted captured write on both routes.
`tests/xsh/par-map-result.xsh` exercises the runtime rule. PAR-BOUND covers
worker bounds and order.

`l1-producer-env` records the XSH-184 disagreement on the historical L1 binary.
The model's producer-environment witness exercises the current scope rule. The producer
cases in `tests/xsh/context-scopes.xsh` exercise the current scope rule.

Reproduce from the repository root, setting `XSH_L1_BINARY` to the supplied
verification binary if it lives elsewhere. Each invocation must exit 0, write
no stderr and match its adjacent file byte for byte:

```sh
python3 - <<'PYPROBE'
import glob, os, subprocess
binary = os.environ.get("XSH_L1_BINARY", "/home/josh/repos/laputa-systems/xsh/.work/tmp/xsh-verif-l1")
environment = os.environ.copy()
for key in ("XSH_PROBE_A", "XSH_PA", "XSH_PB", "XSH_PC"):
    environment.pop(key, None)
for path in sorted(glob.glob("formal/tests/fixtures/l1-*.xsh")):
    result = subprocess.run([binary, path], capture_output=True, env=environment, timeout=20)
    expected = open(path + ".out", "rb").read()
    if result.returncode != 0 or result.stderr or result.stdout != expected:
        raise SystemExit(f"FAIL {path}: exit={result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}")
    print(f"PASS {path}")
PYPROBE
```

The `structured_pipelines` fragment root, in
[`Proofs/Core/Pipelines.lean`](Xsh/Proofs/Core/Pipelines.lean), adds
structured pipelines over a list source (SPEC 13.1-13.3). The syntax model
now has `PipeStage`: a value call, or one of `StreamStageKind`'s stages with
its arguments and its block. Each item passes every stage before the next
item starts; a stage block binds the item to its parameter or, without one,
to `.`, in its own scope, and its tail is its value. `where` keeps the item
when that value is `true`, `map` replaces it and `flat-map` passes each item
of the value's list on in turn; the pipeline gives the list of items that
reach its end, or their count under a closing `count()`. As the verification
binary records `a1 b10 a2 b20` and gives `[11,21]` for two `map` stages over
`[1, 2]`, and `2` for `where { |x| x > 1 } |> count` over `[1, 2, 3]`, so do
the witnesses, and a stage-by-stage order is rejected. A value-call stage
(SPEC 13.1) is a call on the piped value `_`, held in the frame's `piped`:
the first value stage receives the value of the stages before it, evaluated
before its own arguments as the binary does (`sm` for a source and an
argument that each log), a bare method name takes it as receiver, any other
callee as first argument, and an argument written `_` takes it in place; the
stages after it continue from it. The witnesses follow the binary's
`["a","b"]`, `2`, `7` and `[2,7,1]` for `"a,b" |> split(",")`,
`[7, 1, 2] |> where . > 1 |> len()`, `"7" |> parse_int()?` and
`[7, 1] |> [2].extend(_)`. A pending stream
source runs its producer with a sink consumer that carries the stages: each
yield passes the item through them in the pipeline's scope and gathers what
it becomes into the stream's entry. As the binary records `1, 20, 1, 21, 7`
and gives `[0,7]` for `count(2) |> map { |x| trace += [x + 20]; x * 7 }`, so
do the witnesses, which reject collecting the source first, and a piped
stream is consumed. Over a list source or a producer, `drop(n)` and `enumerate` keep state
from item to item: each `drop(n)` argument is evaluated once, in stage
order, before any item is pulled, and becomes `n` stages that each drop one
item and leave (`prepareStages`), and an `enumerate` passes `{index, value}`
on and counts one more; each item hands the stages it left on to the next
through the frame's `restaged`. As the binary gives `[21,31,41]` and logs
`dmmnmnmn` for `map |> drop(note) |> map`, so do the witnesses, which reject
a drop applied after the stages materialized. A producer's sink consumer
carries the stages each yield left (`resumeStaged`), so `count(8) |> drop(2)
|> take(2)` gives `[2,3]` after four yields, as in the binary; a consumer
without stages under a `take` limit now stops at the limit too, where it
had gathered every yield. Before a materializing stage the consumer carries
only the earlier stages (`liveSplit`): the producer is exhausted, its exit
`defer` running, and the materializing stage and those after it then run
over what it gathered, a `take` limiting only them, as the binary logs
`yynn` for `count(2) |> map |> sort |> map` and drains all eight yields
of `count(8) |> batch(count: 2) |> take(2)`. A closing `fold(init)` or
`reduce(init)` with an `|acc, item|` block (`closePipeline`, `foldValues`)
evaluates its initial value once every item has reached it, as the binary
logs `mmmifff` for a logging `map` and initial value, then runs the callback
over the items in order with the accumulator; stage blocks now carry a list
of parameters, a serial stage taking at most one. Every item reaches a
`sort`, `sort-by` or `batch` before any leaves it (`runSegments`): the stages
before it run over every item, it takes what they gave and evaluates its
options, `sort` and `sort-by` ordering stably by `<` on the items or their
keys, `desc: true` reversing that order, and `batch(count: n)` cutting lists
of `n`, and the stages after it continue from its list. The binary logs
`mmmmnnnn` for `map |> sort |> map`, and so do the witnesses. `unique-by`,
`group-by`, `repeat(n)` and `zip(other)` are materializing too, as the binary
logs `mmmmkkkknnn` for `unique-by`: `unique-by` keeps the first item per key
and `group-by` gives `{items, key}` records in first-seen key order, keys
compared as `==` does; `repeat(n)` repeats the list and `zip(other)` pairs it
with `other` as `{left, right}` records up to the shorter. `tee` runs its
block and passes the item on, and a closing `each` runs its block and gives
`Unit`, each item passing both before the next, as the binary logs `tntn`
and `meme`; a closing `count { key }` counts the items by their key's text
(`Str`, `Int` in decimal, `Bool`) into a map in key order, and a closing
`reduce-by(sum:|min:|max: true) { {key, value} }` combines each record's
value into the entry for its key's text. `sum` adds as `+` does. `min` and
`max` use the extrema ordering below. Without a materializing stage or ending
`take`, a keyed reduction runs its callback and combines each item before
requesting the next one. A `take(n)` that ends the transformations is evaluated
once before the source is pulled and stops pulling once `n` items have
reached it: a list's later items never run, and a producer stops as on its
consumer's `break`, so its `defer`s run. As the binary records `[1,2]` for
`[1, 2, 7] |> map { ... } |> take(2)`, `1, 20, 1, 21, 7` for a mapped
`count(8) |> take(2)` and nothing for `count(8) |> take(0)`, so do the
witnesses, which reject a producer that runs on and a list mapped before it
is cut. A source inside one outer `Result` is its `Ok` collection, and an
`Err` raises its error at the pipeline, as the binary counts `2` items
through `good() |> count()` and fails with the error for `bad() |>`; a
`Result` taken as a one-item collection is rejected. Other stages and value
calls are outside the model. A closing `sum()` adds the items with checked
`+`, `first()` gives `Ok` of the first item or `Err` of the machine's
stream-empty error, and `any` and `all` give whether some or every item
passes the block; `first()`, `any` and `all` stop pulling once the answer is
known. As the binary gives `11`, `Ok(7)`, `Err("stream was empty")`, `true`
with the producer stopped after its second yield, and `false` without testing
`7`, so do the witnesses, which reject an `any` that tests every item.
`last()` gives `Ok` of the last item. `min()` and `max()` compare ordered
scalars and recursively ordered record fields, retaining the first equal item.
Both reject NaN, unsupported values, and different kinds in corresponding
fields with `unordered-extrema`. Empty extrema give the stream-empty `Err`.
The keyed reductions use the same rules. For a producer without a materializing
stage or ending `take`, terminal extrema validate each yielded item before the
next pull. A keyed reduction evaluates its mode before pulling and runs its
callback and reduction on each resulting item. Both stop the producer on an
extrema error, so its defer runs before the error leaves. A materializing stage
exhausts the producer before later stages. An ending `take` stops the producer
at its bound before the terminal or keyed reduction runs. A model record has
one retained field order. The runtime's map and vector representations can
validate multiple invalid fields in different orders. The model does not determine the runtime's
first error in that case. The model assumes record field names are unique.
The live witnesses cover delegated lists and nested streams with distinct
creation identities. In the nested terminal and keyed NaN cases the child
defer runs before the parent defer. Neither producer resumes after its yield
or remains pending. A native regression checks the same cleanup order and
the keyed callback's position before cleanup.

The `parameters_and_maps` fragment root adds default and rest parameters
(SPEC 9.2: defaults "are evaluated in the callee's declaration scope, cannot
see other parameters, and run once per call for each omitted argument, in
parameter order, after the supplied arguments") and map comprehensions, where
the later projection of a key wins and the key is projected before the value.

The `expression_store_threading` fragment root, in
[`Proofs/Core/Threading.lean`](Xsh/Proofs/Core/Threading.lean), gives the
statement machine its own frame-threading expression step. `evalExpr` takes
the current frame and returns an `Outcome`: a value with the frame it leaves,
or the outcome that leaves instead, so a failure keeps the writes made before
it. `threadStep` is `CoreEval.step` with the frame threaded and the same
`binary`, `unary`, `indexAt` and `fieldOf`: operands, list elements, record
fields, branch tests, call arguments, assignment selectors and omitted
defaults evaluate left to right, each in the frame the one before it left
(docs/DESIGN.md, Purpose: "Evaluation order is source order"). A value block nested in an
expression runs as a block in the current frame, so `[{ x = 2; 1 }]` writes a
cell that existed before it. Every call that runs a body goes through
`callBlock`, which returns through `returnTo`, so a captured mutable cell
written by a call nested anywhere in an expression reaches the caller (SPEC
9.2: "A writable capture must refer to mutable storage with exactly that
type"), and a call in statement position is the same evaluation. On a frame
without local functions, wherever `CoreEval.evaluate` gives an `Evaluable`
expression (its forms, without `??`, and record literals of named fields
only) a meaning and every expression-bodied
plain function's body is evaluable, the machine gives the evaluator's result
with the frame unchanged, so `covered_expression_evaluation`, `preservation`
and `evaluated_store_writes` describe the machine's results there; with
defaults that leave the frame as it is, the threaded binder is
`bindArguments`, which `parameters_and_maps` describes. Finished results
agree at every fuel, and every result keeps the cells it started with at
their types and leaves the environment and locals as it found them. The
witnesses give `[counter(), counter()]` as `[1, 2]` with `count = 2`,
`counter() * 7 + counter()` as `9` with `count = 2`, `[defaulted(), count]`
as `[1, 1]` through a default that calls the counter, `[{ count = 2; 1 }]` as
`[1]` with `count = 2`, and the bridge's premises on `[7, 8][-0] + 2 * 2`.
Five mutants are rejected: a list step that drops nested writes gives `[1, 1]`
and leaves `count = 0`, right-to-left elements give `[2, 1]`, a right-first
`+` gives `15`, and a nested block run as a call or with the frame before it
loses the write. The bridge excludes local-function calls, `Ok` and `Err`
constructors, `??`, value blocks and every other form the evaluator leaves
unsupported.

The `statement_resolution` fragment root, in
[`Proofs/Core/Resolution.lean`](Xsh/Proofs/Core/Resolution.lean), adds scope
preservation to `Restoring`: every expression and value-block result leaves
with a value or another exit, never a bare normal completion, in a frame with
the environment and locals it started with. From it and the existing
`Represents` lemmas, under the canonical resolution, binding any target
declares its names in the innermost static scope, so destructuring targets
are tied to the pass; a statement that completes normally, a `guard let` of
either form included, leaves a lexical environment representing the pass's
scopes after it; and so does a statement list. The pass's `staticDeclare` now
declares binding and guard targets' names and what sugar's expansion
declares. The witness runs `let {key: a, value: b} = pair; guard let x = ok`
under the canonical resolution, where `a`, `b` and `x` hold `1`, `2` and `7`
and resolve to the pass's binders; the earlier pass, which declared only
single-name lets, is rejected.

The `callable_values` fragment root, in
[`Proofs/Core/Callables.lean`](Xsh/Proofs/Core/Callables.lean), covers SPEC
9.1 callable values. SPEC 3.1 allows declarations only at the top level
("inside a callable body or any block they are `check.nested-declaration`"),
so the machine refuses a function declaration in a block or a callable body
and every callable value names a top-level declaration. A name bound to a
local function evaluates to `Value.callable` with the runtime's identity for
its declaration, an oracle (`callableReference`, `callableCell`).
`value.call(...)` evaluates the receiver, then its arguments, and runs the
named declaration through `callBlock` and `returnTo`, so it writes captured
top-level `var`s through the caller's frame; a `Proc` value's call is the
proc's own `Result` or `Ok` of its value, and a `Pure` value's call is its
value. The witnesses run `var count = 0; proc bump() -> Int { count += 1;
count }; let fns = [bump]` and give `fns[0].call()?` as `1`, then `2`, with
`count = 2` (the verification binary prints the same), call `bump` through a
record and through a `twice(action)` parameter, and call a pure `double` for
`14`; a call that snapshots the store when the value is made gives `[1, 1]`
and is rejected, and a `proc` declared in a block is refused. Calls before a declaration are `declaration_hoisting`'s.

The `declared_constructors` fragment root, in
[`Proofs/Core/Constructors.lean`](Xsh/Proofs/Core/Constructors.lean), covers
SPEC 4.7 and 4.10 constructors. `type` and `error` declarations are top-level
only and bind no runtime name: the machine takes the program's declarations
as a parameter, visible throughout as the runtime makes them, and the
checker's declaration identity as the oracle `Machine.identity`. A record
constructor evaluates its arguments once in written order, places positional
ones in declaration order and named ones by label, fills a missing field from
its default and builds the record in declaration order, nominal for a nominal
schema. `Family.Variant(...)` builds an `Error` whose message is its one
optional positional argument or `Family.Variant` for a payload-free variant,
and its `message` field or `Family.Variant` for a payload variant. The
witnesses match the verification binary: `Point(x: 1)` before `type Point`
gives `{x: 1, y: 7}`, `Pair(right: bump(), left: bump())` gives left `2` and
right `1`, `Labelled("x", 2)` fills fields positionally, and the `Fetch`
errors carry `Fetch.Usage`, `custom`, `Fetch.Missing` with payload `where` and
facet `NotFound`, and `boom`, which a variant pattern and a facet pattern then
match. Declaration-order evaluation, label-free placement and a variant-only
default message are rejected.

The `call_arguments` fragment root, in
[`Proofs/Core/Arguments.lean`](Xsh/Proofs/Core/Arguments.lean), gives every
call of a local function, direct or through `.call(...)`, one argument binder
(`invokeWith`): arguments evaluate once in written order, an `@` splice
supplies a list's items positionally and a `...record` spread its fields by
label, positional arguments fill parameters in order and labelled ones bind
by name, then a default or a final rest parameter's `List`. A label given twice
or to a parameter already filled by position, an unknown label, a missing
required parameter and an extra positional argument are runtime failures
that `try` does not capture. The witnesses match the verification binary:
`sub(right: 2, left: 7)`, `sub(...pair)`, `sub(7, right: 2)`, `total(1,
@more)` and `total(1, 2, @more, 8)` give `5 7 5 10 20`; a local holding a
callable value, `let pick: Op = sub`, is called by name with the callee's own
result, so `pick(7, 2)` and `pick(right: 2, left: 7)` give `5 5`; `[sub][0].call(7, 2)?`
gives `5`, and `call(1, 2, 7)` and `call(1)` fail with `expected 2 arguments,
found 3` and `found 1`, escaping `try`. SPEC 6.3 limits an erased `.call` with
an unknown signature to ordinary positional arguments. The checker rejects
named arguments, record spreads and splices at that boundary. The
proof model's binder also accepts those forms with the callee available.
A mutant for each check
(dropping unknown labels, keeping the first of two, `null` for a missing
parameter, dropping extra arguments) is rejected. Constructors take their
arguments, puns and `...base` spreads through the same `threadArguments`.

The `capture_resolution` fragment root, in
[`Proofs/Core/Patterns.lean`](Xsh/Proofs/Core/Patterns.lean), extends the
pass into nested scopes: under the canonical resolution, pattern captures
bound in a fresh scope and comprehension and `for` targets declare their names
in a new innermost static scope, and a bound body's statements carry
`Represents` from there. A pass that declares captures in the enclosing scope
is rejected. The `pattern_names` root, in the same module, reads capture names
from the syntax: `patternNames` covers every pattern form, an alternation
taking its first alternative's names, and when every alternation's
alternatives bind the same names (SPEC 6.8) a successful match binds exactly
`patternNames pattern` up to order, so `capture_resolution` declares
`patternNames pattern` without the match's names. `[a, b] | [b, a, _]` binds
`b` then `a` on `[1, 2, 7]`, as the verification binary does (`21`); reading
an alternation as all its alternatives' names, or the names in order, is
rejected.

The `body_resolution` fragment root, in
[`Proofs/Core/Bodies.lean`](Xsh/Proofs/Core/Bodies.lean), ties function bodies
to the pass. A call's arguments bind exactly its parameter names, and its body
runs through `callBlock` as `runTail` on the declaration's environment entered
once, with the parameters as locals; `runTail` runs the statements before the
tail as `runStatements` does. Wherever the body's statements have completed
normally, the environment represents the pass's scopes from a fresh scope
above the declaration's, and the locals are exactly the parameters that scope
does not declare, since each declaration hides the locals it shadows
(`statement_hides`). `proc f(x) { let x = 2; return x }` gives `2` and a
shadowing `let` in a nested block leaves `x` as `7`, as on the verification
binary; a pass that resolves parameters above the body's own scope is
rejected. For a script's top-level functions, `script_body_resolution`
derives the premise on the declaration's scopes from `runScript`.

The `hoisted_scopes` and `script_body_resolution` fragment roots, in
[`Proofs/Core/Scripts.lean`](Xsh/Proofs/Core/Scripts.lean), derive those
scopes from `runScript` (SPEC 3.1). The pass's scopes where a script's
statements start (`scriptScopes`) declare its top-level functions and its
program's payload-free variants in the script's scope, and each statement
then declares its names in order. Under the canonical resolution, for a
script whose top-level declarations are `proc`s, `pure`s and `stream`s
(`modelled`; `cli main` stays outside), every closure hoisting binds belongs
to one of the script's declarations and is over an environment representing
the pass's scopes after that declaration: the hoisted functions and variants
and the top-level bindings declared before it, and none declared after it.
So is the closure a declaration binds when it runs. `script_body_resolution`
composes this with `body_resolution` for a script started in the empty
lexical environment: a call of either closure resolves its body as the pass
does (`CallsResolve`), with no premise on the scopes at the declaration.
Hoisting now follows the pass on every statement form it models: a top-level
`guard let` declares its target, sugar hoists as its expansion, and a
`proc` or `pure` the checker gives no declaration fails the hoisting as its
statement fails. `var count = 7; print (first()); proc first() -> Int {
second() + count }; proc second() -> Int { 1 }; let later = 2; print
(first())` prints `8` twice, as on the verification binary, and both of
`first`'s closures agree with the pass on `count`, `second`, `first`, the
variant `Info` and the unresolved `later`; a `guard let` binding read
through a function called above its declaration gives `7`, as on the
binary. A hoisting that closes every function over the environment after
all bindings, one that omits the functions declared after a closure, and
one that skips `guard let` are rejected. The verification binary fails
`let r = first()` above `proc first() -> Int { 2 }` with `unknown captured
name r`, though `first` does not read `r`; SPEC 3.1 makes only a read of a
binding before its statement runs a failure, and the machine follows the
SPEC.

The `declaration_hoisting` fragment root, in
[`Proofs/Core/Hoisting.lean`](Xsh/Proofs/Core/Hoisting.lean), models SPEC 3.1
hoisting ("Declarations are visible throughout their script or module,
including the statements before them"). `runScript` binds a script's
top-level functions and its enums' payload-free variants before any statement
runs, each closure over the environment at its declaration with the earlier
top-level `var`s writable, and every call's body sees every top-level
function, so `isEven` and `isOdd` call each other (a callee that sees only
the functions hoisted before it is rejected); payload variants are called
like functions (SPEC 4.8). So
a binding declared after a callable stays unresolved in its body, and reading
a captured top-level binding whose statement has not run is a runtime failure
(`unknown captured name`) that `try` does not capture. The witnesses follow
`tests/xsh/declaration-hoisting.xsh` on the verification binary: `early()`,
`double(7)` and `Point(x: 1).y` above their declarations give `1`, `14` and
`7`, `read()` before `var count` fails, and a `count` declared after `read`
stays unresolved; a hoisted `bump` writes `count`. An unhoisted machine and
mutants that read the uninitialized binding as stuck or as a default value
are rejected. Because an uninitialized read is now a failure rather than
stuck, `expression_store_threading`'s bridge assumes the frame's resolved
names, and those of every expression-bodied function's defining environment,
are initialized.

The `local_bindings` fragment root covers local function declarations, which
bind a closure over the declaring environment that reads captured cells at the
call (SPEC 9.2: "Stream producers observe current captured mutable storage
before each pull"), the implicit `.` of a handler, list comprehensions, `collect`
and `yield`, text, error-variant, facet and tuple patterns, `guard let`'s
`else { |failure| }` (the new `Statement.guardHandled`), and the canonical
resolver that replaces the oracle's binder and cell choice.

The `pure_forms_laws` fragment root and the witnesses in
[`Proofs/Core/Control.lean`](Xsh/Proofs/Core/Control.lean) cover what this
list no longer names: `Ok(...)` and `Err(...)`, return kinds for
expression-bodied functions, `??` with a named handler parameter (the new
`Expr.handlerBlock`), `Result[Bool]` conditions, `guard let` (the checker's
`Result` or optional form from an oracle), `loop` expressions and `break` with
a value, `return` without a value (`Unit`), index-selector assignment through
`evaluateSelectors` with the `Map[UInt]` key rule, `for` over `Map` in key
order, `Str` and `Bytes`, and alternation, alias, `Ok`/`Err` and variant
constructor and type patterns. Each binding form has a witness that its
binding is visible where SPEC says and a rejected mutant that leaks or hides
it: a block's `let`, `for` targets, `if let`, `while let`, `match` arms,
`guard let` and `??` handler parameters.

The core `Statement` syntax in [`Syntax/Core.lean`](Xsh/Syntax/Core.lean) now
has every `ArenaStmtKind` kind: `use`, `export`, type and error declarations,
the four function-definition kinds with parameters and defaults, signal hooks,
sugar through its expansion, and command statements with their run forms.
`TailBareIdent` is the existing `tailName`. Loader output, formatter-only
flags and spans stay outside.

BASE-NUM is closed by `numeric_semantics` in
[`Proofs/Base/Num.lean`](Xsh/Proofs/Base/Num.lean). It keeps the checked Int,
UInt and Duration results and IEEE Float equality. `%` fails with
`integer-overflow` whenever `/` on the same operands would, so the minimum
`Int` `% -1` fails rather than giving `0`; a remainder without that rule is
rejected. The theorem adds `Duration / Duration`, the `time.millis` and
`time.seconds` clamps from [`Values/DurationOps.lean`](Xsh/Values/DurationOps.lean),
and the bitset methods from [`Values/IntegerOps.lean`](Xsh/Values/IntegerOps.lean):
`.bit_and`, `.bit_or` and `.clear_bits` combine the operands bit by bit and
fail with `integer-bitset` on a negative operand, as the runtime does.

Float arithmetic, negation, comparisons and conversions come from
[`Values/FloatOps.lean`](Xsh/Values/FloatOps.lean). `FloatMeaning` decodes each
operand's raw bits to NaN, a signed infinity or a signed exact multiple of
2^-1074. It specifies `+`, `-`, `*` and `/` through an outcome: a quiet NaN, a
signed infinity, a signed zero, or the exact rational result with its sign. A
rounded outcome below the overflow midpoint must be `BinaryNearest`: no finite
binary64 encoding is closer, and a tie keeps the even encoding. At or above the
midpoint it is the signed infinity. The proof in
[`Values/FloatArith.lean`](Xsh/Values/FloatArith.lean) shows the selected
encoding decodes to the uniform-grid rounding at the value's own binade, that
every other finite candidate is on that grid or below the binade floor, and
that magnitude decoding is strictly monotone. `floatApply` meets the meaning
for every `NaNPolicy`, a policy being any choice of quiet NaN bits (bit 51
set). The meaning fixes every non-NaN result and leaves the payload free, which
the witnesses show with two policies; a signaling NaN result for 0/0 is
rejected. Unary minus flips only the sign bit, so NaN keeps its payload and
`-(+0)` is `-0` where `0 - 0` is `+0`. `<`, `<=`, `>` and `>=` are specified on
exact values with infinities at the ends and are false when either operand is
NaN; the implementation compares total-order keys and is proved to agree, and
the total order itself is rejected as a comparison. `.float()` rounds an Int
like arithmetic and is never infinite. `.floor()`, `.ceil()` and `.round()`
return the unique integer satisfying the floor, ceiling or
nearest-with-ties-away-from-zero bound, after the Int range check, and reject
NaN and infinities.

The special-value table (which operands give NaN, infinity or a signed zero) is
part of the meaning and shared with `floatApply`. The proved content is the
rounding, the overflow, the signed encodings, the comparison order and
determinism. The witnesses compute 0.1 + 0.2, both tie directions at
1 + 2^-53, the overflow midpoint at MAX + 2^970 against MAX + 2^969, subnormal
ties, the signed-zero and infinity cases, and the conversions of 2.5, -2.5 and
2^63. The rejected mutants are ties-away rounding, operand exponents decoded
one too high, unsigned zero results, a non-NaN result for 0/0, `.round()` with
ties to even, negation as `0 - x`, total-order comparison, and bitsets over
magnitudes. Float literals and the `Float` text holes `f`, `e` and `g` round
in [`Values/FloatLiterals.lean`](Xsh/Values/FloatLiterals.lean): the
`float_literal_rounding` root gives a literal the exact decimal value of its
digits and exponent, rounded to the nearest binary64 with ties to even and
overflow to infinity, shows `decimalFloat` computes it and nothing else meets
it, and keeps a text hole's reading finite. Its witnesses are the bits Rust's
`str::parse::<f64>` gives for `1.0`, `0.25`, `1.5e6`, `10e-3`, `0.1`,
`0.30000000000000004`, `1E+2`, `123.456e-2`, `1e400` (infinity), `5e-324` and
`2e-324`, the lexer's refusals `1.`, `1`, `1e` and `.5`, and the text hole's
`-1.5e3`, `7`, `1.`, `.5` and `-0` against its refusals `nan`, `inf`, `1e999`
and `1.5 `; truncation is rejected. A context whose `literals.float` is
`decimalFloat` gives Float literals that meaning; the expression contexts take
the lexer's reading as a parameter. `parseFloatText` reads `parse_float`'s
text as Rust's `parse_float_text` does: trimmed of Unicode whitespace, every
`_` removed, `inf`, `infinity` and `nan` in any case, otherwise a decimal
rounded as a literal is, overflowing to infinity; the witnesses check padded
and underscored text, the special words, overflow, `-0.0` and four refusals.
Outside the model: the Float math methods such as `atan2` and `format_number`, and the identity of the
`float-conversion` error, which the conversions collapse to `none`. The model
claims no Rust or hardware conformance. Witnesses that evaluate binary64
rounding with `decide` raise `maxRecDepth` to 10000, because `Nat.log2`
recursion follows the bit length of numerators up to 2^2200. They need no
`exponentiation.threshold` change: the kernel evaluates the large powers, so
the earlier `exponentiation.threshold 1100` settings were removed.

The validated-type obligations use the Core types directly.
[`Core/Views.lean`](Xsh/Core/Views.lean) names the four validation tags
(`NonEmpty`, `RelPath`, a nominal declaration and a bounded interval), each
base, and the base-view relation: a validated position at any depth of
`NonEmpty`, a list, map value, stream element, optional, result, callable
return, record field or union member may stand for its base. Record fields
and union members are matched in any order, with each target member paired
once. `RowsDistinct` requires distinct labels in every nested row, and
`eraseValidations` replaces validated positions with their bases. The erased
equivalence `≈` (`ErasedEquiv`) is the least equivalence that is closed under
the positions a view descends through and swaps adjacent record fields or
union members. Equivalent types view each other in both directions, and a
record keeps its field count. Core membership reads a retained
stream or callable contract upward-closed under views, because stream items
are checked against the retained type as they are produced.

VAL-WIDEN is closed by `validated_widening` in
[`Validation/Core/Widen.lean`](Xsh/Validation/Core/Widen.lean). Every view
carries members to members in every world, a view into a validated type starts
from the same tag with a base that views to the target's base, and no base
views as its validated type. A view between types whose rows have distinct
labels is precise: erasing validations on both sides gives equivalent types,
and equivalent types have the same members in every world. Such a view also
introduces no validation at any depth: `validationTags` lists the tag of every
validated position, and for each tag the target has at most as many
occurrences as the source. So `List[narrowPort]` does not view as
`List[widePort]`, and the witness shows that the tag clause alone rejects that
pair. Counts cannot place a tag, so the theorem also inverts every congruence:
a view between two lists, `NonEmpty`s, streams, optionals, maps with the same
key, results, callables with the same policy and parameters, records or unions
is a view between their matching parts, with record fields matched by label
and union members by the one-to-one pairing, and a view between two sets, two
modules or two nominal types relates only equal types. A validated source
viewed as a type with no validation tag is a view of its base, and a view from
a type with no validation tag keeps its outer constructor. These clauses take
every view apart from the outside in: the top-level tag rule settles a
validated target position, the validated-source rule moves a validated source
over an unvalidated target to its base, and the inversion for the shared outer
constructor handles every other pair; leaf shapes have no validated positions.
So each validated position of the target is matched with the same validation
in the source. The witnesses reject `Result[narrowPort, widePort]` as
`Result[widePort, Int]`, `NonEmpty[Result[narrowPort, widePort]]` as
`List[Result[widePort, Int]]`, a module with exports `{x: narrowPort, y:
widePort}` as one with `{x: widePort, y: Int}`, and a nominal type over `{p:
RelPath}` as the same declaration over `{p: Path}`. In each pair the erasures
are equal and the tag counts fit, yet each witness shows that any relation
with the clauses it names rejects its pair. The label premise mirrors Rust,
where a record type is a map keyed by label (`Type::Record` in
`src/sema/types.rs`) and cannot repeat one, and a schema that repeats a field
is rejected separately with `check.duplicate-record-field`; the premise is
assumed, not derived from that code. A witness shows that a record view can
drop a duplicate label, so the erased types differ in field count and are not
equivalent. Nested intervals are not views, even though the
interval-containment fragment relates them. A module contract entry must match
its kind and full signature exactly.

VAL-ERASE is closed by `validated_erasure` in
[`Validation/Core/Erase.lean`](Xsh/Validation/Core/Erase.lean): a member
read at its base is a base member, erasure is the identity for `NonEmpty`,
`RelPath` and bounded integers, removes exactly the declaration wrapper of a
nominal member, and keeps references and every base-view observation.

The `validated_store` fragment in
[`Validation/Core/Store.lean`](Xsh/Validation/Core/Store.lean) shows that a cell of a
validated type accepts exactly members, any other write is a `type-error`
that keeps the store, a validated value copied into a base-view cell keeps its
value and references, and later writes to the wider cell leave the validated
holder unchanged. The witness empties a `List[Str]` copy of a `NonEmpty[Str]`
and rejects the same write to the `NonEmpty` cell.

VAL-STORE is closed by `validated_store_writes` in the same module, over every
store-writing form of `store_writing_forms`: a field, key or index write or a
compound assignment commits exactly when the whole updated cell value is a
member, and otherwise raises `type-error` with the store unchanged, so no write
breaks a refinement or a nominal schema; a commit changes no other cell,
including a validated holder. `names[i] = v` on a `NonEmpty` cell commits
VAL-PRESERVE's `replaceAt` (SPEC 4.13). Where `operate .add` is list
concatenation, an explicit premise that BASE-STEP must discharge when it
instantiates `Operate` (SPEC 4.5), `+=` on a `NonEmpty` cell commits through
`add_assign_commits` and `+=` into a `NonEmpty` field of a well-formed record
keeps the field `NonEmpty`. The witness that empties a `NonEmpty` field is
model-level: Rust rejects that program at check time.

VAL-UNION is closed by `union_semantics` in
[`Validation/Core/Union.lean`](Xsh/Validation/Core/Union.lean). It shows that union
membership is membership in a listed member, runtime selection returns the
first accepting member in written order, and membership is preserved when each member views as one of the other's
in any order. General union fit and admissibility belong to G4/TYPE-*. Union admissibility, which
rejects overlapping members, is a checker judgment and is not assumed; the
overlap witness selects `UInt` for `5` and `Int` for `-5`, and a last-match
selector, which picks `Int` for `5`, is refuted.

The `narrowing` fragment root is in
[`Validation/Core/Narrow.lean`](Xsh/Validation/Core/Narrow.lean). It shows that a type
test is true exactly for members, a failed union member test narrows to the
remaining members, a non-null optional value is a member of its element type,
and cell facts learned from passing tests stay sound because assignment forgets
the assigned cell's fact. The witness shows that retaining a `NonEmpty` fact
after assigning `[]` is unsound.

[`Validation/Core/NarrowPaths.lean`](Xsh/Validation/Core/NarrowPaths.lean)
extends that result to Core field paths. A committed Core path assignment
preserves facts about disjoint projections, including when its path also
contains an index or map key. The checker-shaped invalidation is more
conservative: an index or more than 128 fields invalidates the whole binding.
A theorem connects a completed modeled source assignment to this invalidation:
it derives the resolved cell and selector shape from the existing source
statement semantics. It assumes index-selector oracles return index or key
selectors and facts remain sound after evaluating selectors and the right side.
Any sequence of committed Core writes preserves facts invalidated in advance
for every checker path that the sequence writes; a separate result handles
arbitrary effects that leave all non-invalidated cells unchanged. The `!`,
`and`, and `or` fact combinations are sound for their corresponding Boolean
outcomes, with the 128-fact union limit. For a write on the right side of a
short-circuit expression, the composition theorem first retains the left
facts that survive that write.

The revision-stamp model includes the 128-entry mutation-history reset and
the exhausted `u64` case. For any initially sound fact, if the model accepts
its saved stamp after a sequence of the corresponding same-binding writes,
the fact still holds in the resulting Core store. The modeled branch join
derives its invalidation paths from the mutation history, falling back to the
whole binding when the history was compacted past the snapshot or exhausted;
facts it retains stay sound after the corresponding writes. In the checker, reaching
the maximum revision now invalidates saved facts and treats later mutation
history as a whole-binding write; otherwise saturation could retain a stale
fact. The proof assumes the modeled stamp updates cover the actual writes;
it does not extract or verify the Rust implementation.

These results do not prove that the checker finds every write, that its
Boolean aliases and stamps are connected to these modeled facts, that the
source evaluator meets the index and staged-fact premises, or that Core execution
matches the constant evaluator, interpreter, or compiled store. Loop, retry,
call and deferred-block analysis still need those links. VAL-NARROW remains
planned.

VAL-REQUIRE is closed by `recursive_require` in
[`Validation/Core/Require.lean`](Xsh/Validation/Core/Require.lean), over every
Core type, value and world, for `.require`, `.require_exact` and
`.require_stripped`. `convert` is the boundary operation; `Converts` states the
SPEC conversion rule by rule, and the theorem proves that the published `Ok`
value is exactly `Converts` of the candidate, that it is unique and a member
of the target, and that every `Err` is a `schema` error whose structured
failure has no conversion and is located. The rules and their SPEC sources
(`docs/templates/SPEC.md`):

- Recursion: "Records are checked recursively, including inside lists, maps,
  and optional slots, and the result is published only if the whole value
  passes. Extra fields are kept. A `T?` field must still be present." The
  policies apply "through declared record fields, lists, map values, optional
  slots, ordered union alternatives, and validated bases. Maps keep their
  keys. `Any` and erased `Record` slots declare no field set and remain
  opaque." `Result`, streams, callables, error types, `RelPath` and bounded
  integers are checked by Core membership and published unchanged.
- Wire conversion: "Str-backed enum slots are converted from their wire
  strings" and "Unknown strings report the field or index path". The wire
  strings come from `Core.WireEnums`, Core's enum wire-declaration metadata.
- Map publication: "A `Map[Str, V]` slot accepts a map or a record and
  publishes a map of the record's fields ... maps with other key types accept
  only maps."
- Sets: "`.require(Set[T])` accepts a set, or an array whose elements are
  distinct values of `T`; an array that repeats an element fails with
  `schema`."
- Unions: "a value belongs to the first member, in the order written, that
  accepts it", and "If every union alternative fails, the error reports that
  union's path."
- Policies: "`value.require_exact(T)` rejects fields not declared by a
  structural record schema; `value.require_stripped(T)` returns only its
  declared fields", and "Rejection reports the unexpected field's path as a
  `schema` error."
- Modules: "A failed `.require(Contract)` on a module reports every violation
  in one error", with `MissingExport`, `MismatchedExport` and
  `UnexpectedExport` facets; `module_report` and `facets_report` prove both
  directions for each kind.

`Located` places each failure at a path into the candidate whose slot and
value show the reason: an unadmitted shape, a missing or unexpected field, an
unknown wire string, a rejected map key, a rejected or repeated set element, a
union no alternative of which converts, or the complete module violation list.
The premise `WellFormed` in
[`Validation/Core/WellFormed.lean`](Xsh/Validation/Core/WellFormed.lean) is the
type judgment that every record schema lists each field once (Rust
`check.duplicate-record-field`) and every module contract names each export
once (Rust `check.duplicate-name`); `WireWellFormed` requires each Str-backed
enum to list each variant and wire string once. Without `WellFormed` a
stripped publication of `{level: Level, level: Str}` is not a member.
`rowsDistinct_of_wellFormed` shows that a `WellFormed` type is `RowsDistinct`,
so it meets the label premise of VAL-WIDEN's precision and tag-count clauses.
A value export rejects a callable, because SPEC 4.9 reports a `MismatchedExport`
when "an export has another kind". A filesystem entry is converted as its field
record under every policy, because "Choosing a field policy does not change
which containers a slot admits". The error message renders the reported path,
which for an unexpected field is the field's own path ("schema check failed at
future"); its remaining wording is diagnostic.

Boundaries: map and set publication keep the candidate's order, while SPEC 4.5
orders maps by key and Rust sorts them; no Core operation reads that order
today. The lexical codec mode is reachable only from `decode_lexical`, never
from `.require`, and is not modelled. The expected and found export signatures
that SPEC 4.9 puts in module failure messages are not modelled.

The witnesses convert a wire string, report an unknown one at its field and
list index, publish a map from a record, follow the SPEC's `Config` example for
the three policies, report a union path, show that order decides enum
conversion, reject a repeated set element, convert a filesystem entry under
every policy, report three module violations with their facets, and report a
callable under an `Any` value export as `.mismatched "f"`. Mutants detected: a
check without conversion, a skipped enum conversion, a map published as a
record and a dropped field path.

The `nominal_provenance` fragment root is in
[`Validation/Core/Nominal.lean`](Xsh/Validation/Core/Nominal.lean). Core
membership alone admits a forged `.nominal d (.record [])`, so the theorem
adds a provenance judgment over value-forming expressions: scalar, list and
record literals, constructor calls, `.require`, store reads, field reads and
spreads. Every nominal identity in a produced value came from the store or was
named by a constructor or `.require` target in the expression, so a nominal
member was introduced there or read from the store. Constructors check their
schema; declarations that share a name and shape across modules stay distinct.
Calls, iteration and the other expression forms are not in this language; a
machine that adds them must show they are nominal-transparent. The witnesses
include a constructor resolved to another module's declaration, which the
theorem rejects.

VAL-PRESERVE is closed by `validated_operations` in
[`Validation/Core/Preserve.lean`](Xsh/Validation/Core/Preserve.lean): `push`,
`extend`, `+` with a `NonEmpty` on either side, a single-clause comprehension
without a filter and element replacement keep a `NonEmpty`; filtering, slicing
and comprehensions with several clauses return only the base list; `.extend`
returns a new `NonEmpty`, and `+=` on a `NonEmpty` variable is a store write
that commits and keeps the type; and `.parent()` and `.normalize()` keep a
`RelPath`. The path operations
read a path by its non-trivial components, as `strip_prefix` does, in
[`Validation/Core/Paths.lean`](Xsh/Validation/Core/Paths.lean), so `a//b` and
`a/./b` have parent `a`; `.normalize()` resolves `.` and `..` lexically, and
both return `.` when nothing is left. The witnesses show `relative_to`,
`with_ext`, `components` and `Port` arithmetic leaving their validated type,
including `p"...b".with_ext("")`, which gives `..` and fails
`.require(RelPath)`. A nominal spread `{...pkg, version: v}` gives a plain
structural record that is not a nominal member. The witnesses also kill a
result-type rule that keeps `NonEmpty` after filtering.
These definitions follow the SPEC and claim no Rust correspondence.

The `introduction_routes` fragment root is in
[`Validation/Core/Intro.lean`](Xsh/Validation/Core/Intro.lean). It shows that a judged list
literal of typed items is a `NonEmpty` and a rejected one is only plain
splices; path and bounded-integer literals are members exactly when the rule
or interval accepts them; an `fp` literal whose text passes the rule with each
`RelPath` interpolation read as `.` renders to a `RelPath`; constructors and
accepted `.require` results are members; and no view reaches a validated type
from anything else. Constants and field defaults use the same judgments.

The formatted-path proof starts from literal byte chunks and interpolated
expressions with their optional format specifiers. A lookup supplies the
evaluated paths for expressions known to have type `RelPath`. For every
accepted sequence, concatenating the original chunks and path bytes yields
a `RelPath`. Two adjacent interpolations or a formatted interpolation cause
rejection anywhere in the literal. Two known paths separated by a slash
are accepted, including paths with non-UTF-8 bytes. Source parsing, expression
evaluation and correspondence to the Rust checker remain open.

For every pair of native paths, `Intro.strip_prefix_introduction` classifies
the Core method result. Success retains the exact remainder bytes and proves
`RelPath` membership. The three error cases distinguish an empty prefix,
a component mismatch and an invalid relative remainder. The native regression
`test_strip_prefix_returns_a_rel_path_or_fails` exercises these outcomes.

Allocation now uses one generic typed-cell operation in
[`Semantics/Environments.lean`](Xsh/Semantics/Environments.lean). Both the
connected execution machine and shared-value store consume it. General laws
characterize acceptance, reject occupied cells and nonmembers, preserve every
existing cell, and retain the exact new value, type and mutability. Connected
binding, parameter and callable-store preservation proofs reuse these laws.
The shared adapter also rejects any unretained carried reference at allocation.
The connected machine still has its restricted value and membership domains;
this mechanism migration does not establish their correspondence with shared
membership. Type admissibility, valid worlds and complete syntax and execution
remain open, as do BASE-ENV and TYPE-MEMBER.

The experimental foreign-IR bridge also decodes candidate instruction rows,
binary-operation tables, locations, and string pools before passing a
reconstructed program to `FullVerifier`. Other semantic tables still come from
an in-process program. Source-to-IR validation and portable symbol ownership
remain open, so this bridge is not a certificate for foreign programs. The
instruction exchange also retains assignment operations and decodes assignment
path steps. Lean relates an assignment's decoded StoreValue ordinal and source
statement site to scoped checker facts.
An extended comparison reconstructs the replacement expression from raw rows
and from the checked node. It supports scalar literals, reads, binary operations,
records, projection, and conditional expressions, and value blocks that bind
temporaries outside the mapped slots before one value, as scheme lowering emits
for assignment right-hand sides. It rejects different same-type reads and
integer payloads. Its general theorem composes this comparison with
the scoped store typing theorem for every sorted solution. Name spellings come
from the admitted source's name table. The binder-to-slot map is derived rather
than supplied. The source parameter at position i takes slot i only when row i
of the owner function's range in the exported Rust parameter table carries the
parameter's spelling through the exported string pool and sets no rest, default
or reserved bits; the indexed IR's rule, which `FullVerifier` applies, is that a
slot below the parameter count holds the parameter row at that offset. Each
source local takes the slot of the StmtLet row that a test-only Rust export
claims for its declaration site. Lean accepts a claim only when the row lies in
the function's own statement blocks, its exported fact has the local's
mutability (a user `var` is thus told from a compiler temporary), the
initializer resolved through the
function's single-assignment temporaries equals the source initializer, and
binders and slots are injective. Corrupting a claim, a fact, a row slot, or a
store target is rejected for the exported scoped body, and swapped claims for the
exported two-local body. Swapped, renamed, flagged, missing and out-of-range
parameter rows are rejected for both bodies, and malformed parameter documents
fail to decode. The claim table, fact kinds, and the invariant that slots are
never reused remain assumptions of the Rust lowerer;
locals with equal initializers are told apart only by the uses a check covers.
Calls, annotated or destructuring declarations, other value blocks,
the older projected-row fixtures that still pass a map, and operational
correspondence remain open.
Assignment transfer exports retain the checker’s optional value-type override.
For the scoped fixture, Lean relates the emitted assignment fact to the outer
binding and checked projected row; altered transfer facts are rejected.
Resource-marked candidates remain unsupported by the Rust decoder; complete
source-to-IR and execution correspondence remain open.

The connected model represents nested value blocks with a Unit value and a
separate function-return context. Its contextual validators prove source and
node typing for checked blocks, including qualified instances. Block scope
restoration preserves writes to outer cells. Mutable bindings retain their
selected storage type, and assignments use structural compatibility while
preserving the stored value. The model checks qualified storage requirements
and relates them to runtime compatibility; source-derived unique rows and
runtime-relevant call-instance closure remain open. Source admission, lexical
effect bounds, translation validation, and whole-machine correspondence remain open.
The vertical source witness checker excludes adjacent identifier characters and
hyphens, decimal digits followed by identifier starts or dots, `E>`, `==`,
`=>`, `<=`, `>=`, `>>`, and `??`. It also requires each consecutive decimal
digit run to fit in a signed 64-bit integer, even inside an identifier. These
restrictions also exclude reserved words other than the six keywords used by
the vertical grammar, and exclude reserved function names and literal-let
bindings. They are
conservative restrictions on checker acceptance; they do not establish full
SPEC lexical agreement, parse-failure classification or tree-node spans.
The local recursion-depth cap in the record admission witnesses accommodates
kernel reduction of their concrete source byte lists.
The connected machine has conditional initialization, progress, step and
execution preservation proofs. Their premises include grounded function bodies,
storage and function-table certificates; deriving those premises from admitted
source and published Rust facts remains open in general. The call side is
derived: Lean computes the invoked declaration, type arguments, instantiated
parameter and result types, and integer or Bool literal arguments from the
admitted source and the decoded call and body facts, and proves the invocation
machine typed with integer-only faults and safe progress for any function entry
carrying the published scheme with a certified body. The scoped fixture's
derived machine equals its earlier hand-written one, and forged arguments,
instantiations, roles, sites, targets and indices are rejected. For the scoped mutable-local fixture, Lean generates the executable body from the
admitted declaration and checks those nodes against the published facts. Replacing
the assigned parameter with `false` produces a Boolean node and the original facts
fail validation. Lean builds the function entry from the generated body, published
parameter list and scheme, and the substitution returned by validation. For every
entry this checker accepts, its nodes type-check under every well-sorted
substitution satisfying the published requirements. The scoped execution proof
still supplies the store certificate and ordered constraint derivation. The
published Int call grounds the generated body and
closes its storage tag. Its source-selected literal argument initializes a
typed invocation whose finite model executions preserve typing, exclude internal
faults, and retain safe progress. A 16-step execution returns the source-selected
integer 7 with an empty stack. The same derivation returns any supplied integer
for this checked function body. Rust execution correspondence remains open.
A Result slice carries `Ok` construction, `Err` construction and `?` propagation
through the connected path for one test-only fixture of two single-return pure
functions over `Int`, `Str` and `Result`: `Ok(r?)` for a `Result[Int, Str]`
parameter and `Err("no")`. A test-only Rust export publishes the checker's
parameter and result types and the exported instruction, function and parameter rows.
Lean admits the source, validates hand-written candidate bodies against the
source and those types with a checked constraint derivation, and compares each
function's return row, read as a value tree with Ok, Err and propagation
forms, with the candidate's returned node. That comparison reads each
parameter at the slot whose row in the exported Rust parameter table carries
its spelling, as the derived slot map does. The connected machine executes the
validated nodes through construction, success propagation and propagation of
an error to the caller frame; it also unwinds a propagation inside the left
operand of an addition without evaluating the right operand, for a node the
fixture does not include. Controls reject forged signatures, swapped Ok and
Err in the candidate and in the rows, a dropped, misplaced or mistyped
propagation, and forged rows, function tables and parameter rows. A bare `Ok`
under `?`, in a binary operand, a field base, an unannotated declaration or a discarded
statement defaults its error type to `Error` (SPEC 8.5), while an `Ok` at the
function's return keeps the declared error type; witnesses reject the nested
`Ok(Ok(1)? + 1)` at `Result[Int, Str]` and accept it at `Result[Int, Error]`.
Call arguments and record fields are not yet expected positions in the model,
so agreement is shown only for the
fixture. The published facts also give the checker's type of every non-callee expression; Lean pairs them in pre-order with the validated nodes and requires the same types, and forged, shifted, dropped and extra entries are rejected.
A second fixture adds a call of a user function whose Result the caller
propagates: `wrap(n: Int)` returns `Ok(n)` and `lift()` returns `Ok(wrap(1)?)`.
Every function is in scope at the type of its published signature, so the
callee's signature feeds the caller's derivation. The direct call row reads as
a call of the callee's function entry, whose name must be the published one.
The checker publishes no type for a call-name site, so the export gives the
function the checker selected for each call instead, and Lean requires it to
be the function the validated node calls. Controls reject a forged callee
signature, a forged call-site or argument type, a forged, dropped or shifted
call target, a call of an unknown function, and call rows with another target,
argument or tag. The connected machine runs the certified caller node: it
enters the callee's frame with the parameter in a fresh cell, runs the
certified callee body, returns `Ok(1)` to the caller frame, and the caller's
`?` and `Ok` produce `Ok(1)`. With a callee body that returns an error instead,
the caller's `?` unwinds the pending `Ok` call and returns the error to the
caller's own caller frame. Those machine hypotheses follow from a certified
program (every fixture function bound at its published scheme with its
certified body, and `Ok` bound) together with the activation invariant at top
level; a concrete loaded machine satisfies both, and a callee loaded at a forged
scheme does not. Invoking the certified caller in that loaded machine runs its
whole body under the caller frame `callFunction` pushes and returns `Ok(1)` to
it. The typed-scope invariant (`ScopeStateAgrees`) holds over the certified
scopes at the caller's entry, at the callee's entry, where the parameter holds
the `Int` argument, and after the return; the certified scopes are shown equal
to those scopes. Both certified bodies satisfy `FunctionBodyCertified` over the
global scheme bindings (Ok, the callee and the caller), so the invoked machine
is a `TypedMachine`: every execution from it preserves the invariant, faults
only with an integer fault, and is terminal or can take a permitted step. Local declarations, recursion, the base machine and its lowerer, typed whole-function execution, and
source-site binding of propagation and call rows remain open. The source is kept short
because lean4lean exceeds its deterministic timeout when the kernel admits a
source of a few hundred characters.
A scoped fact certificate checks one Rust-exported generic mutable-local example
inside `without`, including source sites, storage requirements, call bindings,
and ten altered decoded facts. Its call check currently supports direct,
unshadowed top-level calls in equality assertions with literal arguments;
other call sites are reported as unsupported. Other effect regions and full
source-to-IR correspondence remain open; the older fact validator still reports
regions as unsupported.

Every claim here starts after parsing unless planned source-admission evidence
covers the source bytes. Rust is the only implementation compared so far. The
plan states the contract a second implementation must meet; no such
implementation or evidence about one exists.

[`Core/ContractSubstitution.lean`](Xsh/Core/ContractSubstitution.lean) characterizes
substitution of known and unknown effect contracts across arbitrary parameter
scopes. Given an initial exact inclusion or permission-coverage judgment, a
substitution preserves that judgment exactly when a resulting unknown contract
on the left also makes the right unknown. For known source expressions,
preservation under every substitution is equivalent to inclusion of their live
parameter dependencies. A parameter hidden by direct effects can therefore
break an otherwise valid inclusion when replaced by an unknown contract.
Source typing must establish the condition before using a substitution law.
Restricted-call permission keeps its separate known-bound rule.
The proof covers the shared effect domain, not source admission or Rust
conformance. It closes no universal obligation.

[`check-inventory.xsh`](scripts/check-inventory.xsh) and its
[tests](tests/scripts/test-check-inventory.xsh) validate inventory structure,
owner coverage, root reachability, and evidence records. They do not test Lean
theorem behavior or Rust conformance. [`xsh-lean.md`](../xsh-lean.md) is the
owner-managed plan and is parsed by the inventory checker; preserve its
G0–G10 structure when updating it.

## Source admission

[`Conformance/Vertical/SourceAdmission.lean`](Xsh/Conformance/Vertical/SourceAdmission.lean)
proves the fragment root `Xsh.Conformance.Vertical.SourceAdmission.source_admission`.
SRC-ADMIT stays planned: the root has no parse-failure judgment, its string
rejection clauses are the Lean scanner's relational reading, `D` admits no
string literals, comments or module inputs, and no Rust lexer correspondence is
shown. The relations `DeclaredString` and `EscapeError` relate the scanner's own
decisions; they are not an independent SPEC reading of source strings.
It decides, for arbitrary source bytes and no imported inputs, one of three
outcomes, each with an exact declarative range:

- `accepted functions scopes` holds exactly on the declared domain `D`. `D`
  fixes a module input list of `[]`, no conflicting adjacent bytes, decimal runs
  within the integer bound, distinct function names, supported names, a slot
  projection for every function, and a tokenization whose trees satisfy the
  independent grammar, ordered propagation, record-call exclusion, and the
  supported-word guard.
- `rejected (.invalidUtf8 span)` holds exactly where the bytes before the span
  are well-formed UTF-8 and no well-formed UTF-8 sequence starts at the span's
  start, stated against `ValidUtf8` and `StartsSeq` rather than the detector.
  The classifier's offset is the least such offset, and the span runs to the end
  of input.
- `rejected (.invalidEscape span)` and `rejected (.unterminatedString span)`
  hold exactly over the declared string envelope `E`, through the relational
  `DeclaredString` (whose invalid-escape case carries `EscapeError`): well-formed
  UTF-8 with no
  `#` comment byte, no `r"`, `b"`, `f"`, `fp"`, `g"`, `p"`, `rx"`, or `e"`
  opener, no `"""`, no `${` or `$(` interpolation marker, and no `'` byte.
  An invalid escape spans the backslash through the
  escape's syntax; a backslash before a line end spans the backslash and the
  line-end bytes. An unterminated string spans the opening quote through
  the line end, excluding the line-end bytes, or through the end of input when
  no line end follows.
- `outside` holds for everything else and makes no SPEC claim: valid UTF-8,
  outside `D`, and either outside `E` or scanning clean.

The accepted outcome also yields a `ScopesProjection` from the accepted
functions to the returned scopes, the positioned tokens of the exact bytes, the
grammar derivation, the decimal interpretation of every number token within the
bound, and a span for the token list that lies within the source. A node's span
is its own tokens' span by construction. `D` contains no quote byte, so an
input that fails the string scan is never in `D`; that disjointness makes the
ranges exact rather than merely sufficient. The classifier decides `D` through
`reconstruct`, so the accepted outcome names the very trees and scopes the
domain requires.

The boundary is the Lean model. It proves nothing about the Rust lexer,
parser, or diagnostics, and `E` and `D` are narrower than the full source
language: interpolation, triple-quoted layout, raw strings, and every
production outside the integer fragment are outside both. The SPEC's claimed
diagnostic codes and message text are not modelled.

## Checked Int arithmetic

`src/arith.rs::checked_int_binary` is the one decision for Int `+`, `-`, `*`,
`/` and `%`. Constant folding declines to fold on any error, and execution maps
the error to its `division-by-zero` or `integer-overflow` diagnostic.
`Core/Arith.lean` models it over mathematical integers. A zero divisor of `/`
or `%` is a division-by-zero error. Otherwise the result is the exact sum,
difference, product, truncating quotient (`Int.tdiv`) or truncating remainder
(`Int.tmod`) when its witness fits signed 64 bits, and an overflow otherwise.
The witness of `%` is its quotient, so `%` fails with `integer-overflow`
whenever `/` on the same operands would, and `MIN % -1` overflows as in Rust.
`checked_zero_divisor`, `checked_ok` and `checked_overflow` characterize the
outcome.

The corpus covers every operator over all pairs drawn from the i64 endpoints
and their neighbours, -7, -2, -1, 0, 1, 2, 3 and 7: 720 rows, SHA-256
`b29f28e51cad10be7c89517682a3a3eb57e15e8674077495e74c644ac180e6e6`. It assumes decimal values denote the same mathematical and Rust
integers. It is finite evidence, not universal Rust refinement, and it closes
none of the 77 universal obligations.

[IMPL.md](IMPL.md) records an `EXTRACTED_REFINEMENT` of this function and of
`src/duration.rs::checked_duration_binary`: Lean theorems over the Charon and
Aeneas translation of the production source, for every operator and every
signed or unsigned 64-bit operand, against `Core/Arith.lean` and
`Values/DurationOps.lean`. They are conditional on that pipeline and its
audited library models, taken from the laputa-systems Aeneas fork at
`f2df0c27`, are not about the shipping binary, and leave `IMPL-REFINE`
planned.

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/ArithCases.lean > "$TMPDIR/arith-cases.txt"
XSH_ARITH_CASES="$TMPDIR/arith-cases.txt" cargo test --locked --profile verification -p xsh --lib -- --exact runtime::eval::arith_conformance::production_matches_lean_int_arithmetic
```

Both exit 0. Five altered corpora, with a wrong remainder, a missing row, a
duplicate row, an out-of-domain operand and a malformed row, exit 101 with
`model/source disagreement`, `incomplete corpus`, `duplicate input`,
`out-of-domain input` and `malformed row`. The native constants,
typed-scalar route, operand-order, UInt, frame-span and Duration arithmetic
tests pass through `cargo dev gate`.

The execution-only scalar call plan derives from verified call, slot, statement,
and signed arithmetic rows. It accepts a ground pure call with supplied Int
operands and a single arithmetic value or return. It checks any implicit
script argument capture at call entry. Each operation uses the same checked
arithmetic decision and operator span. The raw instruction protocol
and its certificates stay the same. The plan keeps the ordinary callee
interruption checkpoint, trace and coverage events, and error unwinding.
Focused force-frame comparisons exercise those observations. The certificate
theorems describe the exported artifact. They provide no refinement theorem
for the Rust call plan.

A generic projection uses the same route when its call instruction belongs to
a driver or ground caller, its verified invocation resolves to plain Int
parameters and result, and the callee returns a single parameter or literal
without any operator, guard, wrapper, schema validation or application
requirement. The scheme's return keeps its conservative resource-transfer
mark. A closed Int result has no resource to transfer. An invocation-dependent
caller can reuse one instruction under
different substitutions and therefore stays on the ordinary route. The
prepared closed invocation is retained for the ordinary failure unwinder.
The finite checks compare the registered generic helper and the polymorphic
fallbacks, including their trace and statement coverage.

## Spec cases

Lean computes expected results for the spec cases. The
[result-control cases](tests/spec/result_control.xsh) observe values, local
write order and assertion failure kinds. The
[Core proofs](Xsh/Proofs/Core/ResultControl.lean) establish model laws from
evaluated operands. The generated native tests compare the corresponding
finite cases against the production runtime.
A case file, [`tests/spec/<file>.xsh`](tests/spec), is an XSH program; each
top-level `let case_*` or `const case_*` binding is one case, and the
statements before it are its setup. Every case file passes `xsht check` and
`xsht lint`; a program the checker rejects is not a case but an `xsht check`
test. A case that fails at runtime is a `let`, since a `const` whose
initializer fails is a `check.const` error, and lint wants module data whose
initializer is a bare literal to be a `const` that something reads.

1. `src/syntax/spec_trees.rs` parses each case file with the production
   parser and writes its trees as
   [`Xsh/Conformance/Spec/Trees/<File>.lean`](Xsh/Conformance/Spec/Trees),
   one module per file with its own name table, and the index
   `Xsh/Conformance/Spec/Trees.lean` that lists them. A Cargo test fails when
   a module is stale. Its own sample,
   [`tests/spec-trees/sample.xsh`](tests/spec-trees/sample.xsh), has one
   statement of each form it exports and goes to
   `Xsh/Conformance/Spec/Sample.lean`; it is not a case file.
2. [`Xsh/Semantics/SpecMachine.lean`](Xsh/Semantics/SpecMachine.lean) is an
   executable machine for `CoreControl.runScript`: literals as
   `Syntax/Grammar/NumberLiteral` reads them, runtime errors with their
   kinds, and the file's names.
3. [`scripts/SpecCases.lean`](scripts/SpecCases.lean) runs each case after
   the statements before it (leaving out earlier cases that fail) and writes
   `tests/xsh/spec/<file>.xsh`: a case with a value stays in place and a test
   asserts its value; a case that fails becomes a test that runs it with
   `test.run_script` and checks the error kind on stderr. A case that Lean
   cannot judge (a form the machine does not model, a stuck evaluation, a
   value with no literal) stops generation with the file and the case. With
   `--check` it writes nothing and fails when a test file is stale; the
   `formal` CI job runs it, and the native job runs the tests.

To add a case, or a case file, and regenerate, from the repository root:

```sh
cargo test -p xsh --lib syntax::spec_trees::write_spec_trees -- --ignored --exact
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build spec-cases
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" exe spec-cases
xsht check formal/tests/spec/<file>.xsh tests/xsh/spec/<file>.xsh
xsht lint formal/tests/spec/<file>.xsh tests/xsh/spec/<file>.xsh
xsht test tests/xsh/spec/<file>.xsh
```

When generation names a case, add the missing rule to `Xsh/Semantics/` (or
the literal to `SpecMachine`), or correct the case. When the native test
fails, Lean and the runtime disagree: fix whichever is wrong. A section is
done when its case file covers every rule of the section and its prose is
deleted from `docs/templates/SPEC.md` ([`SPEC-PLAN.md`](SPEC-PLAN.md)).

## Build and check

The [Lake config](lakefile.toml) keeps build and package output under the
repository's `.work/` directory. Before creating it, ensure `.work/` is ignored
through this checkout's Git exclude file. From the repository root:

```sh
repo_root=$(git rev-parse --show-toplevel)
exclude_path=$(git rev-parse --git-path info/exclude)
if ! rg -qxF '.work/' "$exclude_path"; then
  printf '.work/\n' >>"$exclude_path"
fi
mkdir -p "$repo_root/.work/tmp" "$repo_root/.work/lake-cache"
export TMPDIR="$repo_root/.work/tmp"
export LAKE_CACHE_DIR="$repo_root/.work/lake-cache"
lake --dir="$repo_root/.work" --file="$repo_root/formal/lakefile.toml" build
```

Use the pinned toolchain on `PATH`. From the repository root, check the
inventory:

```sh
xsh formal/scripts/check-inventory.xsh
xsht test formal/tests/scripts/test-check-inventory.xsh
```

Each `scripts/*Cases.lean` prints a corpus that a `production_matches_lean_*`
Rust test compares the production code against. The corpora are committed
under [`corpora/`](corpora) (the largest gzipped), and the Rust tests read them
in every `cargo test -p xsh --lib` run. CI's formal job regenerates each one and
fails when it differs from the committed file. After changing a model that a
corpus prints, refresh the committed files and rerun the Rust tests:

```sh
formal/scripts/check-corpora.sh --write
cargo test --locked -p xsh --lib production_matches_lean_
```

The `XSH_*_CASES` variables in the commands below point a test at another file,
such as an altered control corpus, instead of the committed one. The lexer and
grammar corpora hold every repository source and are too large to commit: CI's
build job writes them and the `lean-corpora` job checks them (see
[Testing](../docs/TESTING.md), Grammar proofs).

After building the model, generate the effect decision corpus from the
repository root:

```sh
LEAN_PATH="$repo_root/.work/formal-build/lib/lean" \
  lean --run formal/scripts/EffectPredicateCases.lean > "$TMPDIR/effect-predicate-cases.txt"
```

Run the manual production comparison in the pinned Linux test container, with
the target and linker environment from [Testing](../docs/TESTING.md). Set the
corpus path to its location inside that container:

```sh
XSH_EFFECT_PREDICATE_CASES="$TMPDIR/effect-predicate-cases.txt" \
  cargo test --locked --profile verification --target x86_64-unknown-linux-musl \
  -p xsh --lib sema::effects::effect_predicate_conformance::production_matches_lean_effect_predicates \
  -- --exact
```

The test rejects incomplete closed-mask coverage, malformed rows and a changed
expected result. Ordinary Rust tests read the committed corpus and do not require Lean.

Generate and compare the deadline-selection corpus in the same environment:

```sh
LEAN_PATH="$repo_root/.work/formal-build/lib/lean" \
  lean --run formal/scripts/DeadlinePolicyCases.lean > "$TMPDIR/deadline-policy-cases.txt"
XSH_DEADLINE_POLICY_CASES="$TMPDIR/deadline-policy-cases.txt" \
  cargo test --locked --profile verification --target x86_64-unknown-linux-musl \
  -p xsh --lib runtime::eval::deadline_policy_conformance::production_matches_lean_deadline_policy \
  -- --exact
```

The deadline comparison requires every admitted input exactly once. Nine
altered corpora reject with the expected diagnostics, including a wrong decision,
a missing input, duplicates, and invalid or unsupported fields. Ordinary Rust
tests require neither Lean nor these generated corpora.

The static membership comparison uses the Cartesian product of 58 types and 66
value fixtures in `MembershipCases.lean` and `membership_conformance.rs`.
The types include Any, Null, Bool, Int, UInt, Float, Str, Bytes, Duration,
Digest, Regex, Path, Unit, List[Int], NonEmpty[Int], Map[Str, Int],
Map[Int, Int], Set[Int], Optional[Int], a record requiring `x: Int`,
Int | Str, Result[Int, Str], List[Optional[Int]], Map[Str, record{x: Int}],
record{x: Int} | Bool, erased record, two enum tag types, Error,
ProcessError, an error family and variant, an error facet, maps keyed by Bool,
Bytes, Path and Duration with Int values, Set[Str], Set[Bool],
Result[List[Int], Str], List[Int] | Map[Str, Int], bounded Int 0..10, bounded
UInt 1..5, List of bounded Int 0..10, Status, a dynamic module, environment
paths, List[Path], NonEmpty[Path], open and exact module contracts for
`x: Int` and an optional `y: Int`, a module with a generic `f` export, a
record requiring `name: Str`, a pure callable returning Int, a scheme callable,
Stream[Int], and a pure function class.
Values include scalar representatives (including negative and zero integers),
empty and populated containers, mismatched elements and keys, and records with
missing, wrong, and extra fields, both result arms with matching and mismatched
payloads, nested valid and invalid containers, tags with and without fields,
structured errors of two families and variants, a process error, one-entry
maps keyed by Bool, Bytes, Path and Duration, sets of Bool and Path, and
success results holding a matching and a mismatched list, the integers 5, 10
and 11, the lists [5] and [11], an exited and a signaled Status, module values
exporting `x`, `y`, both, or nothing, a non-empty and an empty environment-path
snapshot, a filesystem entry whose computed fields expose `name: Str`, pure and
procedure callables, and a stream. The Result error payloads are
raw Str and Int candidates, not claims that source execution constructs them.
Records are open: extra fields are accepted.
String-keyed maps also accept records whose field values match. Map and set keys
are restricted to scalar key representations; this corpus exercises integer
and string keys, and maps and sets keyed by Bool, Bytes, Path and Duration. The precise fixtures are the declared finite domain, not all
values of these types. Record fields and map/set keys are unique; integers,
paths and durations satisfy their representation bounds. Fixture names identify
the same values and types on both sides; their preservation through execution
and source type admissibility are assumptions, not established here.

Nominal record identity is excluded: Rust has no runtime representation for it
and relies on the checker. Other unions and results, and the remaining reference
constructors, are outside this corpus. Unknown and Invalid recovery types are
excluded. For the static route the Lean world makes stream and callable facts
available: a stream value matches any stream type by presence, and a callable
matches its kind; scheme and generic contracts are false, matching static
validation. Runtime type checks also reject environment-path contracts. The
filesystem entry's fields come from the world's computed entry fields on the
Lean side and from the production field view on the Rust side.

The prepared route is a second corpus: 18 types and 12 values in
`MembershipPreparedCases.lean` and `membership_conformance.rs`. Its Lean world
retains Stream[Int], a pure callable returning Int, the scheme declaration
`decl`, and the generic kind `pure`. The types are environment paths,
List[Path], NonEmpty[Path], open and exact module contracts, module callable and
generic exports, callable types for the Int and Str signatures, a scheme
callable, Stream[Int], Stream[Str], pure and procedure function classes,
Status, erased record, and a record requiring `name: Str`. The values are
empty and non-empty environment-path snapshots, module values with `x`, `y`,
nothing, a pure generic export and a pure callable export, pure and procedure
callables, a stream, an exited Status, and a filesystem entry. The Rust callback
supplies the same retained facts: stream membership requires the retained Int
item type, callable membership requires the kind and the retained Int
signature, scheme membership accepts a callable, generic membership requires
the requested kind, and the module export contracts use those callable
decisions. The test also compiles two zero-argument functions returning Int,
one pure and one procedure, and opens a suspended Stream[Int] producer. For
the 16 types and 11 values whose retained facts these declarations supply,
it checks the same 176 Lean decisions against the evaluator, once with runtime
values and once with lowered values. The omitted types are the scheme
declaration and generic module contract. The omitted value is the module
carrying a generic export. Those cases use the supplied callback.

Prepared argument checks, scheme-bearing returns and stored stream items all
use this evaluator operation. Resolving a retained contract can return an
error. The finite Boolean comparison covers successful decisions on the
identified program. Preservation across other programs and executions remains
an assumption.

### Pilot 1A common domain and retained facts

The admitted inputs are exactly the named Cartesian product above, interpreted
as borrowed `ValueView::Runtime` and `ValueView::Lowered` values. The latter
are produced once per fixture by the production `lowered_value_from_runtime_any`
conversion; all admitted fixtures convert. A nested map or set key is borrowed
as `ValueView::Key`. Each fixture that is a key value (Str, Int, Bool, Bytes,
Path or Duration) is also checked directly as `ValueView::Key`, borrowed by the
production `MapKeyRef::from_value`, against each admitted key type (Any, Bool,
Int, UInt, Str, Bytes, Duration, Path): 80 rows, each agreeing with the Lean
decision. Key views are not compared against other types, which the checker
rejects as key types (`check.map-key-type`, `check.set-element-type`); the
production key interface rejects them. Computed-field views for filesystem
entries are covered by the static corpus through the record `name` field. The
closed types are exactly the 58 listed above, with no type variables, `Unknown`,
or `Invalid`. The fixture
names and payloads in the Lean generator and Rust consumer define the finite
domain; the names are an assumed correspondence, not a serialization proof.

For these inputs Any accepts every fixture; each other scalar accepts its own
representation only, except UInt accepts Int values at least zero. In
particular Int accepts both negative and nonnegative integers and neither Int
nor UInt accepts Float or Bool. List[Int] accepts lists whose every item is Int,
including the empty list; NonEmpty[Int] additionally rejects the empty list.
Map accepts maps only when every key and value matches, including empty maps;
Map[Str, Int] also accepts records when every field value is Int, while
Map[Int, Int] rejects records. Set[Int] accepts sets whose keys are all Int,
including the empty set. These fixtures use Str, Int, Bool, Bytes, Path and Duration key
representations; a key of another kind rejects a populated map or set. An
empty map matches every map type and an empty set every set type; neither
matches the other kind. The production
key interface admits only Any, Bool, Int, UInt, Duration, Str, Bytes and Path
as non-recovery key types; other key types reject each key. Optional[Int]
accepts null or an Int. A bounded integer type accepts only integers inside its
bounds that its base accepts: bounded Int 0..10 accepts 0, 5 and 10 and rejects
-1 and 11, bounded UInt 1..5 accepts 5 only among these fixtures, and the list
of bounded Int 0..10 accepts the empty list, [1] and [5] and rejects [11]. The record type requires an `x` field with an Int
value, accepts extra fields, and rejects a missing or mismatched `x` and all
non-record fixtures. Unions accept either named arm; `List[Int] | Map[Str, Int]` also accepts a
record whose fields are Int, through its map arm;
Result checks the payload
against the corresponding success or failure type. Nested types apply those
same decisions to each contained value. The Lean row ends in `rowEmpty` and
Rust has no explicit open-row variable; both decisions accept extra fields.
Erased record accepts every record fixture. Each tag type accepts only tags of
its own enum identity, regardless of variant or fields. Error accepts structured
and process errors; ProcessError accepts only the process error. Family and
variant types require the corresponding structured error identity, and the facet
type requires the facet. Wrong identities, variants, and missing facets reject.
Record and key names are unique. Nominal record identity is unsupported: Lean
requires stored provenance, while Rust stores no such identity and checks the
underlying schema; constructing the requested same-shape identity contrast
would require a production representation change. Other values, constructors
and representations are unsupported by this finite claim, rather than inferred
from the table.

The shared decision receives a callback for retained facts. Its production
routes interpret those facts differently:

| Route | Stream | Callable | Scheme / generic | Environment path |
|---|---|---|---|---|
| Static argument/result checks | stream presence | matching non-stream kind | false | snapshot presence |
| Runtime type checks | stream presence | matching non-stream kind | false | false |
| Prepared argument and scheme-value checks | retained item contract matches; absent contract checks already stored items, and a live source without one errors | retained target type matches expected kind and signature | scheme instance and owning program accept the scheme; generic target has the requested kind and a quantified contract with no instance | snapshot presence |

Prepared checks can return an error while resolving a retained fact; that is
not a Boolean rejection correspondence. Scheme-value validation only invokes
the decision when the type contains a scheme callable. Omitted arguments and
other adapter control flow remain outside membership. Module authentication and
schema conversion are separate operations, not consequences of membership. Schema
decoding passes its immutable `&Evaluator` to module-contract authentication;
this shared reference alone does not establish which observations it needs.

The prepared corpus's Lean `ContractDecisions.stream`, `.callable`, `.scheme`,
and `.generic` decide the same route-specific facts as the Rust callback for
the mapped reference and requested type, signature, declaration, or kind.
Callable and generic Lean judgments additionally require kind equality.
Environment paths are a distinct Lean value constructor, not a
`ContractDecisions` predicate; its primitive judgment recognizes that
constructor. The runtime type-check route's deliberate false results remain
outside the admitted domain.

Validity assumptions are that fixture mappings preserve representations and
identity, types and retained metadata are well formed, and each selected
callback fact describes the corresponding semantic object. Preservation
assumptions are that checking and execution preserve those mappings and facts,
including stream item contracts and callable ownership. Neither validity nor
preservation is proved by this comparison. Lean's `check_iff` proves only that
its decision agrees with its own judgment for the supplied world and decisions;
the finite test separately compares Rust outcomes for the stated fixtures.

The comparison calls the same `value_matches_static_type` used by argument
validation and its shared borrowed structural decision. Lean's `Membership.check`
is proved equivalent to `Membership.value` by `check_iff`; agreement with Rust
on this finite domain is evidence, not universal refinement. TYPE-MEMBER
remains planned. The inventory tracks closure across all 77 obligations.
Ordinary Rust tests do not need the corpus or Lean.

Host verification with Lean 4.35.0 used these commands from the repository root:

```sh
export TMPDIR="$PWD/.work/tmp" LAKE_CACHE_DIR="$PWD/.work/lake-cache"
mkdir -p "$TMPDIR" "$LAKE_CACHE_DIR"
PATH="$HOME/.local/lib/lean4/v4.35.0-prebuilt/bin:$PATH" lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build
xsh formal/scripts/check-inventory.xsh
xsht test formal/tests/scripts/test-check-inventory.xsh
PATH="$HOME/.local/lib/lean4/v4.35.0-prebuilt/bin:$PATH" LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/MembershipCases.lean > "$TMPDIR/membership-cases.txt"
PATH="$HOME/.local/lib/lean4/v4.35.0-prebuilt/bin:$PATH" LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/MembershipPreparedCases.lean > "$TMPDIR/membership-prepared-cases.txt"
wc -l "$TMPDIR/membership-cases.txt" "$TMPDIR/membership-prepared-cases.txt"
sha256sum "$TMPDIR/membership-cases.txt" "$TMPDIR/membership-prepared-cases.txt"
XSH_MEMBERSHIP_CASES="$TMPDIR/membership-cases.txt" cargo test --locked --profile verification -p xsh --lib runtime::eval::membership_conformance::production_matches_lean_membership -- --exact
XSH_MEMBERSHIP_PREPARED_CASES="$TMPDIR/membership-prepared-cases.txt" cargo test --locked --profile verification -p xsh --lib runtime::eval::membership_conformance::production_matches_lean_prepared_membership -- --exact
cargo test --locked --profile verification -p xsh --lib runtime::eval::type_view
```

Each exited 0 on 2026-12-01: the static corpus contained 3828 rows plus its
header (3829 lines), the prepared corpus contained 216 rows plus its header
(217 lines), both comparisons passed, and all five type-view tests passed. The
following controls generate six altered static corpora and run the same test
against each:

```sh
python3 - <<'PYCONTROL'
from pathlib import Path
p = Path('.work/tmp')
rows = (p / 'membership-cases.txt').read_text().splitlines()
wrong = rows.copy(); a = wrong[1].split(); a[2] = '0' if a[2] == '1' else '1'; wrong[1] = ' '.join(a)
missing = rows[:-1]
duplicate = rows.copy(); duplicate[2] = duplicate[1]
outside = rows.copy(); outside[1] = 'outside null 1'
malformed = rows.copy(); malformed[1] = 'any null'
extra = rows + [rows[1]]
for name, content in [('wrong', wrong), ('missing', missing), ('duplicate', duplicate), ('outside', outside), ('malformed', malformed), ('extra', extra)]:
    (p / ('membership-' + name + '.txt')).write_text('\n'.join(content) + '\n')
PYCONTROL
for name in wrong missing duplicate outside malformed extra; do
  XSH_MEMBERSHIP_CASES="$TMPDIR/membership-$name.txt" cargo test --locked --profile verification -p xsh --lib runtime::eval::membership_conformance::production_matches_lean_membership -- --exact > "$TMPDIR/membership-$name.log" 2>&1
  status=$?
  printf '%s exit=%s\n' "$name" "$status"
  rg 'model/source disagreement|incomplete corpus|duplicate input|out-of-domain type|malformed row|corpus exceeds bound' "$TMPDIR/membership-$name.log"
done
```

Each test exited 101 with, respectively, `model/source disagreement`,
`incomplete corpus`, `duplicate input`, `out-of-domain type`, `malformed row`,
and `incomplete corpus`. The loop itself exited 0. The 3828-row static corpus
has SHA-256 `9e0bd5204ab108b7c8b90d5f6e305a61a9fc58ec67db00e8938689c13c9b46e5`;
the 216-row prepared corpus has SHA-256
`05e19b43625c88be161c19eb4acc85982f0c475e5cbb978e183e76149256d50e`.

From `formal/`, run the [project axiom audit](scripts/audit-axioms.sh), its
self-test, and the [fresh kernel check](scripts/check-fresh.xsh):

```sh
/bin/bash scripts/audit-axioms.sh
/bin/bash scripts/audit-axioms.sh --self-test
xsh scripts/check-fresh.xsh
```

The fresh check's [tests](tests/scripts/test-check-fresh.xsh) run from the
repository root with `xsht test formal/tests/scripts/test-check-fresh.xsh`.

The audit rejects unsafe declarations, project axioms, `native_decide`, and
`sorry`; its permitted dependency list is defined in the linked script. The one
unsafe definition it accepts is `T.ctorIdx._impl`, which Lean generates to
compile `T.ctorIdx`, and only with the type and body that Lean gives it. The
Test workflow's `formal` job runs the audit and its self-test on every pull
request and every push to master; the audit builds every module first. The
fresh check is separate, and no CI job runs it. It builds a temporary
workspace under `.work/tmp/` and rechecks the result twice:

- All six kernels bundled with Lean (`lake check --paranoid`) check the closed
  roots of `coverage.json` with everything they depend on, exported by
  `leanexport`. Every one of them must accept.
- Lean's own kernel rechecks the whole root, fragments and artifact
  certificates included, with `leanchecker --fresh Xsh`.

The other five kernels do not see the whole root. Four of them fail on it
whatever the time limit: nanoda overflows its stack, and con-leche, con-ron and
lean4lean exhaust their fuel or step limit in the raw-IR certificates, each of
which evaluates a whole document. Those limits also mean that a proof under a
closed root can be valid for Lean and still need smaller pieces;
`as_aux_lemma` in `round_magnitude_bits_nearest` is there for that.

The steps share the plan's 45-minute limit, and the build, the export and the
six kernels also have limits of 30, 2 and 5 minutes. On four CPUs of a busy
arm64 host (2026-12-24) the build took 570 s, the export 4 s, the six kernels
54 s and the whole root 695 s, 1323 s in all. On a busier x86-64 host the six
kernels took 83 s.

The check requires `bubblewrap` on `PATH` and enabled user namespaces or a
working setuid installation. Its sandbox passes the Lake thread limit to
con-leche's `--jobs` option as well as to Lean. Con-ron uses one worker to fit
its per-worker stack and scratch storage alongside the export within the same
8 GiB address-space limit.
The fresh build limits [glibc malloc arenas](https://sourceware.org/glibc/manual/latest/html_node/Malloc-Tunable-Parameters.html)
to the configured worker count. The official prebuilt compiler otherwise fails
to create a thread under that limit on the qualification host. The same module
compiles with bounded arenas and the unchanged address-space cap.
If a build or checker exceeds its deadline, the command prints its captured
progress and terminates the owned process group. A timeout does not qualify a check.

## Pilot 2 effect algebra domain

The corpus enumerates all 128 effect sets in the order fs, net, process, env,
time, error, io. Each of the 16,384 ordered pairs checks union, exact inclusion,
and permission coverage. Lean uses `union`, `included`, and inclusion in
`permissionClosure`. Rust uses `EffectSet::union`, the finite `Included`
predicate decision, and `effect_covers`. The relation maps each bit to its
corresponding effect.

The contract domain contains unknown, known empty, three finite sets, two
variables, captured error, two symbolic unions, and a masked variable. The
121 ordered pairs compare contract union. Sixteen predicates cover equality,
inclusion, exclusion, and coverage with finite, unknown, and symbolic
contracts. Their 256 ordered pairs compare `EffectPredicate.implies` with
`effect_predicate_implies`. Both sides use the same variable identity mapping
and canonical nonzero masks. Unknown remains distinct from known empty.

Production implication is incomplete: it accepts identical predicates and
certain coverage implications with closed permission sets. The Lean soundness
theorem proves assignment-level coverage implication when all four contracts
are known; unknown contracts have no assigned denotation. Reflexivity holds for
every predicate. The comparison is finite implementation evidence, not universal Rust
refinement. It closes none of the 77 universal obligations.

Host verification used the build environment above:

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/EffectCases.lean > "$TMPDIR/effect-cases.txt"
XSH_EFFECT_CASES="$TMPDIR/effect-cases.txt" cargo test --locked --profile verification -p xsh --lib sema::effects_conformance
```

Both exited 0. The corpus has 16,761 rows (SHA-256 `c74bc152a80e735d165fdd58d04e7ddc1d317a1e2b3512ab25695b96b6a231b3`).
Four altered corpora, with one flipped implication, the last row removed, a
duplicated row and an effect set outside the domain, each exit 101 with,
respectively, `model/source disagreement`, `incomplete corpus`,
`duplicate input` and `out-of-domain input`.
## Pilot 3 cleanup precedence

The model folds finite lists of errors with an identity and a forced flag. It
retains the first forced error, or the first error when none is forced, and
emits each displaced or secondary error immediately. The conservation theorem
relates the input multiset to the retained error and emitted sequence. The
model also states the managed-release recording rule and the final disposition
for supplied force and primary-failure facts. It assumes those facts and error
identities are supplied correctly; resource execution, traceback handling,
signal delivery, and frame scheduling remain outside the model. The Rust
adapter uses the same decisions; the finite corpus is conformance evidence,
not a universal proof of Rust refinement. This fixes a forced cleanup failure
being demoted behind an earlier non-forced failure. CLEAN-ORDER, CLEAN-ONCE,
and CLEAN-ERROR remain planned.

From the repository root, generate and compare the exhaustive corpus of all
four disposition inputs, four recording inputs, and sequences of at most four
managed/unmanaged plain/forced failures:

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/CleanupPolicyCases.lean > "$TMPDIR/cleanup-cases.txt"
XSH_CLEANUP_CASES="$TMPDIR/cleanup-cases.txt" cargo test --locked --profile verification -p xsh --lib runtime::eval::cleanup_policy_conformance::production_matches_lean_cleanup_policy -- --exact
```

Both exit 0 over 349 rows. Four altered corpora, with a flipped report list,
a missing row, a duplicated row and a malformed row, exit 101 with
`model/source disagreement`, `incomplete corpus`, `duplicate input` and
`malformed row`. The regression
`explicit_run::tests::forced_cleanup_failure_overrides_earlier_failure` fails
before the fix with `forced cleanup must surface` and passes after it. The
defer, errdefer, within, resource, traceback, propagation and context-scope
native tests pass through `cargo dev gate` with unchanged counts.

The model and inventory checks run with:

```sh
(cd formal && lake build)
xsh formal/scripts/check-inventory.xsh
xsht test formal/tests/scripts/test-check-inventory.xsh
(cd formal && /bin/bash scripts/audit-axioms.sh)
```

Each exits 0.

## Pilot 4 cleanup order and errdefer dueness

The model selects the next due action from a finite cleanup stack, then updates
its error flag when an executed action has a recorded failure. Its theorems
show that execution indices strictly decrease and occur once, that always and
managed-release actions execute, and that an errdefer executes exactly when
the initial flag is set or a later executed action has a recorded failure.
Resource execution, scheduling, tracebacks and host signal delivery remain
outside the model. The shared Rust selector has a finite comparison with the
model; this is conformance evidence, not universal Rust refinement. CLEAN-ORDER,
CLEAN-ONCE and CLEAN-ERROR remain planned.

For source `defer` and `errdefer`, the Core evaluator keeps the newest
registration at the head of its stack. The selector indexes the same stack
in registration order. `runDeferred_at_selected_cursor` proves that starting
Core evaluation at the selected entry yields the same outcome, accounting
for one fuel step per skipped entry. This holds for every Core exit state
and every stack length, including when no action is due. Managed releases
and the Rust frame scheduler still require separate correspondence proofs.

From the repository root, generate and compare all stacks of at most four
actions over three kinds and three outcomes, with both initial flags:

```sh
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/CleanupOrderCases.lean > "$TMPDIR/cleanup-order-cases.txt"
XSH_CLEANUP_ORDER_CASES="$TMPDIR/cleanup-order-cases.txt" cargo test --locked --profile verification -p xsh --lib runtime::eval::cleanup_order_conformance::production_matches_lean_cleanup_order -- --exact
```

Both exit 0 over 14,762 rows. An altered expected trace exits 101 with
`model/source disagreement`.

The model and inventory checks run with:

```sh
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build
(cd formal && bash scripts/audit-axioms.sh)
xsh formal/scripts/check-inventory.xsh
xsht test formal/tests/scripts/test-check-inventory.xsh
```

### Cleanup order and precedence composition

The composition accounts for every executed failure exactly once across the
recorded and direct reports, selects the first forced recorded failure or the
first recorded failure, and sets the final error flag when a recorded failure
executes. A non-forced managed-release failure cannot become primary. The
model covers finite action lists; the two existing Rust corpora provide finite
conformance evidence, not universal refinement. CLEAN-ORDER, CLEAN-ONCE and
CLEAN-ERROR remain planned.
