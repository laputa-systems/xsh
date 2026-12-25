# Implementation proofs

This page records proofs about selected production Rust functions. They are an
experiment inside the [semantic soundness campaign](../xsh-lean.md) under
`IMPL-REFINE`, which stays planned. Universal verification of Rust, LLVM,
Linux, external commands and native libraries is outside the campaign's
completion criteria. [`coverage.json`](coverage.json) records each accepted
claim in `implementation_proofs` (schema 4, evidence class
`EXTRACTED_REFINEMENT`).

An `EXTRACTED_REFINEMENT` record is a kernel-checked Lean theorem relating a
mechanically extracted model of identified production source to XSH's
independent definitions. It holds conditionally on the named extraction
pipeline and library models. It is not `SPEC_PROVED` (the subject is a model of
Rust, not the independent semantics), not `RUST_CONFORMANCE` (no named Rust
test produced it) and not a proof of a shipped binary. The inventory checker
fails a `checked` record when a production source, copied declaration,
translation, library repository or revision, or toolchain pin differs from the recorded
identity, and when any harness file or formal module that the harness imports
(`proof_sources`: `Core/Arith.lean`, `Values/DurationOps.lean`,
`Values/Scalars.lean`, `Foundation.lean` and every file under
`dev/verify/aeneas`) changes or appears. Such a record must be regenerated and
rechecked, or marked `stale`, which keeps it out of the evidence.
[`record-implementation.xsh`](scripts/record-implementation.xsh) does the first:
it replays the extraction check, the proofs and the source mutants, and only when
all pass writes the digests, the pins and the measured resources.

## Methods adopted

Anthropic's [formal verification report](https://www.anthropic.com/research/formal-verification)
describes the program: Claude-written Rocq proofs that OSS-Fuzz entry points,
compiled to RISC-V, exit normally without memory-safety errors or failed
assertions on all inputs under 64 MB, with patches made during proving
penalized and audited so that a theorem is not made provable by rewriting the
program. Theorem's [OSS Verify proofs](https://github.com/theorem-labs/oss-verify-proofs)
(read at `90e648c1`, release 2026.11.2) state Rocq 9.2.0 theorems about
compiled static riscv64 binaries in LPS, a model of a Linux process running a
RISC-V program. An agreement statement says that on every input within a
memory budget neither the plain nor the sanitizer build reaches an error and
both have the same set of observable traces; a halts statement says every run
ends with an allowed status. A harness assertion compiled into the binary turns
a halts proof into a proof of that property. The trusted base is the Rocq
kernel with `vm_compute`, an axiom allowlist, LPS, the ELF-to-image tools and
the `oft check` wrapper; the compiler and the relation to source are not
trusted and nothing is claimed about them. Binaries are built with clang 20.1.8
against musl (Rust: nightly-2025-07-16 with a sealed, rebuilt standard
library and `panic = "abort"`). Enrollment
([oss-verify](https://github.com/theorem-labs/oss-verify), read at `dc8238d0`)
is a maintainer pull request naming a public repository; the proofs are
written by Theorem's proving systems, and one check needs Docker and up to 20
GiB of memory.

[Aeneas](https://github.com/AeneasVerif/aeneas) translates Charon's LLBC of a
Rust crate into pure Lean functions over a library of Rust models. Its
nightly-2026.11.09-5a392f4 release is the last on Lean 4.35.0 and bundles
Charon 0.1.315 at its pinned commit `454586e9`. The extraction uses that
release's Aeneas binary and Charon built from that commit on a musl host,
because the bundled Charon links the glibc `rustc_driver`; the proofs use its
Lean library from the
[laputa-systems fork](https://github.com/laputa-systems/aeneas) at
`f2df0c27cf7542eeed3607dd199ce212a267b377`, which is `5a392f4b80a4` plus a
correction of the signed remainder model (below), models of core's panic
functions and the changes that Lean 4.37.1 needs. No model that the translation
calls differs from the release's library except the corrected one.

This harness adopts four methods: the subject is identified bytes, the
statement is fixed before the proof, the checker audits every assumption
against an allowlist, and an assertion's failure path must be present in the
checked artifact. It uses Aeneas for the proofs because the theorem then
relates the production function to the independent Lean definitions over its
full domain.

## Claims

### `checked_int_binary`

- **Function and callers.** `src/arith.rs::checked_int_binary`. Constant
  preparation (`src/sema/constants.rs::fold_constant_binary`) folds
  `Some(Ok)` and declines `Some(Err)`; a `const` initializer then reports
  `invalid constant operation or arithmetic overflow`. Execution
  (`src/runtime/eval/lowered_ops.rs::checked_int_binary`) expects `Some` and
  reports the error's `division-by-zero` or `integer-overflow` diagnostic
  with the span it is given; `lowered_binary_value` and the typed scalar
  `ApplyIntBinary` step call it, and so does `compound_assignment_value` for a
  top-level compound assignment.
- **Property.** `Xsh.Core.Arith.checked` for `+ - * / %`: exact sum,
  difference and product, `Int.tdiv` and `Int.tmod`, a zero divisor of `/` or
  `%` is `divisionByZero`, and a result whose witness (the quotient for `%`)
  is outside signed 64 bits is `overflow`. Every other operator returns `None`.
- **Domain.** All 18 `BinaryOp` constructors and all `i64` pairs.
- **Termination.** Claimed: the extracted function returns `ok`.
- **Connection.** The slice crate `dev/verify/aeneas/slice` compiles
  `src/arith.rs` verbatim and a copy of the `BinaryOp` declaration that its
  build script requires to equal `src/syntax/node.rs`. Charon and Aeneas
  translate it to `dev/verify/aeneas/lean/XshImpl/XshArithSlice.lean`.

### `checked_duration_binary`

- **Function and callers.** `src/duration.rs::checked_duration_binary`.
  Constant preparation folds `Ok` and declines `Err`; `lowered_binary_value`
  maps `Duration` and `Int` operands and reports the error's diagnostic.
- **Property.** The SPEC 4.3 table over `Xsh.Values.DurationOps`:
  `Duration ± Duration`, `Duration * Int` and `Int * Duration`,
  `Duration / Int` (truncating) and `Duration / Duration` (an `Int` count);
  every other operator or dimension pair is `InvalidDimensions`. The six
  error identities are distinct: overflow, underflow, negative factor,
  nonpositive divisor (zero and negative `Int`, zero `Duration`), interval
  count overflow and invalid dimensions.
- **Domain.** All 18 operators, all `u64` milliseconds and all `i64` counts in
  either position.
- **Connection.** The same slice and translation. The translation includes
  core's bodies of `TryFrom<i64> for u64` and `TryFrom<u64> for i64` as the
  extraction nightly-2026-09-17 defines them, not the production nightly's;
  the slice witness tests run the production toolchain's conversions on the
  same cases.

## Accepted theorems

```lean
theorem XshImpl.Arith.checked_int_binary_refines
    (op : syntax.node.BinaryOp) (left right : Std.I64) :
    ∃ out, arith.checked_int_binary op left right = ok out ∧
      decode out = expected op left.val right.val

theorem XshImpl.Duration.checked_duration_binary_refines
    (op : syntax.node.BinaryOp) (left right : duration.DurationOperand) :
    ∃ out, duration.checked_duration_binary op left right = ok out ∧
      decode out = expected op (operand left) (operand right)
```

`expected` reads only the independent definitions. For Int
([`ArithSpec.lean`](../dev/verify/aeneas/lean/XshImpl/ArithSpec.lean)) it
maps `+ - * / %` to `Xsh.Core.Arith.checked` and every other operator to
`none`. For Duration
([`DurationSpec.lean`](../dev/verify/aeneas/lean/XshImpl/DurationSpec.lean))
the dimension table is written in the harness: it dispatches each admitted
operator and dimension pair to `Xsh.Values.DurationOps` and every other pair
to invalid dimensions, matching the SPEC 4.3 table (`docs/templates/SPEC.md`,
rendered at `docs/SPEC.md` lines 879–883).
`decode_injective` holds for both decoders, so each extracted result, including
its error constructor, is the unique one with the specified meaning. The
theorems depend only on `propext`, `Quot.sound` and `Classical.choice`.

**Trust boundary.** The theorems are about the Aeneas translation of the
identified source. They rely on rustc nightly-2026-09-17 (the extraction
compiler, not the production nightly-2026-11-09) producing MIR with the
production meaning, on core's `TryFrom` bodies at that nightly matching the
production ones, on Charon and Aeneas preserving it, on the audited Aeneas
library models at the fork commit, and on the pinned Lean kernel. They say
nothing about LLVM, the linked binary or the host.

## Library audit

The translation leaves no axiom, opaque item or noncomputable section;
`extract.sh` refuses one. It calls these library models: `I64`
`checked_add`, `checked_sub`, `checked_mul`, `checked_div` and `checked_rem`;
`U64` `checked_add`, `checked_sub` and `checked_mul`; unsigned `/`
(`UScalar.div`); `Option::ok_or`; `Result::map_err`; `Try::branch` and
`FromResidual` for `?`; and the `as` casts `IScalar.hcast` and
`UScalar.hcast`.
The proofs use the library's specification lemmas, which the kernel checks, so
the trust is in each model definition matching Rust; each was read against
the Rust documentation. One was wrong at `5a392f4b80a4`: signed `checked_rem`
is `Option.ofResult (IScalar.rem x y)`, and `IScalar.rem` failed only on a
zero divisor, so the model answered `Some(0)` for `i64::MIN.checked_rem(-1)`,
and the `%` model answered 0 for `MIN % -1`. Rust returns `None` and panics
there; the slice witness test checks `checked_rem` with the production
compiler. The fork makes `IScalar.rem` fail with
`integerOverflow` at `MIN % -1`, as `IScalar.div` does, gives the signed
remainder lemmas the division lemmas' `hNoOverflow` premise, and adds guards
for every signed width. `check.sh` requires the Lake package to be the pinned
fork commit with a clean working tree. The upstream draft is laputa-systems/aeneas#1; upstream tracks the defect as AeneasVerif/aeneas#1275, with an open fix in #1531.
Aeneas models
`core::num::error::TryFromIntError` as `Unit`, while Charon translates core's
constructor with its `IntErrorKind` payload; `extract.sh` erases exactly those
two payloads to `()`, and the production code discards them in `map_err`.

The generated module sets `maxHeartbeats 1000000` and `maxRecDepth 2048`, the
Aeneas defaults; the hand-written modules set no option.

## Detection evidence

- **Witnesses on the extracted functions**
  (`XshImpl.Controls`): `int_success_and_truncation` computes `2 + 3`,
  `-7 / 2 = -3`, `-7 % 2 = -1`, `7 / -2 = -3` and `7 % -2 = 1`;
  `int_error_branches` computes both zero divisors, add, subtract and multiply
  overflow, `MIN / -1`, `MIN % -1` and an unsupported operator;
  `duration_success_and_truncation` and `duration_error_branches` cover every
  duration result and error. `int_diagnostics` and `duration_diagnostics` pin
  each error's code to the SPEC name.
- **Production execution.** `cargo test` in the slice runs the same cases
  against `checked_int_binary` and `checked_duration_binary` compiled by
  rustc 1.102.0-nightly (5b7b37aef 2026-11-08), the production toolchain, in
  debug and release builds, and checks `i64::MIN.checked_rem(-1)` and
  `checked_div(-1)` are `None`.
- **Harness mutants.** Each is a copy in `XshImpl.Controls` that changes one
  rule, and Lean proves it violates the same refinement property: wrapping
  addition, the upstream remainder model, floored division, an overflow error
  for a zero divisor, an admitted comparison, an implementation that always
  overflows, a division that panics at `MIN / -1` instead of reporting
  overflow, wrapping duration addition, saturating subtraction, a wrapped
  negative factor and a wrapping interval count, and an implementation that
  always reports a type error.
- **Source mutants.** `mutant.sh` replaces `checked_add` with `wrapping_add`
  in a copy of `src/arith.rs` and checked Duration subtraction with
  `saturating_sub` in a copy of `src/duration.rs`, extracts the copies, and
  requires that both unchanged refinement proofs fail and that Lean proves
  each extracted mutant violates its property, at `i64::MAX + 1` and at
  `0ms - 1ms`.

## Adapters

The theorems prove the shared decisions, not their adapters: the code that
hands an operator and two operands to `checked_int_binary` or
`checked_duration_binary` and turns the answer into a value, a diagnostic or a
declined constant. The adapters are not extracted. They live in
`src/runtime/eval` over `LoweredValue`, `RuntimeError`, `Span` and the indexed
IR, which the slice cannot compile verbatim. No Kani harness was written
either. Kani is not installed here, and a harness would need `#[cfg(kani)]`
code inside the runtime modules to reach their `pub(super)` functions, a
production change outside this increment. The evidence is finite Rust
conformance, of the `RUST_CONFORMANCE` kind. It is not in the frozen ledger,
which holds only tests run against binaries built from the frozen commit.

The `*_route_conformance` tests in
[`arith_route_tests.rs`](../src/runtime/eval/indexed/full/arith_route_tests.rs)
take one source form each. A test first reads, from the lowered program,
which rows carry the operation (table below). It then runs every Int
operator, or every SPEC 4.3 Duration dimension form, over a fixed grid
through parsing, checking, lowering, verification and execution, in both the
in-place and the frame execution modes. Each outcome must equal the shared
decision's outcome on the same operator and operands: the same value, the same
error code and message, or, for `const`, a constant that preparation declines
and the checker reports. A runtime failure must also blame the operator, as
SPEC 4.2 and 4.3 require: the traceback's failing span is the binary
expression, or the compound assignment statement with its line ending.

| Source form | Lowered rows | Path to the decision |
|---|---|---|
| `let result = left OP right` over `Int` parameters | `IntBinary` under `StmtLetInt` | in place, `ApplyIntBinary` then `lowered_ops::checked_int_binary`; in frames, `BinaryRight` then `lowered_binary_value` |
| `if left OP right < k` over `Int` parameters | `IntBinary` under `BoolIntCompare` in `StmtIfBool` | the same |
| `let result: T = ...`, a returned `left OP right`, literal operands, and Duration `let result = ...` | `ExprBinary` | in place for verified arithmetic with in-place operands, `eval_indexed_expr_inner` then `lowered_binary_value`; in frames, `BinaryRight` then `lowered_binary_value` |
| `value OP= right` in a function | `StmtAssign` carrying the `AssignOp` | `apply_indexed_assignment`, `lowered_assign_value`, `lowered_binary_value` |
| `value OP= right` at top level | a driver `Assign` step | `compound_assignment_value` in `src/runtime/eval.rs`, then `lowered_ops::checked_int_binary` or `lowered_ops::checked_duration_binary` |
| `const C = left OP right` | none: the operation is folded | `fold_constant_binary` |

The Int grid is the twelve values of `arith_conformance`, which Lean's
`ArithCases` also enumerates: all 144 pairs for each of the five operators,
720 cases per form, 5,760 over eight forms. The Duration grid pairs eight
millisecond values (0, 1, 2, 7, 1000, 2^63 − 1, 2^64 − 2 and 2^64 − 1) with
each other and with eight counts (`MIN`, −7, −1, 0, 1, 2, 7 and `MAX`): 384
cases for each of five forms and 256 for each of the two compound assignment
forms, which keep the left dimension, 2,432 in all. The 8,192 cases run as
4,269 programs, in about a second of test time. `lowered_binary_value`'s
Duration branch and top-level compound assignment share the error mapping in
`lowered_ops::checked_duration_binary`.

Temporary source mutants were each caught by the forms they reach and by no
others. Swapping the operands of `ApplyIntBinary` failed the unannotated
`let` and comparison forms. Swapping them in the Duration branch of
`lowered_binary_value` failed every runtime Duration form, but not the
`const` form. Swapping them in both calls of `compound_assignment_value`
failed the Int and Duration top-level compound forms and no others. (An
earlier mutant, reporting a top-level `/= 0` as `integer-overflow`, was caught
in the Int rules that function used to repeat; XSH-158 removed them.)

XSH-158 is closed. A top-level `name OP= value` is a driver `Assign` step,
which `compound_assignment_value` evaluated with its own checked Int arms and
no Duration arm, so `var d = 1s; d += 500ms` failed with `type-error: +=
assignment cannot combine Duration and Duration`. Its Int and Duration
arithmetic now goes through `lowered_ops::checked_int_binary` and
`lowered_ops::checked_duration_binary`, the adapters of the other routes. The
native tests `test_top_level_compound_assignment_follows_duration_rules` and
`test_top_level_compound_assignment_truncates_toward_zero` check success for
every operator and each Duration error code that compound assignment can
raise, at the statement (`:2:1`). The Int error codes at top level were
already in `test_int_routes_report_each_failure_at_its_operator`.

XSH-155 is closed. `verify_scalar` now rejects an `IntBinary` row whose
operator is not `+ - * / %`, so a verified program cannot reach the execution
adapter's `expect("verified integer binary operation")`. Before the check,
rewriting the lowered `+` of `let result = left + right` to `<` passed
`FullVerifier::verify`. In-place execution then panicked at that `expect`,
and frame execution computed a `Bool` that failed later as `type-error:
lowered return type mismatch`. `int_binary_rows_admit_only_the_arithmetic_operators`
rewrites each of four `IntBinary` rows (under `StmtLetInt`, nested in another
row, and under a `BoolIntCompare`) to each of the thirteen other operators and
requires rejection, and requires the five arithmetic operators to verify.

XSH-159 is closed the same way for the comparison rows. The schema has four
row families whose payload carries a `BinaryOp`: `IntBinary`, `BoolIntCompare`,
`BoolLiteralCompareSlot` and `ExprBinary`, whose operator the checked facts
type. `operator_rows_are_the_schema_rows_that_carry_a_binary_operator` reads
`schema.rs` and fails when a new one appears unclassified. Before the check, a
`BoolIntCompare` row rewritten to `+` passed verification; in-place execution
panicked at `unreachable!("verified typed comparison")` and frame execution
failed with `type-error: lowered expression expected Bool`. A
`BoolLiteralCompareSlot` row rewritten to `<` passed and panicked at
`unreachable!("verified literal comparison")` in both modes. `verify_scalar`
now admits only `== != < <= > >=` in `BoolIntCompare` rows and only `==` and
`!=` in `BoolLiteralCompareSlot` rows.
`comparison_rows_admit_only_their_comparison_operators` rewrites each of six
`BoolIntCompare` rows (an `if` condition and the operands of `or` and `and`)
and two `BoolLiteralCompareSlot` rows to each of the 18 operators, and
requires exactly the admitted ones to verify.

XSH-157 is closed. The `IntBinary` row had no span, so the typed route of an
unannotated `let` over `Int` parameters blamed the enclosing call (`5:9`,
`apply(...)`) in both modes. The row now carries the operator's location, its
payload growing from three words to four as `ExprBinary`'s has. In place,
`ApplyIntBinary` reports at it; in frames, `FrameOperation::Binary` carries it
into `BinaryLeft` and `BinaryRight`. The bridge projection, the raw-IR schema
in `IR/Raw/Schema.lean`, the vertical model (`payloadWords`, the lowering's
`takeSpan`, `intExpression?`, `int_reads_binary`, `int_value_lowers`) and the
three certified documents with `IntBinary` rows follow the change. The native
regression in [`int-arithmetic-routes.xsh`](../tests/xsh/int-arithmetic-routes.xsh)
now requires `:2:16` on the typed route. Before the fix it failed in both modes
with the failure at `5:9`, and after it passes in both.

The remaining assumptions about the adapters are these:

- **Off the grid.** An adapter fault that changes no outcome on the grids
  passes the tests.
- **Unlisted routes.** Field and path compound assignment (`StmtAssignField`,
  `StmtAssignFieldInt`, `StmtAssignPath`), `UInt` bindings, and Int rows over
  field reads, list indexes or byte access are not in the matrix. Each form's
  route is read from its test fixtures, and other source shapes may lower
  differently.

## Reproduce

From the repository root. `extract.sh` and `mutant.sh` need Docker, the first
run needs network access, and `check.sh` and `mutant.sh` need the Lean that
`dev/verify/aeneas/lean/lean-toolchain` names on `PATH`:

```sh
dev/verify/aeneas/extract.sh --check
dev/verify/aeneas/check.sh
dev/verify/aeneas/mutant.sh
cargo test --locked --manifest-path dev/verify/aeneas/slice/Cargo.toml
cargo test --locked --profile verification --target x86_64-unknown-linux-musl \
  -p xsh --lib runtime::eval::indexed::full::arith_route_tests::
xsh formal/scripts/check-inventory.xsh
```

`extract.sh` downloads the Aeneas release and checks its SHA-256, builds the
`linux/amd64` extraction image from `extract.Dockerfile` (Alpine, the owned musl
clang, a musl-host nightly and Charon built from source), runs Charon and Aeneas
in it, extracts the slice and compares the
translation with the committed file (without `--check` it installs it).
`check.sh` fetches Mathlib's cache, requires the Aeneas package to be the
pinned fork commit with a clean working tree, builds `XshImpl`, audits the axioms of the 25 recorded theorems
and runs `leanchecker --fresh XshImpl`.

Measured on the shared 32-CPU host under varying load. On Lean 4.35.0, over
three runs in one 4-CPU slot: extraction 5 s; warm `check.sh` 184, 228 and
288 s; `leanchecker --fresh XshImpl` 172, 204 and 264 s wall, 164, 194 and
250 s user and 2.5 GiB peak resident memory, over the whole import closure
including the Mathlib and Aeneas modules it reaches; a cold `check.sh` 902 s;
both source mutants 23 to 44 s. On Lean 4.37.1, over two runs in one 8-CPU
slot: warm `check.sh` 167 s; `leanchecker --fresh XshImpl` 106 and 160 s wall,
101 and 150 s user and 2.75 GiB; both source mutants 64 s. The loads differed, so
these figures do not compare the two releases. Mathlib (`58f6e1ab`,
Apache-2.0) and Aeneas (Apache-2.0) are dev-only dependencies of
this harness, not of `formal/` or any product.

## Binary route

One bounded investigation of the OSS Verify route used the harness
[`dev/verify/binary/fuzz`](../dev/verify/binary/fuzz/fuzz_targets/checked_int_binary.rs):
an `LLVMFuzzerTestOneInput` that decodes an operator and two `i64` values,
calls the production `checked_int_binary`, compares it with an `i128`
restatement of `Xsh.Core.Arith.checked`, and aborts on a difference. It
returns -1, libFuzzer's rejection, for an input shorter than 17 bytes, so
rejection is distinct from a checked input. A halts proof of its plain build
would prove the property for the binary. The package is a static library,
because the driver supplies `main`. Built for riscv64 musl with rustc
nightly-2026-09-17 (`panic = "abort"`, `opt-level = "s"`, `-Zub-checks=no
--cfg fuzzing`), the entry point keeps the guarded `div`, `rem` and `mulh`
instructions and a reachable call to `std::process::abort`:

```sh
rustup target add riscv64gc-unknown-linux-musl --toolchain nightly-2026-09-17
RUSTFLAGS='-Zub-checks=no --cfg fuzzing' cargo +nightly-2026-09-17 build --locked --release \
  --target riscv64gc-unknown-linux-musl --manifest-path dev/verify/binary/fuzz/Cargo.toml
cd dev/verify/binary/fuzz/target/riscv64gc-unknown-linux-musl/release
member=$(llvm-ar t libxsh_arith_fuzz.a | rg '^xsh_arith_fuzz-[0-9a-f]+\.xsh_arith_fuzz\.')
llvm-ar x libxsh_arith_fuzz.a "$member"
llvm-objdump -dr "$member" | rg 'R_RISCV_CALL|\b(div|rem|mulh)\b'
```

The route stops there. A statement exists only for binaries that the OSS Verify
builder makes from a public repository named in a maintainer's enrollment pull
request, with its own toolchain image (rustc 1.90.0 and a sealed standard
library). Local proof construction over LPS is not available: published proofs
are written by Theorem's proving systems. Local checking would need the
checker image and up to 20 GiB per proof. Even a proof would cover a riscv64
binary built by another compiler, not the x86_64 and aarch64 products.

## Attempts

| Attempt | Classification | Outcome |
|---|---|---|
| Charon from source at `454586e9` | resource exhaustion (shared Rust build slot) | Replaced by the Charon bundled in the pinned Aeneas release, run under glibc in the extraction image |
| Bundled glibc Charon on a musl host | toolchain boundary | `charon-driver` needs the glibc `librustc_driver-415cc549468a4aa5.so`; the musl-host nightly ships `librustc_driver-3dabf58963e930a8.so`, so the image builds Charon at `454586e9` against it |
| Aeneas `-print-unknown-externals` | tool limitation | Aeneas crashed naming a tuple; the flag is not used |
| Translation without core bodies | tool limitation | Two `TryFrom` impls became axioms; including core's bodies replaced them |
| Including core's `TryFrom` bodies alone | tool limitation | Aeneas could not read the fields of opaque `TryFromIntError`; including the struct fixed it |
| Including `TryFromIntError` | harness/correspondence defect | Lean rejected the `IntErrorKind` payload against the library's `Unit` model; `extract.sh` erases the two payloads |
| `checked_rem` refinement with the upstream library | harness/correspondence defect in a library model | Lean proved the refinement false at `(Rem, i64::MIN, -1)` under the upstream model; production Rust returns `None` there, so XSH is correct; the library model is fixed in the laputa-systems fork |
| `ratio_case` closed by `simp` over unfolded bounds | tool limitation | The kernel reported deep recursion; the case now uses the model's own `ratio` lemmas |
| Concrete witnesses by `decide` on `checked_div` and `checked_rem` | tool limitation | Reduction stops at the irreducible `IScalar.min`; the witnesses derive from the model's specification lemmas |

No proof attempt exposed an XSH defect, and no proved source changed.
Writing the adapter regressions exposed the typed-route blame defect
(XSH-157), repaired by carrying the operator span on `IntBinary` rows. The
route tests exposed the top-level compound route (XSH-158), and corruption
probes beside them exposed the unchecked comparison operators (XSH-159). The
production changes are the operator checks in `verify_scalar` (XSH-155,
XSH-159), the top-level compound route's use of the shared adapters (XSH-158)
and the `IntBinary` span (XSH-157).
XSH-150 to XSH-154 concern paths, `.require`, module contracts and map writes,
not these functions, and were not reused.

## Next

Close the adapter gap: prove
that both execution routes pass operators and operands to the shared decision
and report its error at the operator span, which needs the lowering and
indexed-execution steps for `IntBinary` and `ExprBinary` in the IR model. Then apply the same route to the membership decision
behind `value_matches_static_type`.
