# Compression adapter operations

These adapters expose production codec calls to an external benchmark driver. Launch them from this checkout:

```
XSH dev/performance/compression/xsh/adapter.xsh -- MODE ACTION CODEC LEVEL INPUT OUTPUT [ITERATIONS]
BUN dev/performance/compression/bun/adapter.mjs MODE ACTION CODEC LEVEL INPUT OUTPUT [ITERATIONS]
```

Replace `XSH` and `BUN` with the pinned executables. Modes shared by both adapters are `stream`, `file`, and `repeat-file`. ACTION is `compress` or `decompress`; CODEC is `gzip` or `zstd`. Brotli is unsupported. LEVEL is `default`, `applet-default`, or a decimal level: 1, 4, 5, 6 or 9 for gzip, and 1, 3, 6 or 9 for zstd. LEVEL is validated for decoding, but does not select decompression behavior.

`stream` requires `- -` and transforms standard input to standard output. It writes no measurement text to stdout. For `file`, supply input and output paths. Each call reads the input, creates a temporary file in the output directory, completes the transform, copies the source mode and timestamps, synchronizes the output file and atomically replaces the destination. An error must fail the process and leave the prior destination intact. The adapters reject an input and output that name the same file. Directory synchronization is not included. Bun passes timestamps as floating-point seconds, which may lose sub-microsecond precision; record that metadata difference when it matters. The external process timer includes startup and all setup, transform, finalization and publication work.

`repeat-file` requires a final iteration count from 1 to 10000. Each iteration performs a complete file operation. On success stdout contains zero-based index and elapsed monotonic nanoseconds separated by a tab, one line per iteration. Samples are printed after all iterations. Iteration zero is the first operation in that process; later iterations have a warm process and filesystem state, but do not reuse a codec object. Failure produces no successful sample table. Internal timing excludes process startup and printing. Measure RSS in separate fresh-process runs; the sample array and runtime remain live during repeated measurements.

Bun also offers `buffer-stream`, `buffer-file`, `repeat-buffer-file`, and `repeat-buffer`, using Bun's synchronous whole-buffer API. The first three have the corresponding streaming mode's I/O and publication boundary but materialize input and output. `repeat-buffer` loads the input before timing, times each synchronous codec call, then writes the last result to OUTPUT after timing. It measures a warm process, not retained codec state or file publication. Its output is for external validation and is not atomically published. Whole-buffer memory use scales with input and output size. All modes require successful completion before reporting a sample.

## Effective settings

The XSH adapter invokes `compression.transform` with metadata disabled and overwrite enabled. `default` omits the level argument, exercising its actual default of 6 for both formats. `applet-default` supplies gzip 6 or zstd 3, the defaults selected by the production applet; it does not invoke the applet CLI. Explicit levels are passed through. XSH uses flate2 with zlib-rs for gzip and the zstd library for zstd, enables zstd frame checksums, uses no dictionary, and does not request worker threads. Gzip metadata is omitted. Its streaming buffer is 64 KiB. The encoder does not pledge the zstd source size. Window and codec flush behavior follow the library and chosen level. Decoding retains the production transform's format checks and resource limits.

Bun streaming uses `node:zlib` gzip and zstd streams. Numeric zstd levels and `applet-default` explicitly request a frame checksum; `default` supplies no codec options and preserves Bun's ordinary default, including its checksum policy. Gzip numeric and applet levels use the stream level option; `default` supplies no level. No dictionary, additional flush, worker setting or application-defined decompression output limit is requested. Bun chooses the stream chunk size, window and framing. File and stream encoding do not pledge the source length. Verify actual frame metadata with an independent decoder and retain the pinned Bun version and settings with results; API availability and effective defaults are runtime-dependent.

Bun whole-buffer operations call `Bun.gzipSync`, `Bun.gunzipSync`, `Bun.zstdCompressSync` and `Bun.zstdDecompressSync`. Numeric compression levels are passed where applicable; `default` omits options. This API does not expose a zstd checksum option, so its frame must not be assumed equivalent to the checksummed streaming and XSH cases. Whole-buffer encoding knows the input length; record the emitted frame's content-size field and metadata independently. No dictionary is requested. Exact backend, effective checksum, chunking, window, gzip header fields and flush behavior require verification on the pinned binary.

Use the same frozen compressed input for each decompression comparison. Validate output bytes and frame metadata independently outside timed regions. A failed or truncated decode must fail rather than be counted as a measurement; inspect malformed-input, output-limit and temporary-file behavior for each pinned backend before comparing. The stream endpoint can already have emitted partial output when a decoder fails. Adapter timings are not independently validated correctness or memory measurements.

## Qualification controls

For the comparable file table, use input files with integral-second access and modification timestamps. The adapters preserve these exactly in the pinned-binary controls; higher precision is a separate case because of the Bun timestamp conversion. Record each input's mode and timestamps with its result.

In initial pinned-binary header checks, gzip used mtime zero and no filename in both implementations, but XSH emitted OS byte 255 and Bun emitted OS byte 3. XSH zstd and Bun zstd streaming at explicit or applet-default levels emitted checksum-enabled frames; Bun's unmodified streaming default did not. These describe the checked fixtures and binaries, not a substitute for recording every benchmark frame.

The checked Bun binary reports 1.4.6 and has SHA-256 `206054ba2c4e6ff11261279748d45753454dabcd2bc56d3878c530d4b39557b0`. Its pinned source input is `eb788fcfeac80f6e701a25086672237775e02fe3`; the checked XSH binary is the `0ec743be8` primary-calls candidate. Recheck these properties for any replacement binaries.

Run the streaming decode cleanup regression with `BUN_CODEC_TEST_BINARY=/path/to/bun python3 -m unittest dev.performance.compression.test_cleanup`. It checks malformed and truncated gzip and zstd files, including repeated mode, against an existing destination and requires removal of temporary output.

Both adapters accept `-h` and `--help`; invalid invocation exits 2. Bun handles SIGINT cooperatively: a streaming operation is aborted and its temporary file removed before the process restores the default SIGINT disposition and dies from that signal. Its help describes this behavior and the second-signal escape hatch. Synchronous buffer calls cannot service a signal until the call returns; file publication checks cancellation before rename. SIGKILL cannot run cleanup. XSH's production runtime handles an uncaught SIGINT by unwinding at a cancellation checkpoint and exits with status 3 after cleanup.
