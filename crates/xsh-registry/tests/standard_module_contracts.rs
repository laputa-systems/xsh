//! The standard module contracts are defined by the API data that `xsht api`
//! prints. The language reference had a prose section with the same rules;
//! this table keeps each of those rules present in the API data.

use xsh_registry::reference::language_references;
use xsh_registry::signature::{api_spec, record_docs};

/// Each API item and the phrases its summary or contract must contain.
const REQUIRED: &[(&str, &[&str])] = &[
    // SQLite
    (
        "module.sqlite",
        &[
            "cannot be used by another worker",
            "Foreign keys are enabled for every connection",
            "does not change the journal or synchronization mode",
            "does not load extensions",
            "busy_timeout bounds lock waiting only",
            "cancellation and within deadlines govern computation",
            "cleanup never commits",
            "An adapter error does not undo earlier SQL effects",
            "primary and extended numeric codes",
            "errors raised by the adapter have null codes",
            "does not use or close the inherited connection before exec or exit",
            "journal or shared-memory files",
            "do not provide an operating-system sandbox",
        ],
    ),
    (
        "module.sqlite.open",
        &[
            "mode defaults to .Create",
            ".ReadWrite requires an existing database",
            "accepts zero through 2147483647ms",
        ],
    ),
    ("module.sqlite.memory", &["busy_timeout defaults to 5s"]),
    (
        "module.sqlite.rows",
        &[
            "Two result columns with the same name fail with SqliteError.InvalidArgument, also when there are no rows",
            "The statement has run by then",
        ],
    ),
    (
        "module.sqlite.migrate",
        &[
            "no write and no write lock",
            "one immediate transaction",
            "a failed or killed upgrade leaves the old version",
            "the caller commits or rolls back",
            "fails with SqliteError.Newer",
        ],
    ),
    (
        "module.sqlite.check",
        &["does not run it", "Parameters are only counted"],
    ),
    (
        "method.SqliteDb.execute",
        &[
            "exactly one statement",
            "whitespace and comments may follow it",
            "Repeated numbered parameters share one binding",
            "named placeholders and incorrect counts fail",
            "Bool binds as 0 or 1",
            "non-finite floats fail",
            "Result columns are rejected before stepping",
        ],
    ),
    (
        "method.SqliteDb.query",
        &[
            "exactly one statement",
            "runs to completion",
            "every row has one cell per column",
            "embedded NUL bytes and null remain distinct",
            "one million cells and 16 MiB",
            "Exceeding either result limit fails",
        ],
    ),
    ("method.SqliteDb.begin", &["mode defaults to .Deferred"]),
    // Archives and patches
    (
        "module.archive",
        &[
            ".Auto detects the compression from the first bytes when reading and from the destination suffix when writing",
            "bounded hand-off",
            "max_output, max_entry, max_entries",
            "32 KiB base allowance",
            "ArchiveError.Limit",
            "An integrity check the decoder cannot verify is rejected",
        ],
    ),
    (
        "module.archive.list",
        &["NeedsSeek", "Unknown metadata is null, never zero"],
    ),
    (
        "module.archive.extract",
        &[
            "never through a symbolic link",
            "refuses existing names",
            "Publication is atomic per entry and is not durable",
            "Absolute paths, parent traversal, symbolic-link escapes and overwrites are rejected unless asked",
            "pathname confinement, not a process sandbox",
        ],
    ),
    (
        "module.archive.create",
        &["no-replace rename", "with mode 0777"],
    ),
    (
        "module.patch.apply",
        &[
            "opened once",
            "atomic for readers and not durable",
            "pathname confinement, not a process sandbox",
        ],
    ),
    // Small modules
    (
        "module.random.bytes",
        &["Not suitable for keys", "zero returns empty bytes", "env effect"],
    ),
    (
        "module.crypto.ed25519_verify",
        &[
            "Ok(false)",
            "crypto-ed25519-public-key-length",
            "crypto-ed25519-signature-length",
            "crypto-ed25519-public-key",
            "crypto-ed25519-provider",
            "crypto-ed25519-hardware",
            "Small-order public keys are accepted",
        ],
    ),
    (
        "module.applet.su_session",
        &["null keeps the selected account's existing passwd-shell policy", "with -c"],
    ),
    // Network
    (
        "module.net",
        &[
            "must be positive",
            "/etc/laputa/trust-policy",
            "laputa-trust-policy-v1",
            "files larger than 1 MiB fail",
            "does not authenticate the policy or enforce monotonic generations",
            "an installed dangling symlink fails",
            "a custom CA bundle cannot override a block",
            "tls_verify: false is rejected",
            "SSL_CERT_FILE selects the authoritative bundle",
            "never scans implicit certificate directories",
            "SSL_CERT_DIR",
            "fails closed",
            "macOS uses the native platform verifier",
            "snapshots the policy and system root bytes",
            "permanently rejects further HTTPS requests from that client",
            "Plain HTTP does not load TLS policy or roots",
            "HTTP_PROXY is ignored",
            "localhost names and loopback addresses always connect directly",
            "never appear in an error",
            "never falls back to a direct connection",
        ],
    ),
    (
        "module.net.request",
        &[
            "`User-Agent: xsh/<version>`",
            "whatever the case of its name",
            "(default 3)",
            "repeated as GET without a body",
            "Authorization, Cookie and an explicit Host header are dropped",
            "effective_url",
            "redirect_count",
            "before its body is read",
            "(default 10 MiB)",
            "exactly max_body_bytes bytes is not truncated",
        ],
    ),
    (
        "module.net.upload",
        &["`User-Agent: xsh/<version>`", "redirect_limit, fail_status and public_only behave as for net.request"],
    ),
    ("module.net.download", &[".NAME.RANDOM.tmp", "created exclusively", "fs.temp_sibling"]),
    ("module.net.pool", &["idle_timeout must be positive"]),
    (
        "module.net.validate_root_bundle",
        &["NetError.TrustStore", "not certificate dates, revocation"],
    ),
    // Filesystem
    (
        "module.fs",
        &[
            "never emulate it",
            "failure.errno",
            "check.removed-fs-function",
            "xsht lint --fix",
            "gets its label to:",
            "fs.executable(mode) tests a mode and stays",
        ],
    ),
    (
        "module.fs.scan",
        &[
            "larger than that of its directory",
            "never followed below path",
            "listed but not entered",
            "could not be read in full, and the scan continues",
            "held in memory",
        ],
    ),
    (
        "module.fs.remove_scanned",
        &[
            "must be the one that was scanned",
            "a file replaced since then is removed",
            "directories above a failure are stale",
            "The given tree does not change",
        ],
    ),
    (
        "module.fs.discover",
        &[
            "returned and not entered",
            "unless keep matches it too",
            "applies only directly inside path",
            "never followed",
            "returned with its error set",
        ],
    ),
    (
        "module.fs.tree_is_stale",
        &[
            "were last modified and last changed before before_ns",
            "stops at the first entry that fails",
            "vanishes meanwhile fails",
            "never followed",
            "nothing stops a later change",
        ],
    ),
    ("module.fs.walk", &["metadata-unavailable", ".gitignore"]),
    ("module.fs.files", &["metadata-unavailable", ".gitignore"]),
    ("module.fs.dirs", &["metadata-unavailable", ".gitignore"]),
    (
        "method.Path.glob",
        &[
            "in byte order without duplicates",
            "never match a leading .",
            "does not follow a symbolic link to a directory",
            "A root that is not a directory also matches nothing",
            "an empty or absolute pattern and an unreadable directory are errors",
            "never reads .gitignore",
        ],
    ),
    ("method.Path.rglob", &["Exactly glob with `**/` before the pattern"]),
    (
        "method.Path.remove",
        &["A missing path is success by default", "lint.redundant-default"],
    ),
    ("method.Path.remove_dir", &["missing paths remain errors"]),
    (
        "method.Path.is_dir",
        &[
            "p.metadata()?.kind == \"dir\"",
            "kind fs-metadata",
            "is false for all three",
            "lint.prefer-path-kind",
        ],
    ),
    (
        "method.Path.exists",
        &["Like test -e", "A missing path is false", "follow_symlinks: false"],
    ),
    (
        "method.Path.executable",
        &["follows symbolic links, as test -x does", "a dangling link", "fs-executable"],
    ),
    (
        "method.Path.write",
        &[
            "0 through 0o7777",
            "narrowed by the process umask",
            "its bits are set first",
            "(fs-chmod) leaves its contents alone",
            "A mode out of range fails with fs-chmod before the file is opened",
            "0o666",
            "lint.prefer-write-mode",
        ],
    ),
    (
        "method.Path.metadata",
        &["does not follow a symbolic link in the last component", "NotFound", "kind symlink"],
    ),
    ("method.Path.write_lines", &["an empty list writes an empty file"]),
    (
        "method.Path.read_lines",
        &["read_text()?.lines()", "not UTF-8", "returns what write_lines wrote"],
    ),
    (
        "method.Path.read_bytes",
        &["even when the reported file size is zero"],
    ),
    (
        "method.Path.read_prefix",
        &["never reads past count", "A negative count fails with kind fs-read"],
    ),
    (
        "module.fs.stat",
        &[
            "fifo, socket, block and char",
            "dev and ino match",
            "anchored at the evaluator's directory inside a cd scope",
            "a dangling link has kind symlink",
        ],
    ),
    (
        "method.Path.chmod",
        &["EOPNOTSUPP", "Linux symlinks report mode 0777"],
    ),
    ("module.fs.link", &["Linux reports EEXIST while macOS reports EPERM"]),
    (
        "module.fs.copy_file",
        &[
            "FICLONE (clonefile on macOS), copy_file_range, or read and write",
            "reflink defaults to never and sparse to auto",
            "turns zero blocks into holes",
            "Equal source and destination identities are refused before any truncation",
            "force never overrides overwrite: false",
            "On macOS reflink clones with clonefile(2)",
        ],
    ),
    ("module.fs.rename_noreplace", &["never falls back to a racy check"]),
    ("module.fs.xattr_set", &["mode defaults to upsert"]),
    ("module.fs.access", &["EACCES or EPERM returns false", "does not authorize a later operation"]),
    ("module.fs.path_limits", &["path_max includes the terminating NUL byte"]),
    ("module.fs.rename_exchange", &["without a temporary-name fallback"]),
    (
        "module.fs.mounts",
        &["EACCES or EPERM", "any other failure fails the listing at that row"],
    ),
    ("module.fs.mount_for", &["A mount that refuses its statistics is an error"]),
    (
        "module.linux.disk_usage",
        &["(EACCES, EPERM) is left out", "fails with the host's error"],
    ),
    (
        "module.fs.open_root",
        &["take RelPath", "should declare it RelPath", "rejects symbolic-link escapes"],
    ),
    (
        "method.FsRoot.children",
        &["sorted by raw bytes by default", "accepts 0 through 65536", "enumeration_succeeded: false"],
    ),
    (
        "method.FsRoot.read_regular",
        &[
            "not-regular-file",
            "oversize",
            "1 MiB and accepts 0 through 16 MiB",
            "at most one byte past the limit",
            "fs-root-read-regular",
            "never reports a bounded prefix",
        ],
    ),
    (
        "method.FsRoot.read_chunks",
        &["at most 64 KiB", "fs-root-read", "not-regular-file"],
    ),
    (
        "module.hash.digest_stream",
        &[
            "only after the stream reports its end",
            "before any pull",
            "closed without being drained",
        ],
    ),
    (
        "method.FsRoot.rename",
        &["refused unless replace: true", "never durable on its own"],
    ),
    (
        "method.FsRoot.fsync",
        &["any parent component is a symbolic link", "neither durability falls back to a weaker call"],
    ),
    ("method.FsRoot.syncfs", &["ENOTSUP", "symbolic link"]),
    ("module.fs.fsync", &["neither durability falls back to a weaker call", ".Barrier"]),
    (
        "method.Path.write_atomic",
        &["`.NAME.RANDOM.tmp`", "the parent directory is not"],
    ),
    (
        "module.fs.temp_sibling",
        &[
            "longer than 243 bytes",
            "six ASCII letters and digits",
            "fs.root_install_file and its _sha256 form",
            "linux.depmod",
            "a name that exists is drawn again",
            "atomic net.download",
        ],
    ),
    (
        "module.fs.root_install_file",
        &["RelPath", "a failed copy leaves the prior destination intact"],
    ),
    ("module.fs.root_install_file_sha256", &["without a second read"]),
    (
        "method.FsRoot.mkdir",
        &["the process umask narrows it", "set-group-ID", "Directories that already exist keep their bits"],
    ),
    (
        "method.FsRoot.tempdir",
        &["mode 0700", "`.tmp-`", "no slash or NUL"],
    ),
    (
        "method.FsRoot.extract",
        &["cannot redirect a write", "may not be symbolic links"],
    ),
    (
        "method.FsRoot.command",
        &[
            "execveat",
            "Result[Command]",
            "interpreted-executable",
            "not-executable",
            "rooted-executable-unsupported",
            "unsupported-platform",
        ],
    ),
    (
        "method.FsRoot.symlink",
        &["Both `target:` and `path:` labels are required", "evaluated in source order"],
    ),
    (
        "module.fs.symlink",
        &["lint.prefer-argument-label", "the order cannot be observed"],
    ),
    // Required argument labels
    ("method.Path.copy", &["required label to:", "check.named-arg"]),
    ("method.Path.rename", &["by name with to:", "check.named-arg"]),
    ("method.Path.hardlink", &["required label at:", "check.named-arg"]),
    ("method.Path.symlink", &["required label to:", "check.named-arg"]),
    ("method.Str.replace", &["required label with:", "check.named-arg"]),
    ("method.Regex.replace", &["required label with:", "check.named-arg"]),
    // Time
    (
        "module.time",
        &[
            "Three clocks never mix",
            "signed epoch nanoseconds",
            "UTC is explicit",
            "lib.date_parse",
        ],
    ),
    ("module.time.now", &["may step in either direction"]),
    ("module.time.monotonic", &["process-local origin"]),
    ("module.time.boottime", &["CLOCK_BOOTTIME", "persist the boot identity"]),
    ("module.time.format", &["65536 bytes"]),
    (
        "module.time.from_calendar",
        &["missing DST hours are rejected", "normalize true explicitly permits libc calendar normalization"],
    ),
    // Regex
    (
        "module.regex",
        &["scripts and other Unicode properties are compile errors", "byte offsets", "(?m)"],
    ),
    // Linux
    (
        "module.linux",
        &[
            "no environment gate or dry-run switch",
            "linux-unsupported",
            "unsupported-platform",
            "test.linux_fake",
        ],
    ),
    ("module.linux.mount", &["keep their exact bytes"]),
    ("module.linux.modinfo", &["reversible byte-quoted representation"]),
    ("module.linux.posix_message_queue_messages", &["Embedded NUL bytes are rejected"]),
    ("module.linux.posix_semaphore_value", &["Embedded NUL bytes are rejected"]),
    ("module.linux.system_v_semaphore_element", &["concurrent operations may change state"]),
    ("module.linux.sg_io", &["CHECK CONDITION", "linux-storage-fake"]),
    ("module.linux.nvme_admin", &["linux-storage-fake"]),
    ("module.linux.ata_identify", &["linux-storage-fake"]),
    ("module.linux.storage_candidates", &["never opens a device node"]),
    ("module.linux.run_in_namespaces", &["linux-fake-unsupported"]),
    ("module.linux.namespaces", &["linux-fake-unsupported"]),
    (
        "module.linux.run_confined",
        &[
            "Landlock ABI 6 or newer",
            "List[Union[Path, FsRoot]]",
            "even after the handle closes",
            "without proves nothing about the child",
            "Not confined",
        ],
    ),
    ("module.linux.recvfrom", &["rights_closed", "MSG_CTRUNC", "raw sockaddr bytes"]),
    ("module.linux.sendto", &["MSG_NOSIGNAL"]),
    ("module.linux.netlink_request", &["NLMSG_DONE of a dump the kernel could not complete"]),
    (
        "module.linux.netlink_route_request",
        &[
            "16384 bytes",
            "16404 bytes",
            "linux-netlink-wrong-sequence",
            "linux-netlink-wrong-port",
            "linux-netlink-multipart-reply",
            "linux-netlink-malformed-reply",
            "linux-netlink-oversized-reply",
            "process effect",
        ],
    ),
    ("module.linux.ioctl", &["nothing in the runtime grants it"]),
    // Unix
    (
        "module.unix",
        &["no environment gate or dry-run switch", "test.unix_fake"],
    ),
    ("module.unix.wait_pid1_event", &["100 ms", "macOS never reports hangup for a FIFO"]),
    (
        "module.unix.shutdown_process_groups",
        &[
            "maximum grace periods",
            "An unreaped zombie still keeps its group present",
            "reconcile every returned exit",
        ],
    ),
    ("module.unix.redirect_fd", &["Buffered output is flushed", "exact_create_mode"]),
    ("module.unix.dup_fd", &["Buffered output is flushed"]),
    ("module.unix.duplicate_fd", &["closed by exec"]),
    (
        "module.unix.exec",
        &["preserves descriptor and signal state", "held working directory"],
    ),
    ("module.unix.exec_env", &["held working directory"]),
    ("module.unix.set_credentials", &["Replaces supplementary groups first, then primary GID, then UID"]),
    ("module.unix.id", &["getgroups(2)"]),
    ("module.unix.set_tty_attrs", &["now, drain or flush", "TIOCEXT"]),
    ("module.unix.tty_table", &["dsusp and status"]),
    ("module.unix.tty_mode", &["eol and eol2"]),
    ("module.unix.fd_info", &["read, write or read_write"]),
    ("module.unix.fd_stat", &["same record as fs.stat"]),
    ("module.unix.seek_fd", &["whence defaults to start"]),
    (
        "module.unix.poll_fds",
        &["up to 64", "a null timeout waits indefinitely", "re-polls every 20 ms"],
    ),
    ("module.unix.read_utmp", &["A trailing partial record is ignored"]),
    (
        "module.unix.connect_stream",
        &["close-on-exec", "finite Duration", "ECONNREFUSED"],
    ),
    (
        "module.unix.listen_stream",
        &["mode 0600", "EADDRINUSE", "stays untouched", "removes the file after use", "107 bytes on Linux, 103 on macOS"],
    ),
    (
        "module.unix.accept_stream",
        &["close-on-exec", "Timeout", "zero timeout", "left before this call"],
    ),
    // Process
    ("module.process", &["failure.errno"]),
    ("module.process.signals", &["EXIT pseudo-signal (0)"]),
    ("module.process.signal", &["SIGRTMIN+N", "CLD, IOT and POLL", "its own name"]),
    ("module.process.kill_group", &["process-missing"]),
    ("module.process.rlimit", &["null is unlimited", "prlimit(2)"]),
    ("module.process.affinity", &["calling thread", "EINVAL"]),
    ("module.process.scheduler", &["calling thread", "negative or missing pid"]),
    ("module.process.io_priority", &["calling thread", "negative or missing pid"]),
    ("module.process.set_signal_action", &["survive unix.exec", "disables the runtime's cancellation"]),
    ("module.process.wait_timeout", &["consumes nothing"]),
    ("module.process.with_cgroup", &["before the program starts", "Nothing creates or removes the cgroup", "never starts the program outside", "Only Linux"]),
    ("module.process.with_confinement", &["linux.run_confined", "never starts the program unconfined", "stays open", "leaves it confined", "Only Linux"]),
    (
        "module.process.with_credentials",
        &["exactly groups", "never starts the program as the caller", "failure after the change leaves it changed", "Only Linux"],
    ),
    // Standard streams
    ("module.io", &["EBADF", "unix.redirect_fd and unix.dup_fd can reopen"]),
    ("module.io.flush_stdout", &["EPIPE", "process.set_signal_action(\"PIPE\", \"default\")"]),
    // Native tests (was language reference section 17)
    (
        "module.test",
        &[
            "evaluated once per file, before its first test",
            "fresh evaluator",
            "its own captured stdout and stderr, environment, mocks, call log and temporary root",
            "including a failed assert",
            "reports it as skipped",
        ],
    ),
    ("module.test.skip", &["test-skip"]),
    (
        "module.test.timeout",
        &[
            "counted from its start",
            "120s by default",
            "unless the run disabled timeouts",
            "raises a canceled error",
            "defers and other cleanup run",
            "reported as a timeout failure",
        ],
    ),
    ("module.test.temp_dir", &["removes after the test"]),
    (
        "module.test.mock",
        &[
            "dns.lookup, dns.resolve_host, dns.reverse, dns.nameservers, net.start, net.request, net.request_many, net.download, net.download_many and net.upload",
            "a matcher is a partial record",
            "default 1",
            "test-unmatched-mock",
            "operations without mocks reach the real host",
        ],
    ),
    ("module.test.calls", &["Only calls to operations that have mocks are recorded"]),
    (
        "module.test.run_xsh",
        &["run_xsh refuses xsh options", "test fakes do not cover xsht trace runs"],
    ),
    (
        "module.test.expect",
        &[
            "`status` is required",
            "default to none",
            "names every mismatch",
            "status, stdout and stderr in full",
            "`test.expect(...)?` is a statement",
        ],
    ),
    (
        "module.test.linux_fake",
        &[
            "`test.run_script` and `test.run_xsh`",
            "no environment variable or xsh option enables it",
            "`file_project` (a u32)",
            "test-linux-fake",
            "linux-fake-log",
            "arrays of byte values",
            "linux-ipc-observation without writing a log entry",
            "linux-fake-unsupported",
            "still reach the host",
            // storage_fixture
            "re-read on every call and the first matching line answers it",
            "linux-storage-fake",
            "reported with its line number",
            "`direction` (none, from_device or to_device; default none)",
            "which a line needs to match anything",
            "`cdb`, `data_out`, `sense` and `data` are base64 text",
            "even when it also has response fields",
            "calls the function then refused",
            // netlink_fixture
            "linux-netlink-fake",
            "anonymous in-memory files that unix.close_fd releases",
            "each matched only when present",
            "1 when the request's is 0",
            "sequence 1 and port id 4242",
            "a line without datagrams fails the call with ETIMEDOUT",
            "bit n is group n+1",
            "a receive fails with EAGAIN",
            "set_socket_timeout with `fd` and `timeout_ms`",
            // network_replay
            "Calls must arrive in line order",
            "linux-netlink-replay",
            "an error number of 1 or 13 is a permission denial",
            "without the live retry",
            "exits non-zero with a linux-netlink-replay message",
        ],
    ),
    (
        "module.test.unix_fake",
        &[
            "only the test harness installs it",
            "shutdown_process_groups",
            "Every other entry still reaches the host",
            "test-unix-fake",
            "unix-fake-log",
            "`OP [KEY=VALUE]... [?KEY=VALUE]...`",
            "any setting except `log` and `replay`",
            "[A-Za-z0-9_.,-] and at most 32 bytes",
            "a file with no observations are refused",
            "lines starting with # are skipped",
            "in either order",
            "unix-fake-replay",
            "reap_child_events needs `child_pid`",
            "other results fall back to the fixed defaults",
            "A script run under the fake that ends with lines unconsumed exits non-zero",
        ],
    ),
    // Templates
    ("module.template", &["read the environment"]),
    (
        "module.template.render",
        &[
            "{{$}} is the root data",
            "null ranges as empty",
            "sorted key order",
            "top level only",
            "nest at most 64 deep",
            "so {{-3}} is the number -3",
            "\\\\ \\\" \\n \\t \\r",
            "the last argument of the next stage",
            "default DEFAULT X (X when truthy, else DEFAULT)",
            "operand-returning",
            "equals only null",
            "Parentheses and {{$x := ...}} assignment actions are not supported",
            "empty Str, List, Map and record values are falsy",
            "emitting null, a List or a Map is an error",
            "a syntax error in an unexecuted branch still fails",
            "template-syntax",
            "template-render",
            "including inside if",
            "template:LINE:COLUMN:",
            "column counted in characters",
        ],
    ),
];

/// Standard records and the phrases their summary or contract must contain.
const REQUIRED_RECORDS: &[(&str, &[&str])] =
    &[("TestContext", &["`name`", "`file`", "`temp_root`", "`core_dir`", "`xsh_bin`"])];

/// Language reference items that carry rules of the standard API.
const REQUIRED_LANGUAGE: &[(&str, &[&str])] = &[
    ("core.results", &["structured error located at its call site"]),
    ("core.procs", &["by position or by name", "with is a keyword"]),
    ("core.schema-validation", &["unchecked Any receiver must be validated"]),
    (
        "core.native-tests",
        &[
            "check as Result[Unit]",
            "may be `_` or omitted",
            "Without an effect clause a test is unrestricted",
            "check.test-top-level",
            "check.test-export",
            "parse.test-nested",
            "never executes its tests",
        ],
    ),
];

#[test]
fn standard_module_contracts_keep_their_rules() {
    let spec = api_spec();
    let mut missing = Vec::new();
    for (id, phrases) in REQUIRED {
        let Some(docs) = spec.docs(id) else {
            missing.push(format!("{id}: no API item"));
            continue;
        };
        for phrase in *phrases {
            if !docs.summary.contains(phrase) && !docs.contract.contains(phrase) {
                missing.push(format!("{id}: {phrase}"));
            }
        }
    }
    assert!(missing.is_empty(), "missing contract phrases:\n{}", missing.join("\n"));
}

#[test]
fn standard_records_keep_their_rules() {
    let mut missing = Vec::new();
    for (name, phrases) in REQUIRED_RECORDS {
        let docs = record_docs(name);
        for phrase in *phrases {
            if !docs.summary.contains(phrase) && !docs.contract.contains(phrase) {
                missing.push(format!("record.{name}: {phrase}"));
            }
        }
    }
    assert!(missing.is_empty(), "missing record phrases:\n{}", missing.join("\n"));
}

#[test]
fn language_references_keep_standard_api_rules() {
    let references = language_references();
    let mut missing = Vec::new();
    for (id, phrases) in REQUIRED_LANGUAGE {
        let Some(item) = references.iter().find(|item| item.id == *id) else {
            missing.push(format!("{id}: no language reference"));
            continue;
        };
        for phrase in *phrases {
            if !item.docs.contract.contains(phrase) {
                missing.push(format!("{id}: {phrase}"));
            }
        }
    }
    assert!(missing.is_empty(), "missing reference phrases:\n{}", missing.join("\n"));
}

#[test]
fn standard_module_contracts_do_not_point_at_the_language_reference() {
    for (id, docs) in api_spec().docs_entries() {
        assert!(
            !docs.contract.contains("language reference"),
            "{id} sends the reader to prose instead of stating its contract"
        );
    }
}
