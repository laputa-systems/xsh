# Joint annotation cohort

This cohort retains the roots, source pins, source graph and 9,194 AST sites in
[the cohort design](../designs/typing-cohort.md). `eligibility.tsv` fixes each
site's category before the first removal run. Site numbers index the retained
inventory's data rows from zero. No compiler result determines eligibility.

All private local and signature sites are eligible, including private schema
references and explicit `Any` locals. Exceptions retain entry argument decoding,
implicit `require()` validation targets, and explicit entry effect bounds.
Schema definitions and exported interfaces remain unchanged. The `schema`
category includes application options, domain models and wire definitions. It
does not claim that every definition is a wire format.

`cohort.py` reconstructs the joint candidate from exact pinned source archives.
It removes only AST inventory edit spans. Sites restored after a failed joint
check stay in their frozen eligible denominator. `--retain` accepts a TSV whose
first column identifies those restored sites.

The current accepted checkpoint and related source-only candidates are recorded
at the end of this file.

The source pins are XSH `ddc17d3d53c819c343f9ecaa738ac67d59e9033a` and Laputa
`ca658ce1da9d89c55209c25268dfdf687ff4fdc6`. The checking compiler is the qualified
typing successor, not either program-source pin. Compiler or runtime inference,
caller-dependent training and algorithm changes are outside this migration.

## Reproduce the candidate

Run from the isolated corpus worktree. Preserve any earlier scratch attempt
before preparing fresh source views.

```sh
bash dev/consolidation/typing-corpus/prepare.sh
python3 dev/consolidation/typing-corpus/view_digest.py \
  .work/tmp/corpus/original .work/tmp/corpus/reduced-final
bash dev/consolidation/typing-corpus/check.sh \
  "$PWD/.work/tmp/corpus/original" "$PWD/.work/tmp/corpus/check-original"
bash dev/consolidation/typing-corpus/check.sh \
  "$PWD/.work/tmp/corpus/reduced-final" "$PWD/.work/tmp/corpus/check-joint"
```

Preparation adds the accepted `fff7fed23` flock helper and its one lifecycle
witness call to both copied test trees. This fixture correction is outside the
48 program sources and changes no assertion. The pinned program-source views
and annotation counts remain unchanged. The tracked `retained.tsv` is the
accepted 1,040-site input. Preparation regenerates the original e342 view and
the accepted b67 view, then validates all 48 loaded sources. `check.sh` guards
and uses the protected 0fe products; it does not build compiler tools.

Run `run-witnesses.sh` only in the assigned native-suite slot. It fails immediately
if the shared native lock is busy. Each invocation creates a fresh attempt
folder. Each exact selector must actually select and pass one test with no
failures or skips. Container cleanup and source and product checks run on failure
and interruption too.

The twelve XSH witnesses assert byte and character counts, fixed count order,
translation, deletion, squeezing, parser errors, file and stdin operand order,
Unicode delimiters, date precision, offline structured replay and redaction,
malformed replay rejection, gate selection, target propagation and failed
container cleanup. The Laputa witness asserts stable build-plan JSON, round-trip
identity, format rejection and digest rejection. Those assertions provide the
observable comparison for both views. Harness durations are not compared.

## Initial joint-checkpoint result

The original joint checker checkpoint removes 348 of 693 eligible locals (50.22%)
and 529 of 2,190 eligible internal annotations (24.16%). It restores 345 eligible
locals and 1,661 eligible internal sites. The internal removals are 165 parameter
and 364 return annotations. All 202 private effect clauses are retained.
Neither campaign target is met. No restored site leaves the frozen denominator.

Restoration uses parameters first, then required return contexts and directly
implicated local declarations. Some failing declaration groups remain
conservative. The result does not prove that every restored annotation is
individually necessary or that 877 is the maximum possible removal count.
Individual effect-clause lint proofs do not establish joint equivalence through
calls to other declared clauses. No unmeasured joint effect change contributes
to the score.

Required Proc parameters and explicit non-Unit Proc returns retain current
language semantics. Ambiguous method receivers need a distinguishing annotation:
both Str and Bytes provide `byte_at(Int) -> Int?`. The return type cannot select
between them. A caller must not train that declaration. `slice` and `record`
witnesses pass when their existing return context resolves the receiver or field.
The `issue` witness rejects the generic body under the existing direct-composition
restriction. These are distinct from the `replace` and `split` witnesses, whose
known Str helper anchors the parameter but whose earlier method calls fail
verified-indexed lowering. The direct-anchor gaps are fixed by the qualified host-anchor repair. The separate
`indirect-anchor` witness has a genuinely ambiguous receiver: Str and Regex
`replace` both accept the positional Str and labeled `with: Str` arguments and
return Str. Constraining its local intermediate to Str does not determine the
input receiver. Its rejection is preserved; a caller must not select Str for it.

The [prior raw evidence](../evidence/typing-corpus-b235/) preserves the original
613-removal checkpoint. The [host-anchor continuation](../evidence/typing-corpus-host-anchor-b235/)
preserves the 615-removal candidate. The
[finite host-obligation continuation](../evidence/typing-corpus-host-obligations/)
records the earlier 877-removal candidate and its qualified product identities.
Existing generic and adversarial acceptance relies on the retained typing and
host-obligation qualification. This migration changes no compiler source or
embedded standard library. The thirteen existing behavior witnesses pass in each view through the
[documented attempt composition](../evidence/typing-corpus-host-obligations/README.md#paired-behavior-acceptance).
The initial fixture failure remains recorded. Neither annotation target nor
general inference completion is claimed.

## Earlier source-only candidate

The earlier prepared candidate removes 891 sites: 352 locals and 539 internal
annotations (174 parameters and 365 returns). These are planned edits, not
checker or behavior results. The accepted 877 views and retained-site table stay
unchanged. All 202 effect clauses remain in the planned retained table.

The candidate retries these fourteen retained sites:

| Sites | Declaration | Reason to retry |
|---|---|---|
| 2867 | `sys_mem.source_error` parameter | Required projections feed four fixed arguments of exported pure `src.issue`. This fits the expanded generic body grammar. |
| 972, 3913 | `cpu_list_error`, `check_failure` parameters | Retained enum return contexts constrain the constructor payloads. |
| 2569–2571 | `unsupported_issue` parameters and return | The retained concrete `issue` signature supplies argument and result context. |
| 2854–2856 | `sys_mem.error_field` parameters | The retained `meminfo_field` signature and concrete state default supply context. |
| 3601 | `tour_html.attr` parameter | The retained `esc(Str)` argument contract constrains the receiver before replacement. |
| 2430, 2457, 2539, 3022 | CPU, memory, network address and USB endpoint locals | Each initializer names its nominal constructor explicitly. |

Only site 2867 depends directly on quantified body admission. The other thirteen
retry conservative restoration groups with existing concrete context. They must
resolve to closed signatures or retain their annotations. In particular, the
`error_field` call uses user defaults, which the quantified body grammar excludes.
The enum return annotations at sites 973 and 3914 remain explicit.

The source screen covers all 366 Pure declarations with retained signature sites.
The initializer review covers all 58 retained immutable locals. Larger groups contain operators, branches,
loops, aggregates, optional access, or receiver ambiguity. Those groups do not
follow from immutable-let and static-call admission. Return context is not proof
that an arbitrary body becomes ground. No such proof is assumed here.

Reproduce the separate source-only copy after preparing the accepted views:

```sh
plan="$PWD/.work/tmp/corpus/planned-generic-body"
mkdir -p "$plan"
python3 - "$plan/retained.tsv" <<'PY'
import csv, pathlib, sys
retry = {972, 2430, 2457, 2539, 2569, 2570, 2571,
         2854, 2855, 2856, 2867, 3022, 3601, 3913}
rows = list(csv.reader(pathlib.Path(
    'dev/consolidation/typing-corpus/retained.tsv').open(), delimiter='\t'))
assert retry <= {int(row[0]) for row in rows if row[0].isdigit()}
with pathlib.Path(sys.argv[1]).open('w') as stream:
    csv.writer(stream, delimiter='\t', lineterminator='\n').writerows(
        row for row in rows if not row[0].isdigit() or int(row[0]) not in retry)
PY
python3 dev/consolidation/typing-corpus/cohort.py \
  .work/tmp/corpus/original --reduced "$plan/candidate" --retain "$plan/retained.tsv"
python3 dev/consolidation/typing-corpus/validate.py \
  .work/tmp/corpus/original "$plan/candidate" --retain "$plan/retained.tsv"
```

Use a fresh candidate path. Source validation confirms exactly 891 eligible edit
spans across the same 48 sources, with all other annotation spans protected.
It does not run a compiler. The validator's default still checks accepted 877.

Qualification waits for the corrected generic-body compiler, its strict unsigned
value verification, capture ownership, structural return and evaluation-order
checks, and actual source-qualified products. Programs must retain ordinary
semantics. No edit works around missing validation. Then run all eleven original
and reduced check/lower roots and the existing thirteen paired witnesses in an
assigned slot. The current offline system-report and tooling witnesses do not
cover every new helper path.

Existing additional behavior oracles are `test_system_report_cpu_list_parser_handles_sparse_and_large_ids`,
`test_system_report_memory_reports_malformed_and_oversized_meminfo_fields`,
`test_system_report_cpu_collection_preserves_128_present_ids`,
`test_system_report_memory_collects_cgroup_v2_limits_and_visible_ancestors`,
`test_system_report_assembles_network_links_addresses_routes_and_rules`, and
`test_system_report_usb_descriptors_keep_configuration_and_endpoint_ownership`
in `tests/xsh/system-report.xsh`. The tour rendering oracle is
`test_tour_html_renders_prose_markup_and_escapes_text` in `dev/tests/test-tour-html.xsh`.
`test_system_report_memory_does_not_parse_truncated_meminfo_prefix` exercises
the non-observed source path into `source_error` and checks the retained truncation
issue. These selectors are planned coverage, not new passes.

### Remaining target limits

The retained locals comprise 287 `var`, 57 `let`, and one `const` annotation.
Even removing all 58 immutable annotations reaches only 406 of 693 locals.
The 95% target requires 659 removals, including at least 253 currently retained
mutable sites. Immutable-let admission alone cannot reach that target.

The existing local solver already creates inference variables for empty lists,
mutable null initializers and `Map.empty()`. The next local investigation should
trace constraints through collection yields, branch joins and later assignments
before final publication. Adding another initializer fallback would duplicate
that mechanism. A minimal failing case must establish whether constraints are
lost or genuinely ambiguous. Unconstrained collections and incompatible writes
must still reject, and mutable values must remain monomorphic.

The 85% internal target requires 1,862 removals. Required Proc parameters account
for 549 retained sites and non-Unit Proc returns account for 209. Preserving both
current rules caps internal removals at 1,432 of 2,190, even before other retained
sites. This is a current-contract limit, not a denominator change or approval to
expand Proc inference. The remaining 137 Pure return contexts and 564 Pure or
defaulted parameter sites also include ambiguity and aggregate or control-flow
bodies beyond the new grammar.

A bounded next generic slice could address operators on already-ground scalar
operands obtained from required row fields. That requires checked operator
identity and operand/result evidence, including strict signed and unsigned
physical kinds. It must not guess an unconstrained numeric domain. Aggregate
construction and control flow remain separate compiler work. Joint effect
elision still lacks authoritative equality evidence through declared calls.
The 142 individual proofs neither establish that equality nor prove a cycle.

## Independent mutable Set candidate

The Set candidate removes all 109 retained eligible local annotations whose
inventory owner is exactly `var name: Set[...] = set.empty()`. All are `Set[Str]`
annotations inside ordinary functions. The nine sources contain no binding,
parameter or import alias named `set`. This tranche starts from accepted 877,
independently of the generic-body plan.

| Source | Additional removals |
|---|---:|
| `core/lib/system_report.xsh` | 4 |
| `core/lib/system_report_live.xsh` | 9 |
| `core/lib/sys_mem.xsh` | 3 |
| `core/lib/sys_mount.xsh` | 2 |
| `core/lib/sys_block.xsh` | 1 |
| `core/lib/system_report_collect.xsh` | 1 |
| `dev/system_report_check.xsh` | 82 |
| Laputa `pm/catalog.xsh` | 2 |
| Laputa `pm/recipe.xsh` | 5 |

The 986 candidate removes 457 of 693 locals and the unchanged 529 of 2,190 internal
sites. All signatures, all 202 private effects, schemas and entry contracts keep
the accepted 877 choices. The original and reduced 877 views remain unchanged.
The Set copy inherits the same fixture-only flock correction outside the 48
program sources. `prepare_mutable_sets.py` selects every additional site from
frozen AST spans and validates the reconstructed sources. It accepts the original
view and a fresh plan directory, then prints the 109 site IDs.

The [Set proof](../evidence/typing-corpus-host-obligations/mutable-sets/README.md)
records these distinct outcomes:

| Compiler | Candidate | Ordinary check/lower | Paired behavior |
|---|---:|---|---|
| 7491228ab | 986 | Original 11 roots pass; reduced rejects all 109 empty Sets | Not run |
| 020f9c0c7 | 986 | Original and reduced 11 roots pass | 13 original and 13 reduced exact selections pass; no skips |
| 020f9c0c7 | 1065 plan | Reduced XSH rejects with 93 diagnostics; Laputa passes | Not run |
| 76caa6920 | 1065 plan | Original 11 roots pass; reduced XSH rejects with 92 diagnostics; Laputa passes | Not run |

The 749 failure exposes the missing pre-initializer seed context. The 020f repair
supplies the same monomorphic inference cell before checking `set.empty()`.
No program annotation is restored between those runs. The initial wrapper's
singular-file summary typo and every failed output remain preserved.

The 020f native attempt selects exactly one passing test per selector, with zero
failures and skips. All source, product, guard-script, selector and view checks
hold before and after execution. Both owned containers are absent and the
original native lock is released. This proof covers the thirteen existing paired
witnesses. It does not execute every one of the 109 accumulators or prove every
live collector and duplicate-input branch. The unchanged safety tests remain
owned by the Set feature qualification. Full accepted removal credit remains 877
pending that feature's API fixture and documentation gate.

The later source-only collection plan removes another 54 List and 25 conditional
or mutable-null annotations. Its 1,065 removals are unqualified. The diagnostics
map to original AST functions and candidate sites in the same function, without
claiming that every associated site independently causes its diagnostic. The
76caa trial removes only the Path/RelPath mismatch at site 2963 from the prior 93
locations and adds none. No annotation is restored to force that plan through.

The user retains the existing `{}` record contract. All 149 remaining mutable
`Map[...] = {}` annotations stay required and eligible in the original denominator.
Even removing every other local reaches at most 544 of 693 (78.50%), below the 95%
target. The additional unqualified collection plan preserves all 149 annotations.
No implicit Map seed, `Any` fallback, caller training or algorithm edit is used.

## Filtered collection candidate

The separate 1,023 candidate removes another 37 locals atop 986. Forty ascription
sites and two producer-dependent sites from the 79-site plan remain explicit and
eligible. The user-required 149 Map annotations remain. The candidate contains
494 local and 529 internal removals; no denominator changes.

The [filtered collection proof](../evidence/typing-corpus-host-obligations/mutable-sets/README.md#filtered-collection-checks-and-runtime-failure)
retains the complete classification, failed 1,024 view and successful 1,023
check/lowering. Site 2285 needs its original MonitorBattery annotation to supply
optional field context to nested plain Bool/Null branches. Its explicit retention
is the only change between those separate candidates. The 1,023 check reuses the
same-source annotated original baseline with guarded raw-file identity.

The subsequent runtime attempt runs 24 original-view witnesses: 15 pass and nine
fail with `unknown captured name report` at dynamically loaded collector calls.
The reduced view is **not run**. The standalone nonempty unexpected-name witness
passes in the original view. All source/product/view and harness guards hold,
cleanup completes, and the native lock is released. This archive grants no new
accepted removal or runtime credit. The capture repair and a qualified successor
pair remain prerequisites for another paired runtime attempt.

The [module-capture successor](../evidence/typing-corpus-host-obligations/mutable-sets/README.md#module-capture-successor)
runs those same 24 original and 24 reduced witnesses with compiler a4df. All 48
select one test and pass, with no failures or skips. Both views, the fixture and
selector authorities stay unchanged. The earlier failed original attempt and
its unexecuted reduced group remain preserved. Source/product/view guards and
cleanup pass. This is bounded paired evidence for the 1,023 candidate; accepted
removal credit and broader successor acceptance remain with root review.

The [combined compiler joint check](../evidence/typing-corpus-host-obligations/combined-b045/README.md)
finds no overlap between the fourteen generic-plan additions and the Set and
collection additions. Their 1,037-site union rejects site 2867 in `source_error`.
A separate 1,036-site candidate retains that eligible annotation and passes all
eleven reduced roots with ordinary lowering. Fresh original checks also pass.
The candidate removes 498 local and 538 internal annotations. All 149 Map
annotations, 202 private effect clauses and original denominators remain.
At that checker checkpoint, the 1,036 candidate has no paired runtime result on this combined compiler.
Accepted removal credit remains 877.

The [actual combined paired result](../evidence/typing-corpus-host-obligations/combined-b045/README.md#actual-paired-runtime-result)
passes 28 original and 28 reduced behavioral witnesses on the protected b045
products. A public network-fallback fixture covers the three `unsupported_issue`
sites through the real exported collector and full issue payload. The new
fixture also passes ordinary checking and lowering in both contexts. All guards
match and container cleanup succeeds. The 1,036 candidate now has bounded joint
checker and paired behavioral evidence. Accepted removal credit remains 877
pending campaign-owner review.

## Latest accepted checkpoint and related candidates

The [imported pure-call proof](../evidence/typing-corpus-host-obligations/combined-b045/README.md#accepted-imported-pure-call-pair) established the earlier 1,038 checkpoint: 499 of 693 eligible locals and 539 of 2,190 eligible internal annotations.

Root accepts the isolated 1,040 internal-only checkpoint. The tracked
`retained.tsv` now removes only sites 2851 and 2852 from that 1,038 retained
table, leaving `field: Str` at site 2850. `prepare.sh` reconstructs the original
view with the accepted lifecycle fixture overlay, generates the 1,040 candidate,
and validates all 48 loaded sources. The regenerated original and candidate
digests are
`e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899` and
`b67b498467a1dfe613573690288a8c514b9c03d0f895a4a3b20e4fd3b55968f9`.

The accepted candidate removes 499 of 693 eligible local annotations and 541
of 2,190 eligible internal annotations. The frozen 9,194-site inventory, all
149 mutable `Map[...] = {}` annotations, and all 202 private effect clauses
remain unchanged. The 95% local and 85% internal targets remain unmet. The 877,
1,036, 1,037, and 1,038 counts above are earlier checkpoints.

The separate local-only 1,042 candidate removes four annotations from the
earlier 1,038 view in `dev/system_report_check.xsh`:

| Site | Line | Binding |
|---:|---:|---|
| 6372 | 4455 | `actual_class` |
| 6373 | 4460 | `actual_subclass` |
| 6374 | 4465 | `actual_protocol` |
| 6375 | 4470 | `actual_endpoints` |

Each initializer returns `null` when `active_setting` is null. The other branch calls `require(CandidateUsbInterfaceSetting)` and reads an integer field through optional access. The endpoint binding reads `endpoints.len()` through the same optional receiver. The current `if` branch join infers `Int?` from `null` and `Int?`. No grammar or public contract changes.

The preserved 1,042-site view was generated from the earlier 1,038 retained-site table. `validate.py` passes for all 48 loaded sources and protects every retained site, schema, and exported interface span. Only `dev/system_report_check.xsh` differs from the 1,038 view. The count is 503 of 693 eligible locals and 539 of 2,190 eligible internal annotations. The 9,194-site denominator, all 149 Map annotations, and all 202 effects remain unchanged.

Only source validation has run for this alternative. The recorded narrow
qualification is `xsht check dev/tests/test-system-report-check.xsh` in the
original and reduced views, followed by these exact selectors in each view:

- `dev/tests/test-system-report-check.xsh::test_system_report_usb_interface_reference_scores_active_and_available_settings`
- `dev/tests/test-system-report-check.xsh::test_system_report_usb_interface_reference_selects_active_alternate_from_available_settings`

This local-only candidate has no compiler or paired behavior result and adds no accepted credit. The accepted total is 1,040.

### Wider source-only candidate: 1,044

The 1,044 qualification combined the four local edits above with internal sites
2851 and 2852, the `state` and `error_kind` parameters of
`sys_mem.meminfo_issue`. Both values pass directly to fixed parameter slots of
the already imported pure `src.issue` call. Its return annotation was already
removed in the earlier 1,038 checkpoint. Keep site 2850 (`field: Str`): it is
used only inside an interpolated string, which does not establish a parameter
type. This candidate adds no new generic-body expression form or Proc inference.

The preserved 1,044 qualification started from the 1,038 table and removed
sites 6372–6375, 2851, and 2852. This is the same source view as the accepted
1,040 table with the four local edits added. Source generation and `validate.py`
pass for all 48 loaded files. The frozen 9,194 sites, all 149 mutable empty-Map
annotations, and all 202 private effect clauses remain unchanged.

The local source review found 190 sites retained after 1,042: 149 user-required
mutable empty Maps, 40 other non-Map annotations, and the nonempty `Map[Str]`
literal at site 3598. That literal needs its expected type to select Map
construction instead of a record. The Map-comprehension site 8463 was already
removed in 1,038. The other simple null-branch sites 2332, 2543, 3406, 3407,
3476, 6436, 6564, 7427, 7822, and 7823 join plain Null with a concrete Int,
Str, List, or quota record; the current branch inference has no Optional witness
for those pairs. The four edits in 1,042 use optional access in the non-null
branch, but the 1,044 check still rejects them with `expected Null, found Int`.
Optional access does not make this join inferable in that caller. Record and
collection cases also retain concrete schema context:
site 2285 supplies `MonitorBattery` optional-field types, while mutable USB
setting site 6338 is coupled to the later endpoints producer. These are specific
current inference limits, not a claim that every remaining local needs a new
language rule.

The accepted `meminfo_issue` removals use existing imported-pure argument
constraints. Other concrete barriers include enum returns at sites 973 and 3914,
where `.InvalidCpuList(...)` and `.Invalid(...)` need nominal return context;
string replacement receivers at sites 3599 and 3665, which need a Str anchor
because `replace` also accepts Regex; and membership at sites 9111 and 9112,
which is outside the checked read, projection, and call body grammar. No Proc
signature is included.

#### The 1,044 check result

The generated views first omitted the accepted flock fixture correction in
`dev/tests/test-lifecycle.xsh`. `apply_witness_fixture.py` restored the same
helper and call to the original and candidate views. The original view then
matched the exact e342 view retained by the accepted 1,038 and 1,040 proofs.

The 1,044 candidate passes source validation, but its ordinary check fails in
`dev/main.xsh`. The checker reports `expected Null, found Int` for all four USB
locals at sites 6372–6375 in `dev/system_report_check.xsh`. Ten other roots pass
checking and lowering. Keep those four local annotations. The 1,042 USB view
remains a separate, unchecked candidate. The checked original and candidate
digests were
`e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899` and
`a661bd8bb5c09546cb9fd940a8685d3594c27ba3e1e700dda46bc928e9f268b4`. The
actual source-check outputs remain under
`.work/tmp/typing-next-existing-inference/check-1044-accepted-20261017T143500Z/`.

#### The accepted 1,040 internal-only checkpoint

Starting from the accepted 1,038 retained-site table and removing only sites
2851 and 2852 keeps the USB annotations and removes the `state` and
`error_kind` annotations from `sys_mem.meminfo_issue`. The 1,040 view removes
499 of 693 eligible locals and 541 of 2,190 eligible internal annotations.
The frozen inventory, 149 required mutable empty-Map annotations, and 202
private effect clauses remain unchanged. The tracked `retained.tsv` is this
accepted table, and `prepare.sh` reproduces the exact e342 original and b67
candidate whole-view digests with the established lifecycle overlay. Source
validation protects all 48 loaded files.

All eleven 1,040 candidate roots pass ordinary checking and lowering with the
protected 0fe products. The original-root result is inherited from the
accepted 1,038 proof because its original-view digest and product hashes match
that proof. The paired exact memory oracle
`tests/xsh/system-report.xsh::test_system_report_memory_reports_malformed_and_oversized_meminfo_fields`
passed in both views: one selected, one passed, zero failed, and zero skipped in
each. It reaches `meminfo_issue` through malformed and oversized fields and
checks the returned issue state and error kind. Root accepts this isolated
checkpoint; it does not merge inference changes into main. The accepted
truncated-source witness calls the distinct `source_error` helper and does not
cover these parameter sites. The runner, outputs, source/product/view/lock
guards, container resource settings, and cleanup receipts are archived in
`dev/consolidation/evidence/typing-corpus-host-obligations/combined-b045/internal-1040/native-pair/`.

The earlier 877 table briefly produced a 879-removal scratch view when used as
the base for removing sites 2851 and 2852. It was superseded before qualification
by the complete 1,038 retained table and adds no credit. Its raw generated view
is preserved under `.work/tmp/corpus-879-old-retained/`.
