# Compiler producer and prepared-constant proofs

This archive records focused qualification. It makes no timing claim and does
not replace the campaign's full native, resource, or performance gates.

## Source boundaries

The generic-body source is `b36703eb90fdb6cb95cfe61630b07a934879bdb9`,
tree `125bee9d50de4e0a79e01ac55b853c0c223aca7b`. Its predecessor
`001a12163a425d1df7d1b354347d7c9fd268d0a1` passed 107 distinct selectors;
b367 changes the empty-pending-context finish route and passes four affected
selectors plus actual warnings-denied production compilation.

Prepared-constant source is `b045485b86eb07870ce23a07e6b8f8454ad3ad8f`,
tree `27a4ac7c09ad12e64523401b1410e77207837ce0`, based on combined
`a122367bf6a45c80d1977ed97b3c3ab85b2d49b4`. The final host build's captured
a122-relative source diff equals the sealed a122..b045 diff byte for byte.

`LiteralConstant::Record` now exposes `ConstantRecord` with private fields.
The existing fold retains constructor provenance at each actual record
occurrence; ordinary data equality ignores that provenance. Executable pools
store canonical semantic type IDs for constructor identities. Runtime values
and borrowed execution do not acquire source proof cells or inference.

Prepared constants carry independently checked operand contracts. The verifier
authenticates actual data and sparse constructor origins; destination binding
types cannot authenticate them. A structural constant cannot acquire nominal
identity from equal fields, sibling origins, or a forged operand type.
Plain nominal constant ascription is rejected according to the existing SPEC.
The preexisting cold-parameter `DefaultContract` convention remains distinct;
its nominal arm is not new constructor-origin proof.

The test-only successor `cc205933f38547c92bc4787e3bd4e106ecf23ede` changes
only a stale exact diagnostic assertion; qualified production products remain
those built from b045.

## Focused results

- 001a: 107 distinct exact selectors across focused groups. b367 reuses that
  unchanged-scope evidence and adds four affected no-plan/publication/context/
  callee passes. Raw selection maps
  preserve each original log path; this was not one combined 107-test process.
- b045 preparation: the affected 47-selector run passed 43 and had four
  read-only fixture-directory setup failures. All four pass with the corrected
  writable fixture mount. An earlier ten-selector run had nine passes and a
  missing SymbolOwner setup failure; the corrected test passes subsequently.
- b045 final canonical-ID build: actual `-D warnings`, Cargo/Docker/runner zero,
  build-finished true, no OOM. All 18 exact selectors pass, including the four
  fixture retries, three default controls, nominal forgeries, and 4096-item
  ordinary-helper producer budget regression.
- b045 verification products: actual warnings-denied production Rust commands,
  Cargo/Docker/runner zero, build-finished true, no OOM. Products are protected
  copies, outside the mutable Cargo cache.
- b045 native: all 17 exact `record_binding.xsh` tests and all 17 exact
  `typing-capability-witnesses.xsh` tests pass with zero failures/skips.
- Five additional first-slice disposal/forgery host controls pass: four on the
  original b045 harness, and one after correcting its stale diagnostic assertion
  and rebuilding the harness with actual warnings denied. The original four-pass,
  one-fail receipt is retained. Canonical rejection behavior did not change.
- The [46-selector first-slice host follow-up](typing-first-slice-46-072e-proof.tar.gz)
  passes every exact selector once: 22 full-verifier tests, nine scheme tests,
  eight frontend-stat tests, six module-driver tests, and one module-graph test.
  Each invocation selected one test and passed with no skips. The archive holds
  the selector inventory, each raw log and status, and the run guards.
- Documentation generation succeeds. Explicit `xsht check` of
  `docs/snippets/spec/18-destructuring.xsh` exits zero after generation. Only
  generated `docs/SPEC.md` changes. The wrapper's original final status one
  is preserved: its cleanup compared a nonexistent receipt filename. Additive
  reconciliation uses the existing correct before-input receipt and confirms
  identical build inputs/products, unchanged source HEAD/tree, expected docs
  delta, container exit zero/no OOM, and exact container absence.

### First-slice host selector evidence

The 46-selector run used source `072e617a07110664d67939226511cb645ffb9305`,
tree `24d0550664b98f2444a30e2a817fcaf752dffb5d`. Its `src` tree matches the
test-only successor `cc205933f38547c92bc4787e3bd4e106ecf23ede`. Relative to
b045, the only source change is the stale exact diagnostic assertion. The run
invoked the existing `d6c462…` lib harness directly and did not build. The
[`b045` archive](constant-b045-proof.tar.gz) records its successful
`--lib --no-run` build with actual `-D warnings` in
`build-first-slice-assertion-fix.sh` and its raw Cargo status and stderr. The
follow-up archive records the harness hash and before/after hashes for the
protected products. The source and target mounts were read-only.

The run used image
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`,
CPUs 28–31, 8 GiB memory, equal memory and memory-swap limits, and no network.
The container exited zero without OOM. Cleanup returned zero and confirmed that
the container no longer existed.

The historical [`typing-e20914bb9` selector manifest](../../winddown/evidence/typing-e20914bb9/rust/selectors.txt)
has 286 entries and 285 distinct names because one selector repeats. Its
[archived run](../../winddown/evidence/typing-e20914bb9/README.md) reports 286
passes, but the bounded list is not full Rust-suite coverage. The repeated
selector is `user_schemes_execute_after_frontend_drop_on_both_routes`. The retired
`runtime::eval::indexed::full::tests::verifier_rejects_the_retired_function_defer_flag`
selector appears in that manifest but is absent from current source. The
46-selector follow-up excludes it and establishes results only for its named
host tests. It does not establish full-suite or inference acceptance.

The archives retain real failing payload-budget and nominal-forgery controls,
failed setup attempts, old-product source admission receipts, and the distinct
successful results. Failed setup is not counted as behavioral rejection.

## Work and resources

Generic temporary index controls for 64/128 locals report query/parent/comparison
counts of (64,64,64)/(128,128,128), and 28,680/56,328 bytes before the constant
proof scalar extension. These are deterministic bounded controls, not scaling
or timing acceptance. The checked expression row is 24 bytes; its measured
capacity delta is 432 bytes. Canonical constant origins occupy 96 sparse proof
bytes in the focused nominal fixture; the pool row is 40 bytes. Sharing an
origin adds only pool-row capacity. Canonical constructor types are charged in
the existing semantic pool. Verified payload occurrences fund one producer
budget without an additional payload walk or per-owner global allowance.

All builds use pinned image
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`,
Linux musl, offline Cargo, kache, mold, and no additional swap. Final constant
host checks use 4 CPU on 28–31 and 8 GiB. The authorized product build uses
8 CPU on 0–7 and 16 GiB. Native/documentation checks use 4 CPU on 28–31 and
8 GiB under the original native-suite lock inode 62012470. Owned-container
cleanup and absence receipts are included. No release or full-suite build is
claimed here.

## Contents

`generic-b367-proof.tar.gz` contains the exact 107-selector list and raw green
logs, four successor logs, and production build/product receipts.
`constant-b045-proof.tar.gz` contains focused host logs, actual REDs and setup
failures, qualified build/product receipts, native logs, and docs reconciliation.

Full `docs.check` subsequently passes at clean docs/proof source pin
`ca656e99c82bf4014ee997917022f08bf4ac95e6`, tree
`e975bd5a6edcedb5a445f247f8c157835e03fcc3`, using protected b045 products.
It checks fresh rendering, all snippet diagnostics, and the tour project's three
native tests (3 passed, zero failures/skips). The two module integration selectors
`test_same_basename_modules_keep_separate_top_level_bindings` and
`test_module_load_initializers_retain_nested_exports` each pass on default and
forced-frame routes: four exact runs, zero failures/skips. Both wrappers and
Docker exit zero, with no OOM, exact container absence, identical products and
build inputs, clean source afterward, and original native-lock identity
`66307:62012470`. The only compiler-source difference between b045 and ca656
is cc205's one exact diagnostic assertion inside the host-test module; no
production rebuild is needed for this explicit reuse boundary.
