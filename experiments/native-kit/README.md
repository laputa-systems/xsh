# Prebuilt native kit proof (not a product)

Registered before implementation or execution. Baseline `1686b0f62c31e0207204fd186e3462ca664cea28` (existing
native-program owner, #1672). This work is confined to this directory and an
explicit, separately reviewed qualification job. No translator, runtime ABI,
release, existing native builder or gate edits.

## Question

Can a revision-bound prebuilt verification-profile XSH runtime and exact existing
translator support a clean, relocated generated-crate-only build of a different,
owned XSH script without Cargo, checkout, registry/cache access, or LLVM
fallback? A warmed Cargo target is not a prebuilt kit. Initial target is
x86_64-unknown-linux-musl, static PIE linked through the current pinned Crabc
recipe, Forge O2 no LTO, production XSH features plus native-lex, no native-tests.
This is not the ordinary distribution build, ABI stability claim, or ratchets
acceptance.

## Inputs and method

- Pin source above; rust-toolchain November 9 2026, actual full rustc identity
  and exact installed toolchain bytes/image, Forge asset tool lock revision
  a64817340a324123b77c432f0c6c04350fe098a2 (backend must actually execute),
  dev/crabc.lock x86_64 row d783a6435c41f0878d7556039c93f2fdb12867ba /
  2000916 bytes / 2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888.
  Exact source Cargo.lock, tool locks, flags, target/profile/features,
  allocator, rustc report, linker, compiler/stdlib/sysroot and Crabc identities
  belong to a producer receipt. Use actual installed tools and chosen linker,
  not a guessed command. Release-profile LTO bitcode is not the kit.
- Producer builds existing native-lex and the normal interpreter, then an
  independently owned minimal generated probe using existing package and
  program.rs. Capture the exact successful rustc argv for the generated target
  via an observational workspace wrapper (no ambient environment dump). Retain
  the actual Cargo JSON artifact receipts, direct externs, target dependency
  closure and link-search paths, pinned entrypoint sources and link trace.
  Do not infer dependency archive names from glob guesses. Reject ambiguous
  or nonrelocatable paths and unfamiliar invocation flags instead of defaulting
  to Cargo. Do not transfer target caches, registry, source checkout or generated probe.
- Producer publishes an externally locked archive (exact size and SHA-256)
  and manifest (relative members, sizes, digests and mode policy; no symlinks,
  duplicate paths, ambiguous paths, or unknown types). Bind explicit expected
  revision and host toolchain identity, and all link inputs, independently of
  the supplied kit's claims. Use Buildlib verified fetch / safe extraction
  in a private stage and deterministic archive helpers where applicable.
- Consumer has the verified toolchain/Crabc bundle and kit, but no checkout,
  original producer directory, Cargo/target/registry cache, or network.
  Produce a distinct owned script using only the existing native-lex package
  command, then replay the recorded argv with strictly validated relocations
  of source, dependency, native search, output and toolchain paths. Exactly
  one generated rustc invocation; no analysis or runtime dependencies compiled
  on consumer. Preserve full image verifier and existing execution ABI.
- Independent expected smoke outputs, status and stderr are checked against the
  same revision interpreter. Require nonzero covered functions, a generated
  native dispatch witness where supported, and static PIE x86_64 ELF, no
  PT_INTERP or DT_NEEDED, actual Crabc CRT/libc evidence in link trace.
- Hold if missing/corrupt archive member, wrong revision/target/toolchain,
  unsupported invocation or link trace, fallback, consumer access to producer
  paths, or observable mismatch. Refuse before publication and keep failed
  receipts; do not weaken the frozen expectations or silently retry.

Proof script source is experimental until independently reviewed and executed on
a provisioned eligible host. Existing 2x ratchets gate applies later to actual
consumer build plus run, cold and unchanged separately, including acquisition
costs borne by the consumer. No performance or shipping claim from this proof,
no automatic artifact release, no source overlap with #1672 owner.

## Frozen proof entry points and required host separation

The reviewed detached scripts are not installed as executables or used by
`cargo dev native`. Run them only after an independent source review. No
default workflow or release gate is changed. The separate opt-in proof workflow must use distinct isolated
producer and consumer containers, both from the exact independently pinned
host toolchain envelope (include image manifest/architecture and actual
Rust/Forge/backend/compiler/linker/Crabc/Buildlib/bootstrap identities).
Record the actual digest rather than entering an unverified string. The
consumer must be **network-disabled**, with only the verified kit/archive,
externally frozen lock + manifest, proof scripts, pinned Buildlib modules and
toolchain envelope visible. Do not mount the producer checkout/target/registry,
Forge/Cargo store, or any host source/credential directory. The producer source
and target absolute paths must not exist in the consumer; the Crabc product
and toolchain may retain their pinned absolute paths in the envelope. Use a
fresh read-only mount of the verified Crabc extraction on both sides. Keep
private scratch disk and memory bounded; check free space before building,
archiving and extracting, and preserve receipts on failure.

- Verify the Crabc download against the predeclared archive SHA/size, extract
  by pinned Buildlib safe extraction into a private staging path, validate
  members and required static product, publish the verified tree as a
  read-only toolchain input. The producer does not assert trust in a directory
  simply because the archive exists; this extraction binding is an external
  mandatory gate.
- The producer uses `dev/libc.xsh` and `dev/targets.xsh` from the **exact
  source checkout**; set the bootstrap's module path to checked-out dev and
  use Buildlib v0.16.1 for the transport. Invoke a verified prebuilt bootstrap
  XSH rather than Cargo bootstrapping XSH. Check the actual scripts with the
  exact pinned toolchain/runtime before any long build.
- `producer.xsh SOURCE WORK CRABC_ROOT CRABC_ARCHIVE PROOF_DIR FORGE BACKEND
  BOOTSTRAP ENVELOPE_SHA256 HOST_LINKER`: exact virgin SOURCE at baseline
  above, work absent (canonical existing parent). All paths absolute, tools
  supplied by the verified envelope. Runtime/translator/interpreter build
  uses existing Cargo/Forge verification profile, no default features,
  explicit native-lex + allocator-bun/net/ssh/tools, target build-std, pinned
  Crabc's actual target/host split and linker; producer-only private Forge
  store, LTO and lazy library code disabled. Build existing runtime once,
  package the separately frozen producer probe (expected 6 LF), and compile
  one generated probe with the observational wrapper. Cargo's successful
  generated receipt and actual generated image/trace are captured before
  `kit.xsh stage`. If a path/flag is refused, archive the exact raw invocation;
  do not silently substitute guessed options or retry a different architecture.
- `transit.xsh pack KIT OUTPUT_ARCHIVE`: deterministic content package and
  checksums. It prints actual archive length/SHA and manifest SHA. The
  externally trusted producer/transport receipt must then freeze that actual
  archive, digest and manifest outside the kit, next to the toolchain envelope.
  This is evidence transport between qualifying jobs, not a release or a
  floating latest pin. Make an ordinary Buildlib sources lock (schema_version
  1, input name e.g. runtime-kit, version = baseline full SHA, target = exact
  triple, size and sha256 as recorded, url = actual approved artifact location).
  No invented URL or unverified archive identity. Separately pin the manifest
  bytes/digest. A consumer never derives its expected values from the archive
  it is verifying. Artifact upload/download and extraction are implemented by the opt-in job, but remain unexecuted until that job qualifies them.
- `transit.xsh unpack SOURCES_LOCK INPUT_NAME ARCHIVE EXTERNAL_MANIFEST
  MANIFEST_SHA256 ENVELOPE_SHA256 OUT`: verify actual downloaded archive
  size/digest via Buildlib locks, validate the independently supplied manifest,
  apply an exact normalized-name allowlist in Buildlib safe_extract, verify all
  extracted bytes/modes and archive again, atomically install the verified
  directory. Buildlib normalizes empty/dot path components before the callback;
  the allowlist is over those normalized names (duplicates, traversal and
  non-regular members refused), not a proof of rejecting alternative raw
  spellings. The producer's deterministic archive format and external lock
  bind the raw bytes. Keep archive and external manifest mounted read-only
  throughout the multi-pass check/extraction, including any negative control.
- `consumer.xsh KIT MANIFEST_SHA256 ENVELOPE_SHA256 PROOF_DIR BOOTSTRAP WORK`
  invokes the existing translator on the distinct smoke (seven steps, expected
  70 LF), then `kit.xsh replay` with the captured and strictly relocated
  compiler invocation. Proof must use the clean consumer environment above,
  include actual link trace, compiler/backend identities, raw status and bytes,
  and independent interpreted/native/dispatch results. The consumer driver
  contains wrong-manifest, wrong-envelope, synthetic wrong-revision, and
  missing-actual-member controls, all must stop before work/target publication.
  The hosted job also tests corrupt archive bytes against the original lock,
  wrong target, and a corrupt single member on an isolated throwaway copy of
  the real kit: no original artifact mutation. These controls and actual
  container separation remain unexecuted until qualification.
  Evidence-only generated crate compile stdout/stderr and link trace do not
  establish the ratchets acceptance or cache reuse route.

## Opt-in hosted execution

The separate `.github/workflows/native-kit-proof.yml` only admits a push to
`research/prebuilt-native-kit-1686b0f6` with the explicit commit-message marker
`[native-kit-proof]`. Do not arm it until independent review approves the
exact proof tree. Do not use a pull_request trigger, release event or default
gate. Producer and consumer are separate jobs on native x86-64 hosts;
source checkout and build live only in the producer container. The consumer
host checks out pinned input locks and the reviewed proof, but neither of
its isolated containers mounts a checkout or producer path. The first
consumer container verifies/extracts the artifact offline; the second mounts
the resulting kit read-only and directly compiles the generated program.
Both consumer containers have no network, no Docker socket, no inherited
credentials, read-only rootfs, empty /root/.cargo, and the actual pinned
toolchain cargo binary masked. They explicitly refuse any visible Cargo on
PATH. No producer registry or runtime build cache is transferred.

Each job independently checks the baseline Dockerfile digest and OCI index,
selects a unique linux/amd64 manifest, verifies raw manifest SHA and matching
image config ID, installs the pinned Buildlib tool asset, checks locked
bootstrap and Crabc download size and SHA, safely extracts Crabc, and hashes
the exact tool/module trees into its independently computed envelope. The
producer outputs the actual archive SHA, length, manifest SHA and envelope
SHA as separate job outputs; the consumer uses these frozen outputs, not
values from the downloaded archive, and rejects a different independently
computed envelope. The artifact is named uniquely by the workflow run and
attempt. No release artifact is published. Raw failed receipts are retained
where available. The GitHub runner hosts only procurement/transport and
container setup; compiled products remain the pinned musl/Crabc environment.

Negative controls check wrong manifest, envelope, revision, target, missing
member, append-corrupted locked archive, and a changed actual member on a
private full copy. The ordinary smoke requires empty stderr and exact 70 LF;
a separate run requires actual `xsh-native-dispatch` naming the `sum` function,
not an inference from aggregate calls. Consumer also verifies the linker
selected by PATH against the captured exact linker identity.

## Verified consumers and remaining gates

[Run 52312971178](https://github.com/laputa-systems/xsh/actions/runs/52312971178)
produced the kit and passed the independent consumer, including the dispatch
witness and the refusal cases above. The artifact belongs to that run. It
has no release lifetime or distribution guarantee.

To repeat the Linux x86-64 ratchets trial, use that run's locked artifact and
the consumer environment in `host-proof.sh`. Check the archive, external
manifest and independently computed envelope before unpacking. Mount the
extracted kit read-only at `/relocated-kit`. Mount only `dev/ratchets.xsh`
and `dev/source_metrics.xsh` from `ed6672896` in a read-only `/program`.
Use a fresh writable `/consumer`. Keep Cargo masked and networking off.

```sh
XSH_MODULE_PATH=/program /opt/xsh/xsh /proof/kit.xsh -- replay \
  /relocated-kit "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" \
  /program/ratchets.xsh /consumer/work /consumer/ratchets
```

Run `check --root TREE --report FILE` on the **whole** source tree. Scanning
just the two source roots misses the path import into `crates/xshi`.
Compare the executable with `/relocated-kit/bin/xsh /program/ratchets.xsh --`
on identical inputs with `XSH_PREPARED_CACHE=off`. Compare both output
streams, exit status and report bytes. Use the ratchet cases in
[`ci_native_program.xsh`](../../dev/ci_native_program.xsh) for failed checks
and the `join_tokens` dispatch witness.

On 2026-12-28 the static PIE compiled 27 of 51 functions. Both programs
agreed on all 11 real metrics, the compact tree and 17 expected failures.
The disk hook in [usr #474](https://github.com/joshuarli/usr/pull/474)
also built from this kit. It compiled 7 of 29 functions.

Keep the interpreted gate in place. The local trial starts with a verified,
extracted kit. Shipping still requires a durable pinned input, invalidation
when either module or the builder/runtime changes, and paired cold and
unchanged-source measurements including all work the gate performs.
