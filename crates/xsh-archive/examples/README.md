# Measure gzip and zstd inside xsh-archive

Build the example in the same target and profile as the product you are studying.

```sh
cargo build --locked --target x86_64-unknown-linux-musl --profile dist \
  -p xsh-archive --example archive_codec_probe
PROBE="$PWD/target/x86_64-unknown-linux-musl/dist/examples/archive_codec_probe"
```

Build the independent [ruzstd CLI](https://github.com/laputa-systems/zstd-rs/tree/7745aae11de4d50b66d99e2a4a21e7e9c1e26aa0) with `cargo build --locked --release -p ruzstd-cli`. Set `RUZSTD` to that executable. Set `LAPUTA` to the Laputa checkout and `WINDOW_LOCK` to the performance suite's lock. Choose a physical core in `CPU` for the archive probes. GNU gzip decodes every gzip output independently. Launch the driver with the host affinity available to readiness checks. Use a fresh directory in `RESULT`.

```sh
xsh dev/performance/compression/backend.xsh -- \
  --xsh "$PWD" --laputa "$LAPUTA" --probe "$PROBE" --ruzstd "$RUZSTD" --gzip "$(command -v gzip)" \
  --cpu "$CPU" --lock "$WINDOW_LOCK" --out "$RESULT" \
  > "$RESULT.jsonl"
```

Add `--smoke` to check functionality on two fixtures without the timing lock. Treat any timed run with a nonzero readiness status as diagnostic.

For each row, read `setup_ns` and `first_ns` together for the first operation. Read `warm_ns` for subsequent operations. Compare `raw-fresh` with `raw-reused` to measure reset of the same codec context. Compare `archive` with `archive-buffered` to measure streaming through the file path's buffer sizes. The latter leaves file I/O and publication outside the sample.

Read `retained_context_bytes` in setup, first, then last warm order. A null entry means the adapter has no measurement for that phase. Use `adapter_io_buffer_bytes` for the caller's I/O buffers and `sink_copy_bytes_per_iter` for bytes copied to the retained result. These fields exclude allocations inside the codec.

Both readiness checks returned 75 for the December 4 diagnostic. Restore the 795 rows, build provenance and exact input and product digests with the following command.

```sh
git log -1 --format=%b --grep='^ARCHIVE-BACKEND-RAW-GZIP-BASE64$' |
  awk 'body {print} /^ARCHIVE-BACKEND-RAW-GZIP-BASE64$/ {body=1}' |
  base64 -d | gzip -dc > archive-backend.jsonl
```
