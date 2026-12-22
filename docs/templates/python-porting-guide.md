# Porting Python to XSH

For Node scripts, see [Porting TypeScript and JavaScript to XSH](typescript-porting-guide.md).

Use this living guide before porting a Python tool. Port the observable
contract, not the Python object model. Use the [tour](user-tour.md),
[agent context](agent-context.md) and `xsht api` for syntax and signatures on
your target XSH version; this guide focuses on what to carry over and what to
verify.

## Pick a slice and keep Python as the reference

1. Pin the XSH runtime and toolchain. Write down the slice's inputs, stdout,
   stderr, exit or signal status, filesystem effects, and ordering guarantees.
   Identify the entry point and the fixtures that make those behaviors visible.
2. Start with a read-only slice or a pure transformation. Put domain logic in
   imported modules, with a thin CLI or fixture driver for argument parsing,
   I/O, and exit status translation. Keep the Python entry point available
   until the consumer contract is qualified.
3. Record what's covered, partial, or unsupported. Reject unsupported requests
   before side effects; don't silently fall back to Python or turn a missing
   observation into a successful empty result.

[Stuff #306](https://github.com/laputa-systems/stuff/pull/306) applied this
split to the repomod fleet authority: it ported intent validation, snapshot
projection and offline/cached observations behind the v1 interface, while live
observations that weren't collected were marked incomplete. Python stayed the
writer: XSH could report revision conflicts and no-op applies, but refused
mutating requests without writing the catalog.

[usr's sync executor](https://github.com/joshuarli/usr/blob/52ae93bc9e18eea444fb7bd0fe7b2d41ed140384/docs/roadmap.md#campaign-xsh-sync-executor)
shows a later adoption stage: a pinned, opt-in XSH executor with Python as the
default, reference, and rollback. Test the operational launch chain separately
from Python-based test tools. A passing fixture or scratch-home run doesn't
establish parity on other platforms or live services.

The full buildlib port is planned for later work. Use the spike's
[parity register](https://github.com/laputa-systems/buildlib/blob/afa269e2e7376e750132afca273db38580b61def/benchmarks/xsh/readiness-parity.json)
as a starting point, not as evidence that buildlib is ready to switch. The
[0.10.0 release](https://github.com/laputa-systems/buildlib/pull/79) shipped a
Python wheel independently of the spike.

## Translate the idioms

| In Python | In XSH |
| --- | --- |
| Dataclasses and dictionaries with fixed fields | Use a named record, e.g. `type Row = {name: Str, enabled: Bool}`, when the shape is known. Use `Map[T]` for dynamic string keys, and name record types before using them in a collection or optional. |
| `json.loads`, then validate or construct domain values | Decode at the boundary, then use `.require(Row)?` or `.require(List[Row])?`. That checks shape and types, but permits extra fields: validate unknown keys and domain invariants separately if the Python contract does. For genuinely open wire objects, keep `Any` at the boundary and narrow it before use. |
| `raise`, `try/except`, and `None` | Return `Result[T]` for failure and use `?` to propagate it or `match` to handle it. Use `T?` for absence. Use `??` only when the contract really calls for a fallback, not to convert failed I/O into absence. |
| List comprehensions, filtered loops and `dict` iteration | Use comprehensions, `collect` with `yield`, or pipeline stages. Maps iterate in key order, not Python insertion order. If declaration order matters, keep an explicit list of keys; for TOML, look up `toml.declared_keys`. |
| `Path(sys.argv[1])` | Use `fp"{args[0]}"` to interpolate the first argument. The literal `p"{args[0]}"` names a file containing braces. Both type-check. |
| `path.mkdir(parents=True, exist_ok=True)` | Use `path.mkdir(parents: true)?`. This accepts an existing directory. A file blocking the path still causes an error. |
| `TemporaryDirectory` and `try/finally` | Use `tempdir` and `defer`. Host predicates such as `file.exists()?` can fail. Use `write_atomic` for atomic file replacement, not as a substitute for a lock or a lossless config editor. |
| `os.replace(src, dest)` | Use `src.rename(to: dest, overwrite: true)?`. A plain rename checks for an existing entry first, including a dangling symlink. For a staged replacement, use `fs.temp_sibling(dest)?` to choose a name on the same filesystem and clean up the staged entry on failure. |
| `subprocess.run(argv, check=True)` or `capture_output=True` | `run` and `run.text` fail on nonzero status by default. Use `run.capture --text` to inspect status and both outputs, and `try run.capture --text` if you also need to handle launch failure in place. Splice a bound argument list with `@argv`; values aren't split or globbed. Use `cd` and `env` scopes for cwd and environment. |
| Importable library with an `argparse` entry point | Use `pure` for host-independent work, `proc` for effects and `use name` to import a sibling module. Use `cli` when its generated arguments match the old interface; otherwise parse `args` explicitly and test the existing flags, defaults, and usage errors. |
| `unicodedata.normalize("NFKD", s)`, then dropping `unicodedata.combining` characters | Call `s.nfkd()` (or `nfc`, `nfd`, `nfkc`), then `.remove_combining()`. The tables are Unicode 18, so a recently assigned character can differ from an older Python. |
| `difflib.get_close_matches(word, names, n, cutoff)` | `word.close_matches(names, limit: n, cutoff: cutoff)`, with the same defaults and results. |

For example, this script validates a decoded list, projects sorted names, and
passes them to a command without splitting a name that contains a space:

```xsh
{{.guide.python_port.source}}
```

```text
{{.guide.python_port.output}}
```

## Keep compatibility at the boundary

- **Process status is more than a number.**
  [Buildlib #78](https://github.com/laputa-systems/buildlib/pull/78) found that
  on its pinned runtimes an unwrapped run could leave a descendant alive after
  the leader exited, and interruption could exit with status 3 instead of
  terminating by signal. Buildlib kept the behavior in an imported
  [lifecycle shim](https://github.com/laputa-systems/buildlib/blob/e9c8a2524fa8431a934c871e8b625ed8bfb5eeeb/xsh/lifecycle.xsh):
  own the child session, clean up its process group, and re-raise interrupt
  signals after cleanup. Compare raw wait status and descendant cleanup for
  success, timeout, and interruption. Retest against your pin rather than
  assuming either the old gap or the shim is needed today.
- **Data equivalence doesn't imply write compatibility.** When Python
  takes a `flock` on a directory, use `fs.lock(directory)` on that same
  directory; a new lock file would not coordinate. Keep the original TOML
  text beside the decoded value and pass it as `source:` to
  `codec.encode("toml", updated, source: original)` to retain comments on
  surviving entries. Check contention and source preservation before
  moving ownership. Compare canonical bytes as well as parsed values when
  hashes or revision IDs are part of the interface.
- **Treat TOML calendar values as strings at the boundary.** Unlike
  Python's `tomllib`, XSH decodes dates, times and date-times as normalized
  strings. A civil date such as `2027-01-31` is not a timestamp, and local
  times acquire no offset. Source-aware encoding retains an unchanged
  calendar literal; fresh encoding of the string quotes it.
- **Keep optional record observations explicit.** A typed binding such as
  `let observed: Rows? = if offline { null } else { rows()? }` works even
  when `Rows` contains dynamic fields. This keeps absence distinct from
  an empty record and still propagates errors from `rows()`. Test both
  branches before replacing a mutable null-seeded binding.
- **Test recovery across both implementations.** usr used the same writer
  lease and ownership records for both executors. Its
  [contention and recovery tests](https://github.com/joshuarli/usr/commit/6879a2b882cb46b4a0ae82f4e8d9c91eb92b4086)
  killed each executor at known checkpoints, then exercised recovery with
  either executor and compared the final state to an uninterrupted run.
  Also compare filesystem metadata, not just file contents: on Linux,
  [usr found](https://github.com/joshuarli/usr/commit/884fc40edb666d9f1595bf20c9a9e889c663f272) that creating
  a directory and then setting mode `0700` cleared the set-group-ID bit
  inherited from its parent, unlike Python's `mkdir(mode=0o700)`.
- **Keep the seam narrow.**
  [Buildlib #81](https://github.com/laputa-systems/buildlib/pull/81) injected a
  fetch callback to exercise locked cache installation offline. It verified
  payload size and digest, staged beside the final cache location, and
  published without replacing another install. This covered flat, single-tool
  `tar.xz` payloads, not paired layouts like kache. Likewise, the imported
  probe/apply/verify callbacks in
  [#82](https://github.com/laputa-systems/buildlib/pull/82) matched the scoped
  reconciliation journeys, not general scheduler behavior: XSH ran
  resource-disjoint batches, while Python used rolling dispatch. Buildlib
  [later adopted XSH work lists](https://github.com/laputa-systems/buildlib/blob/abbf568a373f9617c9571dc0a86be0f9000a54bc/docs/roadmap.md#xsh-216-work-list-reconcile)
  and added a rolling-dispatch parity case.
- **Keep YAML source marks.** For PyYAML `compose` or `compose_all`, use
  `let docs = yaml.compose(text)?`. In each document `nodes`, start at
  `nodes[0]`. Follow `nodes[i].items` or iterate `nodes[i].entries` and
  look up `nodes[pair.key]` and `nodes[pair.value]`. Aliases reuse indexes.
  Compare scalar `.text` before type conversion. The one-based `.line` and
  `.column` already include the adjustment from Python's zero-based
  `start_mark`. A block script starts at its `|` or `>` indicator.
  For an edit that must distinguish `*build` from its definition, use
  `yaml.source(text)?`. Slice the alias at its own coordinates and follow
  `.target` to inspect the anchored node. A flow collection span includes
  its anchor and tag. A scalar span starts at its content or indicator.
- **Check for a codec before porting a parser.** `dev/check_workflows.py`
  carried its own parser for a YAML subset; the XSH port calls `yaml.decode`
  and narrows the result. YAML 1.2 resolution keeps a key such as `on` a
  string. `Map.get` returns a `Result`, so unwrap it before narrowing:
  `(fields.get("run") ?? null).require(Str)`. `.require` on the `Result`
  itself checks but always fails at run time (XSH-397).
- **`process.argv_words` is not `shlex.split`.** It refuses shell operators
  and `$`, so it cannot read workflow `run:` lines. `shlex` has `join` and
  `quote` but no `split` (XSH-398); `dev/check_workflows.xsh` keeps a small
  POSIX quote splitter (`shell_words`) with its own test.
- **Start host entries through the pinned bootstrap.** A CI step that ran
  `python3 tool.py` on the runner now runs `dev/bootstrap/xsh-run TARGET
  dev/bootstrap/xsh-runtime.lock tool.xsh -- ARGS`, which fetches and
  verifies a released runtime before loading any XSH. To run the same
  script inside a container, mount `applet.current_exe()` read-only, as
  `dev/ci_container.xsh` does, rather than installing a second interpreter.
  Test the script with the pinned runtime too, not only with the checkout's
  build, since it may lag the language.
- **Remove inherited variables with `env(1)`.** Python often runs a child
  with a filtered copy of `os.environ`, for example without every `GIT_*`
  variable. An XSH `env` scope sets or replaces variables, but does not
  remove them. Build `-u NAME` arguments from `env.entries()`, which also
  holds the names that enclosing `env` scopes set, and run the command as
  `run.capture --bytes env @unset NAME=value command @args`. The gate source
  observer (`dev/gate_source.xsh`) does this, and its native test checks it
  with `GIT_DIR`, `GIT_INDEX_FILE` and `GIT_CONFIG_*` set both in the caller
  and in an `env` scope.

## Port regular expressions and generated files

The repository contract checks in `dev/checks` (campaign slice P2, XSH
`94e4443` on Linux x86-64; tests in `dev/tests/test-repository-checks.xsh`)
showed these differences from Python's `re` and `json`:

- **Classes are ASCII unless the pattern says `(?u)`.** XSH regexes use
  regex-lite: `\w`, `\d`, `\s` and `\b` match ASCII only, and `\p{...}` is
  rejected. Python's `str` patterns are Unicode by default, so `\bfoo`
  matches in `éfoo` under XSH but not under Python. Write `(?u)` at the start
  of a pattern that needs Python's classes. `(?i)` still folds only ASCII.
- **Look-around and backreferences work as in Python, and backtrack.** A
  look-behind has a fixed width. A pattern with either of them can take
  exponential time, and a search that passes its step limit is a runtime
  error (`xsht api module:regex` states the limit).
- **`finditer` with groups is `find`, then `captures`.** `Regex.find` returns
  match spans and text without groups. Run `captures` again on each match's
  text. That sees nothing around the match, so it can miss for a pattern
  with look-around, `^`, `$` or `\b`.
- **Put a literal test in front of a pattern over large text.** regex-lite has
  no literal prefilter. Checking that `"name"` occurs with `in` before running
  five patterns over 544 test files cut the inventory check from 6.4 s to 3.2 s
  (Python: 1.3 s).
- **Generated JSON sorts its keys.** `json.encode(value, pretty: true)`
  writes record fields in sorted order with two-space indentation, which
  equals Python's `json.dumps(value, indent=2, sort_keys=True)` for ASCII
  data. Without `sort_keys`, Python keeps insertion order, so a committed file
  that a check compares byte for byte gets one regeneration to the XSH order.
  Compare the decoded values of the old and new files before you commit it.
  Unlike Python's default `ensure_ascii`, XSH writes non-ASCII text as is.
- **`.require` needs every field.** A record schema rejects an object that
  lacks a field, even when the field's type is optional or has a default.
  Where Python read loosely shaped entries with `dict.get`, require
  `Map[Any]` and read each field with `entry.get(name) ?? null`, then
  `.require(Str)`.
- **Match the file set of `glob` and `rglob`.** `fs.walk(root, gitignore:
  false, hidden: true)` lists what `Path.rglob("*.xsh")` lists; the
  defaults skip hidden and ignored files. Sort the paths, because Python's
  `sorted(...)` was usually what fixed the order.

- **Match Python's tree walks and error text when they are output.** The
  formal inventory port ([P6](roadmap.md#slices)) walks module trees with
  `fs.walk(root, gitignore: false, stat: false, hidden: true)`, which, like
  Python 3.13's `Path.rglob`, sees dot entries and does not follow directory
  symbolic links. Python prints an `OSError` as
  `[Errno 2] No such file or directory: '/abs/path'`; XSH words the same
  failure differently, so map the error (`NotFound`, `PermissionDenied`, or the
  `(os error N)` suffix) where stderr is part of the contract.
- **`byte_slice` takes a length.** `text.byte_slice(start, length: n)` reads
  `n` bytes from `start`, unlike Python's `text[start:end]`. A positional
  second argument checks either way, so name it; P6 found a duplicate
  obligation that came from reading an end offset as a length.
- **Own a child's process group without a new session.** A spawned child
  leads its own process group, so `process.kill_group(child.pid, "TERM")`
  stops its descendants, as Python's `start_new_session=True` with
  `os.killpg` did. Add `new_session: true` when the child must not share the
  script's controlling terminal. To relay a child's output while a deadline
  runs, give it the write end of a FIFO and read the nonblocking read end with
  `unix.poll_fds`, as `formal/scripts/fresh.xsh` does.

## Prove parity before comparing speed

- Run `xsht check`, `xsht lint`, and native `xsht test` on the port. Add a
  differential runner that invokes both implementations with the same
  fixtures, cwd, environment, and cache state. Give subprocesses a bounded
  timeout. Compare structured output, relevant text, statuses, and resulting
  state. Normalize only genuinely variable fields, and test deterministic
  IDs with frozen inputs rather than ignoring them everywhere.
- Run the native tests again after `xsht lint --fix`. A plain `--fix` also
  reformats the file, so use `--fix --only RULES` and fix the rest by hand.
  In P6 two of its fixes broke the checker: an `f` prefix added to the Git
  revision `"^{commit}"` changed its meaning (XSH-396), and a dropped
  `?? 0` made the build fail (XSH-427). `xsht check` found only the second;
  the native tests found the first.
- Include negative controls: malformed data and unknown keys, reordered
  inputs, stale or missing cache, rejected operations with unchanged files,
  and relevant process lifecycle cases. Stuff used frozen conformance fixtures
  (including exact snapshot IDs) alongside real-catalog offline checks; its
  live mutations were not part of the test. Buildlib recorded explicit
  covered/partial/excluded cases and retained replayable controls. Pin the
  actual executable and include imported sources in benchmark provenance.
- Time matched workloads in fresh processes with the same setup and report
  startup and work separately where possible. Stuff reported warm median
  wall times on its catalog of 0.33 s vs 0.015 s for Python vs XSH validation,
  and 0.265 s vs 0.04 s for offline brief. By contrast,
  [Buildlib #80](https://github.com/laputa-systems/buildlib/pull/80) beat Python
  on only 3 of 10 rows in exploratory VM runs. Its untimed closure profile
  spent 206 ms recovering TOML declaration order versus 55 ms running checks.
  The later adoption of `toml.declared_keys` removed that source scanner.
  usr's macOS shootout found that the prepared-program cache changed the
  comparison materially, while fresh link installation was still dominated
  by durable writes. Measure cold, warm and invalidated caches separately
  when your port uses one. Investigate ordering reconstruction, startup,
  subprocess and durability costs before attributing a result to the
  language. These results apply to those workloads and pins, not to Python
  ports in general.
- Use `xsht runtime-stats` to separate preparation and execution, and
  `xsht profile` to attribute calls. Use an uninstrumented release binary
  and the same output oracle for the actual timings; a debug or profiled
  run isn't a speed comparison.
- Decode URL escapes with `value.percent_decode()?` instead of slicing
  a string and collecting an intermediate list of bytes. Use
  `value.percent_decode(plus_as_space: true)?` for form-encoded query
  values. Each call decodes exactly one layer and leaves malformed
  `%HH` escapes literal. Invalid decoded UTF-8 is an error, unlike Python's
  default replacement behavior; use strict UTF-8 when comparing with Python.
- Validate decoded inventory rows once at the JSON or TOML boundary. Give
  fields the types the graph traversal actually uses (for example, `Str?` for
  optional text) and use typed field access in the loop. Stuff's upgrade
  planner repeatedly looked up string keys in `Map[Str, Any]` and ran
  `.require(Str)` on each result. Faster checks still leave a lookup and
  validation on every read; validating once also reports malformed data closer
  to its source. Normalize missing fields at the boundary if the Python
  implementation treats them as null or empty.
- When a port computes a digest that need not equal Python's bytes, compare
  how digests change, not the digests: record each step's status and digest
  in both implementations, and check that the same steps give equal and
  different digests. Build the hashed input as one length-prefixed text
  token per entry, and parse each `git ls-files --debug` record with one
  regex. A first version that built `Bytes` fields per value took 13 s on a
  debug build. With these changes, the gate source observer takes about
  7 s on a debug build, 0.78 s on a verification build and 0.39 s in Python
  for a tree of 10,097 files (Linux x86_64, xsh 0.0.1 at `0efce5e`).
- A Python test that patches a function to change the tree in the middle
  of a run has no XSH equivalent. Port the invariant that it protects,
  for example that a stat refresh leaves every rechecked value unchanged,
  and name the adaptation in the test.
- When the port runs an XSH script in a child process with the running
  interpreter (`/proc/self/exe` or `applet.current_exe()`), a test that
  calls it in the `xsht test` process starts `xsht`, which runs no scripts.
  Python tools did not depend on the host binary, so such a test passed
  before the port. Run that call under `xsh` with `test.expect`, as
  `test_invalid_gate_dispatch_never_starts_docker_or_cargo` in
  `dev/tests/test-gates.xsh` does.
- Review each rule's changes after `xsht lint --fix`. `missing-f-prefix`
  adds `f` to any plain string whose `{name}` names a binding in scope. In
  a test with a local `tree`, it changed the Git revision `"HEAD^{tree}"`
  into an interpolation. Write a literal brace in a string as `r"..."`.

## Port generators that write committed files

The test data generators of the repository's P3 slice (awk, sed, patch and
checksum under `core/tests/data/`) were ported with XSH 0.0.1 on Linux. Their
outputs are committed, so the test is `git diff --exit-code` after a run.

- **Run the Python generator first.** Its output can differ from the committed
  tree. The patch generator wrote real symbolic links, but the tree keeps them
  in `in.links.tsv` files that the test reads. Port what the tree holds, not
  what the old script wrote.
- **Freeze values from Python libraries that have no XSH equivalent.** The
  awk table drew subscripts from `random.Random(2024)`, and the patch table
  built diffs with `difflib`. Keep their results as literal data in the case
  module. Then dump both case tables in one canonical shape (for example,
  sorted-key JSON with bytes as integer lists) and compare them before you run
  any oracle.
- **Assemble ordered JSON by hand.** `json.encode` sorts record keys, but
  `json.dump` keeps insertion order. The string escapes and the compact list
  form of `json.encode` match `json.dump(..., ensure_ascii=False,
  separators=(",", ":"))`, so encode each field and join the fields in their
  order. `ensure_ascii=True` output also needs `\uXXXX` escapes that you
  write yourself.
- **Copy runs of plain bytes as slices.** A loop that calls
  `bytes.from_ints([code])` for each byte took 85 s to escape the sed
  transcript; copying unescaped runs with `data[start..index]` took 37 s.
- **Set the mode when you overwrite.** `Path.copy` gives a new destination the
  source's permission bits less the umask. `shutil.copy` also copies the mode
  onto an existing destination and ignores the umask, so call `chmod` after the
  copy when the result needs exactly the source's bits.
- **When the pinned oracle cannot run, compare the generators.** Run the old
  and the new generator under the same stand-in for the oracle, for example a
  private mount namespace that binds the case directory at `/fixture`. Equal
  results show that the generators agree, not that the stand-in agrees with
  the pinned tool, so say which outputs were not checked against it. Results
  that depend on the clock or on an unseeded random source differ between any
  two runs.
- **`xsht lint --fix` also formats the files that it fixes.** Review the
  result as a format change and run the generators again after it.

## Port test fixtures and keepers

The test fixtures of the repository's P4 slice (util-linux keepers, the syslog
sender, the TLS probe) were ported with XSH 0.0.1 on Linux x86-64 and run in
the pinned test image, the util-linux ones inside private namespaces.

- **Flush a ready line.** A keeper prints one ready record and then waits on
  stdin. `print` buffers when stdout is not a terminal, so the reader waits
  until the script ends. Write the line, then call `io.flush_stdout()`, as
  Python's `print(..., flush=True)` did (`identity_lock.xsh`).
- **`start_new_session=True` is `new_session: true`.** The child calls
  `setsid`, and its handle still owns it: `process.kill_group(child.pid, ...)`
  reaches its descendants, and cancelling the handle or leaving its scope
  signals the group and, after `kill_after`, kills members that outlive the leader. Use `detach: true` for a child that must outlive the
  script. Python's `signal.SIG_DFL` in `preexec_fn` needs no counterpart,
  because an XSH child starts with default signal actions.
- **Return 128 + N after cleanup.** To exit as a Python signal handler did,
  call `unix.signal_setup(["TERM", "INT", "HUP"])`, poll the child with
  `process.wait_timeout`, and return `128 + N` when `unix.take_signals()`
  reports a signal; the `defer` that cancels the child and removes the lock
  file still runs. `Status.shell_code()` gives the same number for a child
  that a signal ended.
- **Do not name a script proc `main`.** A plain `proc main(...)` in a script
  is taken as its entry and fails with `compact-unsupported-main`. Use `cli
  main(...)` for a parsed entry, or another name and the top-level `args`
  list when the arguments include `--` and a command line to pass on.
- **`json.decode` rejects repeated keys.** It fails with
  `CodecError.DuplicateKey`, where Python keeps the last value or calls an
  `object_pairs_hook`. util-linux JSON can repeat a column key, so
  `test-lsipc.xsh` folds equal repeated keys with a small parser before it
  decodes. Annotate the results of a recursive proc (`let item: JsonPiece =
  fold_json_value(data, next)?`), or the checker reports "no settled Stream
  return provenance".
- **Run a fixture as another user the same way.** Where Python ran
  `setpriv ... python3 script.py`, run `setpriv ... XSH script.xsh` with the
  test's `ctx.xsh_bin`. `xsh` needed no writable home as UID 10002 with every
  capability dropped. Choose the interpreter from the script's extension, as
  `ul.start_keeper` does, while some keepers stay Python.
- **Keep what must stay narrow.** When one scenario needs a host call that XSH
  lacks, move the others to XSH and leave the Python with that scenario only,
  naming its ticket: `syslog_sender.py` now only passes descriptors
  (XSH-406). `net.listen` and `net.udp_bind` are IP sockets: they replace a
  Python TCP or UDP peer, not a Unix socket that carries descriptors.
  `tls_accept` on an accepted `TcpConnection` replaces a Python TLS server.
  Probe a TLS peer with `net.request` and `ca_certificate:`, not with a second
  Python process.
- **Set a process name by executing a link.** `prctl(PR_SET_NAME)` has no XSH
  call, but the kernel takes `comm` from the last component of the executed
  path. `lslocks-comm-keeper.xsh` links the xsh binary under the requested
  bytes in a private directory, executes the link with `unix.exec`, removes
  the directory in the second run and asserts `/proc/self/comm`. A name holds
  at most 15 bytes and no NUL or slash.
- **Clear the dumpable flag with a UID round trip.** `PR_SET_DUMPABLE 0` has no
  XSH call, but the kernel resets the flag to `fs.suid_dumpable` whenever the
  effective UID changes. `unix.set_resuid(real: null, effective: 65534, saved:
  null)` and back does it for a root fixture. To see the flag, read
  `/proc/PID/fd/N` from a root process that lacks `CAP_SYS_PTRACE`, as both
  have lost it (`setpriv --bounding-set=-sys_ptrace`): it is readable only
  while the target is dumpable. A reader in a user namespace is refused either
  way, so it does not show the flag.
- **A fixture's blocking wait must poll.** `unix.read_fd` retries on EINTR, so
  a TERM sent during it waits for the read, and the `defer` that unmounts waits
  too. Loop on `unix.poll_fd(fd, ["readable"], timeout_ms: 200)` and read when
  it reports. `unix.close_fd` refuses descriptors 0 to 2; give standard input
  back with `unix.dup_fd(saved, 0)` before the mounts under it go.
- **Script `main` takes `Str` and `Path` parameters.** A `proc main(n: Int)`
  fails the check ("fixed parameter of this type cannot bind script
  arguments"); take `Str` and convert with `as Int`.
- **Run a Python fixture's twin in a privileged container.** Build the Linux
  products with `cargo build --target aarch64-unknown-linux-musl` in the pinned
  image, run both keepers on the same arguments and compare the ready line
  after dropping the pid. The native tests need the private namespaces:
  `unshare --mount --ipc --pid --fork --mount-proc` with `XSH_UTIL_LINUX_PRIVATE=1`
  and the three `XSH_UTIL_LINUX_PARENT_*` variables, then `xsht test`.
## Port a container adapter with leases and signals
The util-linux acceptance adapter (`dev/util-linux/check.xsh` over
`dev/util_linux.xsh` and `dev/leases.xsh`, campaign slice P5) ran containers
under `flock` leases and cleaned up on SIGTERM. It was ported with XSH 0.0.1 on
Linux x86_64.
- **Move signal handling to the entry script.** Python installed a SIGTERM
  handler that raised an exception, so `finally` blocks removed the container.
  In XSH, `Canceled` cannot be caught in `main`: with no hook the run exits 3
  after its defers. Declare `on TERM [io] { ...; exit 143 }` in the entry
  script; the hook runs first, then the defers, which may still start
  processes. Hooks cannot be declared in an imported module, so keep the
  logic in a module and the hooks in a thin entry script. Write the cleanup
  in a `defer` that acts only while a state variable says the run is still in
  flight.
- **Ask for the kind once when a path may be missing.** Use
  `entry.kind()? == "symlink"` to include dangling links, or
  `entry.kind(follow_symlinks: true)? == "file"` to test the target.
  A missing component or non-directory prefix gives null. Permission errors
  and loops encountered during lookup still fail.
- **Python `flock` and `fs.lock` coordinate.** Both take `flock(2)` on the
  same file, so a Python holder makes the XSH port report busy and the
  reverse; test both directions. Nonblocking contention is a failure with
  `errno` 11. Use `path.write_new(data)` to publish a new file without replacing
  an existing one. To rewrite a regular file already locked exclusively, use
  `fs.rewrite_locked(lock, data)` instead of reopening its path.
- **Match `argparse` usage errors per subcommand.** A subcommand's error
  prints that subcommand's usage, wrapped at 78 columns when not on a
  terminal, under the program name `dev/util-linux/check.py MODE`; unrecognized arguments are
  reported by the top-level parser. A mutually exclusive group names the
  second option that appears, not the second that was declared. Compare every
  usage error with the Python entry point before you delete it.
- **Replace `unittest.mock.patch` with a seam.** Put the executable in the
  runtime record (`Runtime.docker`), and in the test point it at a shell
  script that logs its arguments and answers from a file of queued
  responses. For a clock or a dispatcher, pass a named `proc`; XSH has no
  closures, so keep the fake's state in a file whose path the test sets in an
  `env` scope.
- **A slow oracle needs a local image.** When the pinned image takes longer
  than a timeout or lacks the pinned package version, derive an image with
  `docker create` and `docker commit` from the local copy, with no network,
  and route `docker` through a wrapper on `PATH` for both implementations.
  Say which results came from the derived image.

- Port a Python test's pinned behavior, not its fixtures' mechanics. Decoded
  JSON objects cannot be changed in place (XSH-426), so the inventory tests
  write a changed document as JSON text and decode it again. Python's
  `lru_cache` hid repeated work across 90 tests; the XSH checker takes the
  expensive live state as an optional argument (`validate_coverage(root,
  coverage, live:)`), and each native test computes it once and checks a table
  of cases. A native test file is found only under a `test_roots` entry in
  `xsht-config.ini`, and every `.xsh` file under that entry must be a test, so
  give tests their own directory beside fixture scripts.

## Port a benchmark harness that pipes and times products
The compression shootout and backend drivers
(`dev/performance/compression/{shootout,backend}.xsh`, campaign slice P7d)
launch products on one pinned CPU, pipe input through them and decode every
output independently. They were ported with XSH 0.0.1 on Linux x86_64.
- **Feed a pipe through a FIFO.** `subprocess.run(input=data)` gave the child
  a pipe. `run.capture` takes stdin only from a path (XSH-460), so write the
  bytes to a file, make a FIFO with `fs.mkfifo`, `spawn run dd if=$file
  of=$fifo` and capture the product with `< $fifo`; the product still reads a
  pipe. Never redirect a `spawn` into a FIFO from the script itself: the
  parent opens the FIFO and blocks, deaf to TERM (XSH-461). Let the child
  shell open it (`sh -c 'exec > "$1"; ...' sh $fifo`).
- **Pin the thread, not the child.** `os.sched_setaffinity` in a `preexec_fn`
  becomes `process.set_affinity(0, [cpu])` around the launch: children
  inherit the calling thread's mask. Restore the previous mask after the
  child, and leave readiness checks unpinned (`core_bench.pin_cpu` and
  `unpin`).
- **Replace the Python oracle with an independent tool, then show what
  changed.** Python's `gzip` and `zlib` were both the decoder and the size
  reference. GNU `gzip -d` decodes, and `gzip -6 -n` replaces the reference
  stream; its sizes differ from zlib level 6 by up to one percent, which moves
  the size budgets, so the README says so. Reproduce the recorded result on
  something that does not depend on the change: here the per-file report was
  byte-identical on both archived evidence sets, and 45 recorded compressed
  streams and 98 of 106 recorded backend artifacts kept their SHA-256.
- **Rebuild formats by hand when Python wrote them.** `tarfile` produced the
  held-out package; the port writes each ustar header itself (mode `0000644`,
  size `%011o`, a six-digit checksum, NUL and space, 512-byte padding and
  10240-byte records) and checks the archive's SHA-256 against the pinned
  manifest. A manifest beside the module cannot be found from the module
  (XSH-464), so it became a constant.
- **Keep a harness importable for its tests.** A signal hook makes a file an
  entry script, so the shootout's campaign lives in `campaign.xsh` and
  `shootout.xsh` holds only the INT, TERM, HUP and QUIT hooks (130, 143, 129,
  131). A cancelled run still removes its `tempdir`.
- **`try { f() }` does not propagate.** Without `?` the block's value is the
  `Result`, so `try { f() } is Err(_)` is false even when `f` fails
  (XSH-462). Write `try { f()? }`.

## Port repository tools that CI and scripts call

Lessons from porting the device-number, mutation, jq scoreboard,
copied-product smoke and locale metadata tools (macOS host, Python 3.12).

- **Run the Python first.** The copied-product smoke tool already failed on
  the current release archive: its sidecar format, the extra
  `core/applets.json` member and the timing line that `xsht check` prints on
  stderr had all moved on. Port the tool to what the packager makes today,
  and say in the commit that the original no longer passed.
- **A test root holds only tests.** Every `.xsh` under a root in
  `xsht-config.ini` is run as a test, so a tool that lived beside its test
  (`showcase/tests/jq-score.py`) moves to `dev/` or `tools/` and the test
  imports it. Export the procs the tests need and keep `proc main` thin.
- **Stand in for the product with a PATH script.** A `docker` stub that logs
  its arguments and answers from canned files proves parity with the Python
  (identical call logs, identical reports) and lets the native test run with
  no daemon. Write the stub as an `r"""` constant: a `$name` in a plain
  string is read as interpolation. Pass the exit status through a file when
  the stub must fail on demand.
- **Render ordered JSON by hand.** `json.encode(pretty: true)` sorts keys and
  Python's `json.dumps(indent=2)` keeps insertion order, so a report or
  committed data file that must stay byte-identical is written field by
  field. Check it by regenerating the committed file and running `git diff`.
- **Resolve script-relative paths before `cd`.** `ctx.file.parent()` is
  relative to the launch directory; inside `cd (root) { ... }` it points
  nowhere. Call `.resolve()?` first.
- **Compare numbers as doubles when the reference does.** jq-style equality
  treats `1000000000000000002` and `1000000000000000000` as the same value,
  so the port converts both sides with `Int.float()` before comparing.
- **Keep a Python file when it needs FFI or runs where xsh does not.** The
  kmod OID-table generator and signature test call libcrypto and libkmod
  through `ctypes`, and the Docker stage that runs them has no xsh. A shell
  replacement is fine when it is a few lines (`tar -xJOf` in place of a
  tarfile helper in `scripts/setup-dev`).
- **`.require(T)` needs the `?` first.** `json.decode(text).require(T)` on
  the `Result` itself always fails (XSH-397); write
  `json.decode(text)?.require(T)` and wrap it in `try { ... }` when the
  caller handles the failure.

## Port a harness family with its tests

`dev/performance` held one Python module per harness, their unittest files
and shell adapters that called them. The last of it (XSH `060d0d7`,
macOS arm64 build; Linux paths ran in a container) taught these lessons.

- **Find the importers before you delete.** The Python modules imported each
  other in process (`check` into `focused`, `core_trace`, `owned_case`;
  `results` into `workloads`), so the leaf harnesses go first. Gate cases
  that ran `python3 -m unittest` become native test cases listed beside the
  XSH sources they cover, and a changed-path test asserts each mapping.
- **Dump both sides as JSON and diff them.** For each module, write a small
  Python driver and an XSH driver that print the same structure (workload
  registry, trace counts, parsed reports, fake `/proc` trees) over the same
  inputs, including mutated ones, and compare the bytes. One driver found 24 of
  935 resource trees that differed, all with counters above 2^63.
- **`Int` is 64-bit.** As in Python, `json.decode` reads `1.0` and `1e2` as
  `Float`, but it rejects integers beyond i64 (XSH-469), so a port that must
  read or write what Python's `json` did keeps a Python-faithful
  decoder (`results.decode_json`) and encoder (`results.py_dumps`). A counter
  that no longer fits is an incomplete observation, never a silent zero.
- **Port argparse once.** Usage text, prefix abbreviations, `--` folding and
  the order of errors are part of the CLI. Three lanes each wrote a parser
  (XSH-472): start from `dev/performance/cli_options.xsh`.
- **A test that patches Python internals has no behavior left.** Map each
  `unittest.mock.patch` to an injected hook, a fake executable first on `PATH`
  (docker, `perf-gate-ready`, `flock`) or a fake `/proc` tree, and say which
  tests were dropped because they pinned `pthread_sigmask` or Popen pipes.
- **Replace a Python driver embedded in a container by an XSH driver.** The
  container mounts the `xsh` binary read-only, runs the driver file and prints
  one JSON row; add `--tmpfs /tmp` when the container is `--read-only` and the
  driver uses `fs.tempdir`. A cached Linux toolchain can predate the checkout, so
  say what the container run did and did not cover.
- **A test that needs an external corpus skips with its reason.** The frozen
  view adapter takes about 21 minutes and needs a Laputa checkout and Linux
  file modes; its native test skips elsewhere and names the missing input. Its
  five Python scenarios share one setup, because the script writes to a fixed
  scratch path and concurrent native tests would overwrite each other.
- **`xsht lint --fix` follows imports.** Run on one file, it also rewrote hunks
  of imported modules that another lane was editing. Fix by file list and
  review the diff.

## Port a benchmark driver that launches containers and compares binaries

The consolidation runner and preparer and the stdlib-port runner and parity
check (`dev/performance/{consolidation,stdlib}_*.xsh`, campaign slice P8; XSH
`780e54e`, macOS arm64 build, Linux checked in the pinned test image) taught
these lessons.

- **A driver that compares two binaries is not an oracle.** `parity.py` and
  `run.py` ran two xsh builds against each other, so both port. A file that
  runs CPython as the subject (`bench/consolidation/python/*`) stays Python;
  say so in the roadmap and the README.
- **Launch the container runner with `env -i`.** `env:` on a command only
  overlays the parent's environment (XSH-478), and the benchmark measures a
  clean one.
- **Mount one directory, so import file-relative.** The container mounts
  `dev/performance` read-only at `/harness`, so the in-container module uses
  `use cli_options as options` while tests import `performance.X`.
- **Capture with a FIFO and `poll_fds`; keep chunks in a list.** Repeated
  `bytes.concat` in the read loop is quadratic; push chunks and join once.
- **There is no rusage for a spawned child.** `cpu_ns` and `max_rss_bytes`
  are null (XSH-476); say so in the report's `resource_scope` and the commit.
- **Reserved words and small spellings.** `run` is reserved, so name the
  module `harness` or the function `launch`. A `const` cannot call a
  constructor: return a list from a `pure fn`. Map literals take no `name:`
  puns. A raw triple string cannot end with a quote. `Float` has no sort
  (XSH-470), so keep a short insertion sort for medians. `f"{x:.2f}"` is
  rejected: use `Float.format` and pad with `:>N`. Build a multi-line
  string with a list and `join("\n")`.
- **`is_file()` and `is_dir()` do not follow a final symlink.** Python's do, so a
  direct translation rejects a tool or helper installed as a symlink. Compare
  `path.kind(follow_symlinks: true)` with `"file"` or `"dir"`, and test it with
  a symlinked fixture.
- **`spawn` puts the child in its own process group.** The kernel stops a child
  that then reads the terminal. Pass `same_group: true` to
  `process.command_argv` for an interactive child, and type into a
  pseudo-terminal in its test.
- **`is_file()`, `is_dir()` and `is_symlink()` are strict.** Use `kind()` for
  missing paths. `Path.resolve()` of a missing path still fails (XSH-477).
- **Do not branch on `Any == false`.** It failed the compile with
  `compact.indexed-build` (XSH-475); read the value into a `Bool?` first.
- **Test host orchestration with a fake `docker` first on `PATH`.** The
  fake logs its argv and prints canned output, so a native test asserts the
  exact docker calls, the effects tar and the parsed rounds. Real containers
  prove only the part the fake cannot: say which kernel limits remained (Docker
  Desktop cannot bind-mount `/proc/modules`).
- **Show parity by diffing the JSON, then mask the clock.** Run the Python and
  XSH drivers on the same inputs, `cmp` the result files, and for timing
  runs compare keys, types, sample orders and verdicts instead of values. The
  XSH spawn measured about 2 ms slower on both sides of a comparison.
- **Symlink modes depend on the mount.** A test that pins a symlink's mode
  passes on a Linux disk and fails on macOS and on a virtiofs mount, in Python
  and XSH alike. Run it with `TMPDIR=/tmp` in the container.
- **Drop tests that pin Python internals.** `Popen` and `pthread_sigmask`
  tests become real-signal tests of the entry (INT 130, TERM 143).
- **`xsht lint --fix` is safe on your own new files.** Give it the file list
  and review the diff.

## Port a research harness that has recorded runs

`bench/codemode` was a Python harness with a live provider, containers, a
bootstrap report and runs already on disk (XSH `de70905`, macOS arm64 with the real
container boundary; no model call was made). The lessons:

- **The recorded outputs are the oracle for pure parts.** Print what the
  Python `report` wrote for each recorded run into a golden file with a shell
  redirect (a captured string loses its final newline) and compare the port's
  bytes with it. `replay.xsh` reruns every recorded run this way.
- **A fake author turns a live command into a parity run.** Put a fake `pi` first
  on `HOME/.local/bin` that picks a canned reply per task, run the Python and XSH
  command on the same arguments with the real containers, and diff the prompts,
  replies, tool ledgers and stdout. Only timings, container names and run paths
  differ. A fake that picks its scenario by hashing the task id needs a rule both
  languages agree on.
- **Compare file by file, then field by field.** Keys that Python's `json.dumps`
  wrote in insertion order come out sorted from `json.encode`; build the object
  with `pyjson.Member` when a recorded file's key order matters, and say where
  you accepted sorted keys.
- **Reproduce the random stream, not the statistics.** The bootstrap reseeds
  `Random(7)` per call; draw `rounds * tasks` floats once and index into them.
  It is CPU-bound, so a debug-build report of 32 cells takes minutes: test it on
  a one-condition fixture and prove the multi-condition path on real runs.
- **Enum variants resolve by the expected type.** Write `let x: T = .Variant`;
  `T.Variant` often does not parse. Constructor names must be unique per module,
  `run`, `backoff` and `Record` are reserved or built in, a map literal `{CONST: v}`
  keys by the word (assign with an index instead), an empty `{}` block is Unit
  (type an empty `Map[Str]`), and optional struct fields cannot be absent in
  `require`.
- **Tests that wait on a real clock become budget tests.** A backoff test that
  sleeps 60 s is replaced by one whose budget is zero, which asserts the stop
  path; the sleeping path stays a ticket until the delay is injectable.
- **Keep what the digests name.** Task fixtures that preregistrations and recorded
  plans pin by digest stay Python, with their `fixture_host.py`; record the reason
  in the roadmap rather than porting them.
- **Retire the parity tools with the reference.** A script whose only job was
  re-judging with Python (`python_rejudge.py` and its `--judged` mode) goes in the
  same change as the Python harness, and the commit body records the parity runs.

## How to update this guide

When you finish a port, add a reusable lesson here: the Python behavior, the
XSH idiom or remaining gap, the version and platform tested, and a link to the
PR and its test or measurement. Replace stale advice when a producer fix lands
and is verified. Edit [the template](templates/python-porting-guide.md) and
[checked examples](snippets/guide/), then run `make docs` and
`make docs-check`.
