# XSH-733 M0 steps 1-2: xnet closure manifest check and native compile report

Dated record for XSH-733 M0 steps 1 and 2 (2026-12-30). It measures the live
xnet reachable closure and XSH's native compiler over it; it is evidence, not a
binary claim for `N6-B-UNIT-002`.

## Inputs

- xnet checkout: main `0787714`
- manifest: `dev/n6/native-compile/closure.json`, sha256
  `2d1ae3e0b42d95350fb9cb6e999b0b06974e564d36d98f2ecec74e4626516458`,
  schema_version 1, 7 entrypoints, 44 reachable modules (18,137 lines,
  701,383 B), 18 unreachable modules (5,742 lines, 216,544 B), 14 XSH modules
  with 70 symbols, 18 method calls. The recorded M0 ask and `receipts/m0-probe.txt`
  pin the earlier 42-module manifest `a77b859a299c34117e6c156b70e2c276ce1dc0e9e20b297d23bc4573d25bab1c`
  (653,502 B); this 44-module manifest supersedes it as the live closure.
- XSH base commit: `3ca7c711d` (PR base; the changes are XSH-only, no Rust).
- native-lex: debug build from `c557deb03` (native-lex sources are unchanged
  to `3ca7c711d`), 190,312,288 B, sha256
  `aa7c809b69cbddc25cf99226e1e30c31e97b817ce504c6b43cba0f9e8c999078`.
- xsht: debug build from `c557deb03`.

## Step 1: reachable-set manifest check

`xsh dev/xnet_closure.xsh --manifest <closure.json> --repo <xnet> --xsht <xsht>`
exited 0 on the live manifest and printed:

```text
xnet-closure ok manifest=/Users/josh/repos/laputa-systems/xnet/dev/n6/native-compile/closure.json sha256=2d1ae3e0b42d95350fb9cb6e999b0b06974e564d36d98f2ecec74e4626516458 schema_version=1 generator=dev/n6/native-compile/closure.xsh entrypoints=7 pending=0 reachable_modules=44 reachable_lines=18137 reachable_bytes=701383 unreachable_modules=18 unreachable_lines=5742 unreachable_bytes=216544 xsh_modules=14 xsh_symbols=70 xsh_method_calls=18 surface_modules=45 surface_functions=610 surface_methods=228 files_checked=62
xsh_modules: bytes=8 crypto=6 fs=6 hash=1 io=1 json=3 linux=11 net=6 path=7 process=6 random=1 sqlite=3 time=4 unix=7
entrypoints: src/adapter/loop.xsh src/control/controller.xsh src/node/agent.xsh src/node/daemon.xsh src/node/node.xsh src/path/agent.xsh src/relay/relay.xsh
pending_entrypoints: none
```

Checks performed:

- schema_version is 1; generator is non-empty; unknown fields are ignored.
- entrypoints, pending entrypoints, reachable/unreachable modules, xsh_modules,
  symbols and used_by lists are sorted and duplicate-free; every module path is
  `src/*.xsh`; entrypoints are reachable modules; pending entries are absent
  from the reachable set.
- reachable, unreachable and all totals recompute from the module rows, and
  the reachable and unreachable path sets are disjoint.
- every xsh_modules name is a standard XSH module in `xsht api summary
  --format jsonl` (45 modules, 610 module functions, 228 distinct receiver
  methods); every symbol member is a function of that module or a receiver
  method; every method-call name is a receiver method or a standard module
  function.
- with `--repo`: all 62 module files exist under xnet with matching byte size
  and line count; every `use` in the 44 reachable modules names a reachable
  local module or a standard module listed in xsh_modules; pending entries do
  not exist under the repo.

Eight surface notes were printed on the live manifest (not drift):

- Six `path.*` symbols are textual matches in the manifest generator, not
  `path` module functions: `path.byte_len` is a `Str` method; `path.chmod`,
  `path.kind`, `path.metadata`, `path.mkdir` and `path.remove` are `Path` or
  `FsRoot` methods.
- `connect` and `listen` in xsh_method_calls are module functions
  (`linux.connect`, `net.connect`, `ssh.connect`; `linux.listen`, `net.listen`),
  not receiver methods.

So the manifest's xsh_modules and xsh_method_calls are conservative textual
over-approximations; every name resolves on the XSH runtime surface, and no
name is unknown. `dev/tests/test-xnet-closure.xsh` covers the valid manifest,
each drift class (schema, totals, duplicates, order, unknown module/symbol/
method, repository bytes/lines/missing file, imports, pending entrypoints),
the note path and the live registry surface.

## Step 2: compile report over the closure

`native-lex package [--hybrid] SCRIPT DIRECTORY` accepts one entry script and
resolves its imports with `XSH_MODULE_PATH=<xnet>/src:<xnet>`. The report runs
it over all 7 closure entrypoints in strict and hybrid modes, canonicalizes
function names to `<repo-relative module path>.<function>` (entrypoint-local
functions take the entrypoint path; embedded names such as
`<xsh-stdlib:sqlite>.apply` stay as printed), and unions by function name.
Compiled function names come from the `Native` entries of the generated
`compiled.rs`; per-function boundary sites come from its `BOUNDARIES_<index>`
tables, and the report fails if those disagree with the package's own counts.
Refusal constructs are normalized by removing the absolute xnet prefix.

### Per entrypoint

| Entrypoint | Functions | Strict compiled | Strict interpreted | Hybrid compiled | Hybrid interpreted | Hybrid boundary sites | Hybrid boundary functions |
|---|---:|---:|---:|---:|---:|---:|---:|
| `src/adapter/loop.xsh` | 77 | 29 | 48 | 38 | 39 | 7 | 6 |
| `src/control/controller.xsh` | 326 | 112 | 214 | 184 | 142 | 95 | 50 |
| `src/node/agent.xsh` | 437 | 156 | 281 | 288 | 149 | 157 | 93 |
| `src/node/daemon.xsh` | 553 | 213 | 340 | 366 | 187 | 168 | 103 |
| `src/node/node.xsh` | 181 | 71 | 110 | 122 | 59 | 68 | 40 |
| `src/path/agent.xsh` | 115 | 47 | 68 | 79 | 36 | 28 | 17 |
| `src/relay/relay.xsh` | 130 | 65 | 65 | 95 | 35 | 29 | 18 |

All 14 package runs succeeded (exit 0). Per-entrypoint sums are 1,819 function
occurrences over 7 programs (many modules are shared); hybrid 1,172 of 1,819
(64.4%) compiled, strict 693 of 1,819 (38.1%).

### Union over the closure

| Mode | Functions | Compiled | Interpreted | Outside closure | Shared functions | Classification conflicts |
|---|---:|---:|---:|---:|---:|---:|
| strict | 817 | 300 (36.7%) | 517 | 5 | 494 | 0 |
| hybrid | 817 | 482 (59.0%) | 335 | 5 | 515 | 0 |

- The union is 812 functions of the 44 reachable modules plus 5 embedded
  `<xsh-stdlib:sqlite>` functions (controller entrypoint only; refused in both
  modes). Closure-only: strict 300 compiled / 512 interpreted, hybrid 482
  compiled / 330 interpreted.
- Hybrid boundary sites: **194 sites in 121 distinct functions**
  (deduplicated by function across entrypoints; no per-function boundary count
  differed between entrypoints). Per-entrypoint boundary sums are 552 sites in
  327 function occurrences.
- The relay entrypoint reproduces the xnet side's probe at the same compiler
  behavior: 95 of 130 functions compiled, 29 boundary sites in 18 functions
  with `--hybrid`.

### Cross-check against the xnet side probe

xnet's measurement-only probe (`lane-m0-probe` @ `9e6558c` from main `0787714`,
driver `dev/n6/native-compile/hybrid-probe.xsh`, receipt
`dev/n6/native-compile/receipts/m0b-hybrid-probe.txt`) measured the same
closure with its own driver. Its numbers match this report for every entrypoint
(compiled/total, boundary sites/functions, strict compiled/total), for the
union (482 compiled / 335 interpreted, 0 mixed; 194 deduplicated boundary sites
in 121 functions across 30 modules; shared-function distribution) and for the
refusal construct counts. The probe binary was built at `ab9d4b64f`; this
report used a debug `native-lex` built from `c557deb03` (no native-lex source
change between the two commits), and the two runs agree exactly.

### Top refused constructs

Strict (top 15 of the top 20 the report prints; 202 distinct combined
construct strings over 517 refused functions, where a function's construct is
the sorted set of every construct that refuses it):

| Count | Construct |
|---:|---|
| 58 | `ExprListBuild` |
| 49 | `ExprModuleCall` |
| 21 | `a parameter of SqliteDb` |
| 18 | `a parameter of SqliteDb, ExprListBuild` |
| 14 | `a parameter of SqliteDb, ExprModuleCall, StmtDefer` |
| 10 | `a call to src/contracts/identity.xsh.ipv4_ok, which is not covered` |
| 8 | `a call to src/contracts/routes.xsh.parse_prefix, which is not covered` |
| 7 | `StmtPrint, ExprAbort` |
| 7 | `a call to src/contracts/identity.xsh.key_from_text, which is not covered` |
| 7 | `a parameter of Error` |
| 6 | `StmtPrint` |
| 5 | `ExprModuleCall, StmtPrint` |
| 5 | `ExprPathFmtString` |
| 5 | `ExprPathFmtString, ExprModuleCall, ExprPathMetadata` |
| 5 | `a call to src/node/lib.xsh.read_optional_regular_bytes, which is not covered` |

Hybrid (top 15 of the top 20; 99 distinct combined construct strings over 335
refused functions; hybrid removes uncovered-callee refusals by turning them
into verified boundary sites):

| Count | Construct |
|---:|---|
| 58 | `ExprListBuild` |
| 49 | `ExprModuleCall` |
| 21 | `a parameter of SqliteDb` |
| 18 | `a parameter of SqliteDb, ExprListBuild` |
| 14 | `a parameter of SqliteDb, ExprModuleCall, StmtDefer` |
| 7 | `StmtPrint, ExprAbort` |
| 7 | `a parameter of Error` |
| 6 | `StmtPrint` |
| 5 | `ExprModuleCall, StmtPrint` |
| 5 | `ExprPathFmtString` |
| 5 | `ExprPathFmtString, ExprModuleCall, ExprPathMetadata` |
| 5 | `a parameter of Path, ExprModuleCall` |
| 5 | `an error that leaves a function without a Result` |
| 5 | `the captured variable session, ExprModuleCall` |
| 4 | `ExprCapture` |

The remaining hybrid refusals are effectful or unlowered admissions: list
builds, module calls, effectful parameters (`SqliteDb`, `Path`, `Error`,
`TcpListener`, `TcpConnection`), `defer`, printing/abort, path format strings
and captured variables.

### Per-module table (44 reachable modules)

| Module | Lines | Bytes | Strict compiled | Strict interpreted | Hybrid compiled | Hybrid interpreted | Hybrid boundary sites |
|---|---:|---:|---:|---:|---:|---:|---:|
| `src/adapter/loop.xsh` | 928 | 28249 | 2 | 26 | 2 | 26 | 0 |
| `src/adapter/looplib.xsh` | 289 | 11368 | 9 | 4 | 11 | 2 | 0 |
| `src/contracts/codec.xsh` | 485 | 20175 | 7 | 22 | 18 | 11 | 22 |
| `src/contracts/control.xsh` | 824 | 40277 | 16 | 19 | 26 | 9 | 15 |
| `src/contracts/dns.xsh` | 167 | 7158 | 3 | 7 | 8 | 2 | 9 |
| `src/contracts/error.xsh` | 8 | 530 | 0 | 0 | 0 | 0 | 0 |
| `src/contracts/identity.xsh` | 311 | 11243 | 7 | 16 | 14 | 9 | 7 |
| `src/contracts/node.xsh` | 409 | 19544 | 3 | 11 | 11 | 3 | 16 |
| `src/contracts/path.xsh` | 146 | 6772 | 7 | 0 | 7 | 0 | 0 |
| `src/contracts/payloads.xsh` | 81 | 3038 | 2 | 8 | 6 | 4 | 2 |
| `src/contracts/policy.xsh` | 192 | 8207 | 2 | 11 | 9 | 4 | 4 |
| `src/contracts/relay.xsh` | 223 | 12374 | 5 | 5 | 7 | 3 | 1 |
| `src/contracts/routes.xsh` | 146 | 5937 | 5 | 5 | 8 | 2 | 4 |
| `src/contracts/wire.xsh` | 231 | 9713 | 11 | 2 | 11 | 2 | 0 |
| `src/control/client.xsh` | 266 | 9274 | 1 | 10 | 2 | 9 | 1 |
| `src/control/config.xsh` | 252 | 9600 | 3 | 8 | 6 | 5 | 2 |
| `src/control/controller.xsh` | 326 | 10973 | 1 | 13 | 2 | 12 | 1 |
| `src/control/enroll.xsh` | 456 | 16398 | 6 | 14 | 7 | 13 | 2 |
| `src/control/keys.xsh` | 88 | 3581 | 0 | 6 | 0 | 6 | 0 |
| `src/control/protocol.xsh` | 867 | 32164 | 20 | 21 | 33 | 8 | 19 |
| `src/control/server.xsh` | 595 | 20797 | 7 | 15 | 10 | 12 | 3 |
| `src/discovery/probe.xsh` | 279 | 12069 | 4 | 11 | 11 | 4 | 3 |
| `src/discovery/stun.xsh` | 216 | 8185 | 0 | 10 | 5 | 5 | 4 |
| `src/node/agent.xsh` | 134 | 4803 | 0 | 2 | 0 | 2 | 0 |
| `src/node/agentlib.xsh` | 1387 | 54213 | 2 | 34 | 14 | 22 | 16 |
| `src/node/apply.xsh` | 550 | 20896 | 23 | 14 | 27 | 10 | 4 |
| `src/node/daemon.xsh` | 1381 | 52042 | 1 | 21 | 2 | 20 | 1 |
| `src/node/daemonlib.xsh` | 619 | 20525 | 32 | 5 | 33 | 4 | 0 |
| `src/node/lib.xsh` | 390 | 13442 | 5 | 19 | 8 | 16 | 3 |
| `src/node/node.xsh` | 868 | 29996 | 11 | 23 | 14 | 20 | 7 |
| `src/path/agent.xsh` | 111 | 3659 | 0 | 2 | 1 | 1 | 0 |
| `src/path/agentlib.xsh` | 597 | 22628 | 5 | 14 | 12 | 7 | 3 |
| `src/path/machine.xsh` | 119 | 4320 | 8 | 0 | 8 | 0 | 0 |
| `src/platform/linux/rtnetlink.xsh` | 430 | 15493 | 17 | 18 | 25 | 10 | 6 |
| `src/platform/linux/wg.xsh` | 471 | 17903 | 12 | 18 | 24 | 6 | 13 |
| `src/policy/firewall.xsh` | 908 | 31328 | 20 | 38 | 44 | 14 | 16 |
| `src/relay/config.xsh` | 261 | 10355 | 1 | 6 | 3 | 4 | 1 |
| `src/relay/engine.xsh` | 59 | 3634 | 2 | 2 | 4 | 0 | 0 |
| `src/relay/frames.xsh` | 66 | 2761 | 8 | 0 | 8 | 0 | 0 |
| `src/relay/queue.xsh` | 79 | 3234 | 4 | 1 | 4 | 1 | 0 |
| `src/relay/relay.xsh` | 93 | 3023 | 0 | 1 | 0 | 1 | 0 |
| `src/relay/server.xsh` | 647 | 28008 | 9 | 10 | 13 | 6 | 3 |
| `src/relay/session.xsh` | 94 | 3837 | 2 | 3 | 5 | 0 | 2 |
| `src/store/registry.xsh` | 1088 | 47657 | 17 | 37 | 19 | 35 | 4 |

Module rows sum to 812 closure functions (strict: 300 compiled / 512 interpreted; hybrid: 482 compiled / 330 interpreted, 194 boundary sites); the 5 embedded sqlite functions are outside the manifest's reachable modules.

## Reproduction

From an XSH checkout at `3ca7c711d`:

```sh
export PATH="$HOME/.local/bin:/usr/bin:/bin"
cargo build --locked -p xsh --features native-lex --bin xsh --bin native-lex
cargo build --locked -p xsht
XNET=/Users/josh/repos/laputa-systems/xnet

./target/debug/xsh dev/xnet_closure.xsh \
  --manifest "$XNET/dev/n6/native-compile/closure.json" \
  --repo "$XNET" --xsht ./target/debug/xsht

./target/debug/xsh dev/xnet_closure_compile_report.xsh \
  --repo "$XNET" --native-lex ./target/debug/native-lex --hybrid --top 20
```

The report prints `native_lex_sha256`, the manifest sha256, per-entrypoint
rows, the union totals, the top `--top` constructs, the 44-module table and
the sorted refused functions with their constructs and entrypoint counts. It
is deterministic for the same inputs and uses
`.work/tmp/xnet-closure-compile-report` as disposable scratch. The `--hybrid`
flag adds the hybrid pass; strict is always measured.

Tests: `dev/tests/test-xnet-closure.xsh` (14 passed) and
`dev/tests/test-xnet-closure-compile-report.xsh` (7 passed, pinning the
package-output and compiled.rs adapters).

## Gaps and next steps

- XSH-743 (`package-summary.json` and per-construct count lines) is not
  implemented; the report parses `native-lex package` text lines and the
  generated `compiled.rs` through typed fail-closed adapters in
  `dev/xnet_closure_compile_report.xsh`, pinned by fixture tests. Compiled
  function names are not printed by `package` today.
- `native-lex package` accepts one script and follows its imports, so the
  closure is measured as 7 entrypoint programs and unioned; there is no
  manifest-driven whole-closure package command yet.
- These are translator coverage counts from a debug `native-lex`, not a built
  binary, binary size, memory or throughput. No `N6-B-UNIT-002` gate is
  claimed; M0b and closure specialization remain ahead.
- For step 3 (whole-program effectful admission on hybrid boundaries), the
  top hybrid refusals name the admissions to cover first: `ExprListBuild`,
  `ExprModuleCall`, `ExprPathFmtString`, `StmtDefer`, `StmtPrint`/`ExprAbort`,
  effectful parameter types (`SqliteDb`, `TcpListener`, `TcpConnection`,
  `Path`, `Error`) and captured variables.
