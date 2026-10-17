# Partial isolated typing integration checkpoint

Source checkpoint `ff5a21f81a55f4757e7deb9d17fe5a69625a4c06`, tree
`045e807ef145988185a0d85e4874bfe0a5116d51`, integrates the accepted typing
lineage into frozen consolidation source in an isolated worktree.
The branch is `campaign/typing-on-consolidation-20261016`.
The worktree is `/home/josh/d/laputa-systems/xsh/.work/wt/typing-on-consolidation`.
Main remains unchanged by this integration. This is partial evidence, not
acceptance of the integrated inference lineage. Native and docs qualification
do not run at this source after root reproduces the defects listed below.

## Source boundary

| Role | Commit |
|---|---|
| Frozen consolidation parent | `0dc9cff7c2b16e4c201adb3abca11d7ebda8e1f4` |
| Accepted isolated typing parent | `256947e1f7f34b939780c0f0c368d639ee9b46a6` |
| Isolated merge | `a79294bdebb9cb3a0481303eacea358a18b3e8ce` |
| Exhaustive dispatch repair | `ff5a21f81a55f4757e7deb9d17fe5a69625a4c06` |

The typing parent includes first-slice export repair `8475984a9`, generic pure
composition `18df5d9b3`, and concrete error-return export repair `5fade8ca1`.
This integration brings their complete preceding inference lineage.
Against the consolidation parent, 68 implementation paths under `src/` and
`crates/*/src/` change by 25,677 additions and 1,748 deletions.
Those gross source counts include inline Rust tests. They are not production
lexical counts or a source-shrink claim.

The changed areas are parser annotations, solver schemes, checker and module
facts, loader and frontend statistics, Full IR and semantic pools, lowering,
verification, runtime binding identities, and XSHT consumers.
The inherited contracts include optional pure parameter annotations,
`ModuleExportType::GenericPure`, immutable checked schemes and substitutions,
and indexed evidence for literal kinds and lexical binding identities.
The integration adds no language feature beyond that accepted lineage.
Generic Proc schemes, generic function values, and effect polymorphism remain
outside the executable slice.

The two code conflicts combine lowerer imports and retain consolidation's
predecoded statement dispatch with typing's added Let metadata.
Consolidation's ordered process AST, lowering, runtime cursor, and corrected
`ProcessCommandArgv` FrameApply cohort remain present.
Documentation keeps the durable composition proof and accepted first-slice
status. SPEC sources retain both inference and process source-order rules.

The first build found an [exhaustiveness failure](initial-build-error.txt).
Typing adds the `UInt` expression variant, while consolidation adds an
exhaustive remaining-kind dispatch. Eager atom decoding already handles `UInt`
as the existing integer runtime value. The repair adds that eager variant to
the remaining-kind classification, matching the frame evaluator.
The compiler and existing literal and schema oracles cover the boundary.

## Rust and build checks

Every retained baseline selector exists in the new 887-test lib harness.
No selector migration or zero-test match was accepted.
The [baseline results](firstslice-results.log) contain 288 passing exact tests,
using the 288 unique names from the retained
[first-slice selector list](../../winddown/evidence/typing-8475984a9/rust-selectors.txt).
The [runner output](firstslice.stdout) records `selected=288`.

The [boundary outputs](rust/) contain 115 further passing selections.
They cover 49 constraints, 10 schemes, 24 module-driver ownership tests,
27 FullVerifier tests, and five focused export, clone-budget, layout,
composition-body, and arena-layout tests.
The [six schema tests](schema.stdout) also pass, including eager atom
classification and the corrected ordered value cohort.
The three groups execute 409 selections covering 319 distinct Rust tests.

Root independently runs three exact checks on the same harness.
The [root output](root-review.stdout) records one passing selection each for
the corrected ordered FrameApply cohort, absent-Result-arm handling, and
symbolic clone budgeting. Those checks duplicate tests in the groups above.

The debug lib harness is:

```text
.work/target-typing-integration/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
```

Its SHA-256 is
`f2dfb9fdcd6044150f2645cf3d5799b2bb616b161982a29a2bb5f3321d14e994`.
The path is relative to the isolated worktree.

The [verification product build](products.stderr) passes for xsh and xsht.
[Actual production warning denial](warning-denial.stderr) passes with
`cargo rustc --locked --offline --profile verification --target x86_64-unknown-linux-musl -p xsh --lib -- -D warnings`.

## Layout and retained storage

Current-source tests preserve the indexed hot-row and arena layout assertions.
`FullTypeArgument` and `FullRowEvidenceField` are eight bytes each.
`FullRowArgument` is sixteen bytes and retains the caller row-tail binder.
`FullStore::retained_bytes` counts each table's capacity using its actual row size.
The passing groups include solver-table, scheme, call-evidence, and frontend
retained-byte accounting checks. These checks do not measure peak RSS.

Verification product sizes are 33,237,296 bytes for xsh and 40,433,936 bytes
for xsht. These are static file sizes without a matched-baseline comparison.
They establish no successor resource or performance acceptance.

## Reproduction environment

The pinned Linux musl image is
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`.
Builds use kache, mold, four CPUs, 8 GiB, and the lane's exclusive target.
Root authorizes omitting the global Cargo lock for this target after checking
host headroom. Native checks retain the shared native-suite lock.
Every container disables network access.

The retained scripts reproduce the bounded commands in this worktree:

```sh
proof=dev/consolidation/evidence/typing-on-consolidation-ff5a21f81
bash "$proof/build-lib.sh"
bash "$proof/run-firstslice.sh"
bash "$proof/run-boundaries.sh"
bash "$proof/run-schema.sh"
bash "$proof/build-products.sh"
bash "$proof/warning-deny.sh"
```

The first-slice runner retains exact-one-test validation and now also permits
an evidence-only descendant with identical source and tests.
Build and test durations in raw outputs are ordinary command output.
No performance measurement or release build runs for this checkpoint.

## Deferred native qualification

The [initial native queue attempt](native-queue-timeout.txt) expires before
Docker starts. It executes no native test and does not start docs.generate.
The prepared [native runner](run-native.sh) is retained only as the attempted
queue input. The timeout is neither a passing nor failing test result.

Root cancels requeuing this source after confirming the review findings below.
The combined native and docs matrix moves to one repaired successor source.
No native result or docs-render result is claimed for this checkpoint.

## Acceptance limits

This bounded checkpoint does not authorize main integration of the full
inference lineage. After consolidation closes, broad canonical and type-
agreement checks and relevant successor resource and corpus acceptance remain
required. Root independently reproduces three further findings at this source:

- Indexing a concrete module export is rejected when an unrelated generic pure
  export is present.
- Mutually recursive declarations with omitted parameter annotations can
  accept inconsistent string and integer uses.
- Passing a chain of 130 immutable Boolean aliases to generic identity with
  an explicit Boolean result exceeds the verifier's semantic type-depth limit.
  Alias hops incorrectly consume that limit.

Separate checker and runtime repair worktrees own those findings. The
binding-namespace and stream-lease retention review also remains open.
These bounded passes do not close those defects or establish leak freedom.
Broader rank-1, row, recursion, higher-order, effect, annotation-removal,
and performance goals remain open. Lean and Phase F remain paused.
