# Gzip and zstd on systems data

Run this family on a single native host using the shipping XSH and Bun products. It shares the performance window lock with the core suite. Use the paired public scripting operations for product comparisons. The archive example measures the underlying Rust library separately.

The corpus uses immutable Git objects from XSH `b3f867c5d1bee4fd56599150f6a4164b7f6e62e4` and Laputa `caabb6706ebb6b4e6646dcb9de126de28f4865ca`. [The manifest](corpus.json) pins each uncompressed length and SHA-256. The three tuning files cover a tiny real recipe, approximately one MiB of generated JSON and log lines, and the first eight MiB of the unpacked Mesa Venus generated tar. Two held-out files cover a tar containing XSH and Laputa source, metadata, PNG and PDF entries, and an already-compressed Mesa source bundle. All files are local during a measurement.

For each codec and product, select one explicit level using the **sum of fresh stdin/stdout median wall times over the three tuning files**. Each file must fit within 105% of its reference compressed size, rounded up, plus 32 bytes. Reference sizes come from Python gzip at level 6, mtime zero, and the system zstd CLI at level 3 with checksum and one compression thread. If no measured level meets every budget, report that outcome. Freeze the choice before evaluating the two held-out files. Report bytes and budget failures per file. This selection rule applies to this corpus.

Use the independent [fleet ruzstd implementation](https://github.com/laputa-systems/zstd-rs/tree/7745aae11de4d50b66d99e2a4a21e7e9c1e26aa0) for both zstd validation and independent frozen streams. Build its existing CLI at that revision with `cargo build --locked --release -p ruzstd-cli` and point `RUZSTD` to the resulting binary. Its independent encoder uses level 1. Python gzip supplies the gzip reference. Both products decode the identical independent bytes and the bytes from each product's default encoder. The runner independently decodes each distinct compressed output and compares every uncompressed byte, length, header and digest outside the timed interval.

Pass a fresh output directory, a common lock, and the exact binaries and core checkout. Run from the XSH checkout that contains these adapters. Select the CPU from the host's available physical cores. Omit `--measure` for parity only. The measured invocation repeats parity, then runs one warmup, seven alternating fresh-process pairs and three dedicated RSS runs per row. Repeated operations report their first call and every subsequent call separately. The clock starts before process creation and stops after output is drained and the process exits. The timing window requires both host readiness checks to pass.

```sh
python3 -B -m dev.performance.compression.shootout \
  --xsh "$XSH" --xsh-source "$XSH_SOURCE" --xsh-revision "$XSH_REV" --xsh-sha256 "$XSH_SHA" \
  --bun "$BUN" --bun-sha256 "$BUN_SHA" --laputa "$LAPUTA" \
  --ruzstd "$RUZSTD" --zstd "$(command -v zstd)" --cpu "$CPU" \
  --out "$RESULT" --lock "$WINDOW_LOCK" --measure
```

The tiny recipe also runs through fresh and repeated zstd file publication at level 3 to expose short-input setup costs. Both products preserve mode and timestamps, synchronize the file and publish it atomically.

The report records executable and adapter hashes, fixture and compressed-stream identities, the selected levels, frame settings, output bytes, first/warm timings and dedicated RSS. A failed command, oracle or readiness check leaves the run without a completion record. The [adapter contracts](OPERATIONS.md) describe framing, checksums, publication and supported modes. Brotli has no production XSH operation in this family.

Render the per-file results table with `python3 -B -m dev.performance.compression.report "$RESULT"`. Absolute startup and throughput from different architectures require separate windows.

An isolated `xsh-archive` experiment moved the existing 64 KiB buffer before the encoder. Five paired runs on three published trees showed no repeatable CPU-time improvement. The change altered the PM fingerprint fixture and increased its compressed output by one byte. Commit `20be2d0ed` preserves the rejected patch and all samples.

## Measure gzip levels 4 and 5

Use the same binaries, core checkout and corpus to compare the explicit gzip levels 1, 4, 5, 6 and 9. Launch the driver with the host affinity available to readiness checks. Give `--cpu` the physical core for the benchmark children. This run uses the registered streaming cases to select a level for each product, then measures both selected levels and level 6 on the two holdouts.

```sh
python3 -B -m dev.performance.compression.gzip_levels \
  --xsh "$XSH" --xsh-source "$XSH_SOURCE" --xsh-revision "$XSH_REV" --xsh-sha256 "$XSH_SHA" \
  --bun "$BUN" --bun-sha256 "$BUN_SHA" --laputa "$LAPUTA" --cpu "$CPU" \
  --out "$RESULT" --lock "$WINDOW_LOCK"
```

Add `--parity-only` to validate all explicit levels on every fixture without timing. Timed runs start after the full parity pass. A `completion` row qualifies the timings after all samples pass validation and both readiness checks pass.

The archived diagnostic sweep records 339 stream observations and control rows. The 105% reference-size budget plus 32 bytes governs this stream selection. The separate Laputa publication replay allows zero gzip-byte growth over level 6 and records member metadata and the encoding fingerprints. The archived timings have readiness status 75.

Restore both raw ledgers and the publication replay instructions from the commit that introduces this driver.

```sh
REV=$(git log -1 --format=%H --fixed-strings \
  --grep='test(perf): register intermediate gzip levels' -- dev/performance/compression/gzip_levels.py)
test -n "$REV" || exit 1
EVIDENCE=$(mktemp -d)
git show -s --format=%B "$REV" \
  | awk '/^GZIP-LEVEL-EVIDENCE-TAR-GZIP-BASE64$/{copy=1;next}
         /^END-GZIP-LEVEL-EVIDENCE-TAR-GZIP-BASE64$/{copy=0}
         copy' \
  | base64 -d > "$EVIDENCE/gzip-level-evidence.tar.gz"
(
  cd "$EVIDENCE" || exit 1
  printf '%s  %s\n' 8b7db7feda908da6af07add7d050925ba2a405e154988524ffaa2fd6488dac7d gzip-level-evidence.tar.gz \
    | sha256sum -c - && tar -xzf gzip-level-evidence.tar.gz
)
```

## Restore the quiet gzip expansion

Restore the complete December 4 quiet-host ledger, launch command, readiness logs, and per-file report. This run recorded 50 parity cases, 42 warmups and 294 timed observations. Both readiness checks passed.

```sh
REV=$(git log -1 --format=%H --fixed-strings \
  --grep='docs(perf): record the quiet gzip level comparison' -- dev/performance/compression/README.md)
test -n "$REV" || exit 1
EVIDENCE=$(mktemp -d)
git show -s --format=%B "$REV" \
  | awk '/^GZIP-LEVEL-CONFIRMATION-BEGIN$/{copy=1;next}
         /^GZIP-LEVEL-CONFIRMATION-END$/{copy=0}
         copy' \
  | base64 -d > "$EVIDENCE/gzip-level-confirmation.tar.gz"
(
  cd "$EVIDENCE" || exit 1
  printf '%s  %s\n' 18821b928cf6f3be82d6d875926b6972ce510ad364c376bc5fb78a0df70bdd9a gzip-level-confirmation.tar.gz \
    | sha256sum -c - && tar -xzf gzip-level-confirmation.tar.gz
)
```
The busy-host short-input zstd pledge diagnostic, including its probe and raw paired ledgers, is preserved in commit `57ada169b`. Restore it with `git show -s --format=%B 57ada169b | awk '/^BEGIN_ZSTD_SHORT_PLEDGE_TAR_GZ_BASE64$/{copy=1;next} /^END_ZSTD_SHORT_PLEDGE_TAR_GZ_BASE64$/{copy=0} copy' | base64 -d | tar -xz` (the archive excludes duplicate fixture files).

## Restore the full shipping comparisons

The December 4 native Linux x86_64 comparisons include the Bun executable from the pinned release, verified XSH distribution binaries, immutable inputs and independent decode results. Restore the original compression baseline from `f7667fc78`. Restore the final integrated comparison by its commit subject. The final archive also contains every glue sample and a separate shared-backend diagnostic. The public scripting rows report wall time through process exit and output draining.

```sh
mkdir -p .work/tmp/bun-shootout/baseline .work/tmp/bun-shootout/integrated
git show -s --format=%B f7667fc78 |
  awk '/^COMPRESSION_EVIDENCE_BEGIN$/{p=1;next}/^COMPRESSION_EVIDENCE_END$/{p=0}p' |
  base64 -d | tar -xz -C .work/tmp/bun-shootout/baseline
result=$(git log -1 --fixed-strings --format=%H --grep='test(perf): qualify the integrated bun and compression comparisons')
test -n "$result" || exit 1
git show -s --format=%B "$result" |
  awk '/^BUN_SHIPPING_EVIDENCE_BEGIN$/{p=1;next}/^BUN_SHIPPING_EVIDENCE_END$/{p=0}p' |
  base64 -d | tar -xz -C .work/tmp/bun-shootout/integrated
python3 -B -m dev.performance.compression.report .work/tmp/bun-shootout/integrated/codec
cat .work/tmp/bun-shootout/integrated/glue-report.md
```

Each compression row gives its sample count, median and range, compressed bytes, file-specific size budget and median dedicated-process peak RSS. Repeated operations also show the first call and the distribution of warm calls. `backend.jsonl` identifies the library example and its individual allocations and timings. See the [shared archive example](../../../crates/xsh-archive/examples/README.md) and the [glue comparison](../../../bench/consolidation/README.md) to rerun those measurements.

The integrated archive's `short-report.md` gives the seven-pair before/after comparison for short XSH zstd files, including file and stream controls above the cutoff. `orchestration.jsonl` retains the matched warm package build. The primary XSH and profiler comparisons have separate evidence records in the [roadmap](../../../docs/roadmap.md#december-optimization-results).
