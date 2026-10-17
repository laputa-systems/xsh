# Repaired typing integration checkpoint

This is an isolated integration checkpoint. Main remains unchanged. Broader successor
canonical, type agreement, corpus, platform, resource, and performance acceptance
remains open. This proof does not authorize an inference merge to main.

## Source and repair boundaries

The final source is `cd5202584e098c193ddbb4a5810ec89a39c78f2c`, tree
`be430d7957b4deca2cc2bdeb7d14cbeabc2ce25a`. It integrates frozen consolidation
`0dc9cff7c2b16e4c201adb3abca11d7ebda8e1f4` and the accepted inference lineage,
including composition `18df5d9b3` and the concrete Err export repair `5fade8ca1`.
Checker repair/proof `2e07bf7af129ac455b9cd6ec50d433c5aa814b0c` and runtime
repair/proof `8c3d5832ee638d1ca630bf4a88dd4a36d9aa76e1` merge without conflicts
at `47d2cd750be2d710b6a98bc51f8ce7c6f2ef9376`.
Their committed evidence retains the original fail-first reproductions.

The full lineage changes parser annotations, inference constraints and schemes,
checker publication, module loading and export identities, Full IR and verifier
ownership, lowering, runtime binding identity, frontend statistics, and XSHT
consumers. This scope extends beyond the final repairs. The initial integration
preserves accepted ordered process operands and predecoded Let metadata; its UInt
addition preserves eager atom classification. The frozen ff5 partial proof remains
separate and explicitly records its unqualified native/docs boundary and defects.

The checker repair permits a constant concrete module index beside unrelated generic
exports. Mutually recursive omitted parameters share declaration-owned provisional
types; components finish before callers contribute evidence. Undetermined recursive
parameters need annotations. The SPEC and template state this rule. Recursive
signatures remain monomorphic. Dynamic and generic module indexing stay rejected.

The runtime repair authenticates immutable aliases iteratively. Alias hops do not
consume semantic type depth. Initializers, annotations, lexical ownership, cycle
rejection, and aggregate materialization budgets remain authoritative.

Composition retains distinct caller/callee scopes, row lacks, closed monomorphic
substitutions, and clone-budget charging. Concrete Err-only module functions keep
their callable signatures. Generic Proc, callable values, and effect contracts do
not expand. These repairs add no dependency, public API, format, or retained-table
layout change.

## Test corrections and retained failures

Checker commit `6c0122510` corrects the existing unresolved-empty-list diagnostic
test: it selects the generic-call diagnostic and asserts unresolved type material.
The program remains rejected. Its previous recovery-type expectation was wrong.

The first full library run at `47d2cd750` returns exit 101: 887 passed, two failed,
three ignored, zero filtered. Its raw output, script, and source/harness pin are
retained in `failed-full-lib-47d2cd750`. Both failures are obsolete fixtures.

Test-only commit `cd5202584` makes the module flags fixture forge unsupported bit
`1 << 3`; kind 3 now validly encodes GenericPure and has a separate payload rejection
test. The forced-discard scheduler fixture executes its declared driver initializer
to publish the checked lexical binding identity before manual frame setup.
Cancellation, child capture writeback, and skipped parent defers remain asserted.
No name fallback or identity-free capture allowance enters production code.
The touched noncontract comment is removed. Production code has zero delta in this
commit. Both corrected tests pass individually before the full rerun.

The earlier widened exact runner initially misses the compiled `/work` fixture path.
Its environmental failure is retained. Adding `/work` read-only and writable scratch
mounts passes the unchanged source selection. An initial product wrapper is edited
while running and returns 127 after Cargo succeeds; the original Cargo success and
wrapper error are retained. The corrected wrapper passes on cached artifacts.
These failures are not credited as successful runs.

## Rust verification

The pinned Linux musl image is
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`.
Offline builds use locked dependencies, kache, mold, repository musl flags, an
exclusive target, four CPUs, and an 8 GiB cap. No formatter, workflow, dependency,
nightly, workspace-wide build, or release build runs.

At `47d2cd750`, 420 distinct exact selections pass, including retained 319 with no
missing selectors or migrations, checker 113, constraints 49, schemes 10, verifier 28,
runtime generic 29, frontend disposal, budgets, capture identity, and layout checks.
Overlaps count once. Root independently passes the three checker and two runtime
regressions with the same harness in the pinned image at one CPU and 2 GiB.
That harness SHA-256 is
`7ca58b3aca84022d06e3bd86f2487c3d6ecea6e61f2a1a88dc7aa862d92449ae`.

The final rebuilt harness at `cd5202584` has SHA-256
`ca269abb049e279d7a67849dfd9e36dd15a4c80bc9519f890703cf3b3463b751`.
It is `.work/target-typing-integration/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2`
in the integration worktree. Its full run passes 889, fails zero, ignores three,
and filters zero using four test threads. All 420 selected names occur among its
passes. The three existing ignores are netlink capture/replay, manual W9 resource
attribution, and cold-start profiling. The corpus annotation/binding fact check
passes. These are library checks, not broad successor corpus acceptance.

The actual production warning-denial command passes on the final source:
`cargo rustc --locked --offline --profile verification --target x86_64-unknown-linux-musl -p xsh --lib -- -D warnings`.
The verification products rebuild on that final source. Build qualification hashes
captured before entering the native queue match the postgate hashes:

| Product | Bytes | SHA-256 |
| --- | ---: | --- |
| xsh | 33,253,904 | f19e7d500ec480f17312e3d242a40f76e74e11365e7a86e4ff848f21a32f7b78 |
| xsht | 40,450,208 | cb0397ec7b11fe5de70661b346f2d0f1cb03f660ee1e7a0855b92d3cc9b54cdf |

These static file sizes are not a baseline comparison or resource acceptance.

## Native and documentation checks

The final products pass 49 native cases with zero failures or skips, across ten
nonempty invocations. The counts are 11 capability witnesses, 14 rank-1 inference
cases, two UInt checks, nine process-frame cases on each route, and two ordered
process-construction cases on each route. This includes all four checker repair
regressions, direct helper composition in both import orders, independent Int/Str
instantiations, negative projection/context boundaries, and concrete Err exports.

The direct dev/docs import wrapper calls docs.generate with the new xsh and xsht.
It exits 0 with empty stdout/stderr and no generated or tracked tree changes.
Native and docs commands use the pinned image, UID 1000, common Git metadata mounted
read-only, isolated writable scratch, and the shared native lock. Native is capped
at four CPUs/8 GiB; docs uses two CPUs/2 GiB. The lock is released before proof writing.
Filesystem repair and root are notified of the actual release.

## Receipts and reproduction

[Full library output](rust/full-lib.stdout), [two exact fixture checks](rust/fixtures.log),
[original full-run failures](failed-full-lib-47d2cd750/full-lib.stdout),
[predecessor exact420](predecessor/combined-rust.log), and
[root independent checks](root-review/stdout.log) retain raw results.
The respective stderr files retain expected panic-test output and actual failures.
The [selection summary](selection-summary.txt) deduplicates the baseline and wider
groups; [full coverage](full-coverage-summary.txt) confirms all 420 names pass finally.
[Native summary](native/summary.tsv) maps invocations to per-case stdout/stderr;
[native counts](native-counts.txt) sums the actual results.

The scripts use the assigned worktree and exclusive target. From that worktree,
run build-lib.sh, run-fixtures.sh, run-full-lib.sh, warning-deny.sh, and build-products.sh.
The native and docs scripts require queue admission, enforce the qualified product
hashes before and after execution, and acquire the shared lock.
render-docs.source.txt preserves the direct wrapper, which run-docs.sh copies into
scratch. select-rust.py validates the baseline 319 and
requested group union against the actual harness-list.txt; it does not execute tests.
The scripts accept an evidence-only descendant when all other source/test inputs
match cd5202584. Historical 47d reproduction requires that source checkpoint.
No additional build or test runs while preserving the receipts.

## Accounting and limits

Hot-row assertions retain FullTypeArgument at 8 bytes, FullRowEvidenceField at 8, and
FullRowArgument at 16. FullStore counts actual table capacities and row sizes.
Solver, scheme, and evidence payload accounting tests pass in the full library run.
The repair adds no retained-table field. Static binary sizes and retained accounting
do not establish peak RSS or successor resource acceptance.

The runtime review rules out the proposed stream producer lease cycle. owned_streams
holds producers until scope end; release_owned_streams cancels producers and releases
namespace leases before pruning binding values. No lease change is made.

No full native suite, successor canonical/type-agreement, broad corpus, platform,
resource, or timing gate is credited here. No performance claim is made.
