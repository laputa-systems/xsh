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

The report records executable and adapter hashes, fixture and compressed-stream identities, the selected levels, frame settings, output bytes, first/warm timings and dedicated RSS. A failed command, oracle or readiness check leaves the run without a completion record. The [adapter contracts](OPERATIONS.md) describe framing, checksums, publication and supported modes. Brotli has no production XSH operation in this family.

Render the per-file results table with `python3 -B -m dev.performance.compression.report "$RESULT"`. Absolute startup and throughput from different architectures require separate windows.

An isolated `xsh-archive` experiment moved the existing 64 KiB buffer before the encoder. Five paired runs on three published trees showed no repeatable CPU-time improvement. The change altered the PM fingerprint fixture and increased its compressed output by one byte, so we rejected it; the evidence bundle is preserved in the commit body.
