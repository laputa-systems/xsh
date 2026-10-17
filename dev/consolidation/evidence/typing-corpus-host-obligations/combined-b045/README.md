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
