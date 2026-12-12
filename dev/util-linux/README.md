# Util-linux acceptance adapter

The oracle is util-linux 2.42.4-r3 in the pinned x86-64 Linux image.
`inventory.tsv` records the 117 executable paths owned by packages with APK
origin `util-linux`; the source package commit is
`087ea48145e24307010ba91f403c5ff8f402568c`. The pinned
[APKBUILD](https://github.com/alpinelinux/aports/blob/087ea48145e24307010ba91f403c5ff8f402568c/main/util-linux/APKBUILD)
defines which utilities and features are present.

The inventory separates cohort membership from implementation disposition:
`partial` means native code without full reference proof, and `absent` means
no native implementation was established at that inventory baseline. Neither
grants parity credit, and outside-cohort commands do not enter the behavior
denominator. The inventory still marks `lsipc` absent; its
[behavior map](coverage/lsipc.md) documents the mixed-selector aggregate as
behavior-only. Thirteen approved oracle-crash vectors receive candidate
assertions without oracle-parity credit; their enclosing selector is behavior
evidence only. The other 36 vectors remain exact comparisons.

## Checks

```sh
xsh dev/util-linux/check.xsh -- inventory --check
xsh dev/util-linux/check.xsh -- harness --self-test
xsh dev/util-linux/check.xsh -- source --check core/lsmem.xsh core/tests/test-lsmem.xsh
```

The inventory check compares installed package paths and exact reference
banners. The harness self-test sends TERM during a container and checks that
the owned container is gone before the lease is released, then runs the native
comparison controls. Signal controls distinguish SIGTERM from its shell
exit-status convention. Missing evidence fails; it cannot produce an empty
pass. `dev/tests/test-util-linux-check.xsh` covers the adapter itself: lease
and cleanup controls, selection, output parsing, budgets and product
qualification.

The adapter is `dev/util_linux.xsh`, with its lease protocol in
`dev/leases.xsh`. The exit status is 0 on success, 1 on a failure, 2 for a
refused command line, 75 when another run holds a lease, and 128 plus the
signal number when TERM or INT stops it. `leases.py` keeps the same protocol
for the Python performance harnesses in `dev/performance/` that import it; the
two implementations share the lock files and the cleanup markers.

Native comparisons preserve stdout and stderr bytes, arguments, status, and
fixture state. Reference and candidate see the same fixture. Only version
banners are checked independently. The native contract and regression
selectors live in `core/tests/`.

## Parity

The cohort is `lslocks`, `lsipc`, `lsmem`, `mountpoint`, and `namei`. Each
command runs natively in XSH. The installed utility is a test oracle and is
never the implementation. `coverage/` maps each command's behaviors to cases.

```sh
xsh dev/util-linux/check.xsh -- parity --command lslocks --case NAME
xsh dev/util-linux/check.xsh -- parity --commands lslocks,lsipc
xsh dev/util-linux/check.xsh -- parity --all --require-positive-boundaries
```

Private native cases run with 5 seconds per case for each command, and at
least 120 seconds; a single case is capped at 30 seconds.

A parity case fails when the reference or the candidate did not run, the
fixture inputs differ, an unexpected signal or timeout occurred, or no case
matched the selector. A skipped, unexecuted, or missing behavior is never a
pass. Output normalization is limited to named nondeterminism such as PIDs and
inode IDs, mapped by fixture identity. The exceptions are:

- `--version` output: the XSH banner `NAME (XSH core) VERSION` and the
  util-linux 2.42.4 banner are each asserted on their own.
- The stale `errno` suffix of the `lsmem` diagnostic for a rooted memory
  directory with no numeric entries.
- The thirteen `lsipc` invocations that crash the reference.

Parity, source checks and the harness self-test run
qualified verification products from
`.work/protected-products/util-linux-runtime-SOURCE` in the original checkout.
`SOURCE` is the latest commit that changed a Rust input: `src`, `crates`,
`third_party`, `tests/helpers`, `.cargo`, `Cargo.toml`, `Cargo.lock`,
`build.rs` or `rust-toolchain.toml`. The
directory's `receipt.json` records that commit and the SHA-256 of `xsh`, `xsht`
and `xsh-test-helper`. These commands refuse to run when a Rust input differs
from `SOURCE` or is untracked, when the receipt is missing or names another
commit, or when a product's hash differs from the receipt.

After a Rust change, build the musl verification products from the new source
and qualify them:

```sh
cargo build --locked --profile verification --target x86_64-unknown-linux-musl -p xsh -p xsht --bin xsh --bin xsht --bin xsh-test-helper
xsh dev/util-linux/check.xsh -- qualify-runtime --products "$PWD/target/x86_64-unknown-linux-musl/verification"
```

`qualify-runtime` copies the three products into the directory for the current
Rust source and writes the receipt. It does not replace a directory that
already qualifies other products; remove that directory to requalify. A
directory that holds the products but no receipt is qualified in place when it
is passed as `--products`. The command does not build the products and cannot
prove which source built them; build them from the checkout it names.

### Accepted divergences

The cohort follows util-linux 2.42.4 as built against musl, except for these
recorded differences. A review reports them only if their behavior changes.

- `lslocks`, `lsipc` and `lsmem` use XSH's shared option parser, which
  honours `POSIXLY_CORRECT` and stops permuting at the first operand, as glibc
  `getopt` does; musl ignores the variable. `mountpoint` and `namei` parse their
  own options and ignore it, as musl does.
- `mountpoint` needs procfs: without `/proc/self/mountinfo` it reports an
  error where util-linux 2.42.4 can fall back to `statmount`.
- `lslocks -Q` evaluates regular expressions in XSH's regex dialect, not POSIX
  ERE, with its own syntax-error text and number parsing. The BLOCKER column
  still names a holder whose row `-i` hides.
- When shared-memory segment sizes total at least 2^64 bytes, `lsipc -g`
  reports the full page count rather than wrapping the byte sum modulo 2^64.
- `lsipc` clamps POSIX object times before 1677-09-21 and after 2262-04-11,
  the ends of the nanosecond `Int` range that `fs.stat` and the time formatter
  share.
- User and group names that are not valid UTF-8 print with U+FFFD in `namei`
  and `lsipc`; the `user` and `group` modules return names as text.
- Display width follows XSH's terminal width rules, not musl `wcwidth`, for
  emoji sequences and the few codepoints where they differ, and the shared
  table escaping prints plane noncharacters such as U+1FFFE raw.
- Without System V procfs tables (when procfs is absent or mounted with
  `subset=pid`, or a table file is missing), `lsipc` lists no System V objects, and `lsipc -g` exits 1
  naming the unavailable tables instead of reading limits through `shmctl`,
  `msgctl` and `semctl` as util-linux does. When `/proc/sys` is masked,
  `lsipc -g` exits 1 naming the unreadable limit instead of using those syscalls.
- `lslocks` reads `/proc/locks` before each owner's descriptors; util-linux
  reads the descriptors first. An owner that exits between the two reads loses
  its COMMAND and HOLDERS attribution (`(unknown)`, or `(undefined)` for an OFD
  row, with empty HOLDERS), and an OFD lock it held drops out of `--pid`
  output, where util-linux keeps the row.
- `lslocks` names an OFD lock's file by the descriptor whose `fdinfo` lists
  that lock, which identifies device and inode. util-linux matches the holder's
  descriptors on inode number alone, so when the holder also has open a file on
  another filesystem with the same inode number it can report that file's PATH
  and SIZE instead.
- Without a `/proc` directory, `lslocks` exits 255 without a diagnostic;
  util-linux reports `failed to open /proc` and exits 1.

### Review standard

The independent close review fails a command for a defect in behavior a user
or script relies on: a wrong answer or exit status, a crash, lost or corrupted
data, unsafe output, or a broken documented option. A byte-level difference in
diagnostic wording, layout or character classification against musl or
libsmartcols is recorded here as an accepted divergence or filed as a ticket;
it does not fail the review.

## Acceptance

The cohort's release acceptance is complete. `resources --check` passed on
`ad9bb05a4`, and `close --check` passed on 2026-11-18 at `a105f3d73`, with an
independent review of that commit and the release baseline built from
`c21b814c1`: 227 parity selectors, 5 positive boundaries and 13 required
gates. The `baseline`, `prepare-baseline`, `resources` and `close` modes and
the release-build and batch machinery behind them were removed when the adapter
moved to XSH; Git history before that change has them. The checks above and
parity remain.

Docker work holds the shared performance guard and the exclusive native
guard; lock acquisition is nonblocking. Unresolved container cleanup retains
its scratch, fences the native lease and fails the command.

The private boundary proof also requires fresh procfs and two unprivileged
identities with zero effective capabilities. The five cohort commands report
failed stdout writes as `NAME: write error` and exit 1; default SIGPIPE still
terminates by signal, while ignored SIGPIPE uses the write-error path.
