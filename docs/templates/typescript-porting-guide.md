# Porting TypeScript and JavaScript to XSH

Start with a Node script in `scripts/` or `tools/` that coordinates builds,
runs checks, manages files or writes a report. Use the [tour](user-tour.md)
and `xsht api` on the version you plan to ship.

## Pick a slice and keep TypeScript as the reference

1. Pick one invocation. Record its arguments, working directory, environment,
   stdin and starting files. Save stdout and stderr separately, the exit code
   or signal, and the files created, changed or removed. Include ordering if
   another tool consumes the output.
2. Start with a read-only operation or a pure transformation. Put that logic
   in a module. Keep the CLI thin so you can test argument parsing, I/O and
   exit codes separately.
3. Keep the TypeScript entry point runnable until both versions pass the same
   fixtures. Reject unsupported requests before writing anything.

## What not to port

Keep application and browser code, scripts that import application modules,
and tests of TypeScript code in TypeScript. Leave pi integrations with the
native TypeScript SDK.

If an npm library does the work, keep its caller in TypeScript. This includes
bundler configs, dev servers and wrappers around Vite or esbuild,
Playwright automation and Vitest harnesses. The same applies when the work
depends on Effect, `ws`, MCP or agent-host-protocol clients, or the
`typescript` compiler API.

For a script that runs `node_modules/.bin` tools, ask what remains if each
command becomes a fixture. If the script still selects targets, orders jobs
or checks artifacts, port that orchestration. If it only forwards flags,
keep the wrapper.

## Translate the idioms

| In TypeScript or Node | In XSH |
| --- | --- |
| `node:fs`, `node:fs/promises` | For sequential sync calls or consecutive awaits, use `Path` operations such as `file.read_text()?` and `file.write(data)`. Use `write_atomic` for atomic replacement, `tempdir dir { ... }` for scratch space and `defer` for cleanup. Check separately whether reads need to overlap. |
| `node:path`, `node:url`, `new URL("./data", import.meta.url)` | For data next to the defining file, bind `let file = module.path()` and use `file.parent() / "data"` when `file != null`. `module.path()` returns the absolute, symlink-resolved path, or `null` for a non-file source. `process.script_path()` instead gives the entry operand, which can be relative or a symlink. |
| `new URL(text, base)`, `URLSearchParams` | `net.parse_url(text, base)?` parses by the same standard. Compare `origin`, which is `null` where JavaScript has `"null"`, and read query values from `params`. `scheme`, `query` and `fragment` leave out the `:`, `?` and `#` that `protocol`, `search` and `hash` include. |
| `encodeURIComponent(text)`, `decodeURIComponent(text)` | `text.percent_encode(keep: "!*'()")` gives the same bytes; without `keep` those five characters are escaped too. `text.percent_decode()?` leaves a malformed escape as it is, where JavaScript throws. |
| `/\p{L}/u`, `/\p{M}/gu` | `rx"\p{L}"` takes the short general category names. Scripts such as `\p{Script=Latin}` and properties such as `\p{White_Space}` are compile errors. The tables are Unicode 16, so characters that a newer Node assigns count as `\p{Cn}`. |
| `node:child_process`, `execFileSync`, `spawnSync` | Use `run` for inherited streams or `run.text` for stdout. Both fail on nonzero exit by default. Splice a bound list with `@argv` to preserve empty arguments and spaces. |
| `spawn`, piped stdio and exit codes | Use `spawn run` and `wait` for overlap. For a completed command's stdout, stderr and status, use `run.capture --text`. Check `status.exited()` before `status.exit_code()?`. Use `try run.capture` to handle launch failure locally. |
| `process.argv.slice(2)`, `process.env`, `process.exit` | Read `args` or declare `cli main` if its flags match. Read `env.get("NAME")?`, scope overrides with `env (overlay) { ... }` and return a status with `exit 2`. |
| `process.kill(pid, 0)`, pid files | `process.kill(pid, signal: "0")` checks liveness; treat an `errno` of 1 (EPERM) as alive. Before signalling a pid read from a file, confirm its identity from `run.capture --text ps -o pid=,args=`, which works on macOS and BusyBox, and refuse a mismatch instead of signalling it. |
| Waiting for a readiness line in a log | Record the log's byte size with `fs.stat(log)?.size` before starting the child, and search only `log.read_bytes()` after that offset. A line left by an earlier run must not count. |
| `fs.writeFileSync(f, data, {mode: 0o600})`, `mkdirSync(dir, {mode})` | `file.write(data, mode: 0o600)` sets the mode on a new file and on an existing one. Create directories with `mode: 0o700.clear_bits(fs.umask()?)` to keep Node's umask behavior. |
| `process.umask()`, `node:os` | Read `fs.umask()?` and `system.hostname()?`. Set a child-only mask with `process.run(plan, umask: 0o077)` or `process.spawn(plan, umask: 0o077)`. |
| `JSON.parse`, interfaces and type assertions | Define a record such as `type Row = {name: Str}`. Validate with `json.decode(text)?.require(Row)?`. Use `.require_exact(Row)?` to reject extra fields. Check domain constraints separately. `json.decode` is stricter than `JSON.parse`: it rejects duplicate keys (Node keeps the last one), integers outside i64 and very deep nesting, and its syntax messages differ. Decide whether stricter input handling is acceptable and record it as a differential exception. |
| `Number`, numbers read from JSON | JavaScript has one number type; XSH keeps `Int` and `Float` apart. `json.decode("12.0")?.require(Int)` fails with "expected Int, found Float", and `12` fails `.require(Float)`, so accept both spellings wherever the Node script accepted either. `Int` is an exact 64-bit integer, so sums and formatting past 2^53 differ from Node's doubles. Keep money in integer cents, and record the exact results as an intended difference with a regression test. |
| `JSON.stringify(a) === JSON.stringify(b)` | `json.encode` writes object keys in sorted order, so two records that differ only in member order encode identically, where Node's comparison sees them as different. Compare decoded values with `==`, decide whether member order matters to the check, and record the decision. |
| Discriminated unions | Translate the wire tag into an enum and `match` its variants. Test unknown tags. |
| `undefined`, `null`, optional chaining | Use `T?` for one kind of absence and `label?.trim() ?? "default"` for a fallback. If omitted and explicitly null fields mean different things, check key presence before converting: `months.get(key) ?? null` is `null` for both a missing key and a stored `null`, so test `key in months` first. A validator that skips this accepts records with required fields missing. |
| `throw`, `try/catch`, rejected promises | Return `Result[T]`. Propagate with `?` or handle `Ok` and `Err` with `match`. An `Err` that reaches the top level through `?` exits 3, where an uncaught Node exception exits 1. If callers check the code, put the body in a `proc` that returns `Result[Bool]` and map `Err` and `false` to `exit 1`. |
| `Promise.all` | For independent work, `par-map(jobs: 4)` bounds concurrency and returns results in input order. Test what happens to unfinished work on the first failure. |
| `node:events` | For a known set of events, pass a callback or consume a stream of tagged values. Keep Node if callers depend on its listener lifecycle. |
| `node:timers/promises`, `setTimeout`, `AbortSignal.timeout` | Delay the next step with `time.sleep(200ms)`. Bound a child with `run --timeout=5s` or set `timeout: 5s` on a request. Test cancellation separately if several operations share one signal. |
| `node:crypto`, `createHash`, `createHmac`, `timingSafeEqual`, `randomBytes` | Use `crypto.hmac_sha256` and `crypto.hmac_sha256_verify` for tags and `random.secure_bytes` for secrets. Use `hash.sha256(data).hex()` for bytes or `hash.sha256(file)?.hex()` for a path. The same forms cover MD5, SHA-1 and SHA-512. See `xsht api --details full api:hash.digest_file` for SHA-224, SHA-384, SHA-3, SHAKE128/256, BLAKE2b, BLAKE3 and SM3. |
| `fetch`, `node:http`, `node:net` | Use `net.request({method: "GET", url, timeout: 5s, fail_status: false})?` to inspect HTTP status and body bytes. Use `net.open` to read a response while it arrives. Use `net.connect` and `net.listen` for TCP, and `unix.connect_stream`, `unix.listen_stream` and `unix.accept_stream` for a Unix socket. For a small HTTP server, pass the received bytes to `net.parse_request_head` and write the response with `connection.send`. |
| `node:sqlite` | Scope the connection with `with db = sqlite.open(file)? { ... }`. Read typed records with `sqlite.rows(db, sql, params)?.require(List[Row])?` and upgrade the schema with `sqlite.migrate(db, STEPS)`. Test open mode, foreign keys and rollback on the same database fixture. For an online backup, open the source with `mode: .ReadOnly`, run `VACUUM INTO` with the destination quoted as an SQL string literal, then open the copy read-only and check that `PRAGMA integrity_check` returns `ok`. `SqliteError.message` includes the engine detail when supplied; use the variant, `code` and `extended_code` for program logic. |
| `node:test`, `node:assert/strict` | Move the script's fixtures into `test` blocks, use `assert` and run `xsht test`. |
| `node:zlib` | For bytes in memory, use `compression.compress(data, .Gzip)` and `compression.decompress(data, .Gzip, max_bytes: 16MiB)`, or `.Zlib`, `.Deflate` and `.Zstd`; the limit replaces `maxOutputLength`. For files, use `compression.transform(src, dst, "gzip")` and add `decode: true` for gunzip. Use the formats `"zlib"` and `"deflate-raw"` for zlib-wrapped and raw DEFLATE streams. |
| `fs.watch`, `chokidar` | Open `fs.watch(trees, files, timeout: 150ms)?` before building. In the [rebuild loop](#rebuild-on-change), a change sets a dirty flag and a quiet interval starts one build. Changes during the build queue up for the next pass. See `xsht api api:fs.watch` for errors and scope cleanup. |
| `localeCompare`, `Intl.Collator` | Sorting compares code points; collation by locale is unavailable. For machine identifiers, document code-point order as the contract and restrict the alphabet, for example to `^[a-z0-9][a-z0-9-]*$`, so the two orders agree. Compare the sorted output with Node's before cutover. |

## Rebuild on change

Open the watcher before the first build, so changes made during that build
are queued. A change sets a dirty flag; the next quiet pull starts one
rebuild. A failed build is reported and the loop keeps watching.

```xsh
proc rebuild() {
  let status = run.status node scripts/build.mjs
  if !status.ok {
    eprint "build failed, keeping the previous build"
  }
}

var trees: List[Path] = [p"scripts"]
var files = [p"../../Cargo.toml", p"../../Cargo.lock", p"entry.ts", p"orange.jsonc", p"tsconfig.json"]
for crate in fs.children(p"..")? {
  continue unless crate.kind == "dir"
  for name in ["src", "assets"] {
    let dir = fp"{crate.path}/{name}"
    if dir.exists() {
      trees += [dir]
    }
  }
  let manifest = fp"{crate.path}/Cargo.toml"
  if manifest.exists() {
    files += [manifest, fp"{crate.path}/build.rs"]
  }
}

let changes = fs.watch(trees, files, timeout: 150ms)?
rebuild()
var dirty = false
for changed in changes {
  if changed {
    dirty = true
  } else if dirty {
    dirty = false
    rebuild()
  }
}
```

## Publish a complete build

When readers need several files from one build, prepare them in a fresh
directory on the destination filesystem. Validate the whole directory
before publishing it. For the first install, `fs.rename_noreplace(prepared,
destination)?` fails if another writer created the destination. For a
replacement, `fs.rename_exchange(prepared, destination)?` swaps the two
names. The old build is now at `prepared`. Clean it up after the swap.

Test a failed rebuild with a previous build in place. Readers should still
see the previous files. If the filesystem cannot exchange directories,
report the error. Removing the destination first would leave readers
without a build. A reader that needs a consistent set across multiple
opens must also pin the generation it reads.

Treat process supervision as a separate port. If stopping a process tree
depends on a group ID, session ID or start time, verify those fields on
each supported host. A PID alone can belong to a different process by
the time the watcher restarts.

## Run the next rebuild after a failure

The [extensions rebuild queue](https://github.com/joshuarli/extensions/blob/1dff3aca65a8815970216c6e344fd24475905a30/scripts/rebuild-queue.ts)
chains each build onto the previous promise. Catching a rejection inside
the chain lets the next build run.

```ts
export function createRebuildQueue(reportFailure: (error: unknown) => void) {
  let queue = Promise.resolve();

  return (rebuild: () => Promise<void>) => {
    queue = queue.then(rebuild).catch(reportFailure);
    return queue;
  };
}
```

Its [test](https://github.com/joshuarli/extensions/blob/1dff3aca65a8815970216c6e344fd24475905a30/scripts/rebuild-queue.test.ts)
awaits a failing build, then a successful one. For this batch, store callbacks
so each build starts only when its turn comes. Pass the error to the reporter
inside the loop. Writing `rebuild()?` there would stop at the first failure.

```xsh
{{.guide.typescript_port.source}}
```

The fixture prints its observations in order.

```text
{{.guide.typescript_port.output}}
```

- **Covered** — one failure report followed by one completed build.
- **Partial** — the trace compares the error message. The original test also
  checks the reported error object.
- **Unsupported by this batch** — adding work while a build runs and returning
  a promise to each caller. For filesystem triggers, see [Rebuild on change](#rebuild-on-change).

## Verify the port

1. Pin Node, XSH and XSHT. Run the actual launcher cold with an empty tool
   cache, then warm with the populated cache. Check which binary each run
   selected and whether the second launch still needs the network.
2. Give each implementation a fresh copy of the same fixture. Compare both
   output streams byte for byte, including final newlines, then compare status,
   file contents, modes and deletions. Include a path with spaces, malformed
   input, a failed child and a timeout where applicable.
3. List covered, partial and unsupported cases as above. Keep the reference
   for any case callers still need. Record the runtime revision, platform
   and test that support each parity claim.

Add reusable lessons to [the template](templates/typescript-porting-guide.md)
and [checked examples](snippets/guide/). Run `make docs` and `make docs-check`.
