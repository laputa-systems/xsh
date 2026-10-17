# Mutable Set corpus proof

The corpus source stays at `03b0aad7394f351408a72c2360a23e9fbf936d18`, tree
`51787d9420c922484a8a779a57d3f2357aea82e3`, through both the 020f native guard and
the 76caa check guard. The later archive commit changes proof and documentation
only. The 9,194 frozen AST sites, 693 eligible locals and 2,190 eligible internal
annotations retain their original categories.

## Set candidate

`prepare_mutable_sets.py` selects all 109 eligible mutable empty Set initializers
from the accepted 877 retained table. The candidate removes 457 locals and 529
internal annotations, totaling 986. Internal counts remain 165 parameters and
364 returns. All 202 effects remain explicit. Schemas, public interfaces, entry
contracts and source algorithms are unchanged. The fixture-only real-flock
correction outside the 48 program sources applies to both views.

The original view contains 14,287 entries with digest
`e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899`.
The 986 reduced view contains 14,287 entries with digest
`43ad0beddeb95ef7f695598664156df29605831df3156433a11ea356d39d8c35`.
The original 877 reduced view remains unchanged.

The top-level `original/`, `reduced/`, `state/` and `run-check.sh` retain the failed
7491228ab attempt. Original checks pass. Reduced checks reject 102 XSH and seven
Laputa empty Set initializers. The runner's `1 files` summary typo is preserved.
Its failure is separate from the actual reduced compiler status 2.

`020f-check/` retains the fresh successful ordinary checks after the seed-context
repair. Both views check ten XSH roots and one Laputa root. All four batches exit
0 with an actual lower-stage summary and no diagnostics. The unchanged candidate
receives no annotation restoration between the failed and successful attempts.

`020f-native-26/` retains the actual native run and hardened runner. Each view
selects and passes thirteen exact witnesses. All 26 invocations select exactly
one test, pass one, fail zero and skip zero. The wrapper exits 0. Source, products,
selector and digest-helper hashes, both complete view digests and native-lock
inode guards match before and after. Both exact owned container IDs are absent.
The original lock inode is 62012470. The lock is free after process exit.

The execution compiler is `020f9c0c799a0e17c2b0006ced779e416a3a8052`, tree
`1f67a4262727c8779e3135bf0fa49132ef9f7c12`. Verification products are read-only:

| Product | SHA-256 |
|---|---|
| xsh | `171025d26de98b7eafed618e0ddbf0e8bbfc0792030fa6c4c09c8a16fa9e772a` |
| xsht | `4060fbfee92d74c9492465a1c95dbe6a70a0cde1fd25d4f8dfc21a7eb097623f` |
| helper | `5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d` |

The native runner SHA-256 is
`f8c8e0122558643692602f6219ef2123b66ad427c10d373367c2ff4c701b7394`.
Its selector authority is the archived `witnesses.tsv`, SHA-256
`a6e8c5aa651584592a800edc7d9b1983e11e71bf0c15b686c137a3ea8fcd0102`.
The archived `view_digest.py` SHA-256 is
`0212c5bb08d7faa5948fdeb6f26cc1329440bf4532d3473d896ab0be6b8a0154`.

Execution uses pinned image
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`,
UID 1000, no network, four CPUs, affinity 12–13, 8 GiB memory and no extra swap.
The native selector deadline remains 120 seconds. No timing or broad corpus
acceptance follows from this run. The existing assertions compare outputs,
failures, operation order, target propagation and cleanup. They do not exercise
all 109 accumulators independently. Full accepted removal credit remains 877
pending the Set feature's API fixture correction and documentation gate.

## Unqualified collection plan

`collection-plan/prepare.py` reproduces the separate 54 List plus 25 conditional
or mutable-null annotation removals atop 986. Source validation protects all
48 loaded source transformations and all 149 mutable `Map[...] = {}` annotations.
The plan contains 536 removed locals and 529 removed internal annotations,
totaling 1,065. Its 14,287-entry digest is
`b3c7baba21066818d06b42b7e7e6ab7c7745fb5b7ae0e878ee0dbe4de7743b17`.
No behavior run or successful whole-candidate inference claim exists for it.

`collection-plan/020f-red/` preserves reduced XSH status 2 with 93 diagnostics and
Laputa status 0 with ordinary lowering. The unchanged annotated 020f result is
in `020f-check/original/`. `collection-plan/76caa-red/` preserves a fresh original
11-root pass, reduced XSH status 2 with 92 diagnostics, and reduced Laputa status
0 with ordinary lowering. Both trials use two CPUs, affinity 12–13 and 8 GiB with
no extra swap. They take no native or Cargo lock. All source, product and view
guards hold, and every owned container is absent.

The latter compiler is `76caa6920b43861df386d4f208a3a1bdff2f9974`, tree
`8d032d81485eb0dd1d01603d38aa7827ae1ebf50`. Its xsh hash is
`b8b6f9530dc1c5a97ac9e1469148cf1d4a6b23f8715e0a844b1a0a2791ba5179`;
its xsht hash is `7d1344167e20651887dbe093f34724939ff56f2fb6babab0265c3ac2bf9ede05`.
The helper hash is unchanged. The literal pins remain in each actual runner.

`diagnostic-delta.tsv` removes only the Path/RelPath mismatch at site 2963,
`sys_mount.usage_path`, and adds no diagnostic location. The 92 remaining
locations retain their original function and candidate-site associations in
`diagnostic-sites.tsv`. Those associations identify candidates in the same AST
function, rather than independently proving each site's necessity or cause.
No restoration, denominator change or additional removal credit follows.

The user retains `{}` as Record. All 149 mutable Map annotations stay required
inside the original eligible denominator. The maximum possible local score under
that rule is 544 of 693 (78.50%); the 95% target remains unmet. The 85% internal
target also remains unmet. Individual effect proofs do not establish joint
elision authority, so all 202 effects remain explicit.

All archived raw files and runners were compared byte-for-byte with their scratch
originals during archival. Previous failed attempts remain unchanged.

## Filtered collection checks and runtime failure

The following attempts keep corpus HEAD
`215f2eac74fe5372d53884e41f284a139668bea5`, tree
`35dc674570038ab7d472575b4bc2213239735482`, clean through their guards.
The annotation inventory and eligibility table remain unchanged. The 986 and
1,065 views and their earlier raw evidence remain unchanged too.

`collection-plan/site-classification.tsv` covers all 79 proposed collection sites
by original inventory ID, path, line, binding and source-specific reason. The
final split retains 40 ascriptions and two producer-dependent sites, and removes
37 candidates. The 40 comprise 25 List element-shape contexts and 15 plain
Null/value joins without an existing Optional witness. All retained sites stay
in the eligible denominator. The 37 comprise 29 List contributions, six IF joins
with an existing Optional witness, the supported Path/RelPath contribution at
2963, and the typed selected-setting contribution at 6371. The latter sites
receive joint checker evidence, without a separate per-site repair claim.

| Archive | Candidate | Actual ordinary result | Native result |
|---|---:|---|---|
| `048-1024-red/` | 1,024 | Fresh original 11 roots pass. Reduced XSH exits 2 with four diagnostics; Laputa passes. | Not run |
| `048-1023-check/` | 1,023 | Reduced ten XSH roots and one Laputa root exit 0 with lower-stage summaries and no diagnostics. Original baseline is explicitly reused. | Separate attempt below |
| `048-native-original-24-red/` | 1,023 | Prior checker result retained | Original: 15 pass, 9 fail, 0 skip. Reduced: **not run**. |

The 1,024 view has digest
`27ba0cad59b994b374fa39eff77d1bb5c96467a98c3986b713646a705134491e`.
Site 2285, `monitor_batteries`, contains nested plain Bool/Null IF expressions
for `present` and `online`. The first two diagnostics reject those joins without
the original MonitorBattery optional-field context. The other two report the
resulting List field and enclosing record mismatch. Root explicitly retains
2285 as the fortieth ascription in the separate 1,023 view. The failed 1,024 view
and its exact four-cause mapping remain preserved.

The 1,023 candidate removes 494 locals and 529 internal annotations. Its
14,287-entry digest is
`ea2d5b45565deaad981b00e32b5b9b1c1b860d752c438d7280bf04bfd6c45d2f`.
All 149 mutable Map annotations, the 40 ascriptions, the two deferred sites and
eight other retained locals remain, totaling 199 eligible local retentions.
The candidate receives check/lowering evidence only. No accepted removal or
runtime credit follows from this archive.

The reused original baseline is the fresh 048 run archived in
`collection-plan/048-1024-red/original/`. The actual receipt names scratch attempt
`collection-048-check-20261017T083146Z-7366`. The 1,023 runner hashes its six
original output/status files and six source/product/view guard files before and
after the reduced run. Their identity digest is
`03e5cb8b48f0049780a3f8abb6618f343eb78a941c2a542e94c5ef0b887a4d3a`.
The receipt says `REUSED original 11-root baseline`; it does not claim a new
original execution during the 1,023 attempt.

Both checks use compiler-built source
`0481479e7604ae84910d20432288fc84ccceff63`, tree
`f57a3b654749e6fbc1558671e977b800a342ae8e`. The physical verification products are:

| Product | SHA-256 |
|---|---|
| xsh | `c0db1965e71060448de92bc5c2f2cae370f2a593c5423ff6dfbeea960b82df6f` |
| xsht | `75911429de6c09a3f25bb5d2faaa70c2b89eae64affa8a924bacb650f4b194f8` |
| helper | `5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d` |

The native run pins clean source
`bc96e556f9d21306767416e59f6b657bd4667268`, tree
`fd4ecd7e53081d6c4165844ed4255fdc0a792dc4`, and those same physical 048 products.
Its source guard proves that the only tracked difference from 048 is
`tests/xsh/local-inference.xsh`. Rust and every other build input are byte-identical.
The changed test text is separate from the frozen program views.

The native runner intends 24 original and 24 reduced exact selections. All
24 original selectors run. Fifteen pass. Nine collector witnesses fail with
`unknown captured name report`, at exported `SystemReportLiveCollector` calls
loaded through `module.load`. Each failed invocation selects one test and reports
one failure, with no skip. The original-view container exits nonzero, so the
runner stops before creating or executing a reduced-view group. No reduced
runtime status or output is fabricated. This failure occurs in the annotated
original view and prevents paired qualification.

`048-native-original-24-red/witness-coverage.tsv` maps the proposed witnesses to
all 37 additional sites and names their assertions. The final companion fixture
lives outside both frozen views in the archived `harness/` directory. Its guarded
config discovers `/harness` and resolves imports through `/views/xsh` and
`/views/laputa`; no main checkout is mounted. It calls the actual view export
`compare_block_queue_sources` with a nonempty unexpected candidate and empty
before/after lists. It asserts `unexpected_names == ["new-device"]`, candidate
count one, matched count zero and an inexact comparison. That original-view
companion passes. The reduced-view companion does not run.

The actual native runner SHA-256 is
`2eab7b0da445fb57e5bc05fae170bacc2b4a5803e6e595e71ee7218f8e39b068`.
All literal selector, fixture, config, coverage and digest-helper pins remain in
that runner and its before/after guard outputs. Both check runners and the
native runner retain bounded deadlines, source/product/view guards and exact
owned-container cleanup. The native run uses four CPU quota, affinity 12–13,
8 GiB memory, no extra swap, no network and UID 1000 in pinned image 3b8b013.
The original native lock inode 62012470 is released. All five native guard pairs
match, the owned original container is absent, and the wrapper exits 1. No new
native execution or retry is included in this archive.

Every newly copied raw file and actual runner was compared byte-for-byte with
its scratch original. The module owner owns the captured-name repair. No
annotation restoration, algorithm edit, runtime inference or denominator change
is used to bypass this failure.

## Module-capture successor

`collection-plan/a4df-native-48/` records the successful successor to the failed
original-view capture attempt. All 24 original and 24 reduced selectors execute.
Each invocation selects one test and reports one pass, zero failures and zero
skips. The wrapper exits 0 and reports 48 passes. The standalone nonempty
unexpected-name fixture passes in both views.

The compiler is clean source `a4dfb63433d6421113398eb75ff99427002c1058`, tree
`9e9408fa2e69af16af1334373d5bfbbb2368faac`. This compiler includes the dynamic
module-capture repair. Its physical verification products are xsh
`dace3a2402a1854fa9a5699ed818e05a68a637fef13eef657c943b6465829696`,
xsht `f064e7d09d9e62e8abeb24d5afce2c280c96d746015850a7b200281558c9c0c5`,
and helper `5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d`.
The successor runner removes the obsolete bc96-to-048 identical-input claim.
Its SHA-256 is `297149a7ebb0a6b52be5108d9bce6ba76238c1add7998d849e086e76a8cdf003`.

Corpus guard HEAD is `fb3eef4a4163ba334905ddd8ae8c9b687f0d3aaa`, tree
`daecee5a15344231472691fa5ce1f2d1e0612ec7`. The original e342 and reduced ea2d
14,287-entry view digests are unchanged. The same 24 selectors, harness fixture,
harness config and 37-site coverage mapping retain their earlier hashes.
Their exact authorities are archived with the previous attempt and checked by
both actual runners. No frozen program source or annotation changes between the
failed and successful runtime attempts.

The successor retains four CPU quota, affinity 12–13, 8 GiB memory, no extra swap,
no network, UID 1000 and the same pinned container. Every native selector keeps
the 120-second deadline. All five source, corpus, product, view and lock guard
pairs match before and after. Both exact owned containers are absent and the
original native lock inode 62012470 is released. The raw attempt is
`native-module-20261017T090957Z-8101`. All 130 copied files, including its actual
runner, match the scratch originals byte-for-byte.

The previous original 15-pass/9-failure attempt remains unchanged. Its reduced
group was not run. The successor supplies the first complete paired runtime
result for the 1,023 candidate. Its ordinary 11-root checker proof remains bound
to source 048 as recorded above; this runtime result is bound to source a4df.
These bounded results do not advance accepted removal credit or replace broader
successor acceptance. The original denominators and unmet targets remain.
