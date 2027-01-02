# XSH-483: Proof-carrying prepared images (trust cached verification without weakening memory safety)

**Status:** Accepted (2026-12-14: verification still dominates warm hits, which meets the condition `docs/roadmap.md` set for the structural-always, semantic-trusted split) · **Area:** prepared cache, IR verifier · **Base:** xsh master `268c95678` (line references are to this revision)

## Problem

A warm prepared-cache hit still decodes the image and then runs the whole `FullVerifier` again. That covers both the structural checks and every semantic proof (`src/runtime/eval/indexed/full/program_image.rs:2511-2515`, `:2517-2531`; called from `src/runner.rs:848,857` and `src/runtime/eval/lowered_run/units.rs:294`, `lowered_run.rs:1681`).

buildlib's campaign (buildlib PR #107, `benchmarks/README.md` lines 214-218) puts about 60% of warm-hit CPU in verification and its allocations. With xsh#250 and xsh#257 applied, XSH is still about 1.8-2.2x mise on `ready-one` and the readiness graphs, and `cache-key` takes 9.3 ms. The targets are 0.5x mise on warm resolution and single checks, and a `cache-key` under 5 ms.

### Measured breakdown (this RFC)

Setup: instrumented verification build of `268c95678` on macOS arm64, with timers around `decode_image` and the phases of `verify_with_contexts`. Values are medians of 25 warm hits; wall and CPU come from `hyperfine`, 40 runs.

| Entry | Image | Instrs / fns | Decode | Full verify | Verify phases: prelude / function walk / drivers / scheme+producer proofs / marks | Warm CPU (user) | Off CPU | Empty-script CPU |
|---|---|---|---|---|---|---|---|---|
| buildlib `buildlib.xsh` (usage path) | 343 KB | 4,109 / 58 | 1.4-1.6 ms | 4.4-6.6 ms | 0.3 / 1.6-1.9 / 0.15 / 2.1-3.4 / 0.02 ms | 13.2 ms (8.8) | 29.1 ms | 5.9 ms |
| `use tool_cache` + print | 187 KB | 2,054 / 38 | 1.4 ms | 3.1 ms | 0.2 / 1.2 / 0.08 / 1.5 / 0.02 ms | 9.9 ms (6.3) | 18.5 ms | 5.9 ms |

- Decode plus verify accounts for roughly 80-100% of the CPU a warm hit spends above an empty script.
- Verify alone is 60-80% of that, which agrees with buildlib's sampled profile.
- The marks table that execution needs costs only 0.02 ms to derive. Its expensive part is the per-function walk that produces the in-place proof.

## What execution consumes from the verifier

The verifier produces one table that execution reads: `FullStore::in_place: OnceLock<InstructionMarks>` (`full.rs:1164`). It is installed at `full.rs:23038-23046` and contains:

- the per-instruction in-place bitset (`ProofMarks.in_place`, `full.rs:804-814`);
- `ImmediateRows` (`immediate_rows`, `full.rs:869-951`);
- field spellings, which can be recomputed from the store (`PreparedFieldSpellings::collect`, `full.rs:982-993`).

Readers are at `full.rs:8175`, `8226`, `8518-8565`. Several of them `.expect("an admitted block has installed rows")`, which is the crash the buildlib skip-verification experiment hit.

Every other derived table is built lazily at run time and does not depend on the verifier: `scalar_calls`, `fast_pattern_ifs` (`scalar_calls.rs:2553-2585`), `external_scopes` (`full.rs:2406`), `headers`, `identities` and `link_names`.

Memory safety depends on structural invariants only:

- `payload_unchecked`, `verified_string` (UTF-8 and bounds) and `verified_span` (`full.rs:1402-1500`);
- unchecked tag, data, pattern and block reads (`full.rs:8617-8621`, `8658-8664`, `8718-8733`, `9376-9392`, `9454-9461`);
- `FullCursor::raw` reading past a payload (`full.rs:8801-8803`);
- `IrBlockId::from_raw(..).unwrap_unchecked()` and the unchecked span and string reads (`decode.rs:94-101`, `303`, `438`).

The immediate-row consumers use checked indexing (for example `immediate_arm`, `full.rs:8544-8549`). A wrong row therefore panics or misroutes; it cannot cause undefined behavior (UB).

## Existing trust model

- **Cache key:**
  - The key binds the runtime identity: ELF build-id, an executable BLAKE3 memoized by a stat stamp, or the Mach-O UUID (`prepared_cache.rs:656-760`).
  - It also binds operand paths, module roots, the entry scope and the source digests (`:107-134`), and the closure manifest plus every closure digest (`:473-490`). Unit keys are built at `:98-105`.
  - The image itself repeats the source digests and is refused if they differ (`program_image.rs:2470-2474`, magic `XSHIMG07`/`XSHMOD07`).
- **Integrity:** each file is `header || payload || BLAKE3(payload)`. The header carries a magic, the identity, the key, a tag and the length (`prepared_cache.rs:525-546`); readers compare it with the header they expect. The seal is unkeyed BLAKE3 of the payload, so the image digest a proof binds is already established by the seal and a trusted hit hashes the image once.
- **Permissions:**
  - The directory must be owned by the effective user ID with mode `& 077 == 0` (`:147-155`).
  - Each file must be a regular file opened `O_NOFOLLOW`, owned by the effective user ID, not group- or other-writable, with `nlink == 1`, and at most 64 MiB (`:165-185`).
  - Writes go to a temp file opened `O_EXCL`, mode 0600, then are renamed into place (`:192-218`).
- **Stated boundary** (`docs/ARCHITECTURE.md:1470-1476`): the owner and mode checks stop substitution, and verification does not. A substituted image "can still run a different valid program". TODO tickets XSH-313 and XSH-388 (since closed for this reason) and the item at TODO.md:323 already classify verified-but-forged images as "outside the cache trust boundary".

## Constraints

1. Memory safety must not depend on cache contents. Any image, forged or buggy, must never reach UB.
2. "Verification gates execution" (`ARCHITECTURE.md:5-7`): no unproven code may run, and a refused hit must become a miss before any observable work.
3. Cold, miss and cache-off costs must not regress beyond noise.
4. Entries from another build, image format or proof format must never be used.
5. This is a reversal of `roadmap.md:189`, which keeps full verification on hits. That entry allows revisiting it only "if verification still dominates", and then only as a structural-always / semantic-trusted split. The measurements above show it still dominates.

## Threat model

| Actor or cause | Can write the cache? | Can write the sources? | Today's defense | What re-verification adds |
|---|---|---|---|---|
| Same user, malicious code | yes | yes | none, out of scope: it can edit sources or `~/.profile` | nothing; it can substitute any *valid* malicious program |
| Other local users | no (dir 0700, owner checks) | usually no | permission checks | nothing |
| root, NFS-root on a shared home | yes | yes | out of scope | memory safety against crafted images |
| Restored CI cache, synced or copied home | yes, as the same user ID | n/a | key binds build identity | memory safety against crafted images |
| Random corruption, truncation, bit flips | n/a | n/a | BLAKE3 seal plus header length | nothing (already refused as `Unread::Refused`) |
| Version skew | n/a | n/a | runtime identity in key and header, image magic | nothing, unless the identity collides (fixed build-id) |
| Encoder/decoder asymmetry, compiler bug | n/a | n/a | **full verify of `decode(bytes)` on every hit** | this is its real remaining job |
| Verifier non-determinism | n/a | n/a | none | none (both runs agree or disagree arbitrarily) |

Re-verifying on every hit therefore protects against two things: UB from crafted or buggy images, and encoder/decoder asymmetry. The design must keep both protections without paying for semantic proofs on every launch.

## Options

### (a) Persist the verifier output and skip verification on a hit

The proof is guarded by a digest binding the source digests, the build ID and the verifier version.

- **Threat result:** the binding already exists (key plus identity); only a proof-format version is new. Skipping *all* verification puts the `unsafe` sites in the trust of the cache bytes. An encoder bug, an identity collision or an NFS/CI-restored entry becomes UB, which is exactly why `roadmap.md:189` rejected it.
- **Failure modes:** UB on crafted or buggy images; asymmetry bugs go silent.
- **Speedup:** the largest possible, removing 4.4-6.6 ms of the roughly 7.3 ms of load CPU on `buildlib.xsh`.
- **Size:** S (proof codec plus install, about 300 lines).
- **Verdict:** rejected as stated; adopted below in split form.

### (b) Keyed MAC with a per-user secret

- **Threat result:** a MAC defeats nobody who can already write the cache under the current checks, because the same user ID can read the key. It only helps against cross-host copies (CI restores, home sync) when the key is not copied with them, and then those restores become useless. It says "a holder of the key wrote this", not "this decodes to a verified program", so encoder asymmetry remains. It does not by itself justify skipping verification.
- **Failure modes:** key-file races and permissions, key loss (benign: all misses), a false sense of security.
- **Speedup:** none. Keyed BLAKE3 costs the same as the current seal.
- **Size:** S.
- **Verdict:** not required. It is optional hardening of the substitution boundary that already exists, and is listed as an open question.

### (c) Keep verification, make it cheaper

- **Allocation and arena work** in `VerificationTables`/`MaterializedTypes` and `verify_schemes` (1.5-3.4 ms here): a plausible 20-40% of verify (estimate). It also helps cold preparation, where verify is 11.6-15% (`roadmap.md:115`, `:958`). It cannot reach the targets alone.
- **Lazy per-function verification at first call:** violates constraint 2, because a failure after side effects cannot become a miss. Producer, scheme and link proofs are whole-program (`full.rs:22134-23048`).
- **Incremental per-function proof caching:** carries the same trust as (a), with more machinery.
- **Size:** M for the allocation work.
- **Verdict:** keep as a complementary stage.

### (d) Do nothing

The buildlib gates 1, 2, 3 and 5 stay unmet. XSH stays about 1.8-2.2x mise on readiness, and hits keep paying 60-80% of load CPU for proofs that are deterministic in (bytes, build, sources).

## Recommendation: (a) in split form

**Structural verification always runs; the semantic proof is persisted once and trusted.**

1. **Structural verifier, every hit (memory safety).**
   - Add `FullVerifier::verify_structure`, a linear walk that re-establishes every invariant an `unsafe` site cites. That covers:
     - column lengths;
     - `data` ranges inside `extra`;
     - payload width against the tag's shape;
     - block ids being non-zero, in bounds, of the expected kind and owner;
     - instruction ids inside the owner's range;
     - string ids, string ranges and UTF-8 of the string pool;
     - location ids, source ids and span bounds;
     - pattern and stage ids.
   - Drive the walk from the existing declarative shape table: `payload_shape()`/`PayloadShape`/`WordRole` (`schema.rs:359,653,2078`; `full.rs:63032-63048`). The image decoder already walks it for symbol positions (`program_image/shapes.rs:356,387`), so new tags cannot silently escape.
   - Acceptance budget: at most 10% of today's full-verify instructions on the same image.
2. **Proof section, verified once (semantics).**
   - Append `ProofTables { in_place bitset, ImmediateRows }` with its own magic and `PROOF_FORMAT_VERSION`, plus the BLAKE3 of the image payload it proves. It goes in a sealed file of its own beside the image.
   - Field spellings are recomputed, not stored.
3. **Proof provenance: promote on first hit.**
   - The store path is unchanged, so cold cost is unchanged. It writes the image without a proof.
   - The first hit runs today's full verify on `decode(bytes)`. On success it atomically stores the proof derived from that exact decoded program. That removes the encoder-asymmetry risk, because the proof is of the bytes that later hits decode.
   - Later hits run: unseal, decode, `verify_structure`, decode the proof, bounds-check the proof against the store (lengths, row and block indices, slot < slot_count, string ranges in the pool), then install it with `in_place.set`.
   - A proof that fails these checks falls back to full verify, not to running.
4. **Trust conditions.**
   - The proof is honored only when the entry passed the existing directory and file checks.
   - Bind `PROOF_FORMAT_VERSION` and a compile-time source fingerprint (git commit + dirty flag, from `build.rs`) into proof-bearing entries, as a guard against toolchains that stamp a fixed build-id.
   - `XSH_PREPARED_CACHE_VERIFY=full` forces today's behavior.
   - `XSH_PREPARED_CACHE_ORACLE=1` re-derives the proof and asserts it equals the persisted one.
5. **Type-state.** Make execution accept only a program carrying a `Verified` token that can be minted only by the builder, by full verify, or by structural verify plus a bound proof. A future path then cannot run an unproven program by mistake.
6. **Documentation.** Amend `ARCHITECTURE.md:1470-1476` to say:
   - structural verification guarantees memory safety on every hit;
   - semantic invariants are proven once per (image bytes, build) and trusted from an owner-only cache;
   - a cache writer can make a hit violate semantic invariants (panic or misbehave in safe Rust), which grants no capability beyond the substitution it already has.

### Expected speedup

Grounded in the measurements above; to be confirmed on Linux dist builds.

- **`buildlib.xsh` warm hit:** saves about 3.9-6.1 ms. Verify is replaced by roughly 0.5 ms of structural walk plus proof install. CPU drops from 13.2 to about 7-9 ms, and load-attributable CPU from about 7.3 to about 2.5-3 ms (roughly 2.5x).
- **Linux `ready-one`** (13.3 ms with #250 and #257): estimated 7.5-9 ms, about 1.0-1.2x mise.
- **`cache-key`** (9.3 ms): estimated 5-6 ms.
- **What remains:** this reaches parity, not 0.5x. The next levers are decode (1.4-1.6 ms, about 20% of load: lazy or zero-copy image sections), the closure source read and digest on each hit, and option (c).

## Plan

| Stage | Content | Size | Exit gate |
|---|---|---|---|
| 0 | Phase counters (decode / structural / proof / full verify) in profile and receipt; receipt `entry.proof: none\|promoted\|trusted\|refused` (`prepared_cache/receipt.rs`) | S | Rows labelled by actual path |
| 1 | `verify_structure` from the shape table; audit mapping every `SAFETY:` comment in `src/runtime/eval` to a structural check (CI lint); run it before full verify on today's path (no behavior change) | M (~800 lines plus tests) | Fuzz/ASan corpus clean; ≤10% of full-verify instructions |
| 2 | Proof codec, bounds validation, promote-on-first-hit, trusted install for entry images; `PROOF_FORMAT_VERSION` and source fingerprint; force-full and oracle env vars; type-state token | M (~600 lines) | Tests below; Linux measurement |
| 3 | The same for `module.load` and unit images (`load_module_image`) | S-M | Module/unit oracle sweeps cold and warm |
| 4 | Option (c) allocation work in the verifier (helps cold and first hit) | M | Cold and first-hit instructions down |
| 5 | Decode cost: lazy or zero-copy sections | M-L | Separate RFC if needed |

Native Linux musl proof is required. macOS arm64 qualification stays pending until the owner's laptop is connected.

## Tests that prove it safe

1. **Corruption (every entry kind: whole, command-N, cli, module, unit, provisional and promoted).** Flip every bit in sampled windows of the header, image, proof and checksum; truncate at 64 cut points; append bytes; empty file. Each must be `Refused`, with identical stdout, stderr and status: a damaged image falls back to fresh preparation (receipt `rejected`), a damaged proof to the full verifier (receipt `refused`).
2. **Re-sealed structural forgeries** (simulating an attacker or an encoder bug). Mutate ids, ranges, payload widths, string-pool UTF-8, zero block ids, location ids. `verify_structure` must refuse every one.
   - Property test: for every mutation it *accepts*, running all runtime decoders in checked mode (`verified: false`) over every owner must never hit a bounds or shape error, i.e. every unchecked access would have been in bounds.
   - Run the fuzz target under ASan, and the small fixture set under Miri.
3. **Re-sealed proof forgeries.**
   - Out-of-bounds rows, blocks, slots or string ranges, or a length mismatch, must fall back to full verify.
   - In-bounds but wrong proofs must produce no UB under ASan. Document that a panic or misroute is the accepted outcome there.
4. **Cross-version.**
   - Run two binaries with different build-ids or UUIDs, including a copied binary with a patched note: entries are never shared.
   - Bumping `PROOF_FORMAT_VERSION` downgrades promoted entries to full verify.
   - A fixture cache written by release N-1 is a miss on N.
   - Same build-id with a different source fingerprint: the proof is ignored.
5. **Determinism.** Full verify of `decode(bytes)` in separate processes under different env, cwd, locale and `XSH_*` settings gives byte-identical proofs. With the oracle on, persisted proof equals re-derived proof across the lib suite, cache integration tests, native sweeps, the Laputa catalog and plan, and the buildlib suites, cold and warm.
6. **Differential.** Full suites run cache off, warm forced-full, and warm-trusted with identical outputs.
7. **Permissions and races.**
   - The existing refusals still hold: writable directory, hard link, symlink, foreign owner.
   - N concurrent first hits promote one entry to a valid, single-inode file.
   - A crash between temp write and rename leaves the provisional entry usable.

## Measurement plan

- **Instruction counts:** Linux x86-64 musl dist builds of master and candidate; `perf stat -e instructions:u`, interleaved, median of 20, receipt-validated. Rows:
  - `buildlib.xsh` usage path;
  - the `tool_cache` import script;
  - buildlib campaign rows `ready-one`, `cache-key`, `toolset-resolve`, `ready-chain-16` and `ready-layered-j1`;
  - Laputa catalog and plan.
- **States per row:** off, cold, first hit (promotion), trusted hit.
- **Acceptance:**
  - trusted-hit instructions on `buildlib.xsh` at most 45% of the current warm hit;
  - structural pass at most 10% of full verify;
  - cold and off within ±0.3%;
  - first hit within +3% (one extra write). Measured when that write repeated the image, +5.6% on `buildlib.xsh` (47.26M to 49.93M `instructions:u`), +5.3% on the `tool_cache` import and +6.3% on `core/awk.xsh`: about 3.6 points of structural pass and 2.2 points of proof encoding and rewrite. Accepted 2026-12-14 as a one-time cost per entry, because trusted hits then run at 31.9% (`buildlib.xsh`), 38.8% and 30.8% of today's warm hit; promote on first hit stays.
- **End to end:** buildlib `make campaign` gates 1, 2, 3 and 5 with paired ratios and 95% CIs, against master with #250 and #257. Report honestly whether parity or 0.5x is reached.

## Implementation notes (stages 0-3)

- **Source fingerprint.** A proof binds the BLAKE3 of the running executable, memoized by the executable's stat stamp in the cache directory, instead of a git commit and dirty flag from `build.rs`. It tells two dirty builds of one commit apart and needs no build script. Only Linux computes it today; other platforms keep the full verifier on every hit until their qualification.
- **File layout.** The image `KEY.TAG.xshprep` and its proof `KEY.proof-TAG.xshprep` are sealed files whose headers bind the build identity, the key and their own tag. Eviction removes a proof before its image. The proof section is `XSHPRF01 || PROOF_FORMAT_VERSION || executable fingerprint || BLAKE3(image payload) || symbol table || in-place marks || ImmediateRows`; the image's seal digest is that same `BLAKE3(image payload)`.
- **Refusal.** A proof file that is torn, unsafe or another entry's, a proof of another format, executable or image, or one that names an index outside the program, makes the hit run the full verifier, and the receipt says `refused`. The hit stores the proof it derived, except over a proof of another format or executable: two executables with one ELF build-id and different bytes (stripped or re-signed copies) share entries, and would otherwise replace each other's proofs on every alternating hit. A hit that cannot write the proof it derived reports `promote_failed`.
- **Bounds.** The proof check bounds every slot by the largest slot count of any function or driver step, not by the slot count of the function that owns the row; a slot past its own frame reaches only a checked read. Immediate operand and row references are checked as depth-bounded forests before installation. These checks bound the immediate tables; they do not re-prove the semantics of a trusted owner-local image.
- **Type-state.** Installing a prepared image accepts only a `VerifiedProgram`, which only `FullVerifier::verify_image` (structure, then full verify) or `FullVerifier::trust_image` (structure, then a bounds-checked proof) mint. Programs the builder installs directly still pass as `FullProgram`.
- **Module and unit images.** Their proofs name sources through the image's module layout, as the image does, so a proof stays valid wherever the workspace loaded the modules. A hit promotes an image only after its links and interface were accepted. Links are installed by comparing contracts on every load, trusted or not. The receipt's `phases` say what ran: a trusted hit counts in `proof` and not in `full`.
- **Entry driver.** The comparison of the script driver and the command line with the parsed entry source runs in the hit that derives the proof, before the proof is stored. It is a function of the image bytes, which hold the source's digest, so a trusted hit skips it and never parses the entry.
- **Settings.** `XSH_PREPARED_CACHE_VERIFY` set to any non-empty value, `full` included, keeps the full verifier. `XSH_PREPARED_CACHE_ORACLE=1` compares a trusted proof with the full verifier's and round-trips a derived one, panicking on a difference.
- **Per-function preparation.** A decoded image carries no in-process preparation tables beyond the verified rows. Function identities resolve lazily from the image's spellings without interning every function name, and materialized semantic types reuse a child type already built by another parent while charging the same materialization work and nesting limit. First calls still decode headers, scalar body plans, static call sites and leaf rows; that part stays per-process work (XSH-734).

## Open questions

1. Resolved (2026-12-14): promote on first hit, so the cold store path and its cost stay as they are. Round-trip verification at store time would add about 20% miss CPU here for a first hit that is already fast.
2. Restoring an XSH cache from an untrusted CI cache is equivalent to running its code today. Should we document that, or add the per-host MAC from (b) and accept that cross-job warm caches stop working?
3. Does any `unsafe` outside `indexed/full` assume a semantic fact? The audit in stage 1 must classify each `unsafe` in `src/runtime/eval`; `lowered_ops.rs:193-217` relies on run-time UTF-8, which looks fine.
4. Can the verifier be made provably order-independent (no `RandomState` iteration affecting the result or the marks)?
5. Should the source fingerprint replace or supplement the build-id in the identity for all entries, not just proof-bearing ones?
6. Resolved (stage 3): the module and unit warm-hit derivations (`derived_ground_contract`) need no extra binding. They read the program's signature, ground schemas and schema identities, which are image bytes the proof binds by BLAKE3, and the parsed source, which every hit reads again. None of them reads the proof tables.
