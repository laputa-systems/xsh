# Combined compiler joint candidate

The union of the existing 877, generic 891, Set 986 and collection 1,023 plans
contains 1,037 removals. The fourteen generic-plan sites do not overlap the
109 Set additions or 37 collection additions. None of those fourteen sites
was already included in 1,023.

| Component | Local sites | Internal sites | Total |
|---|---:|---:|---:|
| Generic plan | 4 | 10 | 14 |
| Mutable Set plan | 109 | 0 | 109 |
| Collection plan | 37 | 0 | 37 |
| Joint union | 498 | 539 | 1,037 |
| Passing joint candidate | 498 | 538 | 1,036 |

The union retries exactly the existing plans. It introduces no new source
algorithm, annotation category or language rule. The 149 mutable Map annotations
and all 202 private effect clauses remain explicit. The original 9,194-site
inventory and 693-local and 2,190-internal denominators remain unchanged.
The passing joint candidate reaches 71.86% of eligible locals and 24.57% of
eligible internal sites. Root accepts this bounded 1,036-removal checkpoint after independent review
of all 56 strict runtime summaries, guards and the additional 46 host controls.
Both campaign targets, 95% local and 85% internal, remain unmet.

## Actual checks

The checking products come from compiler source `b045485b8`, with proof checkout
`ca656e99c82bf4014ee997917022f08bf4ac95e6`, tree
`e975bd5a6edcedb5a445f247f8c157835e03fcc3`. The reviewed compiler proof checkpoint is `072e617a07110664d67939226511cb645ffb9305`.
The recorded runs retain their historical ca656 source guard and production
compiler `b045485b86eb07870ce23a07e6b8f8454ad3ad8f`. Their protected directory is
`.work/wt/typing-constant-proofs/.work/tmp/typing-constant-proofs/products-b045485b8`.
The physical hashes are:

- xsh: `5ee74bd0e28601b9e93ef0ca09687e6ae20b526d01817088455fb937128bc6d6`
- xsht: `8d250f134735d7c5e3895ddbb48b97be0acc62f82a3be2e2483268971a21d2f5`
- helper: `5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d`

Both attempts guard corpus source `ec258b52b382e2942cd5ed39d99512f540d417bf`, tree
`1181262141098f6742138aa75048575a19b09bf3`. The actual runners record the full
source and product authority. Neither attempt builds a compiler or runs native
tests. Both use the pinned musl image, four CPU quota on CPUs 28–31, 8 GiB memory,
no extra swap, no network and read-only program views and products.

`1037-red/` contains fresh original checks of ten XSH roots and one Laputa root.
All eleven pass with ordinary lowering. The reduced Laputa root passes.
The reduced ten-root XSH invocation exits 2 with one diagnostic at site 2867:
`core/lib/sys_mem.xsh:182`, parameter `source` of `source_error`.

```xsh
pure source_error(source) {
  src.issue("meminfo", source.observation.state, source.error_kind, source.errno)
}
```

The diagnostic is `check.local-inference`: the generic pure body is outside
current body admission. The callee has four required fixed parameters and a
concrete `Issue` return. This archive records the actual rejection without
claiming a specific internal cause or expanding the admitted grammar.

The separate 1,036 candidate restores only annotation site 2867. That site
stays eligible in the internal denominator. `1036-check/` contains the actual
reduced ten XSH roots and one Laputa root. Both invocations exit 0 and report
ordinary lowering. The original eleven-root result is reused from `1037-red/`.
Its twelve baseline files have identity
`31ae1fa079365e6eb48e50224378696e32e3117c12b9fcc9c5e67abb00972adc`.
The runner checks that authority before and after. No original checks are
claimed as fresh executions in the second attempt.

All source, product and view guards match before and after both attempts.
Every owned container is absent. The native-suite lock is never acquired.
The 72 checker raw and preparation files match their scratch originals
byte-for-byte. Existing original, 877, 986, 1,023 and failed candidate views
remain unchanged. At this checker checkpoint, no paired runtime result exists for 1,036 on this compiler.
Earlier runtime receipts retain their original sources and scope.

## Reproduction authorities

`prepare.py` records the exact three disjoint addition sets and validates the
1,037 candidate against the frozen AST edit spans. It uses the retained earlier
plan tables under the corpus worktree's ignored scratch directory. Its output
records every retried ID and the protected Map and effect counts. It refuses
to overwrite an existing candidate through `cohort.py`.

The 1,036 retained table equals the 1,037 retained table plus the original
retained row for site 2867. `cohort.py ORIGINAL --reduced FRESH --retain TABLE`
reconstructs that separate view. `validate.py ORIGINAL FRESH --retain TABLE`
checks all 48 loaded sources against the original AST spans.

Both whole views retain 14,287 entries. Their exact digests are:

| View | Digest |
|---|---|
| Original | `e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899` |
| Failed 1,037 | `3ca197c78635e7c7425025a51107e6653f3bb5e1994de9ee06c789d44a7f5946` |
| Passing 1,036 | `de282646a029c64ed55fc42f8c5cd284649c822b889503ea63df92d27d91ea25` |

The raw scratch attempts are `combined-b045-check-20261017T101126Z-13032` and
`combined-b045-supported-check-20261017T101215Z-19631` under the corpus worktree's
`.work/tmp/corpus/`. The accepted 877 result, broader feature acceptance and
performance qualification remain separate.

## Proposed paired runtime coverage

The existing 24 collection selectors remain required. Three existing selectors
add direct checks for the new generic-plan paths:

- `tests/xsh/system-report.xsh::test_system_report_cpu_list_parser_handles_sparse_and_large_ids`
  covers site 972 with sparse IDs, range expansion and invalid-list errors.
- `tests/xsh/system-report.xsh::test_system_report_memory_reports_malformed_and_oversized_meminfo_fields`
  covers sites 2854–2856 with missing values, malformed units and range failures.
- `dev/tests/test-tour-html.xsh::test_tour_html_renders_prose_markup_and_escapes_text`
  covers site 3601 through link attribute rendering and escaped HTML output.

Existing collection selectors cover local sites 2430, 2457, 2539 and 3022 in
CPU, memory, network and USB collection. Existing topology-reference rejection
assertions cover site 3913 through `SystemReportCheckError.Invalid`.

Sites 2569–2571 belong to `unsupported_issue`. Its private caller
`mark_unsupported` runs when a requested section remains `SectionNotRequested`.
The current selectors do not establish that condition. At preparation, those three sites have
checker evidence but no claimed direct runtime path coverage.

The proposed matrix therefore contains 27 selectors per view, or 54 invocations.
That initial proposal has not run. Prior a4df and 048 runtime results use different compiler products.
The new candidate also differs from the earlier 1,023 view. Both original and
reduced runtime slots need fresh combined-compiler execution. The new eleven-root
original checker baseline is reusable only under its exact recorded authority.

## Actual paired runtime result

`native-56/` records the combined-compiler successor. All 28 original and 28
reduced invocations select one test and pass with zero failures and zero skips.
The wrapper exits 0 and reports 56 passes. The standalone nonempty
unexpected-name fixture still passes in both views.

The additional public network fixture resolves the three-site coverage gap
above. The frozen collector leaves its network section `SectionNotRequested`.
When `selected` is `network` and `include_local_mount_usage` is false, the public
`collect_from_root` path calls `mark_unsupported` and then `unsupported_issue`.
The fixture uses an owned empty `FsRoot`, labels both boolean arguments and
asserts `SectionUnsupported`, empty network collections and the complete issue
payload. The issue contains network, section, Unsupported,
`collector_not_implemented`, null errno and an empty Unsupported text detail.
No production test seam or changed program view supplies this path.

The exact fixture is `native-56/test-network-unsupported.xsh`, SHA-256
`48b420ab173be0be1228e3943919bd51224de582da9c67342141f9b6221de263`.
The prior 24 selectors plus three existing generic-path selectors and this
fixture give exactly 28 distinct selectors. `selectors.tsv` has SHA-256
`db810ed897aad9a1ae531c51d583e84b0e59629e59a7a6dbe678f8563ce53aa6`.
`coverage.tsv` maps all 37 collection additions and 13 supported generic-plan
additions to actual assertions. That map has SHA-256
`07aca0d2e074c8ba00245f7b4162170b301a04558152d84e30ab9596fb6f43b7`.
The map establishes selected path coverage. It does not claim separate runtime
coverage of every Set accumulator or every source branch.

The actual runner is `native-56/run-witnesses.sh`, SHA-256
`a631bef9971c30f4ba9b789e1e2d6be85da3a76bdf64aacd3d038b32c08178eb`.
It guards corpus source `09f036927a7b2962e10c0148d8749b231f9fa053`, tree
`308289eb11f3488fc7f24afc1c7bb035569058d1`. Compiler ca656, protected b045
products and both e342 and de282 view digests retain the exact authorities above.
All five corpus, compiler, product, view and native-lock guard pairs match before
and after. Both exact owned containers are absent. The original native lock
inode 62012470 is released and independently admits an exclusive nonblocking lock.

Each test keeps the 120-second timeout. The pinned container uses four CPU quota
on CPUs 28–31, 8 GiB memory, no extra swap, no network and UID 1000. Views,
products and harness files mount read-only. No build or full native suite runs.
The actual scratch attempt is
`combined-b045-supported/native-combined-20261017T102406Z-27270`.

`network-fixture-check/` preserves the preceding ordinary `xsht check` of the
new fixture in each exact harness context. Both select one file, exit 0 and
report ordinary lowering. Its four corpus, compiler, product and view guard
pairs match. The preflight never opens the native lock. Its runner has SHA-256
`413661da01a9e672563375e82a8d7b987bb29c32b0748512c4af0c7b2f286319`.
The scratch attempt is
`combined-b045-supported/network-fixture-check-20261017T101707Z-17143`.

The archive contains 185 files. Direct byte comparison covers 180 output and
state files plus the fixture, selectors and coverage files. The two archived
runner scripts have no separately located scratch originals. Their recorded
hashes and contents remain available, but separate script-fidelity comparison
is not established. This narrows the earlier claim that all 185 copies were
independently compared with scratch originals.

The earlier failed 1,037 result and earlier feature-specific runtime receipts
remain unchanged. Site 2867 remains eligible and retained. The reused original
eleven-root checker authority remains unchanged. Root accepts 1,036 removals,
498 of 693 eligible locals and 538 of 2,190 eligible internal annotations,
with the original 9,194-site inventory, 149 Map annotations and 202 effects retained.
The 95% local and 85% internal targets remain unmet.

This checkpoint remains isolated. It includes ordinary checking, lowering and
28 paired behavioral witnesses on production compiler b045. It does not claim
a full native suite, timing qualification or an inference merge to main.
Broader successor acceptance remains separate.

## PlanAction local continuation

The separate `plan-action-8410/` candidate removes only local site 8410 from
the accepted 1,036 candidate. That site is `var action` in frozen Laputa
`pm/plan.xsh:387`. Its initializer calls the declared exported
`types.plan_action_build`. Subsequent assignments call the same helper or
`types.plan_action_reuse_remote`. Both return the declared `PlanAction` enum.
The old declaration-group failure also removed the protected Map annotation
on `actions`. This continuation retains that Map annotation.

The new candidate contains 1,037 removals, 499 eligible locals and 538 eligible
internal sites. It retains internal site 2867, all 149 Map annotations and
all 202 effects. The original 9,194-site inventory and denominators remain.
This candidate is distinct from the failed 1,037 union that removed site 2867.
Root accepts this bounded delta after reviewing the targeted lowering result,
all four native outcomes and the guard pairs. The accepted total is 1,037,
499 of 693 eligible locals and 538 of 2,190 eligible internal annotations.
Both the 95% local and 85% internal targets remain unmet.

Reproduction uses the accepted 1,036 retained table, removes only row 8410,
and invokes the existing `cohort.py` and `validate.py` against the frozen
original archives. AST validation passes all 48 loaded sources. Compared with
the accepted 1,036 view, only `laputa/pm/plan.xsh` changes. Both whole views
retain 14,287 entries. The original digest remains e342 above. The new digest is
`9c55de3620d7e1faf2404dd2f48f350e02c3d75869fe72f093237c8f7c2d5dd5`.

The targeted reduced `pm/plan_json.xsh` check exits 0 and reports one file with
ordinary lowering. The original eleven-root baseline is reused under the same
twelve-file identity `31ae1fa079365e6eb48e50224378696e32e3117c12b9fcc9c5e67abb00972adc`.
The actual runner verifies that identity before and after. Unchanged XSH source
bytes retain the earlier combined-compiler checker evidence. No original
checks or full eleven-root reduced rerun are claimed as fresh executions here.

Both native selectors pass once in each view:

- `test_build_plan_is_deterministic_and_has_dependency_first_order` asserts the
  initialized build action, new-package reason and dependency-first ordering.
- `test_build_plan_reuses_exact_remote_and_carries_retrieval` first resolves a
  build, then replaces the action with reuse-remote. It checks the action reason,
  non-null retrieval and unchanged artifact key.

Both selectors belong to `tests/pm/pm_plan.xsh`. All four actual invocations
select one test and report one pass, zero failures and zero skips. No test seam
or program algorithm changes. The wrapper exits 0. Source, product, view,
corpus and lock guards match. Every owned container is absent. The original
native lock inode 62012470 is released and independently admits EXNB acquisition.
The CPU window is released to the imported-pure owner after terminal guards.

Production products remain the protected b045 pair above. The guarded proof
checkout is `0040390cfce6f8c9b599bb77c75038e5bda2c85f`, tree
`0fe59562c291e8fcbfe7682d721338dba4388b01`. The runners check unchanged compiler
build inputs relative to historical ca656. Corpus source is
`9ec2e82f12d2c282eedd55a7ce0731a36d34e122`, tree
`702714b32ee923d026cd50232728476a3250d43e`. The same pinned offline container
uses four CPU quota on CPUs 28–31, 8 GiB memory and no extra swap. Native tests
keep the default 120-second timeout. No builds or full native suite run.

The actual scratch authorities under the corpus worktree are:

- `.work/tmp/corpus/plan-action-1037-check-20261017T104617Z-2189`
- `.work/tmp/corpus/plan-action-1037/native-plan-action-20261017T104640Z-4645`
- `.work/tmp/corpus/run-plan-action-check.sh`, SHA-256
  `96568a3b9feba2f80ce6cbdf78143f08bd720aebb6f1d62891c88704ccf282cb`
- `.work/tmp/corpus/run-plan-action-witnesses.sh`, SHA-256
  `f2e4bedbbd9406efd058b2d7ce532d4ac305bcc0c20e5f8bf2da1acb6b0edcf1`

The 71 archived files comprise 66 output and state files, one preparation
output, two selection files and two runners. Each compares byte-for-byte
with its separately located scratch original at the exact paths above. The imported-pure implementation for site 2867
is a separate qualification seam. A future 1,038 candidate would additionally
remove that site and needs its own qualified compiler and joint evidence.
This continuation changes no compiler source or accepted earlier view.

The four new native invocations qualify the site 8410 delta. The prior 56-run
combined result retains its original 1,036 view and scope. This checkpoint does
not relabel that older matrix as a fresh 1,037 run. The continuation remains
isolated and claims no full native suite, timing qualification or main merge.

## Imported pure-call checker continuation

The separate `imported-pure-2867/` candidate removes only internal site 2867
from accepted 1,037. That site is parameter `source` of `source_error` in
`core/lib/sys_mem.xsh`. The new plan contains 1,038 removals, 499 eligible locals
and 539 eligible internal annotations. All 149 Map annotations and 202 effects
remain retained. The 9,194-site inventory and original denominators remain.
At this checker checkpoint, accepted removal credit remains 1,037 pending
feature and paired runtime review.

AST span validation passes all 48 loaded sources. Compared with accepted 1,037,
only `xsh/core/lib/sys_mem.xsh` changes, by removal of that parameter annotation.
Preparation starts from the accepted 1,037 retained table and removes row 2867.
The existing `cohort.py` and `validate.py` reconstruct and validate the fresh view.
The original e342 digest remains unchanged. Both views have 14,287 entries.
The fresh candidate digest is
`9d958942a1001fd53024dc091c2930a0a7326b839d696a41d0f3938909339dbf`.

The compiler source is `0fe1469d1808b5f963bd841165af6c10f2c3e93b`, tree
`79fdb956ee01e3bf4cced9b85ff109bcb8b7d662`. Its protected products are under
`.work/wt/typing-imported-pure-admission/.work/tmp/typing-imported-pure/products-0fe1469d1`.
Their physical hashes are:

- xsh: `38b848c828591d6aa46a902d0404dfe42298e36cc2a6c6512eb2af9c1f460736`
- xsht: `23ca0dd9ccb8b9723f41d199ab41d4a242c90c96277ce83e13b002e67b23a2b2`
- helper: `5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d`

All eleven original roots and eleven reduced roots pass ordinary checking and
lowering. Each view runs one ten-root XSH invocation and one Laputa invocation.
All four statuses are zero and all summaries report lowering. These original
checks are fresh on the new compiler. No b045 original result is reused.

The runner guards corpus `30fe1da054635673e5cbfb4460171f6081ab9b36`, tree
`2123931af1016ee7862c507a45e24416fed8ffb2`. Source, product and view guards
match before and after. All owned containers are absent and the wrapper exits 0.
The pinned offline container uses four CPU quota on CPUs 28–31, 8 GiB memory
and no extra swap. No native lock, native harness or compiler build is used.
The owner releases its compiler source freeze and the CPU window after terminal
guards.

The raw scratch attempt is
`.work/tmp/corpus/imported-pure-1038-check-20261017T110615Z-8998` in the corpus
worktree. The runner is `.work/tmp/corpus/run-imported-pure-1038-check.sh`,
SHA-256 `a0fefa663507a2fcf5476b0361003faa1643d3852ffb6fa801532993a443c9a6`.
The archived output, state, preparation and runner copies match those separately
located scratch originals byte-for-byte.

The proposed paired witness is
`tests/xsh/system-report.xsh::test_system_report_memory_does_not_parse_truncated_meminfo_prefix`.
It writes a meminfo source beyond the collector's 1 MiB read limit and calls the
public collector. It asserts a withheld total and exactly one memory/meminfo
issue with `Truncated` state. `sys_mem.parse` takes its non-Observed source branch
and calls `source_error(source)`. This checks an observation read-boundary
failure rather than malformed parsed text. At the checker checkpoint, the witness has not run on the new
pair. The feature's three native controls and this original/reduced pair
remain separate acceptance gates. No 56-run matrix, timing qualification or
main merge is claimed for this continuation.

## Accepted imported pure-call pair

Root accepts the bounded 1,038-removal checkpoint after reviewing the feature's
three native controls and this pair. The accepted isolated total is 499 of
693 eligible locals and 539 of 2,190 eligible internal annotations. The original
9,194-site inventory, all 149 Map annotations and 202 effects remain unchanged.
Both the 95% local and 85% internal targets remain unmet.

`imported-pure-2867/native-pair/` contains the actual original and reduced
truncated-memory-source witness. Each invocation selects one test and reports
one pass, zero failures and zero skips. The wrapper exits 0. This pair observes
the real read-boundary path into `source_error`, as mapped above.

The actual runtime compiler proof is `987ec5ce02887f60b18b8fe49934c2232276de76`,
tree `b0c2f9787c49fe5c041336bf3c24854ba28563c7`. Production compiler inputs remain
`0fe1469d1808b5f963bd841165af6c10f2c3e93b`. The runner verifies that their exact
delta consists of the imported-pure evidence README and proof archive. Protected
product hashes remain the qualified 0fe hashes above. Corpus guard is
`b30773d7a754166430f04fcd6275ab405acbb54f`, tree
`cf893708b4e12de9d56764617bc455fc6d152fb6`. Original e342 and reduced 9d958
whole-view digests remain unchanged, with 14,287 entries each.

All five corpus, compiler, product, view and lock guard pairs match before and
after. Every exact owned container is absent. The original native lock inode
62012470 is released and independently admits exclusive nonblocking acquisition.
The pinned offline container uses four CPU quota on CPUs 28–31, 8 GiB memory,
no extra swap and the default 120-second timeout. No owned jobs remain.

The actual raw scratch attempt is
`.work/tmp/corpus/imported-pure-1038/native-imported-pure-20261017T123327Z-23985`.
The executed runner is `.work/tmp/corpus/run-imported-pure-1038-witnesses.sh`,
SHA-256 `a3598613c4d46dfcfd4ec750e64e1181fa74e2f4ec78a84e124b7238caa638ec`.
All 40 new raw, selection and runner copies compare byte-for-byte with separately
located regular scratch originals. The earlier archive's runner-fidelity limit
remains unchanged.

The fresh original eleven-root and reduced eleven-root checker record remains
in proof commit b307. Its actual corpus guard is 30fe and production compiler is
0fe, as recorded above. The new pair adds two runtime
invocations. It does not rerun or relabel the earlier 56- or four-invocation
matrices. This acceptance remains isolated and claims no full native suite,
timing qualification or inference merge to main.
