use super::{ApiDocs, MethodReceiver, MethodReceiverSig, ModuleEntry};
use std::collections::BTreeMap;

pub fn module_api_id(module: &str, function: &str) -> String {
    format!("module.{module}.{function}")
}

pub fn method_api_id(receiver: MethodReceiver, method: &str) -> String {
    format!("method.{}.{}", receiver_name(receiver), method)
}

/// Returns module functions that construct or initialize values of a type.
/// These associations enrich API discovery only; runtime dispatch is unchanged.
pub fn associated_module_functions(
    receiver: MethodReceiver,
) -> &'static [(&'static str, &'static str)] {
    match receiver {
        MethodReceiver::Map => &[("map", "empty")],
        MethodReceiver::TcpListener => &[("net", "listen")],
        MethodReceiver::TcpConnection => &[("net", "connect")],
        MethodReceiver::UdpSocket => &[("net", "udp_bind")],
        MethodReceiver::HttpStream => &[("net", "open")],
        MethodReceiver::Http2Connection => &[],
        MethodReceiver::FsRoot => &[
            ("fs", "open_root"),
            ("fs", "tempdir"),
            ("fs", "project_root"),
            ("fs", "user_root"),
        ],
        MethodReceiver::FsFile => &[("fs", "open_file")],
        MethodReceiver::SharedMap => &[("fs", "map_shared")],
        _ => &[],
    }
}

pub fn receiver_name(receiver: MethodReceiver) -> &'static str {
    match receiver {
        MethodReceiver::PathConstructor => "Path",
        MethodReceiver::Result => "Result",
        MethodReceiver::EnvPathList => "EnvPathList",
        MethodReceiver::Path => "Path",
        MethodReceiver::Int => "Int",
        MethodReceiver::Float => "Float",
        MethodReceiver::List => "List",
        MethodReceiver::Map => "Map",
        MethodReceiver::Record => "Record",
        MethodReceiver::Stream => "Stream",
        MethodReceiver::Str => "Str",
        MethodReceiver::Bytes => "Bytes",
        MethodReceiver::Status => "Status",
        MethodReceiver::Digest => "Digest",
        MethodReceiver::FsTree => "FsTree",
        MethodReceiver::Regex => "Regex",
        MethodReceiver::ProcessHandle => "ProcessHandle",
        MethodReceiver::NetJob => "NetJob",
        MethodReceiver::FsRoot => "FsRoot",
        MethodReceiver::FsFile => "FsFile",
        MethodReceiver::SharedMap => "SharedMap",
        MethodReceiver::SqliteDb => "SqliteDb",
        MethodReceiver::TcpListener => "TcpListener",
        MethodReceiver::TcpConnection => "TcpConnection",
        MethodReceiver::UdpSocket => "UdpSocket",
        MethodReceiver::HttpStream => "HttpStream",
        MethodReceiver::Http2Connection => "Http2Connection",
        MethodReceiver::NonEmpty => "NonEmpty",
        MethodReceiver::RelPath => "RelPath",
        MethodReceiver::Set => "Set",
    }
}

pub(super) fn build_api_docs(
    modules: &[ModuleEntry],
    methods: &[MethodReceiverSig],
) -> BTreeMap<String, ApiDocs> {
    let mut docs = BTreeMap::new();
    for module in modules {
        insert(
            &mut docs,
            format!("module.{}", module.name),
            module_docs(module.name),
        );
        for function in &module.sig.functions {
            insert(
                &mut docs,
                module_api_id(module.name, function.name),
                module_function_docs(module.name, function.name),
            );
        }
    }
    for receiver in methods {
        for method in &receiver.methods {
            insert(
                &mut docs,
                method_api_id(receiver.receiver, method.name),
                method_docs(receiver.receiver, method.name),
            );
        }
    }
    docs
}

fn insert(docs: &mut BTreeMap<String, ApiDocs>, id: String, value: ApiDocs) {
    assert!(
        docs.insert(id.clone(), value).is_none(),
        "duplicate API documentation for '{id}'"
    );
}

fn module_docs(module: &str) -> ApiDocs {
    let (summary, contract) = match module {
        "applet" => (
            "Internal primitives for shipped core applet scripts.",
            "This module is reserved for the maintained core applets rather than general scripts.",
        ),
        "archive" => (
            "Archive creation, extraction, listing, compression, and decompression.",
            "Extraction APIs preserve their rooted destination boundary and reject unsafe archive paths. format selects .Tar, .Zip or .Cpio and compression selects .Auto, .Plain, .Gzip, .Bzip2, .Xz, .Lzma or .Zstd; .Auto detects the compression from the first bytes when reading and from the destination suffix when writing. A source stream is read as the archive is processed, a script-produced stream through a bounded hand-off to the archive reader. One shared budget (max_output, max_entry, max_entries, with fixed metadata and decoder-workspace limits) bounds every layer. XZ checks its estimated decoder workspace for every block and concatenated member, including filter state and the decoder's 32 KiB base allowance; the 64 KiB input buffer is additional, so this is not a limit on all allocator use. Exceeding the workspace limit reports ArchiveError.Limit while reading; allocation and source I/O failures remain I/O errors. An integrity check the decoder cannot verify is rejected.",
        ),
        "bytes" => (
            "Byte inspection, encoding, decoding, copying, and hashing helpers.",
            "Keep binary data as Bytes until an explicit text or display boundary.",
        ),
        "cli" => (
            "Script command-line parsing into typed option records.",
            "Descriptors define the stable script-facing command-line contract.",
        ),
        "compression" => ("Compression of files, standard streams and bytes in memory.", "transform works on files and streams; compress and decompress work on Bytes. In transform, null paths select standard input and output; named destinations are created exclusively unless overwrite is true."),
        "crypto" => (
            "Ed25519 and ECDSA P-256 signatures, P-256 ECDH, AES-128-GCM, AES key unwrap, RSA PKCS#1 v1.5 verification, HMAC, HKDF-SHA256 and PBKDF2.",
            "Verification accepts raw message bytes and detached signatures. HMAC tags and AEAD associated data cover raw message bytes. Graviola operations need its CPU features (AES, PCLMULQDQ, ADX, AVX2) and report crypto-*-hardware when a feature is missing. The SHA-1 and AES key unwrap operations use RustCrypto.",
        ),
        "locale" => ("Locale numeric and month metadata.", "Reads an explicit locale without changing process or thread locale. Bytes retain their encoding. musl uses a committed GNU libc metadata projection with exact supported names and aliases; other targets query installed native locales. Unavailable names return errors. This does not provide collation or character classes."),
        "numeric" => ("Native C long double text conversion.", "Uses an isolated C locale and the target C long double precision and range; values never pass through XSH Float."),
        "cpu" => ("CPU capability queries.", ""),
        "darwin" => (
            "Apple Silicon Hypervisor.framework virtualization: VMs, guest memory, vCPUs, registers, interrupts and the GIC.",
            "Every entry acts on the host through Hypervisor.framework and requires the com.apple.security.hypervisor entitlement; the process effect makes those calls explicit. On any other platform, and on Intel macOS, every entry including hv_registers, hv_sys_registers and hv_simd_registers fails with HvError.Unsupported. A binary without the entitlement fails with HvError.Denied, and a second hv_vm_create while the process VM lives fails with HvError.Busy. The module owns at most one VM per process and one host thread per vCPU, because Hypervisor.framework binds a vCPU and its registers to the thread that created it: hv_vcpu_create starts that thread, hv_resume arms it without waiting, hv_exited returns a descriptor that becomes readable when the vCPU has an exit, hv_take_exit reports the exit once and clears it, and hv_stop asks every running vCPU of the VM to leave the guest, which reports Canceled. A vCPU's registers, system registers and timer state are readable and writable only while it is stopped, which is the state after hv_take_exit and before hv_resume; hv_resume refuses a vCPU whose exit has not been taken. vm, vcpu and the descriptor hv_exited returns are integers the script owns: hv_vm_destroy destroys any remaining vCPUs, hv_vcpu_destroy stops a running vCPU first, and the descriptor is closed with unix.close_fd. hv_vm_map pins the SharedMap it maps: memory.close fails with fs-map while a VM maps any of it, and hv_vm_unmap, hv_vm_destroy or closing the mapping's range release the pin. Guest addresses, host offsets and lengths are multiples of hv_page_size, a positive length cannot wrap, and two live mappings cannot share guest addresses or host pages. GIC entries report HvError.Unsupported when the host lacks the GIC v3 device; Hypervisor.framework has no destroy for it, so hv_gic_destroy releases XSH's claim and the device ends with the VM. GIC v3 state accessors read and write distributor, redistributor and ICC registers of the created device; redistributor and ICC accesses run on the vCPU's own thread.",
        ),
        "diff" => ("Unified diff generation.", ""),
        "dns" => (
            "DNS lookup and name resolution helpers.",
            "Network and lookup failures remain typed error data.",
        ),
        "elf" => (
            "ELF file-format inspection and dynamic dependency metadata.",
            "",
        ),
        "random" => ("Cryptographic and non-cryptographic random bytes.", "Use random.secure_bytes for keys, tokens and other secrets, and random.bytes for test data."),
        "env" => (
            "Environment variable and PATH manipulation.",
            "Environment changes are explicit values or lexical overlays.",
        ),
        "error" => (
            "Expected validation failure construction.",
            "error.fail returns validation Result data; propagating it requires the enclosing error effect.",
        ),
        "fs" => (
            "Filesystem reads, writes, metadata, links, permissions, locking, and installation.",
            "Filesystem APIs use typed Path values and return structured records at metadata boundaries. File-utility primitives report the kernel's view and never emulate it: a facility the host or filesystem lacks fails with its errno (failure.errno), so callers test for EOPNOTSUPP, EXDEV or EEXIST rather than parse messages. An operation on one path is a Path method. The fs functions that took the path first and did the same (chmod, copy, executable of a path, exists, metadata, mkdir, read_text, remove, rename, write and write_atomic, with their command forms) were removed: a call of one is check.removed-fs-function, which names the method. Where the first argument is statically a Path or a string literal the diagnostic carries the rewrite that xsht lint --fix applies: that argument moves in front of the call, the rest stays as written so operands are still evaluated left to right, and the destination of copy and rename gets its label to:. Text that is not a literal is converted first with Path(text); a command form, a comment beside the path, or a literal with no p-string spelling is rewritten by hand. fs.executable(mode) tests a mode and stays.",
        ),
        "group" => (
            "Unix group lookup records.",
            "Host lookup failures remain typed error data.",
        ),
        "hash" => (
            "Digest calculation and checksum verification.",
            "Hash file contents as bytes, not formatted text.",
        ),
        "csv" => ("Delimited tables with explicit header, delimiter and column options.", "Plain fields remain strings; use codec.decode_as or codec.read_as for explicit schema-guided lexical conversion."),
        "codec" => ("Structured text encoding, decoding, and files.", "Formats use fixed identifiers and reject values without a faithful representation."),
        "yaml" => ("YAML 1.2 decoding, encoding, and files.", "Custom tags and conflicting merged keys are rejected."),
        "toml" => ("TOML decoding, encoding, and files.", "Datetime values have no XSH representation and are rejected."),
        "ini" => ("Case-preserving INI decoding, encoding, and file helpers.", "Untyped fields remain strings."),
        "io" => ("Script stdin and stdout helpers.", "Standard descriptors absent when the process starts stay logically closed: stdin reads and descriptor operations fail with EBADF, and buffered output reports EBADF when flushed. Empty output does not need an open stream. Child commands inherit that absence unless an explicit redirection replaces the stream; unix.redirect_fd and unix.dup_fd can reopen a standard stream."),
        "json" => (
            "JSON encoding, decoding, files, and streams.",
            "Parsed JSON is dynamic; require a schema before trusting fields.",
        ),
        "linux" => (
            "Linux-specific boot, mount, device, and shutdown operations.",
            "This is a narrow privileged surface with platform and host-global constraints. linux entries act on the host as soon as they are called, including destructive ones (halt, reboot, mount, insmod, link and address changes, write_partition_table). There is no environment gate or dry-run switch; the process effect is what makes these calls explicit. On other platforms entries fail with linux-unsupported, except posix_semaphore_value, posix_message_queue_messages and system_v_semaphore_element, which fail with unsupported-platform. Native tests can install test.linux_fake. Network primitives move bytes between a script and the kernel: packet and message layouts stay in the script, and the system-call wrappers fail with the kernel errno.",
        ),
        "list" => ("List collection helpers.", ""),
        "map" => ("Map collection helpers.", ""),
        "set" => ("Set constructors.", ""),
        "mime" => ("MIME type lookup and media-type parsing helpers.", ""),
        "module" => (
            "User module loading helpers.",
            "Dynamic module values require an explicit contract before use.",
        ),
        "net" => (
            "HTTP request, transfer, and connection-pool helpers.",
            "Network failures remain typed error data. Every HTTP request timeout (timeout, dns_timeout, connect_timeout, tls_timeout, headers_timeout, body_idle_timeout) and a pool's idle_timeout must be positive. HTTPS clients read the optional administrator policy at /etc/laputa/trust-policy: UTF-8 with LF line endings and a final LF, the first line laputa-trust-policy-v1, then a line generation N where N is a positive canonical decimal u64, then zero or more lines blocked-spki-sha256 followed by 64 lowercase hexadecimal digits. Duplicate hashes, unknown lines, CRLF and files larger than 1 MiB fail. XSH does not authenticate the policy or enforce monotonic generations; Laputa authenticates it before it atomically publishes this root-administered file, and Laputa installations must provide it. A truly absent path allows general XSH use; an installed dangling symlink fails. A blocked SHA-256 SPKI digest rejects every supplied peer certificate with that key, including unused intermediates and alternate cross-signed certificates; a custom CA bundle cannot override a block, and blocked anchors are excluded even when the peer omits them from its chain. With a policy installed, tls_verify: false is rejected, because an unverified peer can omit its issuer and hide that issuer's key; without a policy the option remains. Verified TLS keeps hostname and handshake-signature checks. On Linux SSL_CERT_FILE selects the authoritative bundle; otherwise XSH selects the first existing canonical bundle and never scans implicit certificate directories. Directories named by SSL_CERT_DIR add roots from regular files, following symlinks. An unreadable or malformed selected bundle or configured extra root fails closed. macOS uses the native platform verifier unless a CA bundle is selected; supplied peer certificates still follow the SPKI policy, but native anchors the peer omits stay under macOS policy because the platform verifier does not expose its selected anchor, while explicit bundles follow XSH anchor blocks. Custom CA bundles are read when the client is created. The first HTTPS request snapshots the policy and system root bytes. Before each later admission to the HTTP transport, including redirects and pooled connections, XSH compares the current files with that snapshot, and an observed change, removal or malformed replacement permanently rejects further HTTPS requests from that client: recreate the pool with net.close_pool, net.close_all_pools or net.pool, or restart the process, to load new trust. Operations already admitted to the transport may finish, including internal queues, retries, TLS resumption and response streams; operations submitted but not yet admitted must pass the current snapshot check, so immediate cutover requires draining or restarting the workload. Plain HTTP does not load TLS policy or roots. Requests, downloads and uploads use the HTTP proxy that the environment of the call names, by curl's rules: https_proxy or HTTPS_PROXY for https URLs, http_proxy for http URLs, and all_proxy or ALL_PROXY where the variable of the scheme is unset. The lowercase name wins and an empty value counts as unset. HTTP_PROXY is ignored, because a CGI server fills it from a client's request header. no_proxy or NO_PROXY lists hosts, domains with their subdomains, addresses and address ranges that connect directly, or is * for every host. Unlike curl, localhost names and loopback addresses always connect directly. An https request opens a CONNECT tunnel, so TLS, certificate checks and the trust policy apply to the server as without a proxy; for a proxy that issues its own certificates, SSL_CERT_FILE or ca_certificate names a bundle with its CA. An http request is sent to the proxy whole. A user and password in the proxy URL are sent to the proxy only and never appear in an error. Only http:// proxies are supported. A proxy that is unusable, unreachable or refuses the tunnel fails the request with NetError.Connect; XSH never falls back to a direct connection. connect_timeout bounds the connection to the proxy and then its answer. A caller's own Proxy-Authorization header replaces the URL's user and password on a forwarded http request; where the environment names a proxy, that header is dropped from a request that the server itself reads, through a tunnel or directly. The TCP and TLS sockets of net.connect, SSH and DNS queries do not use a proxy. Releases before proxy support connected directly whatever these variables said, so a program that already runs with them set starts using the proxy.",
        ),
        "sqlite" => (
            "Embedded SQLite databases and transactions.",
            "Connections are evaluator-owned resources: a handle belongs to its evaluator and cannot be used by another worker. Foreign keys are enabled for every connection. The module does not change the journal or synchronization mode and does not load extensions. busy_timeout bounds lock waiting only; cancellation and within deadlines govern computation. Closing a database rolls back unfinished work, and with releases its database on every exit; cleanup never commits. An adapter error does not undo earlier SQL effects, so use an explicit transaction when a group of statements must be atomic. Operations fail with SqliteError, which carries an operation and a message; engine errors carry SQLite's primary and extended numeric codes where available, and errors raised by the adapter have null codes. External commands may run while a database is open; a child created for a command does not use or close the inherited connection before exec or exit. SQLite may create journal or shared-memory files beside a file database. Typed paths and effects do not provide an operating-system sandbox.",
        ),
        "ssh" => (
            "Native SSH connections and remote command execution.",
            "Host trust is mandatory: a pinned fingerprint or a known_hosts file. A remote exit status or signal is a result; every failure is an SshError variant that says whether the request may have reached the server. A session is an owned capability.",
        ),
        "patch" => (
            "Rooted patch application.",
            "Patch paths are constrained to the supplied root.",
        ),
        "path" => (
            "Path normalization and resolution.",
            "Path conversion is explicit at string and filesystem boundaries.",
        ),
        "process" => (
            "Process discovery, command construction, execution, spawning, and signals.",
            "Process status data and runtime failures are distinct contracts. Process-control primitives report the kernel's view and never emulate it; every failure carries failure.errno.",
        ),
        "syntax" => (
            "Inspect immutable XSH source snapshots.",
            "Queries read the supplied source only, without following imports. Spans are UTF-8 byte offsets local to that source snapshot.",
        ),
        "record" => ("Record inspection helpers.", ""),
        "regex" => (
            "Regex compilation, matching, captures, and replacement.",
            "Regex syntax is the common Rust regex surface, plus look-around (?=...), (?!...), (?<=...) and (?<!...) and backreferences \\1 and (?P=name) with CPython re behavior: a look-behind has a fixed width, and a reference to a group that did not match fails. \\d, \\s, \\w and \\b are ASCII; under the (?u) flag they mean what CPython re means for str (letters and numbers as of Unicode 16), while (?i) folds only ASCII. \\p{L} and \\P{L} match by general category in any of its short names, such as L, Lu, M, N, P, S or Z, with or without (?u); scripts and other Unicode properties are compile errors. A pattern without look-around or backreferences searches in time linear in pattern size times text length. One with either backtracks, which can take exponential time: each search may take 1000000 steps plus 200 per byte of text, after which the call fails with a runtime error instead of answering. Match offsets are byte offsets. ^ and $ anchor to the start and end of the whole text, so a pattern ending in $ does not match before a final line feed: trim line-oriented input with .trim() or use (?m) to anchor at line breaks.",
        ),
        "shlex" => (
            "POSIX-like shell word rendering helpers.",
            "Rendering does not create implicit shell execution.",
        ),
        "system" => ("Host system identity records.", ""),
        "test" => (
            "Native XSH test assertions, temp resources, and host-effect mocks.",
            "Use native tests for focused XSH behavior coverage. A test file's imports and module bindings are evaluated once per file, before its first test, and each test then runs in a fresh evaluator started from that state, with its own captured stdout and stderr, environment, mocks, call log and temporary root (ctx.temp_root, removed after the test). Under coverage tracing the module bindings are evaluated again for each test. A test passes when its body returns Ok. It fails when the body propagates an Err, including a failed assert, or raises a runtime diagnostic; an Err of kind test-skip, which test.skip returns, reports it as skipped.",
        ),
        "template" => (
            "Text templates for configuration files and generated documents.",
            "Templates read data but cannot call XSH functions, read the environment, or reach the host; missing fields are errors.",
        ),
        "time" => (
            "Clock, sleep, command measurement, and duration display.",
            "Three clocks never mix: time.now is wall-clock time that may step in either direction, time.monotonic has a process-local origin, and time.boottime is shared by every process of one boot. Calendar conversion returns signed epoch nanoseconds, so dates outside that integer range fail. Local conversion follows the process timezone; UTC is explicit. Civil formatting uses the host calendar and locale through time.format. Human and relative date grammar belongs to the XSH lib.date_parse module used by date and touch, which can take an explicit baseline and follows libc for missing DST hours; there is no whole-parser native API.",
        ),
        "tui" => (
            "Terminal styling, control sequences, and width-aware text padding.",
            "",
        ),
        "unix" => (
            "Unix process-group, PID 1, hostname, uptime, exec, and reaping helpers.",
            "Unix host operations have platform, privilege, and process-lifecycle constraints. unix entries act on the host when called: set_hostname, set_tty_attrs, pid1_setup, process-group spawns and signals, and exec have no environment gate or dry-run switch. Native tests use test.unix_fake instead of the host.",
        ),
        "user" => (
            "Unix user lookup records.",
            "Host lookup failures remain typed error data.",
        ),
        "utils" => ("Process-scoped utility helpers.", ""),
        _ => panic!("missing module documentation for '{module}'"),
    };
    ApiDocs {
        summary: summary.to_string(),
        contract: contract.to_string(),
        example: crate::examples::source(&format!("module.{module}")),
        tags: vec![module.to_string()],
    }
}

fn module_function_docs(module: &str, function: &str) -> ApiDocs {
    let doc = function_doc(module, function)
        .unwrap_or_else(|| panic!("missing function documentation for {module}.{function}"));
    ApiDocs {
        summary: doc.summary.to_string(),
        contract: doc.contract.to_string(),
        example: crate::examples::source(&module_api_id(module, function)),
        tags: api_tags(module, function, doc.tags),
    }
}

#[derive(Clone, Copy)]
struct DocRow {
    summary: &'static str,
    contract: &'static str,
    tags: &'static [&'static str],
}

fn api_tags(scope: &str, name: &str, tags: &[&str]) -> Vec<String> {
    let mut result = Vec::new();
    for tag in std::iter::once(scope)
        .chain(std::iter::once(name))
        .chain(tags.iter().copied())
    {
        if !result.iter().any(|existing| existing == tag) {
            result.push(tag.to_string());
        }
    }
    result
}

fn function_doc(module: &str, function: &str) -> Option<DocRow> {
    let docs: Option<(&'static str, &'static str, &'static [&'static str])> = match (
        module, function,
    ) {
        ("system", "locale_numeric_info") => Some(("Reads locale decimal and thousands separators.", "Returns decimal_point and thousands_separator as Bytes for the explicit locale's numeric category. Empty or NUL-containing names return locale-name; unavailable or unsupported metadata returns locale-unavailable. musl reads an immutable GNU libc byte projection; other targets query an isolated installed native locale.", &["locale", "numeric"])),
        ("system", "locale_time_info") => Some(("Reads locale abbreviated month names.", "Returns twelve Bytes entries in calendar order, January through December, for the explicit locale's time category. Empty or NUL-containing names return locale-name; unavailable or unsupported metadata returns locale-unavailable. musl reads an immutable GNU libc byte projection; other targets query an isolated installed native locale.", &["locale", "time"])),
        ("system", "parse_long_double") => Some(("Parses a native C long double prefix and returns its ordering key.", "Consumed is a byte offset, including leading whitespace, or zero when no number is recognized. NUL ends parsing. range_error reports native ERANGE. C locale is isolated from process locale. Keys compare lexically: failed conversion, NaN, negative infinity, negative finite values, zero, positive finite values, positive infinity. All NaNs and signed zeros compare equal. Keys are opaque and target-specific.", &["numeric", "parsing", "ordering"])),
        ("system", "format_long_double") => Some(("Parses and formats numeric text with native C long double precision.", "Accepts fFeEgGaA with optional nonnegative C-int precision; null uses the native default. alternate selects the # form. Reports consumed bytes and ERANGE from parsing. Uses C locale; retains signed zero, infinities, NaNs and target-native rounding. Invalid conversions, invalid precision, formatting and allocation failures return errors.", &["numeric", "formatting"])),
        ("system", "long_double_precision") => Some(("Returns the target C long double significand bit count.", "Matches the native parsing and formatting boundary: 64 on x86 extended precision, 113 on IEEE binary128 targets, and 53 on targets where C long double is binary64.", &["numeric", "precision"])),
        ("codec", "decode_all") | ("codec", "decode_all_bytes") => Some(("Creates an owned lazy stream of decoded items.", "JSON Lines, YAML documents and CSV/TSV records use the existing Stream owner. decode_all takes text and decode_all_bytes takes bytes. Construction consumes no item. Each pull yields Ok(value) or a structured CodecError. Framed JSON Lines and CSV row errors may recover; header, framing, budget and YAML failures terminate. Input, item and emitted-payload budgets are cumulative. TOML and INI do not support sequences.", &["codec", "stream", "decoding", "ownership"])),
        ("codec", "read_all") => Some(("Opens one owned reader for lazy decoded items.", "Declares filesystem effects at creation. The existing Stream owner closes the reader on exhaustion, terminal failure, cancellation or early drop. Codec failures retain the actual input Path; mid-read host failures keep their host facets and propagate at the pull site. Parsing consumes bounded chunks and never collects the file. Supported formats and recovery follow decode_all.", &["codec", "stream", "filesystem", "ownership"])),
        ("codec", "encode_all") | ("codec", "encode_all_bytes") => Some(("Encodes an explicit list as a format sequence.", "Accepts List[Any], never resumes a Stream or executes callbacks, and applies per-value limits plus cumulative item and output limits. JSON emits compact JSON Lines; YAML emits documents; CSV/TSV share one ordered header and exact row key set. encode_all returns text; encode_all_bytes returns bytes. TOML and INI reject sequences.", &["codec", "stream", "encoding", "limits"])),
        ("codec", "decode_as") => Some(("Decodes lexical fields using an explicit schema.", "The mandatory trailing type operand uses schema syntax and determines Result[T]. Value operands remain in declared order, evaluate left to right, and accept matching labels in that order; reordered and spread arguments fail. CSV, TSV and INI fields convert only at typed leaves; existing schema admission owns missing fields, unions, refinements and wire enums. Strings, Any and extra fields retain exact text. Self-describing formats fail.", &["codec", "schema", "lexical"])),
        ("codec", "read_as") => Some(("Reads lexical fields using an explicit schema.", "Reads a bounded file and admits its CSV, TSV or INI values under the mandatory trailing schema. Declares filesystem effects; codec failures retain the input path. The schema is not a runtime argument.", &["codec", "schema", "filesystem"])),
        ("csv", "decode") => Some(("Decodes delimited rows with explicit table options.", "Headers default true and delimiter defaults comma. Headers must be unique and row widths equal. Headerless input produces row lists. Fields remain strings and columns is not a decode option.", &["csv", "table", "decoding"])),
        ("csv", "encode") => Some(("Encodes rows with explicit column order.", "Headers default true, delimiter defaults comma, columns defaults inferred and escape_formulas defaults false. Explicit columns determine record field order and headerless output omits their names. Invalid or conflicting options fail.", &["csv", "table", "encoding"])),
        ("csv", "read") => Some(("Reads delimited rows from a file.", "Uses the same headers and delimiter options as csv.decode and retains codec input paths. Filesystem errors keep their host category.", &["csv", "filesystem"])),
        ("csv", "write") => Some(("Writes delimited rows after validating encoding.", "Uses the csv.encode options and defaults overwrite to false. Complete encoding precedes destination creation or replacement, so encoding failure preserves an existing destination.", &["csv", "filesystem", "encoding"])),
        ("codec", "decode") | ("yaml", "decode") | ("toml", "decode") => Some((
            "Decode one bounded text document with strict duplicate-key rejection.",
            "Untyped INI fields remain strings. TOML dates, times and date-times decode to normalized strings.",
            &["codec", "text", "dynamic"],
        )),
        ("yaml", "source") => Some((
            "Read a YAML stream as one list of positioned YamlSourceNode records per document.",
            "Like yaml.compose with distinct nodes for alias occurrences. Follow target to the definition or edit the occurrence at its own span. The same syntax and alias replay limits apply.",
            &["yaml", "text", "order"],
        )),
        ("yaml", "compose") => Some((
            "Compose a YAML 1.2 stream into one list of positioned YamlNode records per document.",
            "Index zero is the root. Aliases reuse the original index and span. Mapping entries retain order, duplicate and complex keys and merge keys. Scalar text precedes type resolution. Block scalar spans start at the indicator. CodecError carries the problem message, line and column.",
            &["yaml", "text", "order"],
        )),
        ("json", "declared_keys") => Some((
            "List the decoded member names of a JSON object in source order.",
            "Validates the whole document. The optional path defaults to the root. Str steps select literal object keys; Int steps select zero-based array indexes. Missing keys, invalid indexes, and wrong container types (including a non-object target) yield CodecError.Schema.",
            &["json", "text", "order"],
        )),
        ("toml", "declared_keys") => Some((
            "List the keys of one TOML table in the order the document declares them.",
            "Decodes the whole document with the limits, syntax and duplicate-key errors of toml.decode. path selects the table, the root when empty. A key created implicitly by a deeper header or dotted key counts where it first appears. A missing component, or one naming a non-table or an array of tables, fails with CodecError.Schema and value_path.",
            &["toml", "text", "order"],
        )),
        ("codec", "decode_bytes") => Some((
            "Decode bytes after strict UTF-8 validation.",
            "Trailing documents and values outside the XSH representation fail.",
            &["codec", "bytes", "dynamic"],
        )),
        ("codec", "encode") | ("toml", "encode") => Some((
            "Encode a value as one text document.",
            "Unsupported values fail rather than being stringified or omitted. For TOML only, source supplies the original document and preserves comments and formatting of retained entries where possible.",
            &["codec", "encoding", "text"],
        )),
        ("yaml", "encode") => Some((
            "Encode a value as one text document.",
            "Unsupported values fail rather than being stringified or omitted.",
            &["codec", "encoding", "text"],
        )),
        ("codec", "encode_bytes") => Some((
            "Encode a value as UTF-8 text bytes.",
            "Unsupported values fail rather than being stringified or omitted.",
            &["codec", "encoding", "bytes"],
        )),
        ("codec", "read") | ("yaml", "read") | ("toml", "read") => Some((
            "Read and decode one bounded document from a path.",
            "Host errors remain host errors; codec failures include the input path.",
            &["codec", "filesystem"],
        )),
        ("codec", "write") | ("yaml", "write") | ("toml", "write") => Some((
            "Encode fully before creating or replacing the destination.",
            "overwrite defaults to false and atomically refuses existing paths, including leaf symlinks. Replacement follows host write semantics.",
            &["codec", "filesystem", "encoding"],
        )),
        ("codec", "formats") => Some((
            "Return capabilities in stable format order.",
            "Each record names its identifier and single, sequence and lexical_typing support.",
            &["codec", "discovery"],
        )),
        ("json", "read") => Some((
            "Reads one JSON document from a path.",
            "Successful parsing returns Any; require a schema before trusting fields. A number written with a fraction or an exponent is a Float even when it is whole, so 2.0 and 1e2 are Floats; other numbers are Int and fail with CodecError.Overflow outside i64.",
            &["json", "file", "dynamic"],
        )),
        ("json", "project") => Some((
            "Reads selected top-level fields of a JSON object from bytes.",
            "Missing fields stay absent. Selected values follow json.decode, including its integer range and UTF-8 rules. Unselected values must obey JSON grammar and decoder limits, but their string bytes need not be UTF-8 and their numbers need not fit XSH. Top-level keys are strict and must be unique. This is not whole-document validation.",
            &["json", "bytes", "projection"],
        )),
        ("json", "decode") => Some((
            "Parses one JSON document from UTF-8 text.",
            "Successful parsing returns Any; require a schema before trusting fields. A number written with a fraction or an exponent is a Float even when it is whole, so 2.0 and 1e2 are Floats; other numbers are Int and fail with CodecError.Overflow outside i64.",
            &["json", "utf8", "dynamic"],
        )),
        ("json", "schema") => Some((
            "Derives the JSON Schema 2020-12 document of a checked type.",
            "The operand is a type, named as in value.require(T), and the result is constant data. A value from json.decode satisfies the schema exactly when its require(T) succeeds, so unknown record fields are allowed, an optional field may be null or absent, and a constructor default does not make a field optional. JSON Schema ignores how a number is written: require rejects 2.0 for Int and 1 for Float although the schema accepts them; Union[Int, Float] accepts every number in both. A type that no decoded value satisfies, such as Path, Bytes, Duration, a handle, a callable or a map without Str keys, is check.json-compatible.",
            &["json", "schema", "validation"],
        )),
        ("json", "write") => Some((
            "Writes one JSON-compatible value to a path.",
            "Uses json.encode formatting (pretty, ensure_ascii, spaced and field_order). Unsupported values fail before writing.",
            &["json", "file"],
        )),
        ("json", "write_lines") => Some((
            "Writes one JSON document per output line.",
            "Each compact row accepts the ensure_ascii and field_order options of json.encode. At most 1,000,000 items and 128 MiB of total output are accepted; encoding completes before the destination is overwritten.",
            &["json", "lines"],
        )),
        ("archive", "list") => Some((
            "Lists archive members as a stream of structured records, one per pull.",
            "The source is a path, a Bytes value or a Stream[Bytes]; TAR and CPIO read sequentially and ZIP needs a seekable source (a path or Bytes) and fails with NeedsSeek on a stream. Names and link targets are raw bytes. Unknown metadata is null, never zero. A listing verifies the archive structure and outer compression only when it is consumed to the end; the last pull then returns the error if either is damaged. Entry bodies are skipped, so their checksums are not verified. Listing two names does not verify an archive.",
            &["archive", "listing", "streaming"],
        )),
        ("archive", "extract") => Some((
            "Extracts an archive below a destination directory through a retained root.",
            "Entries are written into a private staging directory, never joined to a host path and never through a symbolic link, and published only after the archive and its compression read to their ends. A new destination appears whole; an existing one receives no-replace renames, so a failed extraction leaves it unchanged, and an extraction that stops while it publishes puts back what it changed. The default policy refuses existing names, allows relative symbolic links that stay inside the destination, refuses devices and FIFOs, keeps permission bits only and applies no ownership. Publication is atomic per entry and is not durable: nothing is synced. Checksums are integrity checks, not proof of who wrote the archive. Absolute paths, parent traversal, symbolic-link escapes and overwrites are rejected unless asked. The destination root is opened once and every later create, rename and removal resolves beneath that descriptor, so replacing the destination path or an ancestor with a symlink after the open cannot redirect a write; acquiring the root from a path is the one ambient step. This is pathname confinement, not a process sandbox.",
            &["archive", "extraction", "rooted"],
        )),
        ("archive", "create") => Some((
            "Creates a tar or cpio archive from paths below a source root.",
            "Entries are read through the source root without following symbolic links, in sorted order, and written through one compression lifecycle. The archive is written to a temporary file in the destination directory and published with a no-replace rename, so a failed create leaves no destination. The compression follows the destination suffix when it is Auto. Levels are checked per algorithm before anything is written. TAR output carries no timestamps or owners; CPIO keeps the source's. Zip creation is not available. Every symbolic link is recorded with mode 0777, so an archive does not depend on the host's symlink permissions.",
            &["archive", "creation", "rooted"],
        )),
        ("archive", "compress" | "decompress" | "decompress_bytes") => Some((
            "Converts a single file through an explicit compression boundary.",
            "Output is published through a temporary file and a no-replace rename. Decompression reads the stream to its end so a damaged or cut trailer is an error, and decoded output is bounded by a budget. Keep binary data as Bytes until an explicit UTF-8 conversion is required.",
            &["archive", "compression", "bytes"],
        )),
        ("patch", "apply") => Some((
            "Applies a unified patch below an explicit root.",
            "Patch paths stay rooted at the supplied directory and traversal escapes are rejected. Absolute paths, parent traversal, symbolic-link escapes and overwrites are rejected unless asked. The destination root is opened once and every later create, rename and removal resolves beneath that descriptor, so replacing the destination path or an ancestor with a symlink after the open cannot redirect a write; acquiring the root from a path is the one ambient step. Each file is staged and published by rename, which is atomic for readers and not durable. This is pathname confinement, not a process sandbox.",
            &["patch", "rooted"],
        )),
        ("path", "absolute") => Some((
            "Makes a path absolute using the evaluator's current working directory.",
            "The conversion is lexical and does not require the target to exist or resolve symlinks.",
            &["path", "absolute", "cwd"],
        )),
        ("fs", "open_file") => Some((
            "Opens an existing regular file, or creates one, and returns an opaque FsFile.",
            "The descriptor backs positioned I/O, size, identity, resize, sync and advisory byte-range locks without reopening the path. writable defaults to true and opens read-write; false opens read-only. create creates a missing file with mode 0666 under the process umask; existing files keep their mode. exclusive requires create and fails if the path exists. A final symlink fails with ELOOP and a non-regular file fails with fs-file. No flock is taken on the descriptor. Methods read_at, write_at, size, identity, resize, sync, sync_data and close operate on the handle; fs.set_range and fs.range_blocked take FsFile. The owning scope closes the handle after its defers; close releases it early and every close releases all ranges. Renaming or unlinking the path after open does not change the open file. Range locks belong to the open file description and conflict with POSIX fcntl record locks held by other processes; do not combine range locks with fs.lock on the same file, because on macOS flock and fcntl locks conflict with each other.",
            &["filesystem", "locking", "ownership"],
        )),
        ("fs", "map_shared") => Some((
            "Maps length bytes of an open regular file shared for reading and writing, returning an opaque SharedMap.",
            "The handle must come from fs.open_file and be open for writing; length is a positive byte count no larger than the file's current size, and the mapping starts at offset zero with MAP_SHARED so stores reach the file and other mappings of it. A read-only handle, zero length, a length past the file end or a host refusal fails with errno and facets under fs-map. The owning scope unmaps the mapping after its defers; close unmaps it early. A mapping named by a linux.kvm_set_memory slot stays mapped until that slot ends: close fails with fs-map while a slot names it, and dropping the handle while pinned leaves the unmap to the last slot's end. Atomic and byte operations check their ranges against the mapped length and fail with fs-map instead of touching memory outside it. Another process that truncates the file below the mapped length can make a mapped page fault with SIGBUS; the caller must hold a lock that keeps every process from truncating the file while a mapping is live. Within this process, every truncating operation (FsFile.resize, Path.truncate, Path.write, FsRoot.write, fs.copy_file, fs.copy_tree and fs.rewrite_locked) refuses to truncate below a live mapping of that file under the same live-map lock.",
            &["filesystem", "memory", "mapping"],
        )),
        ("fs", "set_range") => Some((
            "Sets, changes or clears one byte range's mode on a handle from fs.open_file.",
            "offset and length are bytes from the start of the file; length 0 extends to the end of the file. mode is fs.RangeMode: Shared, Exclusive or Unlocked. Uses open file description locks on the handle's descriptor, so closing another descriptor of the file in this process leaves the held ranges in place. Changing a range is atomic and never conflicts with ranges the same handle holds. A conflicting lock held by another open file description, in this process or another, makes the nonblocking call return Err(is WouldBlock) and keep the host errno; other failures are host or fs-file errors. A released or foreign handle fails with fs-file. Closing the handle releases every range.",
            &["filesystem", "locking", "ownership"],
        )),
        ("fs", "range_blocked") => Some((
            "Reports whether another lock would block a mode on a byte range without changing any lock.",
            "Uses F_OFD_GETLK on a handle from fs.open_file with the same offset and length rules as fs.set_range, where length 0 extends to the end of the file. It returns true when a conflicting lock held by another open file description exists and false otherwise; Unlocked has nothing to acquire and always returns false. A released or foreign handle fails with fs-file.",
            &["filesystem", "locking", "ownership"],
        )),
        ("fs", "rewrite_locked") => Some((
            "Rewrites and syncs the regular file behind an active exclusive lock.",
            "Writes the bytes at offset zero, removes any old suffix and syncs the file through the locked descriptor without reopening its path or releasing the lock. The rewrite is not an atomic replacement and errors can leave partial changes. A shared, directory, released or foreign lock fails with fs-lock.",
            &["filesystem", "locking", "ownership"],
        )),
        ("fs", "lock_identity") => Some((
            "Reads the device and inode of a live lock's file or directory.",
            "dev and ino come from the locked descriptor and can be compared with FsRoot.stat. A released lock or a lock from another evaluator fails with fs-lock.",
            &["filesystem", "locking", "ownership"],
        )),
        ("fs", "lock") => Some((
            "Acquires a filesystem lock and returns an opaque FsLock.",
            "An existing directory is locked directly; a missing path is created as a file. mode accepts 0o0 through 0o7777 and defaults to 0o666. The process umask applies at creation; locking an existing path does not change its mode. A symlink at path fails with fs-lock and ELOOP, and neither its target nor a missing target is opened or created. path and shared are readable, immutable metadata. fs.lock_identity reads the locked object's device and inode. Its owning scope unlocks the handle after its defers; use fs.unlock for early release or a with scope when a release failure must be reported. Unlock fails after release or in a foreign evaluator; contention during nonblocking acquisition returns Err(is WouldBlock) and keeps the host errno. Path open and other failures do not acquire this facet. A blocking acquisition waits like time.sleep: a within deadline, a cancellation or a signal ends the wait, and the lock is not taken.",
            &["filesystem", "locking", "ownership"],
        )),
        ("fs", "tempdir") => Some((
            "Creates a temporary directory and returns its FsRoot.",
            "The owning scope closes the root after its defers; use root.close() for early release or a with scope to report a release failure.",
            &["filesystem", "temporary", "ownership"],
        )),
        ("fs", "tempfile") => Some((
            "Creates a temporary file and returns a record with its FsRoot and path.",
            "The root in the returned record is closed by its owning scope after its defers; use root.close() for early release or a with scope to report a release failure.",
            &["filesystem", "temporary", "ownership"],
        )),
        ("fs", "tempdir_in") => Some((
            "Creates a private temporary directory below a chosen parent.",
            "The returned FsRoot owns the directory and removes it with its contents when closed.",
            &["filesystem", "temporary", "ownership", "rooted"],
        )),
        ("fs", "open_root" | "root") => Some((
            "Creates or accesses a rooted filesystem capability.",
            "Use rooted operations when a workflow must not escape its destination tree. Rooted path parameters of FsRoot methods and fs.root_install_file take RelPath, which excludes absolute paths and a .. that climbs above the starting point; a function that passes a path to a rooted operation should declare it RelPath. Resolution checks the actual path and rejects symbolic-link escapes.",
            &["filesystem", "rooted", "capability"],
        )),
        ("fs", "watch") => Some((
            "Watches recursive directories and individual filenames for changes.",
            "Pass at least one tree or filename and a positive timeout. Each tree and each file's parent must exist. Selected files can appear, disappear or be replaced. Tree traversal skips symlinks. Registration arms directories before listing them and finishes before success: start the initial build after opening the stream. Each pull returns true for coalesced changes (including new subtrees covered before delivery) or false after a quiet timeout. Changes during a build stay queued. Setup returns Err on failure. Lost roots, queue overflow and other watch failures interrupt iteration with fs-watch. Leaving the owning scope releases the stream and its descriptors. On macOS allow a descriptor per watched vnode.",
            &["filesystem", "streaming", "watch"],
        )),
        ("fs", "files" | "walk") => Some((
            "Produces lazy structured filesystem entries.",
            "Honors .gitignore files even outside a Git checkout. On fs.walk, ignore_names replaces the additional per-directory ignore filenames (default [\".fdignore\"]). An empty list retains only the standard ignore rules. Use gitignore: false to include ignored entries. The default hidden: false omits dot-prefixed files and directories. Use stream terminals to choose materialization. With stat: false the metadata fields are unavailable, and reading one fails with metadata-unavailable instead of returning a placeholder.",
            &["filesystem", "streaming", "walk"],
        )),
        ("fs", "dirs") => Some((
            "Produces lazy structured filesystem entries.",
            "Honors .gitignore files and omits dot-prefixed entries by default, as walk does; gitignore: false and hidden: true change that. With stat: false the metadata fields are unavailable, and reading one fails with metadata-unavailable instead of returning a placeholder. Use stream terminals to choose materialization.",
            &["filesystem", "streaming", "walk"],
        )),
        ("fs", "scan") => Some((
            "Reads a whole directory tree into an FsTree with the totals of each subtree.",
            "The methods of FsTree read the entries, which are named by an integer identifier; the root is 0 and has path as its name, and the identifier of an entry is larger than that of its directory. A directory's apparent and allocated bytes and its descendants count cover everything below it, not the directory itself; a file with several links counts at each one. A mount point or a directory seen before is listed but not entered. The error of an entry says why it could not be read in full, and the scan continues. Symbolic links are listed and never followed below path. exclude names exact paths relative to path, which are left out with everything below them. The directory is read in parallel. The tree is held in memory, in a compact form that does not grow the heap of the script, does not follow later changes, and can be neither stored nor sent to another process.",
            &["filesystem", "scan", "sizes"],
        )),
        ("fs", "remove_scanned") => Some((
            "Removes entries of a scanned tree for good and returns the tree without them.",
            "It removes what FsTree.removal reports for the same entries. Each directory is opened without following symbolic links and must be the one that was scanned, but a file replaced since then is removed. A directory that gained an entry stays. A failure is counted, failure holds the first one, and the removal goes on; in the returned tree the directories above a failure are stale and the totals leave out what was removed. The given tree does not change. A stop signal ends the removal with a canceled error, after which the tree no longer matches the filesystem.",
            &["filesystem", "scan", "remove"],
        )),
        ("fs", "discover") => Some((
            "Finds entries by name below a directory, in byte order, without looking inside the ones it finds.",
            "Each pattern matches one whole entry name with the *, ? and [...] of Path.glob; unlike Path.glob, * also matches a leading dot. An entry matching names is returned and not entered, even when skip also matches it. A directory matching skip is not entered unless keep matches it too; a skip pattern that starts with / applies only directly inside path. An optional nonempty pattern also matches entry names by regular expression, decoding malformed UTF-8 with replacement. Directories matching exclude_dirs are omitted before matching. By default hidden and ignored entries are searched. Set hidden to false to omit hidden entries, ignore_files to true to honor .ignore and .fdignore, and gitignore to true for repository Git rules. Symbolic links are returned but never followed, and one_file_system, true by default, keeps the search on path's filesystem. A directory that cannot be read is returned with its error set, and the search continues; an unreadable path fails the call. A stop signal ends the search with a canceled error, and one captured by unix.signal_setup stays pending for unix.take_signals. Only names and kinds are returned, so use fs.stat on a result for anything else.",
            &["filesystem", "search", "names"],
        )),
        ("fs", "tree_is_stale") => Some((
            "Tells whether everything in a directory tree is old and ordinary enough to delete.",
            "True when the directory and every entry below it belong to uid, were last modified and last changed before before_ns, in nanoseconds since the Unix epoch, are on the directory's filesystem, and are directories, regular files or symbolic links, and no entry below it has a name matching without. Each pattern matches one whole entry name with the *, ? and [...] of Path.glob, and * also matches a leading dot. The check stops at the first entry that fails, and an entry that vanishes meanwhile fails. Symbolic links are never followed; a path that is not itself a directory is an error, and so is a directory that cannot be read when no other entry failed first. An Ok(true) describes the tree as it was read: nothing stops a later change.",
            &["filesystem", "cleanup", "age"],
        )),
        ("fs", "install" | "install_as") => Some((
            "Installs a file with explicit destination and mode policy.",
            "Use this instead of separately creating parents, copying, chmodding, and touching a destination.",
            &["filesystem", "install", "permissions"],
        )),
        ("process", "spawn") => Some((
            "Starts a typed command in the background and returns its pid record.",
            "The command's stdin, stdout, and stderr redirections apply; a stream it does not redirect is connected to /dev/null. A redirection that cannot be opened is an error and the command does not start. The record's command is the target and its argv is the vector the child received, argv[0] first. The returned pid record does not carry lexical ownership. The child is released to the background reaper; use the spawn language form when a scope must own a ProcessHandle. Optional umask (0..=0o777) sets the file creation mask only in the new child; omitted inherits the parent's mask. The option does not affect redirections opened by the parent. An invalid mask fails before launch.",
            &["process", "ownership", "handle"],
        )),
        ("process", "spawn_duplex") => Some((
            "Starts an owned local command with a live stdin pipe and two separate output pipes.",
            "The positive lifetime is an absolute deadline measured from launch and checked by pipe operations and ordinary wait, not by a background timer. Scope cleanup or cancellation reaps the direct child even if the script makes no further pipe calls. Redirections, detaching, and command timeouts are not accepted. Read any wanted output before ordinary wait, which half-closes stdin and discards unread output. Wait-any, wait-ready and wait-timeout do not accept a duplex handle.",
            &["process", "ownership", "stdio"],
        )),
        ("process", "wait") => Some((
            "Waits for one or more owned process handles.",
            "Waiting consumes the handle lifecycle and returns status data instead of treating nonzero exits as runtime errors.",
            &["process", "ownership", "status-data"],
        )),
        ("cli", "parse") => Some((
            "Parses script arguments into a typed option record.",
            "Inline and prepared const descriptors retain the same checked option shape; dynamic descriptors remain runtime-validated.",
            &["cli", "typed", "argv"],
        )),
        ("cli", "applet") => Some((
            "Parses BusyBox-style applet arguments and compact option forms.",
            "Use for shipped command scripts that need compatibility flags rather than inventing local argv parsing. A `gnu` record in the schema selects GNU getopt_long grammar and diagnostics (bundling, abbreviations, permutation, `numeric`, `stop`, `unsupported`, per-utility exit status); see the CLI section of the specification.",
            &["cli", "applet", "argv"],
        )),
        ("cli", "commands") => Some((
            "Dispatches a typed subcommand schema.",
            "Command and fallback descriptors own positional conversion and rest-argument behavior. Literal and prepared const descriptors retain the fields common to every command/fallback shape; command-specific fields and genuinely dynamic descriptors still require explicit validation. The same normalized command plan supplies checking and runtime parsing.",
            &["cli", "subcommands", "typed"],
        )),
        ("module", "path") => Some((
            "Returns the physical defining file of this call, or null for a non-file source.",
            "The absolute native path preserves bytes and resolves symlinks. Use its parent to find data beside the defining module. Unlike process.script_path(), the result is independent of the entry operand.",
            &["module", "path", "source"],
        )),
        ("module", "load") => Some((
            "Loads a documented XSH module and returns its export record.",
            "Runtime-loaded modules must have a ##! module doc and ## docs on every export before they are checked or lowered.",
            &["module", "dynamic", "documentation"],
        )),
        ("hash", "checksum" | "checksum_stdin") => Some((
            "Calculates a bounded streaming checksum and content byte count.",
            "Algorithms are crc (POSIX length-inclusive CRC), crc32b (reflected IEEE CRC-32), bsd, and sysv. The returned record contains checksum and size in bytes. File and remaining stdin reads use at most 64 KiB of input buffering; errors and invalid algorithms are returned explicitly.",
            &["hash", "checksum", "streaming"],
        )),
        ("hash", "digest_file" | "digest_stdin") => Some((
            "Calculates a digest using bounded file or remaining stdin reads.",
            "Algorithms are md5, sha1, sha224, sha256, sha384, sha512, blake2b, sha3, shake128, shake256, sm3, and blake3. length is in bits: BLAKE2b defaults to 512 and accepts multiples of 8 from 8 through 512; SHA3 accepts 224, 256, 384, or 512; SHAKE defaults to 256/512 for SHAKE128/SHAKE256 and accepts positive lengths; SM3 is fixed at 256; BLAKE3 defaults to 256 and accepts positive multiples of 8. A zero length selects an algorithm default where one exists. Reads use at most 64 KiB of input buffering. Invalid algorithms, lengths and I/O errors return explicit errors.",
            &["hash", "digest", "streaming"],
        )),
        ("hash", "digest_stream") => Some((
            "Calculates a digest over every chunk of a byte stream.",
            "Algorithms and length are those of digest_file. Chunks are hashed in order as they are pulled, one at a time, so memory does not grow with the input. A Digest is returned only after the stream reports its end: if pulling a chunk fails, that failure is returned as the Err with its kind and errno and no digest exists. Invalid algorithms and lengths are explicit errors. On any error the stream is closed without being drained, which runs its producer's defers. An invalid algorithm or length is returned before any pull.",
            &["hash", "digest", "streaming"],
        )),
        ("hash", "sha256" | "sha512" | "sha1" | "md5") => Some((
            "Calculates a digest from bytes or a file path.",
            "Hash bytes at the content boundary; format the digest only for storage, display, or comparison.",
            &["hash", "digest", "bytes"],
        )),
        ("crypto", "ed25519_verify") => Some((
            "Verifies a detached RFC 8032 Ed25519 signature. Small-order public keys are accepted, as in OpenSSH; callers taking untrusted keys must check them.",
            "Uses the PureEd25519 variant and passes message bytes unchanged, without text decoding or prehashing. public_key must be 32 bytes and signature must be 64 bytes. A valid signature returns Ok(true); a well-sized invalid signature returns Ok(false). Malformed lengths, invalid public-key encodings, and provider failures return Err with kinds crypto-ed25519-public-key-length, crypto-ed25519-signature-length, crypto-ed25519-public-key, and crypto-ed25519-provider respectively. Missing CPU features return crypto-ed25519-hardware, naming the feature. Small-order public keys are accepted, as in OpenSSH; callers taking untrusted keys must check them. The operation has no host effects.",
            &["crypto", "ed25519", "verification", "signature"],
        )),
        ("crypto", "ed25519_public") => Some((
            "Derives the 32-byte RFC 8032 Ed25519 public key of a 32-byte seed.",
            "secret must be exactly 32 bytes: the private seed (a keypair is a seed from random.secure_bytes(32) plus this key). Uses the PureEd25519 variant. A seed of another length returns crypto-ed25519-secret-length; missing CPU features return crypto-ed25519-hardware, naming the feature; provider failures return crypto-ed25519-provider. The operation has no host effects and copies the seed only for the derivation.",
            &["crypto", "ed25519", "public-key", "derivation", "signing"],
        )),
        ("crypto", "ed25519_sign") => Some((
            "Signs a message with a detached RFC 8032 Ed25519 signature.",
            "Uses the PureEd25519 variant and signs the message bytes unchanged, without text decoding or prehashing. secret must be exactly 32 bytes (the seed) and the result is the 64-byte signature; verify it with crypto.ed25519_verify. A seed of another length returns crypto-ed25519-secret-length; missing CPU features return crypto-ed25519-hardware, naming the feature; provider failures return crypto-ed25519-provider. The operation has no host effects.",
            &["crypto", "ed25519", "signing", "signature"],
        )),
        ("crypto", "sae_p256_start") => Some((
            "Starts a fresh SAE group 19 exchange using kernel randomness.",
            "Supply a nonempty password, a 1 to 32 byte SSID, and distinct six-byte local and peer addresses. Choose h2e for hash-to-element or false for hunting and pecking. Only commit (96 bytes) is public. Keep state private and local to one exchange. Password identifiers and rejected groups are unsupported.",
            &["crypto", "sae", "p256"],
        )),
        ("crypto", "sae_p256_confirm") => Some((
            "Computes the 32-byte SAE group 19 confirmation tag.",
            "Use private state from sae_p256_start, the 96-byte peer commit and a 16-bit send counter. Missing or invalid inputs and reflected commits fail. Keep the same peer commit for sae_p256_finish.",
            &["crypto", "sae", "p256"],
        )),
        ("crypto", "sae_p256_finish") => Some((
            "Verifies an SAE group 19 peer confirmation before returning pmk and pmkid.",
            "Use the peer's 16-bit counter and 32-byte tag. A failed confirmation returns crypto-sae-confirm. Keep the 32-byte pmk secret. The pmkid is 16 bytes. The caller owns exchange lifetime and replay checks.",
            &["crypto", "sae", "p256"],
        )),
        ("crypto", "aes128_cmac") => Some((
            "Calculates the 16-byte AES-128-CMAC authentication tag.",
            "Provide a 16-byte key and raw message. Verify received tags with crypto.constant_time_equal using the protocol's fixed tag length.",
            &["crypto", "aes", "cmac"],
        )),
        ("crypto", "constant_time_equal") => Some((
            "Compares secret bytes without revealing the first differing position.",
            "Lengths are public. Equal-length inputs are compared in constant time with respect to their contents. Different lengths return false.",
            &["crypto", "constant-time", "bytes"],
        )),
        ("crypto", "hmac_sha1") => Some((
            "Calculates the 20-byte HMAC-SHA1 tag for protocols that require SHA-1.",
            "Pass raw key and message bytes. For a protocol that uses the first 16 bytes, verify received tags with crypto.hmac_sha1_128_verify.",
            &["crypto", "hmac", "sha1"],
        )),
        ("crypto", "hmac_sha1_128_verify") => Some((
            "Checks a 16-byte tag against the first 16 bytes of HMAC-SHA1.",
            "The comparison takes constant time for 16-byte tags. A mismatch or any other tag length returns Ok(false).",
            &["crypto", "hmac", "sha1", "verification"],
        )),
        ("crypto", "pbkdf2_hmac_sha1") => Some((
            "Derives length bytes with PBKDF2 for protocols that require HMAC-SHA1.",
            "Iterations and length must be positive. Iterations times the number of 20-byte blocks must be at most 10,000,000. Out-of-range arguments return crypto-pbkdf2-range.",
            &["crypto", "pbkdf2", "hmac", "sha1"],
        )),
        ("crypto", "aes128_key_unwrap") => Some((
            "Unwraps RFC 3394 key data with a 16-byte AES wrapping key.",
            "The wrapped input must be at least 24 bytes and a multiple of 8 bytes. An integrity failure returns crypto-aes128-integrity without plaintext.",
            &["crypto", "aes", "key-wrap"],
        )),
        ("crypto", "hmac_sha256") => Some((
            "Calculates the HMAC-SHA256 tag of a message as a Digest.",
            "The tag is the RFC 2104 HMAC over the bytes unchanged. A key of any length is accepted; 32 random bytes suit most uses. Check a received tag with crypto.hmac_sha256_verify, because comparing digests with == takes time that depends on where they differ. Missing CPU features return crypto-hmac-hardware, naming the feature.",
            &["crypto", "hmac", "sha256", "signature"],
        )),
        ("crypto", "hmac_sha256_verify") => Some((
            "Checks a received HMAC-SHA256 tag in constant time.",
            "Returns Ok(true) only when tag is the whole 32-byte tag of message under key. A different, truncated or longer tag returns Ok(false); the time taken does not reveal where a 32-byte tag differs. Missing CPU features return crypto-hmac-hardware, naming the feature.",
            &["crypto", "hmac", "sha256", "verification", "constant-time"],
        )),
        ("crypto", "pbkdf2_hmac_sha256") => Some((
            "Derives length bytes from a password with PBKDF2 and HMAC-SHA256.",
            "This is the RFC 8018 function that SCRAM-SHA-256 logins use to salt a password. The work grows with iterations times the number of 32-byte blocks in length; both must be positive and their product at most 10,000,000, and the call runs to its end once started, so check a count that a peer chose before passing it on. For a password stored by your own program, prefer a function made for that. An out-of-range argument returns crypto-pbkdf2-range, and missing CPU features return crypto-hmac-hardware, naming the feature.",
            &["crypto", "pbkdf2", "hmac", "sha256", "password", "scram"],
        )),
        ("crypto", "p256_public") => Some((
            "Derives the X9.62 uncompressed public point of a P-256 secret key.",
            "secret must be a 32-byte big-endian scalar in 1..n-1; the result is 65 bytes, 0x04 followed by x and y.",
            &["crypto", "p256", "ecdsa", "ecdh", "public-key"],
        )),
        ("crypto", "p256_ecdsa_sign") => Some((
            "Signs a message with ECDSA P-256 over SHA-256, returning an ASN.1 DER signature.",
            "Graviola signs with RFC 6979 and the section 3.6 additional randomness; the result is not normalised to low-S. Verify with crypto.p256_ecdsa_verify.",
            &["crypto", "p256", "ecdsa", "sha256", "signature"],
        )),
        ("crypto", "p256_ecdsa_verify") => Some((
            "Verifies a detached ASN.1 DER ECDSA P-256 signature over SHA-256 of a message.",
            "public_key must be a 65-byte X9.62 uncompressed point on P-256. A well-formed invalid signature returns Ok(false); a malformed key returns an error.",
            &["crypto", "p256", "ecdsa", "sha256", "verification", "signature"],
        )),
        ("crypto", "p256_ecdh") => Some((
            "Computes the 32-byte P-256 ECDH shared secret of a secret key and a peer's public point.",
            "Both secret and peer_public are checked before the agreement: secret is a 32-byte scalar in 1..n-1 and peer_public a 65-byte X9.62 uncompressed point on P-256.",
            &["crypto", "p256", "ecdh", "key-agreement"],
        )),
        ("crypto", "aes128_gcm_seal") => Some((
            "Seals plaintext with AES-128-GCM, returning ciphertext followed by a 16-byte tag.",
            "key must be 16 bytes and nonce 12 bytes; aad is authenticated without being encrypted. Open with crypto.aes128_gcm_open.",
            &["crypto", "aes", "gcm", "aead", "encryption"],
        )),
        ("crypto", "aes128_gcm_open") => Some((
            "Opens AES-128-GCM sealed data, returning the plaintext or Ok(null) when authentication fails.",
            "key must be 16 bytes, nonce 12 bytes and sealed at least 16 bytes (ciphertext followed by the tag). A tag mismatch returns Ok(null), never partial plaintext.",
            &["crypto", "aes", "gcm", "aead", "decryption"],
        )),
        ("crypto", "x25519_public") => Some((
            "Derives the 32-byte RFC 7748 X25519 public key of a 32-byte secret scalar.",
            "secret must be exactly 32 bytes; X25519 clamps it as RFC 7748 specifies before deriving the public key. A seed of another length returns crypto-x25519-secret-length; missing CPU features return crypto-x25519-hardware, naming the feature. The operation has no host effects.",
            &["crypto", "x25519", "curve25519", "public-key", "derivation"],
        )),
        ("crypto", "x25519_shared") => Some((
            "Computes the 32-byte RFC 7748 X25519 shared secret of a secret key and a peer's public key.",
            "secret and peer_public must both be exactly 32 bytes. A peer key that is a low-order point and yields the all-zero shared secret is rejected with crypto-x25519-public-key, as RFC 7748 section 6.1 requires. Wrong lengths return crypto-x25519-secret-length or crypto-x25519-public-key-length; missing CPU features return crypto-x25519-hardware.",
            &["crypto", "x25519", "curve25519", "ecdh", "key-agreement"],
        )),
        ("crypto", "chacha20poly1305_seal") => Some((
            "Seals plaintext with ChaCha20-Poly1305 (RFC 8439), returning ciphertext followed by a 16-byte tag.",
            "key must be 32 bytes and nonce 12 bytes; aad is authenticated without being encrypted. Open with crypto.chacha20poly1305_open. Wrong lengths return crypto-chacha20poly1305-key-length or crypto-chacha20poly1305-nonce-length; missing CPU features return crypto-chacha20poly1305-hardware.",
            &["crypto", "chacha20", "poly1305", "aead", "encryption"],
        )),
        ("crypto", "chacha20poly1305_open") => Some((
            "Opens ChaCha20-Poly1305 sealed data, returning the plaintext or Ok(null) when authentication fails.",
            "key must be 32 bytes, nonce 12 bytes and sealed at least 16 bytes (ciphertext followed by the tag). A tag mismatch returns Ok(null), never partial plaintext. Wrong lengths return crypto-chacha20poly1305-key-length, crypto-chacha20poly1305-nonce-length or crypto-chacha20poly1305-length; missing CPU features return crypto-chacha20poly1305-hardware.",
            &["crypto", "chacha20", "poly1305", "aead", "decryption"],
        )),
        ("crypto", "xchacha20poly1305_seal") => Some((
            "Seals plaintext with XChaCha20-Poly1305, returning ciphertext followed by a 16-byte tag.",
            "key must be 32 bytes and nonce 24 bytes; aad is authenticated without being encrypted. Open with crypto.xchacha20poly1305_open. Wrong lengths return crypto-chacha20poly1305-key-length or crypto-chacha20poly1305-nonce-length; missing CPU features return crypto-chacha20poly1305-hardware.",
            &["crypto", "xchacha20", "chacha20", "poly1305", "aead", "encryption"],
        )),
        ("crypto", "xchacha20poly1305_open") => Some((
            "Opens XChaCha20-Poly1305 sealed data, returning the plaintext or Ok(null) when authentication fails.",
            "key must be 32 bytes, nonce 24 bytes and sealed at least 16 bytes (ciphertext followed by the tag). A tag mismatch returns Ok(null), never partial plaintext. Wrong lengths return crypto-chacha20poly1305-key-length, crypto-chacha20poly1305-nonce-length or crypto-chacha20poly1305-length; missing CPU features return crypto-chacha20poly1305-hardware.",
            &["crypto", "xchacha20", "chacha20", "poly1305", "aead", "decryption"],
        )),
        ("crypto", "hkdf_sha256_extract") => Some((
            "Performs the RFC 5869 HKDF-SHA256 extract step, returning the 32-byte pseudorandom key.",
            "The extract step is HMAC-SHA256 with salt as the key over ikm; an empty salt uses an all-zero key of the hash length. Expand with crypto.hkdf_sha256_expand.",
            &["crypto", "hkdf", "sha256", "key-derivation"],
        )),
        ("crypto", "hkdf_sha256_expand") => Some((
            "Performs the RFC 5869 HKDF-SHA256 expand step, deriving length bytes from a pseudorandom key.",
            "prk must not be empty; info is bound to the output and length must be between 1 and 8160 (255 times 32).",
            &["crypto", "hkdf", "sha256", "key-derivation"],
        )),
        ("crypto", "rsa_verify_pkcs1_sha256") => Some((
            "Verifies an RSASSA-PKCS1-v1_5 SHA-256 signature against a PKCS#1 DER RSA public key.",
            "public_key is a DER-encoded PKCS#1 RSAPublicKey, not a certificate or SubjectPublicKeyInfo. A well-formed invalid signature returns Ok(false); a malformed key returns an error.",
            &["crypto", "rsa", "sha256", "verification", "signature"],
        )),
        ("sqlite", "open") => Some((
            "Opens a file database in the current working-directory scope.",
            "mode defaults to .Create; .ReadWrite requires an existing database and .ReadOnly cannot write or create. busy_timeout defaults to 5s and accepts zero through 2147483647ms. Paths retain native bytes and are not SQLite URIs. Foreign keys are enabled. The owning scope closes the connection and rolls back unfinished work. Busy timeout bounds lock waiting only.",
            &["sqlite", "database", "resource"],
        )),
        ("sqlite", "memory") => Some((
            "Opens a private in-memory database.",
            "busy_timeout defaults to 5s and accepts zero through 2147483647ms. The owning scope closes the connection and rolls back unfinished work.",
            &["sqlite", "database", "resource"],
        )),
        ("sqlite", "rows") => Some((
            "Runs one query and returns each row as a map from column name to cell.",
            "Follow it with `.require(List[Row])?` for typed records: a TEXT cell validates as Str or as a string enum, and NULL needs an optional field. Two result columns with the same name fail with SqliteError.InvalidArgument, also when there are no rows; rename one with AS. The statement has run by then. Parameters, cells and limits are those of `db.query`. For a single value use `db.query(sql)?.rows[0][0].require(Int)?`.",
            &["sqlite", "sql", "query", "record"],
        )),
        ("sqlite", "migrate") => Some((
            "Applies the migration steps that a database does not have yet.",
            "Each step is a list of statements that takes the database from the version of its index to the next; `PRAGMA user_version` holds the version, so never edit, reorder or remove a released step. A current database is only read: no write and no write lock. Otherwise the missing steps and the new version are one immediate transaction, so a failed or killed upgrade leaves the old version, and a process that waited for another one's upgrade finds it done. Waiting for the lock is bounded by busy_timeout and fails with SqliteError.Busy. In a transaction of the caller, the steps run in it and the caller commits or rolls back. A database with a higher version than there are steps fails with SqliteError.Newer. Steps must not contain transaction statements.",
            &["sqlite", "schema", "migration", "transaction"],
        )),
        ("sqlite", "check") => Some((
            "Checks statements against the migrated schema, for tests.",
            "Applies the steps to an empty in-memory database and compiles each statement with EXPLAIN, which does not run it. Returns one text per statement that names an unknown table or column, has a syntax error, or takes another number of parameters than `params`; an empty list means that all are good. SQLite reports the first problem of a statement. Parameters are only counted: their types and values are not checked. Fails if a step fails.",
            &["sqlite", "sql", "test", "schema"],
        )),
        ("ssh", "connect") => Some((
            "Connects, verifies the host key, and authenticates one SSH user.",
            "Options: host, port, user, timeout_ms; exactly one of host_key (a SHA256 fingerprint) or known_hosts (a Path); exactly one of key (an unencrypted Ed25519 OpenSSH key file) or agent (the agent socket Path) with agent_identity (the SHA256 fingerprint of the Ed25519 identity to sign with). timeout_ms defaults to 10000. Options and trust material are checked before any connection is made; unknown, changed, revoked and malformed trust fail before any credential is read or the agent is contacted, and known_hosts is never written. A key file readable by group or others, not a regular file, or larger than 64 KiB is SshError.Key. The agent is asked only to sign for agent_identity and is never forwarded. The returned SshSession is an opaque owned handle that no program can build, show or serialise; close it or let its scope release it. timeout_ms bounds peer silence, and connecting, authenticating and each key exchange also have a whole-operation deadline (30 seconds or timeout_ms if longer); signals end them as SshError.Canceled.",
            &["ssh", "connect", "trust", "session"],
        )),
        ("ssh", "connect_all") => Some((
            "Connects several hosts in parallel and returns one result per target.",
            "Takes {targets: List[Record], jobs: Int}; each target has the ssh.connect options and jobs (1 to 16, default 4) bounds the connections opened at once. The result lists, in order, either an owned SshSession or the SshError for that target, so one host's failure does not hide the others. Every session belongs to the calling scope, outlives the workers that later use it, and is closed with that scope.",
            &["ssh", "connect", "parallel", "session"],
        )),
        ("ssh", "exec") => Some((
            "Runs one remote command string over an SSH session.",
            "Returns the exit code, signal, missing-completion flag, and captured stdout and stderr; a returned result means the command was submitted. A nonzero exit or signal is a result; a channel closed without either has missing = true and exit_code -1, never zero. Options: timeout_ms (whole command; none means only cancellation ends a silent command; a timed-out command is sent no signal), max_output (default 16 MiB, applied to each captured stream; a stream sent to a file is not captured and not limited), env (a Record of Str values sent as SSH env requests before the command; servers accept only the names they allow, commonly LANG and LC_*, and a refused one is SshError.Rejected with the command not run), stdin (Bytes), stdin_path, stdout_path, stderr_path; when both stdin and stdin_path are given the bytes are sent first and then the file, so a framing header can precede a streamed payload. A command string containing NUL is SshError.Options. A signal cancels a running command as SshError.Canceled: the client sends it TERM and waits up to 2 seconds for its exit report, which does not prove the command stopped. One command runs per session; another call while it runs is SshError.Busy and is never queued. A failure found before the request starts on the connection (invalid options or env names, NUL, SshError.Busy, SshError.Local for a path option that cannot be opened) leaves the session usable. Any failure after that, SshError.Rejected included, leaves it unusable: ssh.info reports usable = false and later calls fail with SshError.Unusable and ssh.Certainty.NotSubmitted. An SshError carries certainty: ssh.Certainty.NotSubmitted means retrying is safe, ssh.Certainty.Submitted means the command may have run.",
            &["ssh", "exec", "remote", "stream"],
        )),
        ("ssh", "info") => Some((
            "Reports the authenticated host identity and negotiated algorithms of a session.",
            "Returns the host, port, user, usable (false once a failure has made the session unusable), verified host-key fingerprint, key exchange, host-key algorithm and both ciphers. Fails with SshError.Busy while a command runs on the session.",
            &["ssh", "session", "trust"],
        )),
        ("ssh", "certainty") => Some((
            "Reads the execution certainty of an SshError.",
            "Returns ssh.Certainty.NotSubmitted when the failed request never reached the server, so retrying is safe, and ssh.Certainty.Submitted when it may have, so the outcome must be observed before any retry. Every SshError variant carries a certainty, but only message is readable as a field on a value typed SshError; this reads it without matching each variant.",
            &["ssh", "error", "retry"],
        )),
        ("ssh", "close") => Some((
            "Closes an SSH session.",
            "Closing is explicit release; the owning scope closes a session that is still open. Fails with SshError.Busy while a command runs on the session and SshError.Session once it is closed. Closing the connection does not prove that remote descendants ended.",
            &["ssh", "session", "cleanup"],
        )),
        ("net", "listen") => Some((
            "Listens for TCP connections and returns an owned TcpListener.",
            "host is an IP address or a name, and the listener is reachable only through the address it binds: use 127.0.0.1 or ::1 for loopback, 0.0.0.0 or :: to accept from the network. port 0 picks a free port; listener.port and listener.host report the address bound. The socket is opened with SO_REUSEADDR. The scope that receives the listener closes it, as does listener.close(). Failure is a NetError: Dns for a name that does not resolve, Io when no resolved address can be bound.",
            &["net", "tcp", "server", "ownership"],
        )),
        ("net", "connect") => Some((
            "Opens a TCP connection and returns an owned TcpConnection.",
            "host is an IP address or a name; each resolved address is tried in order until one connects. timeout bounds the whole call after name resolution and fails with NetError.ConnectTimeout; without it the host's own connect timeout applies. A refused or unreachable destination is NetError.Connect. The scope that receives the connection closes it, as does connection.close().",
            &["net", "tcp", "client", "ownership"],
        )),
        ("net", "udp_bind") => Some((
            "Binds a UDP socket and returns an owned UdpSocket.",
            "host is an IP address or a name: 0.0.0.0 or :: receives on every interface, and port 0 picks a free port that socket.port reports. interface restricts the socket to one network interface by name (SO_BINDTODEVICE on Linux, IP_BOUND_IF on macOS). broadcast: true sets SO_BROADCAST, which sending to a broadcast address needs, as for Wake-on-LAN. The scope that receives the socket closes it, as does socket.close(). Failure is a NetError: Dns for a name that does not resolve, Io when the socket cannot be set up or bound.",
            &["net", "udp", "broadcast", "ownership"],
        )),
        ("net", "validate_root_bundle") => Some((
            "Validate a PEM certificate bundle without changing trust.",
            "Pure: reads no files, makes no connection and changes no trust settings. Every PEM certificate must decode and be accepted by the TLS root store. Empty bundles, raw DER, malformed certificates, nested or unknown PEM markers and non-certificate PEM sections fail with NetError.TrustStore. UTF-8 explanatory text without control characters is allowed outside PEM sections. Every certificate section is validated. Validation checks bundle structure, not certificate dates, revocation, hostname or trustworthiness.",
            &["net", "tls", "certificate", "trust", "validation"],
        )),
        ("net", "parse_request_head") => Some((
            "Parses the head of an HTTP/1.1 request from the bytes a server has received.",
            "Pure. Returns null while the head is incomplete, so a server receives more bytes and passes the whole buffer again. A complete head has method, target and version (HTTP/1.1 or HTTP/1.0) as sent, headers in the order received with repeats kept and the space around each value removed, and consumed, the length of the head with its blank line: the body starts at bytes[consumed..]. Body framing, Host and every other header stay the caller's to interpret. NetError.MalformedHead is a head no further bytes can repair, such as a folded header line, space before a colon, a control byte, or a byte outside ASCII in the target or a header value. NetError.HeadTooLarge is a head over 64 KiB or 128 headers; check the buffer's length to enforce a lower limit.",
            &["net", "http", "server", "parse", "headers"],
        )),
        ("net", "parse_url") => Some((
            "Parses an absolute URL, or a reference against a base, by the WHATWG URL Standard.",
            "Pure: nothing is resolved or requested. Browsers follow the same standard, so the scheme and host are lowercase, an internationalized host is in its ASCII form, dot segments are resolved and a default port is dropped. href is the whole address in that form. scheme has no colon, query no question mark and fragment no number sign; each of host, port, query and fragment is null when absent, and origin is null for a scheme without one, such as data. username, password, path, query and fragment stay percent-encoded; params is the query as decoded name and value pairs in order, with repeats kept and plus signs read as spaces. base must itself be absolute. It departs from the standard in rare cases: a caret in a path is not encoded, a reference that starts with three slashes is refused against an http or https base, and file addresses lose repeated leading slashes and the host before a drive letter. Any scheme and any credentials are accepted, so check scheme or origin before trusting an address. A failure is NetError.MalformedUrl, whose message never repeats the address.",
            &["net", "url", "uri", "parse", "origin", "query", "resolve"],
        )),
        ("net", "request") => Some((
            "Performs one structured HTTP request; timeouts must be positive.",
            "All request timeouts (timeout, dns_timeout, connect_timeout, tls_timeout, headers_timeout, body_idle_timeout) must be positive. Sends `User-Agent: xsh/<version>` by default. Supply a `User-Agent` header to replace it. Network, timeout, and response failures remain typed error data: a NetError variant (Dns, Connect, ConnectTimeout, Timeout, Tls, Certificate, TrustStore, EmptyReply, Status, Redirect, Unsupported, Write, Io, Other) to branch on, never a boolean. redirects bounds how many redirects are followed (default 3) and redirect_limit selects what happens to a redirect that is not followed: error (default) fails with NetError.Redirect, return hands back the 3xx response with its Location header. A followed 301 or 302 answer to POST, and a 303 answer to any method but GET and HEAD, is repeated as GET without a body; 307 and 308 repeat the method and body; Authorization, Cookie and an explicit Host header are dropped when the redirect leaves the origin. With fail_status: true a final response whose status is outside 2xx fails with NetError.Status before its body is read, so max_body_bytes cannot replace the status error with a body-limit failure. A body larger than max_body_bytes (default 10 MiB) fails with NetError.Other unless truncate_body: true is set: the body is then cut at the limit, the connection is closed rather than read to its end, and the response keeps its status and headers and reports truncated: true (false on every other response). truncate_body belongs to net.request, net.request_many and net.start; net.download and net.upload do not take it. A supplied User-Agent header replaces the default whatever the case of its name. A response's url is the URL the request was submitted with, effective_url the URL it came from after redirects, and redirect_count how many redirects were followed. A body of exactly max_body_bytes bytes is not truncated. With public_only: true the request connects only to addresses of the public Internet, for a URL that someone else chose: every address the name resolves to is checked right before the connection, for each redirect as well, and NetError.Connect reports a name without a public one. Loopback, private, shared (100.64.0.0/10), link-local, documentation and multicast addresses are not public, nor are IPv6 addresses that carry such an IPv4 address. Where the environment names a proxy for the URL the request fails too, because the proxy resolves the name.",
            &["net", "http", "status-data"],
        )),
        ("net", "start") => Some((
            "Starts an owned HTTP request and returns its NetJob handle.",
            "The handle is evaluator-owned and must be consumed with wait or cancel; transport work never executes XSH code.",
            &["net", "http", "ownership", "job"],
        )),
        ("net", "wait_ready") => Some((
            "Waits until one of several TCP sockets can be used without waiting.",
            "readable holds connections to receive from, writable connections to send on, listeners listeners to accept on and http2 HTTP/2 connections whose next_event would return at once; a connection may be both readable and writable. Returns as soon as any is ready, with the positions of all that are in each list. When timeout passes first, or at once with a zero timeout, the lists are empty; without timeout the call waits until one is ready. A connection whose peer has closed it or that failed counts as ready, and the next call on it says so. Ready is a hint: on TLS a received record may not be complete yet, and another worker may take a listener's connection first, so use a zero timeout for the call that follows. The wait also sends TLS records that send_some left queued on any connection given, and moves HTTP/2 connections on: it answers pings and sends what is queued. A closed socket, or one that another worker owns, fails with NetError.Io, as does a listener that another worker closes during the wait. A signal, cancellation or an enclosing within block ends the wait. The cost grows with the number of sockets given, not with the time spent waiting.",
            &["net", "tcp", "readiness", "multiplex", "server"],
        )),
        ("net", "wait_any") => Some((
            "Waits until one of several UDP sockets, TCP connections, listeners or files can be used without waiting.",
            "udp holds UDP sockets to receive from and udp_writable UDP sockets to send on, tls_readable connections to receive from and tls_writable connections to send on, listeners listeners to accept on and files open FsFile handles to read from; one value may appear in both a readable and a writable list. Returns as soon as any is ready, with the positions of all that are in each list: udp_readable positions in udp, udp_writable positions in udp_writable, readable positions in tls_readable, writable positions in tls_writable, listeners positions in listeners and files positions in files. A regular file is always ready to read. When timeout passes first, or at once with a zero timeout, the lists are empty; without timeout the call waits until one is ready. A connection whose peer has closed it or that failed counts as ready, and the next call on it says so. Ready is a hint: on TLS a received record may not be complete yet, and another worker may take a listener's connection first, so use a zero timeout for the call that follows. The wait also sends TLS records that send_some left queued on any connection in tls_readable or tls_writable. A closed socket or file, or one that another worker owns, fails with NetError.Io, as does a listener that another worker closes during the wait. A signal, cancellation or an enclosing within block ends the wait. The cost grows with the number of sockets and files given, not with the time spent waiting.",
            &["net", "udp", "tcp", "tls", "readiness", "multiplex", "server"],
        )),
        ("net", "open") => Some((
            "Sends an HTTP request and returns once the response head arrives, leaving the body to be read.",
            "Takes the request record of net.request and follows redirects the same way; the returned HttpStream carries status, reason, headers, url, effective_url and redirect_count. timeout bounds the whole exchange, the body included, so leave it out for a response with no set end; headers_timeout and body_idle_timeout bound the wait for the head and for each part of the body. max_body_bytes applies only when given, and a longer body then fails with NetError.Other after the bytes before the limit; truncate_body is refused. The request uses HTTP/1.1. An evaluator holds at most 16 open responses, and another net.open then fails with NetError.Other; each par-map worker has its own. The scope that receives the response closes it, as does response.close().",
            &["net", "http", "stream", "ownership"],
        )),
        ("net", "download_at") => Some((
            "Streams an atomic download to a relative file in an open FsRoot.",
            "The destination parent must exist. Request options match net.download. Pass dest as the relative path argument. Atomic publication is required. Completion waits for publication or cleanup.",
            &["net", "http", "download", "root"],
        )),
        ("net", "request_many" | "download_many") => Some((
            "Executes a bounded batch of network operations with ordered results.",
            "Batch ordering is preserved even though transport work is concurrent.",
            &["net", "batch", "ordered", "bounded"],
        )),
        ("applet", "hash_password") => Some((
            "Creates a password hash using a named crypt algorithm.",
            "Unsupported algorithms and invalid password policy inputs return an error rather than a partial hash.",
            &["auth", "password", "hash"],
        )),
        ("applet", "verify_password") => Some((
            "Checks a password against a stored crypt hash.",
            "Malformed or unsupported hashes fail closed and return false.",
            &["auth", "password", "verification"],
        )),
        ("applet", "current_euid") => Some((
            "Returns the effective user ID of the running process.",
            "The value describes the host process credentials, not the XSH source user record.",
            &["auth", "identity", "host-state"],
        )),
        ("applet", "test_host") => Some((
            "Reports whether this interpreter was built as a native test host.",
            "Only a test host honors fixture account, kernel-module, and core-script environment overrides; shipped builds select canonical paths and reject the `test` module.",
            &["applet", "native-tests", "host-state"],
        )),
        ("applet", "current_exe") => Some((
            "Returns the executable path of the running applet process.",
            "The host may report an error when the executable path cannot be resolved.",
            &["applet", "path", "host-state"],
        )),
        ("applet", "su_session") => Some((
            "Starts a login-style session for a selected Unix user.",
            "This crosses a privilege and process boundary; the returned status is data and environment preservation is explicit. shell is an optional Path: null keeps the selected account's existing passwd-shell policy. command stays Str text passed to that executable with -c.",
            &["auth", "privileged", "process"],
        )),
        ("applet", "login_session" | "sulogin_session") => Some((
            "Starts a login-style session for a selected Unix user.",
            "This crosses a privilege and process boundary; the returned status is data and environment preservation is explicit.",
            &["auth", "privileged", "process"],
        )),
        ("bytes", "zero") => Some((
            "Allocates a zero-filled byte buffer.",
            "The requested length controls allocation size; allocation and capacity failures return HostIo with ENOMEM.",
            &["bytes", "allocation"],
        )),
        ("bytes", "from_ints") => Some((
            "Builds Bytes from integer byte values.",
            "Every integer must fit the byte range; invalid values return an error.",
            &["bytes", "conversion", "validation"],
        )),
        ("bytes", "squeeze") => Some((
            "Collapses repeated adjacent copies of one byte.",
            "The target byte must be between 0 and 255. Other bytes are copied unchanged; runs are collapsed only within this input buffer.",
            &["bytes", "conversion", "runs"],
        )),
        ("bytes", "repeat_prefix_count") => Some((
            "Counts complete copies of a byte pattern at the beginning of a buffer.",
            "The pattern must not be empty. A trailing partial copy is not counted.",
            &["bytes", "comparison", "runs"],
        )),
        ("bytes", "from_text") => Some((
            "Encodes UTF-8 text as Bytes.",
            "The conversion is lossless for Str and does not append a terminator.",
            &["bytes", "utf8", "conversion"],
        )),
        ("bytes", "concat") => Some((
            "Concatenates a list of byte buffers.",
            "Inputs are copied into one owned result in list order.",
            &["bytes", "copy", "collection"],
        )),
        ("bytes", "human") => Some((
            "Formats a byte count for human-readable display.",
            "The result is presentation text; it is not a parseable replacement for the original count.",
            &["bytes", "display"],
        )),
        ("bytes", "pack_le" | "pack_be") => Some((
            "Packs an integer into fixed-width little- or big-endian bytes.",
            "Accepts nonnegative Int values that fit in 1, 2, 4, or 8 bytes. Use pack_signed for signed fields.",
            &["bytes", "encoding", "endian"],
        )),
        ("bytes", "unpack_le" | "unpack_be") => Some((
            "Unpacks fixed-width little- or big-endian bytes into an integer.",
            "Reads 1, 2, or 4 bytes as unsigned and 8 bytes as signed from offset. Use unpack_signed to sign-extend smaller fields.",
            &["bytes", "decoding", "endian"],
        )),
        ("bytes", "read_le" | "read_be") => Some((
            "Reads a fixed-width little- or big-endian integer, returning null when the field cannot be read.",
            "Uses the same widths and signedness as unpack_le and unpack_be: 1, 2, or 4 bytes are unsigned and 8 bytes are signed from the low 64 bits. Invalid widths, negative or out-of-range offsets, and truncated buffers return null instead of an error.",
            &["bytes", "decoding", "endian", "optional"],
        )),
        ("bytes", "with_le" | "with_be") => Some((
            "Writes a fixed-width little- or big-endian integer into a byte buffer.",
            "Accepts the same nonnegative values and widths as pack_le and pack_be. Returns the updated buffer unchanged when it is uniquely owned, and otherwise copies it once. Invalid widths, out-of-range values, negative or out-of-range offsets, and buffers too short for the field return null.",
            &["bytes", "encoding", "endian", "optional"],
        )),
        ("bytes", "with_bytes") => Some((
            "Writes a byte patch into a byte buffer at an offset.",
            "Returns the updated buffer unchanged when it is uniquely owned, and otherwise copies it once. An empty patch leaves the buffer content unchanged. Negative or out-of-range offsets, or a patch past the end of the buffer, return null.",
            &["bytes", "copy", "optional"],
        )),
        ("bytes", "pack_signed") => Some((
            "Encodes a signed integer as two's complement.",
            "Choose a width of 1, 2, 4, or 8 bytes and little or big endian. Values outside the signed range return an error.",
            &["bytes", "encoding", "integer", "endian"],
        )),
        ("bytes", "mix_signed") => Some((
            "Adds blocks of signed samples and multiplies the sum by a gain.",
            "Samples are 1, 2, or 4 bytes wide in little or big endian order. Each result is rounded to the nearest sample, and one outside the signed range becomes the nearest end of it. Blocks of different lengths, a length that is no multiple of the width, and a gain that is not finite return an error. An empty list gives no bytes.",
            &["bytes", "samples", "sound", "integer", "endian"],
        )),
        ("bytes", "unpack_signed") => Some((
            "Reads a two's complement integer from a byte offset.",
            "Reads 1, 2, 4, or 8 bytes in little or big endian order and sign-extends to Int. The whole field must fit within data.",
            &["bytes", "decoding", "integer", "endian"],
        )),
        ("bytes", "read_signed") => Some((
            "Reads a two's complement integer, returning null when the field cannot be read.",
            "Reads 1, 2, 4, or 8 bytes in little or big endian order and sign-extends to Int. Invalid endian values, widths, offsets, or truncated buffers return null instead of an error.",
            &["bytes", "decoding", "integer", "endian", "optional"],
        )),
        ("bytes", "pack_float") => Some((
            "Encodes a floating-point value as binary bytes.",
            "Choose binary16, bfloat16, binary32, or binary64 and little or big endian. Rounds to nearest with ties to even, preserves signed zero, overflows to signed infinity, and emits a canonical positive quiet NaN.",
            &["bytes", "encoding", "float", "endian"],
        )),
        ("bytes", "unpack_float") => Some((
            "Decodes a floating-point value from binary bytes.",
            "format is binary16, bfloat16, binary32, or binary64; endian is little or big. offset is a nonnegative byte offset, and the selected value must fit within data.",
            &["bytes", "decoding", "float", "endian"],
        )),
        ("bytes", "resize") => Some(("Resizes a file through its opened descriptor.", "size must be nonnegative. create permits creation; exclusive requires create and fails if the path exists. regular opens without blocking and rejects nonregular descriptors before resizing. Host errors retain errno.", &["bytes", "filesystem"])),
        ("bytes", "read_at" | "write_at" | "zero_at") => Some((
            "Reads, writes, or clears a byte range at an explicit offset.",
            "Offsets and lengths are bounds-checked; an out-of-range operation returns an error without partial mutation. regular true opens without blocking and rejects nonregular descriptors before I/O.",
            &["bytes", "offset", "bounds"],
        )),
        ("bytes", "copy") => Some((
            "Copies a byte range between buffers.",
            "Source and destination ranges are checked before copying so an invalid request cannot partially write the destination.",
            &["bytes", "copy", "bounds"],
        )),
        ("bytes", "copy_file") => Some((
            "Copies bytes between files with explicit range options.",
            "Filesystem failures and range validation remain errors at the file boundary.",
            &["bytes", "filesystem", "copy"],
        )),
        ("cli", "parse_full") => Some((
            "Parses the complete script argument schema including help and usage policy.",
            "Established constant descriptors retain the concrete values shape; source provenance and warnings keep their ordinary contracts.",
            &["cli", "typed", "usage"],
        )),
        ("cli", "tokens") => Some((
            "Tokenizes command-line flags without executing them.",
            "Token boundaries preserve attached values and option clusters for the later typed parser.",
            &["cli", "argv", "tokens"],
        )),
        ("cli", "usage") => Some((
            "Renders usage text from a command-line descriptor.",
            "Usage is derived from the descriptor rather than a second hand-maintained option list.",
            &["cli", "usage", "documentation"],
        )),
        ("cpu", "count") => Some((
            "Reports the host CPU count available to the process.",
            "The value is a host capability observation and may differ from the machine-wide physical core count.",
            &["cpu", "host-state"],
        )),
        ("diff", "unified") => Some((
            "Builds a unified diff between two text paths.",
            "The result is structured summary data plus diff text; missing or unreadable inputs return an error.",
            &["diff", "text", "filesystem"],
        )),
        ("dns", "lookup") => Some((
            "Looks up one DNS record type for a name.",
            "Resolver failures remain typed errors and unsupported record types are not silently downgraded.",
            &["dns", "net", "lookup"],
        )),
        ("dns", "resolve_host") => Some((
            "Resolves a host name into address records.",
            "The resolver may return multiple addresses; callers must preserve the returned order only when their policy requires it.",
            &["dns", "net", "host"],
        )),
        ("dns", "reverse") => Some((
            "Performs reverse DNS lookup for an address.",
            "A missing PTR record is an error result rather than an invented host name.",
            &["dns", "net", "reverse"],
        )),
        ("dns", "nameservers") => Some((
            "Reads the host resolver nameserver configuration.",
            "The result reflects current host configuration and does not establish a persistent resolver policy.",
            &["dns", "host-state", "configuration"],
        )),
        ("elf", "inspect") => Some((
            "Inspects ELF headers and dynamic dependency metadata.",
            "Malformed files return structured errors; the parser does not execute or load the inspected object.",
            &["elf", "binary", "inspection"],
        )),
        ("error", "fail") => Some((
            "Constructs an expected validation failure as Result data.",
            "error.fail(message) returns Result[Unit, Error] with kind validation; propagating it requires the enclosing error effect.",
            &["error", "validation", "failure", "result"],
        )),
        ("error", "failure") => Some((
            "Constructs an expected validation failure as an Error value.",
            "error.failure(message) is the error that error.fail(message) wraps; the `fail MESSAGE` statement returns it as `Err`. The call names this function even where `error` is a local binding.",
            &["error", "validation", "failure", "value"],
        )),
        ("random", "bytes") => Some((
            "Returns `count` non-cryptographic pseudorandom bytes. Not suitable for keys, tokens or other secrets.",
            "A negative count returns an error; zero returns empty bytes. Requires the env effect.",
            &["random", "bytes"],
        )),
        ("random", "secure_bytes") => Some((
            "Returns `count` bytes from the operating system's cryptographic random source.",
            "Suitable for keys, tokens, nonces and secret file names. Uses getrandom(2) on Linux, which waits until the kernel source is seeded, and getentropy on macOS. Fails rather than using a weaker source. A negative count returns an error; zero returns empty bytes. Requires the env effect.",
            &["random", "bytes", "secure", "token", "key"],
        )),
        ("env", "get") => Some((
            "Reads one environment variable as text.",
            "Missing variables and invalid host bytes remain distinguishable results. A literal identifier name is written `e\"NAME\"`, which reads the same way.",
            &["env", "lookup", "utf8"],
        )),
        ("env", "get_or") => Some((
            "Reads an environment variable with an explicit fallback.",
            "The fallback is used only for absence; invalid encoding is not hidden by it.",
            &["env", "lookup", "fallback"],
        )),
        ("env", "bool" | "int" | "list") => Some((
            "Reads and converts one environment variable to a typed value.",
            "Conversion errors are returned as data, so malformed configuration cannot become a silent default.",
            &["env", "configuration", "typed"],
        )),
        ("env", "entries") => Some((
            "Reads every environment variable with its name and value as raw bytes.",
            "Unlike `env.list` it never rejects an entry that is not valid UTF-8, so callers can pass such values through unchanged; entries are ordered by name.",
            &["env", "configuration", "bytes"],
        )),
        ("env", "path" | "path_list" | "path_entries") => Some((
            "Reads a path-valued environment variable into typed path data.",
            "Empty components and platform path separators are preserved according to the explicit path-list contract.",
            &["env", "path", "configuration"],
        )),
        ("fs", "cwd") => Some((
            "Returns the evaluator's current working directory.",
            "The value is XSH runtime state and may differ from the host process cwd after a scoped cd.",
            &["filesystem", "cwd", "state"],
        )),
        ("fs", "project_root") => Some((
            "Opens an application directory as an owned filesystem root.",
            "The selected host application directory is created if necessary. Closing the root releases its descriptor without removing the application directory.",
            &["filesystem", "root", "discovery"],
        )),
        ("fs", "user_root") => Some((
            "Opens a configured user directory as an owned filesystem root.",
            "An unavailable directory kind fails. Closing the root releases its descriptor without removing the user directory.",
            &["filesystem", "user", "path"],
        )),
        ("fs", "gitroot") => Some((
            "Finds the Git worktree root containing a path.",
            "Repository discovery is filesystem state; a path outside a Git worktree returns an error.",
            &["filesystem", "git", "root"],
        )),
        ("fs", "temp_sibling") => Some((
            "Names a hidden temporary path beside a path, for producing a file that is then renamed over it.",
            "The result is `.NAME.RANDOM.tmp` in the same directory, where NAME is the path's final component and RANDOM is drawn anew by every call, as `write_atomic` names its temporary file. NAME is shortened when the full name would not fit: a NAME longer than 243 bytes is cut from its end so the name stays within 255 bytes. Nothing exists at the result when the call returns, and the call creates nothing, so the name is not reserved: two calls get different names by chance, not by a lock. A path without a final component is an error. RANDOM is six ASCII letters and digits. Every writer that stages a file beside its destination and publishes it by rename uses this name: both write_atomic forms, fs.install, fs.root_install_file and its _sha256 form, the compression module's output file, atomic net.download, and the three module indexes that linux.depmod replaces (modules.dep, modules.alias, modules.softdep). Those writers create the file exclusively, so a name that exists is drawn again; a write that is killed leaves its file under that name, and a cleanup matches that form for each destination NAME.",
            &["filesystem", "temporary", "rename"],
        )),
        ("fs", "children") => Some((
            "Lists immediate filesystem children as structured entries.",
            "The operation is shallow; use walk or files when recursive traversal is intended.",
            &["filesystem", "listing", "streaming"],
        )),
        ("fs", "filesystem_stats") => Some((
            "Reads filesystem capacity statistics for a path.",
            "Capacity fields are host filesystem observations and may change between calls.",
            &["filesystem", "metadata", "capacity"],
        )),
        ("fs", "mounts") => Some((
            "Reads mounted-filesystem records for the host.",
            "Mount information is a host-global snapshot and may be unavailable on unsupported platforms. A mount that refuses its statistics with a permission error is left out. A permission error is EACCES or EPERM, and the mount is left out as df leaves it out; any other failure fails the listing at that row.",
            &["filesystem", "mount", "host-state"],
        )),
        ("fs", "mount_for") => Some((
            "Reads the mounted-filesystem record of the mount that holds a path.",
            "Mount information is a host-global snapshot and may be unavailable on unsupported platforms. A mount that refuses its statistics is an error.",
            &["filesystem", "mount", "host-state"],
        )),
        ("fs", "remove_manifest") => Some((
            "Removes files and empty parents listed by a manifest.",
            "Manifest paths are cleaned and constrained before removal, and the result reports what was removed.",
            &["filesystem", "remove", "manifest"],
        )),
        ("fs", "copy_tree") => Some((
            "Copies a directory tree and returns copy statistics.",
            "Symlink and overwrite policy are explicit; the returned record describes completed entries.",
            &["filesystem", "copy", "tree"],
        )),
        ("fs", "symlink") => Some((
            "Creates a symbolic link with explicit target and link paths.",
            "The target is stored as link text and is not required to exist at creation time. It keeps its two positional operands, target then link. lint.prefer-argument-label rewrites it to link.symlink(to: target), which evaluates the link first, so the rewrite is offered only where the order cannot be observed: one operand is a literal, or both only read (a name, a field path, or text that interpolates those).",
            &["filesystem", "symlink"],
        )),
        ("fs", "root_read" | "root_read_text") => Some((
            "Reads bytes or UTF-8 text below a rooted filesystem capability.",
            "The relative path is checked against the root and traversal or absolute escapes are rejected.",
            &["filesystem", "rooted", "read"],
        )),
        ("fs", "root_read_result") => Some((
            "Reads a bounded byte snapshot below a rooted filesystem capability.",
            "The typed result preserves state, errno, stable error kind, partial bytes, and truncation without converting failure text into state.",
            &["filesystem", "rooted", "read", "observation", "bounded"],
        )),
        ("fs", "root_read_regular") => Some((
            "Reads a bounded snapshot of one regular file below a rooted filesystem capability.",
            "The path is opened beneath the root with symbolic links refused in every component and without waiting for a peer. The opened descriptor decides the result: an opened entry that is not a regular file fails with kind not-regular-file, a file larger than max_bytes fails with kind oversize, and kind, mode, size, uid, gid, nlink, dev and ino are read from that same descriptor. A file replaced at the path between two calls is reported by the identity of the descriptor each call opened. max_bytes defaults to 1 MiB and accepts 0 through 16 MiB; an oversized file fails after reading at most one byte past the limit. Host failures keep kind fs-root-read-regular and the kernel's errno, including a refused symbolic link (ELOOP) and an entry the kernel will not open, such as a socket. Unlike read_result it never reports a bounded prefix: an oversized file is a failure, not a truncated success.",
            &["filesystem", "rooted", "read", "bounded", "observation"],
        )),
        ("fs", "root_filesystem_stats") => Some((
            "Reads exact filesystem capacity counters below a rooted directory capability.",
            "The query uses a directory opened within the root; oversized kernel counters are reported as a range failure instead of being truncated.",
            &["filesystem", "rooted", "capacity", "observation"],
        )),
        ("system", "execution_units") => Some((
            "Returns the host page size and process clock-tick rate.",
            "Both values come from the platform parameter interface and are needed to convert procfs page and tick counters without assuming common defaults.",
            &["system", "process", "units", "metadata"],
        )),
        ("fs", "root_children") => Some((
            "Enumerates child paths below a rooted filesystem capability.",
            "Each child is the listed path joined with the entry name (a bare name when listing `.`), kept lossless as a RelPath so it can be passed straight back to rooted operations; use .name() for the entry name. Children are sorted by raw bytes by default; ordered: false preserves filesystem enumeration order, including partial entries. max_entries defaults to 65536 and accepts 0 through 65536. The result carries partial entries, stable error state, errno, and truncation status. Truncation retains the first max_entries paths in the selected order. A truncated result reports enumeration_succeeded: false.",
            &[
                "filesystem",
                "rooted",
                "enumeration",
                "bounded",
                "observation",
            ],
        )),
        ("fs", "root_write") => Some((
            "Writes bytes or text below a rooted filesystem capability.",
            "The relative path cannot escape the root.",
            &["filesystem", "rooted", "write"],
        )),
        ("fs", "root_write_atomic") => Some((
            "Atomically replaces a file below a rooted filesystem capability.",
            "The relative path cannot escape the root. The data reaches the disk before a rename publishes it and the parent directory is synchronized after, so a crash leaves the old or the new content and at worst a stray temporary, named `.NAME.RANDOM.tmp` beside the destination (NAME is shortened when the full name would not fit). mode sets the exact permission bits of the result and defaults to a plain write's. replace is \"any\" (default), which replaces whatever is at the destination including a symlink itself, or \"regular_or_absent\", which fails with the errno of what it found (ELOOP for a symlink, EISDIR for a directory, EEXIST for a special file) and creates an absent destination without replacing a file that appears meanwhile. The destination check and the rename are separate steps: serialize writers with fs.lock when a concurrent writer to the directory could swap the destination in between. Renaming onto a bind-mounted file fails with EBUSY. durability applies to both synchronizations: durability (fs.Durability) defaults to .Full, a device flush through power loss (F_FULLFSYNC on macOS); .Barrier only orders the data before later writes (F_BARRIERFSYNC on macOS). Both are fsync on Linux.",
            &["filesystem", "rooted", "write", "atomic"],
        )),
        ("fs", "root_exists") => Some((
            "Tests whether a path exists below a rooted filesystem capability, following symbolic links unless asked not to.",
            "With follow_symlinks true (the default) a link whose relative target stays below the root is followed, so a link to an existing entry exists and a dangling link does not (false). A link with an absolute target, or one that leaves the root, is refused as an error rather than followed, even when the absolute target names a place inside the root, and a link loop is an error: a refusal is not the same as absence, so it is never false. A missing path is false. With follow_symlinks: false the entry itself is tested: it is true for any link, whatever its target, and false only where nothing is at the path; a lookup failure is still an error.",
            &["filesystem", "rooted", "metadata"],
        )),
        ("fs", "root_metadata") => Some((
            "Inspects a path below a rooted filesystem capability.",
            "The root boundary is enforced before the host lookup, including for symlink-sensitive paths.",
            &["filesystem", "rooted", "metadata"],
        )),
        ("fs", "root_stat") => Some((
            "Returns complete stat metadata for a path below a rooted filesystem capability.",
            "Paths are resolved relative to the open root without rebuilding a host pathname. Final symlinks are not followed by default; set follow_symlinks to true to inspect the target. Traversal outside the root is rejected, and host errors preserve errno when available.",
            &["filesystem", "rooted", "metadata", "symlink"],
        )),
        ("fs", "root_readlink") => Some((
            "Reads a symlink target below a rooted filesystem capability.",
            "The target is returned as a lossless Path value without following it; callers must treat it as untrusted path data.",
            &["filesystem", "rooted", "symlink", "observation"],
        )),
        ("fs", "root_readlink_result") => Some((
            "Observes a symlink target below a rooted filesystem capability.",
            "The target remains a lossless Path and is null on failure; state, errno, and error kind distinguish absence from denied or failed reads.",
            &["filesystem", "rooted", "symlink", "observation"],
        )),
        ("fs", "root_symlink") => Some((
            "Creates a symlink below a rooted filesystem capability.",
            "Both `target:` and `path:` labels are required: the former gives link text, and the latter names the link below the root. parents creates each missing parent as mkdir without mode does. target stays a Path because it records link contents; only path is resolved beneath the root. The supplied operands are evaluated in source order.",
            &["filesystem", "rooted", "symlink", "mutation"],
        )),
        ("fs", "root_mkdir") => Some((
            "Creates a directory below a rooted filesystem capability.",
            "Without mode the directory is created as mkdir(2) creates it for 0777: the process umask narrows it, and on Linux it inherits a set-group-ID bit from its parent. With mode it gets exactly that mode, which also clears an inherited set-group-ID bit. parents creates each missing directory above it the same way and accepts one that already exists. The path is validated against the root and cannot address an outside destination. Directories that already exist keep their bits. Path.mkdir has no mode and leaves intermediate directories to the umask.",
            &["filesystem", "rooted", "mutation"],
        )),
        (
            "fs",
            "root_remove" | "root_chmod",
        ) => Some((
            "Mutates a path below a rooted filesystem capability.",
            "Relative paths are validated against the root before the mutation and cannot address an outside destination.",
            &["filesystem", "rooted", "mutation"],
        )),
        ("fs", "root_install_file") => Some((
            "Installs a file between rooted filesystem capabilities.",
            "Relative paths are validated against the root before the mutation and cannot address an outside destination: source and destination are RelPath names beneath their respective roots. The destination is staged and published by rename, so a failed copy leaves the prior destination intact; publication is atomic for readers and not durable. Directories that parents: true creates follow the rule of FsRoot.mkdir without mode.",
            &["filesystem", "rooted", "mutation"],
        )),
        ("fs", "root_rename") => Some((
            "Renames a path below a rooted filesystem capability.",
            "Relative paths are validated against the root before the mutation and cannot address an outside destination. An existing destination is refused unless replace: true. Publication by rename is atomic for readers and never durable on its own: fsync the file and its parent directory.",
            &["filesystem", "rooted", "mutation"],
        )),
        ("fs", "root_syncfs") => Some((
            "Flushes the whole filesystem that holds a rooted filesystem capability.",
            "Linux only (syncfs); other hosts fail with ENOTSUP. It makes writes already issued durable but does not fsync directory entries by name; fsync the published file and its parent directory for that. It fails when any parent component of the root path is a symbolic link.",
            &["filesystem", "rooted", "durability"],
        )),
        ("fs", "root_tempdir") => Some((
            "Creates a private temporary directory below a rooted filesystem capability.",
            "The directory is created through the root's descriptor with mode 0700 and a unique name that starts with prefix (default `.tmp-`; no slash or NUL). The returned FsRoot owns it and removes it with its contents when closed, through the same descriptor, so moving or closing the parent root first does not strand it.",
            &["filesystem", "temporary", "ownership", "rooted"],
        )),
        ("fs", "root_install_file_sha256") => Some((
            "Installs a file between rooted filesystem capabilities and returns the SHA-256 digest of the bytes it wrote.",
            "Behaves as root_install_file, hashing the same copy that is staged and published, so the digest covers exactly the installed bytes without a second read. A failed install returns an error and no digest.",
            &["filesystem", "rooted", "mutation", "hash"],
        )),
        ("fs", "root_fsync") => Some((
            "Flushes a file or directory below a rooted filesystem capability to stable storage.",
            "Rename and write publication are atomic in visibility only; fsync the published file and its parent directory to make them durable. A symlink or special file fails. durability (fs.Durability) defaults to .Full, a device flush through power loss (F_FULLFSYNC on macOS); .Barrier only orders the data before later writes (F_BARRIERFSYNC on macOS). Both are fsync on Linux. It fails when any parent component is a symbolic link. A filesystem that refuses the request fails with its errno; neither durability falls back to a weaker call.",
            &["filesystem", "rooted", "durability"],
        )),
        ("fs", "root_path") => Some((
            "Returns the host path represented by a rooted filesystem capability.",
            "Treat the returned path as a diagnostic boundary; rooted operations remain the capability-safe interface.",
            &["filesystem", "rooted", "path"],
        )),
        ("fs", "close_root") => Some((
            "Closes an owned rooted filesystem capability.",
            "Close fails with fs-root if the root was already closed or belongs to another evaluator. A temporary root removes its directory; directory-removal errors are not reported by close.",
            &["filesystem", "rooted", "ownership"],
        )),
        (
            "fs",
            "executable" | "world_writable" | "sticky" | "setuid" | "setgid" | "owner_executable"
            | "group_executable" | "other_executable",
        ) => Some((
            "Tests permission bits of a mode.",
            "The argument is a mode Int, such as the mode field of an FsEntry; nothing is looked up, so whoever read the mode decided whether a symbolic link was followed. metadata, ls and walk entries describe a link itself, whose own mode is not that of its target and on Linux has every execute bit set: check kind before trusting the bits, or use Path.executable.",
            &["filesystem", "permissions", "metadata"],
        )),
        ("fs", "du") => Some((
            "Calculates disk usage for a filesystem path.",
            "The count follows host filesystem allocation semantics rather than only logical file length.",
            &["filesystem", "usage", "metadata"],
        )),
        ("fs", "chown" | "chgrp") => Some((
            "Changes filesystem ownership metadata.",
            "The operation is privilege-sensitive and accepts explicit numeric or named ownership inputs as defined by its signature.",
            &["filesystem", "ownership", "privileged"],
        )),
        ("fs", "mkfifo") => Some((
            "Creates a named FIFO at a path.",
            "Creation is host-global filesystem state and fails when the path already conflicts with the requested node.",
            &["filesystem", "fifo", "privileged"],
        )),
        ("fs", "stat") => Some((
            "Reads complete metadata for a path without following a final symlink unless asked.",
            "The record is a point-in-time snapshot with nanosecond times, link count, device and inode identity, and the full file kind; fs.metadata keeps the narrower FsEntry shape. A relative path reaches the kernel unchanged (one lstat or stat of the operand, errors naming it as written) while the evaluator's directory is the process directory, and is anchored at the evaluator's directory inside a cd scope. The kind includes fifo, socket, block and char. Two paths are one file when dev and ino match. With follow_symlinks: false a missing path fails with NotFound and a dangling link has kind symlink.",
            &["filesystem", "metadata", "inspection"],
        )),
        ("fs", "set_owner") => Some((
            "Changes a path's owner and group by numeric ID in one call.",
            "A null uid or gid is left unchanged; symlinks are not followed unless asked; the call is privilege-sensitive and failures carry their errno.",
            &["filesystem", "ownership", "privileged"],
        )),
        ("fs", "set_times") => Some((
            "Sets access and modification times with nanosecond precision.",
            "Each time is set from atime_ns/mtime_ns (nanoseconds since the epoch), from atime_sec/mtime_sec with an optional atime_nsec/mtime_nsec in [0, 1e9) for instants outside the signed nanosecond range, to the kernel's current time with atime_now/mtime_now, or left unchanged; at most one source per time; symlinks are not followed unless asked.",
            &["filesystem", "timestamps", "metadata"],
        )),
        ("fs", "mknod") => Some((
            "Creates a file, FIFO, socket, or device node with an explicit mode.",
            "The mode is subject to the process umask; char and block nodes need privilege; the call fails rather than replacing an existing path.",
            &["filesystem", "device", "privileged"],
        )),
        ("fs", "makedev" | "dev_major" | "dev_minor") => Some((
            "Converts between a device number and its major and minor parts.",
            "The functions are pure arithmetic over the host's dev_t encoding.",
            &["filesystem", "device", "pure"],
        )),
        ("fs", "link") => Some((
            "Creates a hard link, optionally following a final symlink in the source.",
            "By default the link names the symlink itself, as linkat(2) does without AT_SYMLINK_FOLLOW; an existing destination fails with EEXIST. Hard-link attempts keep the host errno: for a directory source and an existing destination, Linux reports EEXIST while macOS reports EPERM.",
            &["filesystem", "hardlink", "mutation"],
        )),
        ("fs", "umask") => Some((
            "Returns the process file-creation mask.",
            "The mask is process-global state; reading it does not change it on Linux.",
            &["filesystem", "permissions", "host-state"],
        )),
        ("fs", "statvfs") => Some((
            "Reads raw filesystem counters for the filesystem holding a path.",
            "The values are a point-in-time observation in fragment-size units; use fs.stat device identity to tell whether two paths share a filesystem.",
            &["filesystem", "capacity", "inspection"],
        )),
        ("fs", "xattr_list") => Some((
            "Lists extended attribute names in sorted order.",
            "Available on Linux and macOS; follow_symlinks defaults to true. Names must be UTF-8; unsupported filesystems and permission failures retain the host errno.",
            &["filesystem", "attributes", "inspection"],
        )),
        ("fs", "xattr_get") => Some((
            "Reads an extended attribute as raw bytes.",
            "Available on Linux and macOS; no ACL, SELinux, or capability payload is decoded or changed. Missing attributes return the host error rather than an empty value; follow_symlinks defaults to true.",
            &["filesystem", "attributes", "bytes"],
        )),
        ("fs", "xattr_set") => Some((
            "Writes raw extended attribute bytes.",
            "mode defaults to upsert; create refuses an existing attribute and replace requires one. follow_symlinks defaults to true; Linux and macOS enforce namespace permissions and payload validity.",
            &["filesystem", "attributes", "mutation"],
        )),
        ("fs", "xattr_remove") => Some((
            "Removes one extended attribute.",
            "Available on Linux and macOS; missing attributes fail with the host errno, and follow_symlinks defaults to true.",
            &["filesystem", "attributes", "mutation"],
        )),
        ("fs", "sync_path") => Some((
            "Synchronizes a file or its containing filesystem.",
            "mode defaults to all (fsync); Linux also supports data (fdatasync) and filesystem (syncfs). The path opens nonblocking so FIFOs cannot wait for a writer; an EACCES read-open failure retries write-only without truncation, while other open errors propagate. Synchronization itself waits for writeback. Unsupported modes on other hosts fail with ENOTSUP.",
            &["filesystem", "durability"],
        )),
        ("fs", "rename_exchange") => Some((
            "Atomically exchanges two existing directory entries.",
            "Linux and macOS use the kernel exchange operation, including files, symlinks, and directories. Both names must exist; unsupported filesystems and cross-filesystem exchanges fail without a temporary-name fallback.",
            &["filesystem", "rename", "atomic"],
        )),
        ("fs", "access") => Some((
            "Checks path access using effective credentials.",
            "read, write, and execute default to false; no requested modes checks existence, and every requested mode must be allowed. Effective IDs, supplementary groups, ACLs, and host privileges apply. EACCES or EPERM returns false; missing paths and other host failures return errors with errno. follow_symlinks defaults to true. This observation does not authorize a later operation or prevent races.",
            &["filesystem", "permissions", "inspection"],
        )),
        ("fs", "path_limits") => Some((
            "Reads the host name and path byte limits for a path.",
            "name_max and path_max come from pathconf on Linux and macOS. A missing path, indeterminate limit, or unsupported host fails instead of inventing a bound; path_max includes the terminating NUL byte.",
            &["filesystem", "paths", "inspection"],
        )),
        ("fs", "rename_noreplace") => Some((
            "Renames a path atomically without replacing an existing destination.",
            "An existing destination fails with EEXIST; a filesystem without RENAME_NOREPLACE fails with its errno and never falls back to a racy check.",
            &["filesystem", "rename", "atomic"],
        )),
        ("fs", "data_ranges") => Some((
            "Lists the runs of allocated data in a possibly sparse file.",
            "Bytes outside the returned ranges, up to the file size, are holes; a filesystem without hole reporting yields one range.",
            &["filesystem", "sparse", "inspection"],
        )),
        ("fs", "copy_file") => Some((
            "Copies file, FIFO, or device bytes with sparse and reflink control.",
            "Virtual files, FIFOs, and devices stream until EOF using bounded memory. Virtual regular sources attempt kernel copying before streaming unless sparse always is requested; their reported lengths never bound the copied bytes. FIFO and device destinations receive every byte without truncation or sparse seeks, report hole_bytes zero for every sparse policy, and attempt reflink always as a clone request that fails with the kernel's errno (EINVAL for a device, EXDEV across mounts or volumes, ENOTSUP where the filesystem cannot clone) instead of copying. bytes reports the logical length copied, including holes. sparse and reflink accept auto, always, or never; overwrite false creates the destination exclusively; creation mode is the only metadata copied. Source identity is checked before destination truncation. force defaults to false; when true and overwrite is true, only a destination-open failure may unlink and reopen an existing destination after the source is pinned. Source failures and transfer failures never trigger replacement. destination_replaced reports an actual successful force unlink and reopen, without inferring it from inode numbers. reflink_error and offload_error retain actual failed automatic clone and first kernel-copy attempts, including their host errno; mechanisms with no failed attempt report null. It copies by FICLONE (clonefile on macOS), copy_file_range, or read and write. reflink defaults to never and sparse to auto; sparse always also turns zero blocks into holes, and physical allocation around holes depends on the filesystem. Equal source and destination identities are refused before any truncation, and force never overrides overwrite: false. On macOS reflink clones with clonefile(2): the clone is made under a private name beside the destination and renamed over it, so the destination keeps its mode but gets a new inode, a symlink destination is followed, cloned xattrs are removed and timestamps reset to the current time, a source with file flags other than UF_COMPRESSED declines cloning, and a clone needs a regular source and destination on one APFS volume; automatic cloning is attempted only for a new destination when sparse is auto, and an existing destination or another sparse policy skips the automatic attempt and copies. copy_file_range offloading is not attempted there, so offload_error is null.",
            &["filesystem", "copy", "sparse"],
        )),
        ("fs", "fsync") => Some((
            "Flushes a file or directory to stable storage.",
            "The operation is a durability boundary; success reports the host call, not a cross-device durability guarantee. A symlink at path is followed. durability (fs.Durability) defaults to .Full, a device flush through power loss (F_FULLFSYNC on macOS); .Barrier only orders the data before later writes (F_BARRIERFSYNC on macOS). Both are fsync on Linux. A filesystem that refuses the request fails with its errno; neither durability falls back to a weaker call.",
            &["filesystem", "durability"],
        )),
        ("fs", "sync") => Some((
            "Flushes file or filesystem state to the host.",
            "The operation is a durability boundary; success reports the host call, not a cross-device durability guarantee.",
            &["filesystem", "durability"],
        )),
        ("fs", "unlock") => Some((
            "Releases an opaque filesystem lock handle.",
            "Unlock consumes the handle and fails with fs-lock when it has already been released or belongs to another evaluator. Its owning scope unlocks it after the body's defers; use with when the release failure must be returned.",
            &["filesystem", "locking", "ownership"],
        )),
        ("group", "current") => Some((
            "Returns the current process group record.",
            "The record reflects host identity state at lookup time.",
            &["group", "identity", "host-state"],
        )),
        ("group", "lookup" | "by_gid") => Some((
            "Looks up a Unix group by name or numeric ID.",
            "Missing entries and NSS failures remain typed lookup results.",
            &["group", "identity", "lookup"],
        )),
        ("group", "add" | "remove") => Some((
            "Adds or removes a Unix group entry.",
            "The mutation is privilege-sensitive and changes host account state; callers must handle the returned status explicitly.",
            &["group", "identity", "privileged"],
        )),
        ("hash", "crc32" | "crc32c") => Some((
            "Calculates a CRC checksum for bytes.",
            "CRC is an integrity check, not a cryptographic authenticity guarantee.",
            &["hash", "checksum", "bytes"],
        )),
        ("hash", "parse_check_line") => Some((
            "Parses one checksum-file verification line.",
            "The parser preserves the filename and expected digest so verification can remain an explicit later step.",
            &["hash", "checksum", "parsing"],
        )),
        ("hash", "verify_file") => Some((
            "Verifies a file against a named digest.",
            "A digest mismatch is status data; unreadable files and unsupported algorithms remain errors.",
            &["hash", "verification", "filesystem"],
        )),
        ("ini", "decode") => Some((
            "Parses INI text into a structured map.",
            "Section and key spelling follow the INI implementation; malformed input returns an error.",
            &["ini", "parsing", "text"],
        )),
        ("ini", "encode") => Some((
            "Encodes a structured map as INI text.",
            "Only values representable by the INI format are emitted; unsupported structures return an error.",
            &["ini", "encoding", "text"],
        )),
        ("ini", "read") => Some((
            "Reads and parses an INI file.",
            "Filesystem and parse failures remain errors at the file boundary.",
            &["ini", "filesystem", "parsing"],
        )),
        ("ini", "write") => Some((
            "Encodes and writes an INI file.",
            "Serialization occurs at the explicit path boundary and does not silently discard unsupported values.",
            &["ini", "filesystem", "encoding"],
        )),
        ("io", "stdin_read") => Some((
            "Reads up to max_bytes bytes from standard input without reading ahead.",
            "max_bytes must be positive and fit an allocatable byte buffer. A read can return fewer bytes than requested; an empty result means EOF. Bytes beyond the result remain available to stdin reads and child processes.",
            &["io", "stdin", "bytes"],
        )),
        ("io", "write_stderr") => Some((
            "Buffers UTF-8 text on standard error without a newline.",
            "Use flush_stderr before reading an interactive response to make a prompt visible. Captured output remains in the evaluator's output sink.",
            &["io", "stderr", "utf8"],
        )),
        ("io", "write_stderr_bytes") => Some((
            "Buffers raw Bytes on standard error without a newline.",
            "Preserves arbitrary byte values, including invalid UTF-8. Use flush_stderr to report host write failures; captured output remains in the evaluator's output sink.",
            &["io", "stderr", "bytes"],
        )),
        ("io", "flush_stderr") => Some((
            "Writes buffered standard error to the host and reports write failures.",
            "Captured output belongs to its output sink, so flushing succeeds without draining it. Host failures carry errno, including EBADF for a closed descriptor.",
            &["io", "stderr", "flush"],
        )),
        ("io", "stdin_bytes") => Some((
            "Reads all standard input as Bytes.",
            "The operation preserves arbitrary bytes and consumes the evaluator's stdin source.",
            &["io", "stdin", "bytes"],
        )),
        ("io", "stdin_text") => Some((
            "Reads all standard input as UTF-8 text.",
            "Invalid UTF-8 is an error rather than replacement text.",
            &["io", "stdin", "utf8"],
        )),
        ("io", "stdin_line") => Some((
            "Reads one line from standard input.",
            "Consumes LF or CRLF without reading ahead. Invalid UTF-8 is an error; EOF returns an empty string, as does an empty line.",
            &["io", "stdin", "lines"],
        )),
        ("io", "write_stdout") => Some((
            "Writes UTF-8 text to standard output.",
            "Output is explicit I/O and the value is not implicitly converted through shell word rules.",
            &["io", "stdout", "utf8"],
        )),
        ("io", "write_stdout_bytes") => Some((
            "Writes raw Bytes to standard output.",
            "The operation preserves byte values and does not append a text newline.",
            &["io", "stdout", "bytes"],
        )),
        ("io", "flush_stdout") => Some((
            "Writes the buffered standard output to the host and reports the outcome.",
            "Output normally leaves the process when the script ends and its write errors are not visible; flush_stdout fails with the host errno (EPIPE, ENOSPC, EBADF) so a utility can exit nonzero. Captured output is not buffered for the host, so there it succeeds and does nothing. The runtime ignores SIGPIPE; process.set_signal_action(\"PIPE\", \"default\") makes a closed pipe end the process as it would a shell utility.",
            &["io", "stdout", "flush"],
        )),
        ("json", "encode") => Some((
            "Serializes one JSON-compatible value to text.",
            "Keys sort by default. field_order names leading keys of the outer record or Str-keyed map; the first occurrence wins, unknown names are ignored and remaining keys stay sorted. Nested keys stay sorted. ensure_ascii escapes non-ASCII scalars and DEL with lowercase UTF-16 escapes. spaced adds one space after commas and colons on one line; pretty takes precedence. Unsupported dynamic values return an error instead of being stringified implicitly.",
            &["json", "encoding", "dynamic"],
        )),
        ("json", "encode_lines") => Some((
            "Serializes a list of values as newline-delimited JSON.",
            "Each value must be JSON-compatible. At most 1,000,000 items and 128 MiB of total output are accepted; an encoding failure returns no partial text.",
            &["json", "encoding", "lines"],
        )),
        ("json", "get") => Some((
            "Reads a value at a JSON path.",
            "The result is dynamic data; callers must validate the returned shape before using it as a typed record.",
            &["json", "path", "dynamic"],
        )),
        ("json", "remove" | "set") => Some((
            "Removes or replaces a value at a JSON path.",
            "Path traversal and value compatibility are checked explicitly; the operation returns an updated document value.",
            &["json", "path", "dynamic"],
        )),
        ("linux", "uevent_stream") => Some((
            "Reads Linux network interface or route records.",
            "The result is a host-global snapshot and is only available on Linux.",
            &["linux", "network", "host-state"],
        )),
        ("linux", "network_dump") => Some((
            "Reads links, assigned addresses, routes, policy rules, and their raw route-netlink attributes.",
            "Each dump is bounded and validated for framing, sender, sequence, kernel errors, and interruption; enumeration_succeeded requires all four dumps and every entity decode to finish, while field issues may remain.",
            &["linux", "network", "netlink", "host-state"],
        )),
        (
            "linux",
            "link_up"
            | "link_down"
            | "set_ipv4_address"
            | "flush_ipv4_addresses"
            | "add_default_ipv4_route"
            | "del_default_ipv4_route",
        ) => Some((
            "Changes Linux network link or route configuration.",
            "The operation mutates host-global networking state and requires the corresponding platform privilege.",
            &["linux", "network", "privileged"],
        )),
        ("linux", "write_device" | "read_device" | "root_device" | "block_devices") => Some((
            "Reads or changes Linux block-device state.",
            "Device paths address host-global resources and may require privilege; no implicit device discovery is performed.",
            &["linux", "device", "privileged"],
        )),
        ("linux", "mount") => Some((
            "Changes Linux mount or swap state.",
            "The operation is host-global, privilege-sensitive, and can affect processes outside the current script. source is the kernel source operand as Bytes, so symbolic sources and filesystem paths keep their exact bytes; target is a Path resolved through the host filesystem boundary.",
            &["linux", "mount", "privileged", "host-global"],
        )),
        (
            "linux",
            "mount_all" | "umount_all" | "swapon" | "swapon_all" | "swapoff" | "swapoff_all",
        ) => Some((
            "Changes Linux mount or swap state.",
            "The operation is host-global, privilege-sensitive, and can affect processes outside the current script.",
            &["linux", "mount", "privileged", "host-global"],
        )),
        (
            "linux",
            "meminfo" | "dmesg" | "is_mountpoint" | "file_attrs" | "file_version" | "open_files"
            | "partition_table" | "blkid" | "rfkill_list" | "loop_list" | "modules",
        ) => Some((
            "Reads a Linux host-state record or inspection stream.",
            "The result is a point-in-time observation and is unavailable or restricted on hosts without the corresponding Linux interface.",
            &["linux", "inspection", "host-state"],
        )),
        ("linux", "disk_usage") => Some((
            "Reads a Linux host-state record or inspection stream.",
            "The result is a point-in-time observation and is unavailable or restricted on hosts without the corresponding Linux interface. Without a path it lists every mount whose statistics the host gives the process: a mount that refuses them with a permission error (EACCES, EPERM) is left out, as df leaves it out, and any other failure fails the listing at that row. With a path it names one mount and fails with the host's error when that mount refuses.",
            &["linux", "inspection", "host-state"],
        )),
        ("linux", "modinfo") => Some((
            "Reads a Linux host-state record or inspection stream.",
            "The result is a point-in-time observation and is unavailable or restricted on hosts without the corresponding Linux interface. A Str is only a module name; a file is read only when given a Path. For a Path whose file name is not UTF-8, name uses the reversible byte-quoted representation and filename keeps the original Path bytes.",
            &["linux", "inspection", "host-state"],
        )),
        ("linux", "posix_semaphore_value") => Some((
            "Reads the current value of an existing named POSIX semaphore.",
            "Passes the exact name bytes to sem_open with no creation flags, reads sem_getvalue, and closes the handle. Embedded NUL bytes are rejected. Linux reports zero when waiters exist. Missing names and permission failures retain host error causes. Real Linux IPC state is required; fake mode returns an error.",
            &["linux", "ipc", "semaphore", "inspection"],
        )),
        ("linux", "posix_message_queue_messages") => Some((
            "Reads the number of messages in an existing POSIX message queue.",
            "Opens the exact name bytes read-only, reads mq_getattr.mq_curmsgs, and closes the descriptor. It neither receives messages nor creates a queue. Missing names and permission failures retain host error causes. Real Linux IPC state is required; fake mode returns an error. Embedded NUL bytes are rejected.",
            &["linux", "ipc", "message-queue", "inspection"],
        )),
        ("linux", "system_v_semaphore_element") => Some((
            "Reads one existing System V semaphore element's value, wait counts and last-operation PID.",
            "The ID selects an existing set and index selects one element. Four sequential semctl observations return value, waiting_for_increase, waiting_for_zero and pid; concurrent operations may change state between observations. IDs and indices must fit nonnegative native integers. Permission and disappearance errors retain host causes. No semaphore value is changed. Real Linux IPC state is required; fake mode returns an error.",
            &["linux", "ipc", "semaphore", "inspection"],
        )),
        ("linux", "block_signatures") => Some(("Probes recognized storage signatures.", "Reports exact byte offsets and signature bytes. GPT probing validates header and partition array checksums. Probing does not establish filesystem consistency.", &["linux", "storage"])),
        ("linux", "wipe_block_signatures") => Some(("Erases selected recognized storage signatures.", "Validates all requested offsets against current probe results before writing. Selected signature bytes are zeroed; later host write errors may leave earlier signatures erased.", &["linux", "storage", "destructive"])),
        ("linux", "sysctl_get" | "sysctl_load_dirs" | "file_project") => Some((
            "Reads Linux sysctl configuration values.",
            "Values are read from the host kernel interface and path or permission failures remain errors.",
            &["linux", "sysctl", "host-state"],
        )),
        ("linux", "sysctl_set" | "set_file_attrs" | "set_file_version" | "set_file_project") => Some((
            "Changes Linux kernel or filesystem attributes.",
            "The mutation is host-global or persistent filesystem state and requires explicit privilege.",
            &["linux", "mutation", "privileged"],
        )),
        ("linux", "kill_all") => Some((
            "Sends a signal to the selected Linux process set.",
            "The selection and signal are explicit; the returned record reports attempted results without hiding permission failures.",
            &["linux", "process", "signal", "privileged"],
        )),
        ("linux", "chroot" | "pivot_root" | "switch_root") => Some((
            "Changes the Linux process root or root-transition state.",
            "This is a privileged process-boundary operation with irreversible host effects for the calling process tree.",
            &["linux", "root", "privileged", "process"],
        )),
        ("linux", "mknod") => Some((
            "Creates a Linux device node.",
            "Device numbers and mode are explicit; creation changes host filesystem state and normally requires privilege.",
            &["linux", "device", "filesystem", "privileged"],
        )),
        ("linux", "insmod" | "rmmod" | "modprobe" | "depmod") => Some((
            "Loads, removes, or indexes Linux kernel modules.",
            "Kernel module changes are privileged host-global effects and may alter the running system immediately.",
            &["linux", "kernel", "privileged", "host-global"],
        )),
        ("linux", "hwclock" | "set_hwclock" | "set_system_clock") => Some((
            "Reads or changes Linux hardware and system clock state.",
            "Clock mutation is host-global and privilege-sensitive; time values are not inferred from local display text.",
            &["linux", "clock", "privileged", "host-global"],
        )),
        ("linux", "rfkill_block" | "rfkill_unblock") => Some((
            "Blocks or unblocks a Linux radio device.",
            "The operation changes host device policy and requires the platform interface and privilege available to the process.",
            &["linux", "rfkill", "privileged"],
        )),
        ("linux", "loop_attach" | "loop_detach") => Some((
            "Attaches or detaches a Linux loop device.",
            "Loop-device state is host-global; callers own the attached resource and must detach it deliberately.",
            &["linux", "loop", "ownership", "privileged"],
        )),
        ("linux", "mkswap") => Some((
            "Initializes a filesystem path as Linux swap space.",
            "The operation changes persistent block metadata and must be treated as a destructive privileged boundary.",
            &["linux", "swap", "destructive", "privileged"],
        )),
        ("linux", "write_partition_table") => Some((
            "Writes a Linux partition table description.",
            "Partition writes reject invalid records before mutation: sector geometry must match, positive consistent extents must not overlap. DOS permits at most four primary partitions, no extended partitions and valid nonzero hexadecimal type/id. GPT permits at most 128 partitions and valid nonzero GUIDs; empty disk/partition GUIDs request UUIDv4. Names permit at most 36 UTF-16 code units and no NUL.",
            &["linux", "storage", "destructive", "privileged"],
        )),
        ("linux", "fsck") => Some((
            "Runs filesystem consistency checking through the Linux boundary.",
            "Repair policy and target device are explicit; status data must be inspected before treating the check as successful.",
            &["linux", "filesystem", "status-data", "privileged"],
        )),
        ("linux", "halt" | "poweroff" | "reboot") => Some((
            "Requests a Linux system power-state transition.",
            "This is an immediate host-global effect; callers must make the requested transition explicit and final.",
            &["linux", "shutdown", "privileged", "host-global"],
        )),
        ("map", "empty") => Some((
            "Creates an empty Map with key and value domains determined by the checked context or subsequent Map operations.",
            "The new map owns its entries and has no inherited process or module state. `{}` is an empty Record unless a Map type is expected.",
            &["map", "collection", "constructor"],
        )),
        ("mime", "lookup_ext") => Some((
            "Looks up a MIME type by file extension.",
            "The result is a database lookup and does not inspect file contents.",
            &["mime", "lookup", "extension"],
        )),
        ("mime", "lookup_path") => Some((
            "Looks up a MIME type from a path's extension.",
            "A matching extension returns MimeInfo; a missing extension or unknown row returns null. Only the path spelling is inspected; the file need not exist and its bytes are not read.",
            &["mime", "lookup", "path"],
        )),
        ("mime", "parse") => Some((
            "Parses a media type into structured fields.",
            "Malformed media-type syntax returns an error instead of a partially trusted record.",
            &["mime", "parsing", "text"],
        )),
        ("net", "download") => Some((
            "Downloads one HTTP response to a destination path; timeouts must be positive.",
            "All request timeouts must be positive. Sends `User-Agent: xsh/<version>` by default. Supply a `User-Agent` header to replace it. The destination write and response status are explicit failures; a network response is not implicitly text. redirects, redirect_limit, fail_status and public_only behave as for net.request, and effective_url and redirect_count describe the redirects followed. With the default atomic: true the body is staged beside the destination as .NAME.RANDOM.tmp, created exclusively, and published atomically. Its name has the same random suffix and NAME byte limit as fs.temp_sibling.",
            &["net", "http", "filesystem"],
        )),
        ("net", "upload") => Some((
            "Uploads a path or byte source in one structured HTTP request; timeouts must be positive.",
            "All request timeouts must be positive. Request, transport, and response failures remain typed error data and the source is read explicitly. Sends `User-Agent: xsh/<version>` by default; a supplied User-Agent header replaces it. redirects, redirect_limit, fail_status and public_only behave as for net.request.",
            &["net", "http", "filesystem"],
        )),
        ("net", "pool") => Some((
            "Creates a named HTTP connection pool; idle_timeout must be positive.",
            "The idle_timeout must be positive. Pool state is evaluator-owned and must be closed when the workflow ends; it is not a process-global singleton.",
            &["net", "http", "ownership", "pool"],
        )),
        ("net", "close_pool" | "close_all_pools") => Some((
            "Closes one or all evaluator-owned HTTP connection pools.",
            "Closing releases reusable connections and makes later requests use a new pool or explicit default state.",
            &["net", "http", "ownership", "cleanup"],
        )),
        ("process", "list" | "threads" | "stats" | "port" | "ports") => Some((
            "Reads structured process or listener information from the host.",
            "The result is a point-in-time observation; entries can disappear or change before a later operation uses them.",
            &["process", "host-state", "inspection"],
        )),
        ("process", "current_pid") => Some((
            "Returns the current process ID.",
            "The identifier belongs to the host process running the evaluator and is not stable across invocations.",
            &["process", "identity", "host-state"],
        )),
        ("process", "script_path") => Some((
            "Returns the script path this process was started with.",
            "The path is exactly as the kernel or caller passed it: relative paths stay relative and symlinks are not resolved, so an alias sees its own name. It fails when the process was not started from a script.",
            &["process", "identity", "host-state"],
        )),
        ("process", "which") => Some((
            "Resolves an executable through the current PATH.",
            "Resolution reports absence as data and does not start or inspect the target process.",
            &["process", "path", "lookup"],
        )),
        ("process", "signal") => Some((
            "Looks up a signal by name and returns its name and number.",
            "Besides the names that process.signals lists it reads SIGRTMIN+N and RTMAX-N and the spellings CLD, IOT and POLL; a number that no name covers is its own name.",
            &["process", "signal", "pure"],
        )),
        ("process", "kill") => Some((
            "Sends a selected signal to a process.",
            "Signal delivery is an explicit host effect; permission, liveness, and target errors are not converted to success.",
            &["process", "signal", "privileged"],
        )),
        ("process", "signals") => Some((
            "Lists the named signals of the host in number order.",
            "The list starts with the EXIT pseudo-signal (0) and ends with RTMIN and RTMAX where the host has real-time signals; numbers that carry no name are absent.",
            &["process", "signal", "pure"],
        )),
        ("process", "parent_pid") => Some((
            "Returns the parent process ID of this process.",
            "A process whose parent exited reports the process that adopted it.",
            &["process", "identity", "host-state"],
        )),
        ("process", "group_id" | "session_id") => Some((
            "Reads the process group or session ID of a process, or of this one for 0.",
            "The IDs are host process-table state and can change after the read.",
            &["process", "identity", "host-state"],
        )),
        ("process", "set_group_id" | "new_session") => Some((
            "Moves a process into a process group, or makes this process a session leader.",
            "Both change host process-table state; setpgid(2) rules apply (children before exec, same session), and a group leader cannot start a session.",
            &["process", "group", "host-state"],
        )),
        ("process", "kill_group") => Some((
            "Sends a signal to every member of a process group.",
            "Unlike unix.kill_process_group it reports a missing group and a refused member as errors; signal 0 only probes. A missing group fails with kind process-missing.",
            &["process", "signal", "privileged"],
        )),
        ("process", "priority" | "set_priority" | "nice") => Some((
            "Reads or changes scheduling priority (niceness).",
            "which selects a process, a process group, or a user for the first two; nice adds to this process's niceness and returns the result; lowering niceness needs privilege and every failure carries its errno.",
            &["process", "priority", "privileged"],
        )),
        ("process", "rlimit" | "rlimits" | "set_rlimit") => Some((
            "Reads or changes the resource limits of this process or another.",
            "Limits are process-global and inherited by children; null is unlimited, an omitted bound is left unchanged, and raising a hard limit needs privilege. A pid of 0 or none is this process; another pid goes through prlimit(2), which needs the same user or privilege and fails with ESRCH for a missing process and ENOSYS where the host cannot reach other processes.",
            &["process", "limits", "host-state"],
        )),
        ("process", "affinity" | "set_affinity") => Some((
            "Reads or changes the CPUs a process may run on.",
            "A pid of 0 is the calling thread, which unix.exec carries into the new program. affinity lists CPU numbers in order; set_affinity takes the same list and fails with EINVAL when none of its CPUs is online or allowed, while CPUs the kernel does not configure are ignored. Another process needs the same user or privilege; a missing one fails with ESRCH and a host without the call with ENOSYS.",
            &["process", "scheduler", "host-state"],
        )),
        ("process", "scheduler" | "set_scheduler") => Some((
            "Reads or changes the scheduler policy and priority of a process.",
            "policy is other, fifo, rr, batch, idle, deadline, or ext. set_scheduler keeps the niceness of the target; reset_on_fork makes children start under the other policy, and runtime_ns, deadline_ns, and period_ns switch to sched_setattr(2) for the deadline reservation or the time slice of other and batch. Real-time and deadline policies need privilege or an rtprio limit, and every failure carries its errno. A pid of 0 names the calling thread, which unix.exec carries into the new program; the kernel's answer for a negative or missing pid is reported as the error.",
            &["process", "scheduler", "privileged"],
        )),
        ("process", "scheduler_priorities") => Some((
            "Reports the lowest and highest priority a scheduler policy accepts.",
            "The kernel answers for every policy it knows; a policy it lacks, such as ext without sched_ext, fails with EINVAL.",
            &["process", "scheduler", "host-state"],
        )),
        ("process", "io_priority" | "set_io_priority") => Some((
            "Reads or changes the I/O scheduling class and level of a process, group, or user.",
            "which selects a process, a process group, or a user, and 0 is the caller's own. A group or user reads as the highest priority among its members. class is none, realtime, best-effort, or idle; the realtime class needs privilege, and a level outside 0 to 8191 fails with EINVAL. Every failure carries its errno. A pid of 0 names the calling thread, which unix.exec carries into the new program; the kernel's answer for a negative or missing pid is reported as the error.",
            &["process", "io", "privileged"],
        )),
        ("process", "signal_action" | "set_signal_action") => Some((
            "Reads or changes how this process treats a signal.",
            "ignore and default survive unix.exec, which is how nohup is built; replacing INT or TERM disables the runtime's cancellation for that signal, and children started with run restore the defaults themselves. The runtime ignores PIPE for its own writes whatever the process was started with, so PIPE reports, and passes to every child, the action the process was started with until set_signal_action replaces it; default makes the process itself die on a closed pipe.",
            &["process", "signal", "host-state"],
        )),
        ("process", "wait_timeout") => Some((
            "Waits for one process from an owned handle set for at most a duration.",
            "A timeout returns null and consumes nothing, so the caller can signal the child and wait again; a completion behaves like wait_any.",
            &["process", "ownership", "status-data"],
        )),
        ("process", "argv_words") => Some((
            "Splits a command string into an argv vector.",
            "The parser returns words without executing them and preserves the explicit quoting rules of the API.",
            &["process", "argv", "parsing"],
        )),
        ("process", "command_argv") => Some((
            "Builds a command plan from an executable and argv list.",
            "Arguments remain separate values; no shell expansion, word splitting, or implicit command execution occurs. The target selects the program by PATH name or path, and the child receives argv exactly: argv[0] is its first item and need not name the target. Env accepts a Record or Map[Str, Bytes]; map values overlay inherited environment entries without UTF-8 conversion, with the same environment-name and NUL validation as record entries. Optional env_clear uses only the supplied env entries instead of overlaying the parent; omitted env then means an empty environment. A bare target is searched using the child's PATH; use a path target when there is no PATH. Stdin accepts Path or Bytes; byte content is delivered exactly while captured output drains, without a temporary file; empty Bytes closes input, and text must be explicitly encoded. Optional accept declares unique ordinary exit codes in 0..255 and is retained by execution and owned waits. Optional same_group applies to spawn: the child stays in the caller's process group instead of leading its own, so its handle signals and cancels address the child's pid alone and never the caller's group; it conflicts with detach and new_session. A spawned child otherwise leads its own process group, and optional new_session runs setsid in the child so that it also leads a new session; its handle still owns it, so cancel and scope exit signal its group. Only detach releases a child from its handle. Every child starts with the default actions for HUP, INT, QUIT, TERM, USR1, USR2, ALRM, TSTP, TTIN, TTOU, XCPU, and XFSZ even when the script ignores them; optional ignore_hup starts it ignoring HUP instead, and PIPE follows the action process.set_signal_action holds.",
            &["process", "argv", "plan"],
        )),
        ("process", "run") => Some((
            "Runs a typed command and returns its process status.",
            "A nonzero child status is status data unless the plan has an explicit accept policy; policy rejection returns ProcessError.UnexpectedExit with the actual status. Setup and execution failures remain errors. Optional umask (0..=0o777) sets the file creation mask only in the new child; omitted inherits the parent's mask. The option does not affect redirections opened by the parent. An invalid mask fails before launch.",
            &["process", "status-data", "execution"],
        )),
        ("process", "capture") => Some((
            "Runs a typed command and returns its status and its output as bytes.",
            "max_output bounds stdout and stderr separately, in bytes, and defaults to 16 MiB. A stream over it kills the child's process group, reaps the child and fails with ProcessError.CaptureLimit; a descendant that left the process group is not killed. A nonzero child status is status data unless the plan has an explicit accept policy. A stream that the plan redirects to a file is empty. On Linux, address_space sets both RLIMIT_AS bounds of the new child, in bytes and never above the inherited hard bound; its descendants inherit the limit, each for its own address space. An invalid bound, or an address_space on another host, fails before launch.",
            &["process", "status-data", "execution"],
        )),
        ("process", "with_cgroup") => Some((
            "Returns a command plan whose child starts inside an existing cgroup.",
            "path is a cgroup v2 directory, such as /sys/fs/cgroup/services/web. The child writes itself into its cgroup.procs before any other step and before the program starts, so everything the program starts is in the cgroup too, whatever session or process group it moves to. Nothing creates or removes the cgroup: make it with mkdir, set its limits and read cgroup.events as files, stop everything in it by writing 1 to cgroup.kill, and remove the empty directory with remove_dir. Every launch of the plan joins it: run, capture, spawn, spawn_duplex, unix.daemon_start, the unix.spawn_* calls and linux.run_in_namespaces, whose child joins by the caller's path. unix.exec and unix.exec_env move the calling process itself. The caller's identity needs write access to cgroup.procs here and in the common ancestor, also when the plan changes credentials. A join that fails, for example because the cgroup is gone, fails the launch and never starts the program outside; process launches report ProcessError.Spawn and unix launches a cgroup error, both with the errno. Only Linux launches such a plan; on another host every launch fails with ENOTSUP. With --cpumax the child leaves this cgroup for the one that option makes.",
            &["process", "command", "cgroup", "linux"],
        )),
        ("process", "with_confinement") => Some((
            "Returns a command plan whose child the kernel confines to declared paths.",
            "The child enters the domain that linux.run_confined describes, with the same requirements and the same limits, and read, write and tcp mean what they mean there. Only paths are accepted, and each is opened at launch, so a missing one fails that launch. Every launch of the plan applies it: run, capture, spawn, spawn_duplex, unix.daemon_start, the unix.spawn_* calls and linux.run_in_namespaces. It comes last: the child joins the cgroup and takes the identity of the same plan first, and its working directory, redirections and controlling terminal are opened outside the domain. A notification descriptor that unix.spawn_process_group or unix.spawn_process_group_log passes stays open, and every other descriptor above standard error is closed. unix.exec and unix.exec_env confine the calling process itself, so a failure after that leaves it confined. A domain the kernel can't enforce fails the launch and never starts the program unconfined; process launches report ProcessError.Spawn and unix launches a confinement error. A plan has one domain, the last one given. Only Linux launches such a plan.",
            &["process", "command", "linux", "sandbox"],
        )),
        ("process", "with_credentials") => Some((
            "Returns a command plan whose child runs under another numeric identity.",
            "The child sets its real, effective and saved IDs to uid and gid and replaces its supplementary groups with exactly groups; an empty list drops them all, and nothing is looked up or inherited. Resolve an account name with user.lookup and its groups with user.groups. The caller keeps its own identity, and a plan without credentials keeps the caller's. Every launch of the plan applies them: run, capture, spawn, spawn_duplex, unix.daemon_start, the unix.spawn_* calls and linux.run_in_namespaces, which then refuses its own uid, gid and drop_groups. unix.exec and unix.exec_env change the calling process itself, so a failure after the change leaves it changed, as unix.set_credentials does. The change is the last step before the program starts: the caller's identity finds the program, opens redirections and the controlling terminal and enters cwd, and the new identity needs permission to execute the program. The environment is unchanged; set HOME, USER, LOGNAME and SHELL in the plan. A refused change, such as EPERM for an unprivileged caller, fails the launch and never starts the program as the caller; process launches report ProcessError.Spawn and unix launches PermissionDenied or HostIo with the errno. IDs outside 0..=4294967294 are rejected here. Only Linux launches such a plan; on another host every launch fails with ENOTSUP.",
            &["process", "command", "credentials"],
        )),
        ("process", "wait_any") => Some((
            "Waits for one process from an owned handle set.",
            "Waiting consumes the selected handle lifecycle and returns status data for the child that completed.",
            &["process", "ownership", "status-data"],
        )),
        ("process", "wait_ready") => Some((
            "Waits for a process handle to become waitable.",
            "Readiness does not itself erase the handle or turn a nonzero child exit into a runtime error.",
            &["process", "ownership", "status-data"],
        )),
        ("regex", "compile") => Some((
            "Compiles a regular expression into a reusable Regex value.",
            "Dynamic patterns return structured regex-compile errors. Static patterns can use raw rx literals validated once during checked program preparation.",
            &["regex", "parsing", "compiled"],
        )),
        ("regex", "captures_host_bytes") => Some((
            "Captures a host libc regular expression against bytes and returns byte offsets.",
            "Uses the regular expression dialect accepted by the platform libc, including host extensions. Defaults to basic, case-sensitive syntax. Extended syntax and case folding are explicit; offsets are half-open. NUL input returns an error on platforms whose POSIX engine cannot match it. Use captures_bytes when the portable POSIX pattern restrictions are required.",
            &["regex", "bytes", "host-dialect"],
        )),
        ("regex", "find_bytes") => Some((
            "Finds nonoverlapping POSIX regular expression matches as byte offsets.",
            "Defaults to basic, case-sensitive regular expressions. Extended syntax and case folding are explicit. Offsets are half-open; empty matches advance one byte. NUL input returns an error on platforms whose POSIX engine cannot match it.",
            &["regex", "bytes", "search"],
        )),
        ("compression", "transform") => Some(("Compresses or decompresses a byte stream.", "Null source/destination select standard input/output. Explicit zlib (RFC 1950) and deflate-raw (RFC 1951) each take one complete stream with no trailing input, levels 0..9 and no pass_through. Raw DEFLATE has no checksum. Neither format participates in detection. For gzip, bzip2, xz, lzma and zstd, decoding also accepts \"auto\" or a comma-separated list such as \"xz,lzma\": the codec is then chosen from the first bytes of the input, which are replayed so a pipe is read once. Input that matches no listed format fails as unrecognized. Level defaults to 6, metadata to true; test requires decode and no destination. pass_through requires decoding, test false and null destination, and copies input that is not in the named (or any listed) format; a raw lzma stream is recognized by its header, strictly when the format was detected and leniently when lzma was named. gzip/xz/lzma levels are 0..9; bzip2 levels are 1..9; zstd levels are -131072..22, with 0 selecting the codec default. Named destinations publish through a temporary file; failures preserve the existing destination. Standard output may contain a partial stream. File mode and times are preserved; gzip header timestamps are used only with metadata true.", &["compression", "io", "filesystem"])),
        ("compression", "compress") => Some(("Compresses bytes in memory.", "format is .Gzip, .Zlib, .Deflate (raw) or .Zstd. level is 0..9, or -131072..22 for .Zstd, and defaults to 6; another level fails with ArchiveError.Options. A gzip header carries no name and no time, so equal input gives equal output. With .Zstd, prefix is data the reader already holds: the output refers back into it, up to 128 MiB before the current position, so a new version of a file compresses to little more than its changes. Decompressing then needs the same prefix. Another format with a prefix fails with ArchiveError.Options.", &["compression", "bytes"])),
        ("compression", "decompress") => Some(("Decompresses bytes in memory, up to a limit.", "format is named, never detected. max_bytes has no default: longer output fails with ArchiveError.Limit, and the output buffer never grows past the limit. A decode that would exceed it stops there instead of running to the end of the input. Damaged input and trailing bytes fail with ArchiveError.Corrupt, a stream that ends early with ArchiveError.Truncated. .Gzip accepts concatenated members; .Zlib and .Deflate take one stream, .Zstd one frame. .Deflate has no checksum. prefix is the one given to compress, for .Zstd only; a different prefix fails with ArchiveError.Corrupt.", &["compression", "bytes", "limit"])),
        ("compression", "gzip_name") => Some(("Reads a gzip header filename.", "Returns only a safe filename component, or null when the header has no usable filename.", &["compression", "filesystem"])),
        ("linux", "sample") => Some(("Samples Linux CPU, memory, process and disk counters.", "Cross-file snapshots are not atomic. Times use milliseconds; disk sectors are 512 bytes, paging counters use KiB and swap counters use host pages. PID and start_ticks identify a process. proc_root selects a fixture root; missing or malformed required counters fail.", &["linux", "sampling"])),
        ("linux", name) if super::linux_storage::function_doc(name).is_some() => {
            super::linux_storage::function_doc(name)
        }
        ("linux", "module_plan") => Some(("Resolves kernel module dependencies and options.", "Reads indexes and configuration without running commands. remove chooses reverse dependency removal order; loaded reports current kernel state.", &["linux", "kernel"])),
        ("linux", "privileges") => Some((
            "Reads the capability sets, securebits, no_new_privs and parent-death signal of the calling thread.",
            "effective, permitted and inheritable come from capget; bounding and ambient list every capability the kernel defines. A capability is its number (0 is CAP_CHOWN); names belong to the caller. The state is per thread and changes as the setters below run.",
            &["linux", "privileges", "host-state"],
        )),
        ("linux", "set_capabilities") => Some((
            "Replaces the effective, permitted and inheritable capability sets of the calling thread.",
            "All three sets are named arguments of capability numbers in 0..63 and are replaced together with one capset call. The kernel refuses growing the permitted set, an effective capability that is not permitted, and an inheritable capability outside the bounding set (or outside the permitted set without CAP_SETPCAP) with EPERM. Dropping all three sets is irreversible for the thread.",
            &["linux", "privileges", "privileged"],
        )),
        ("linux", "drop_bounding_capability") => Some((
            "Removes one capability from the bounding set of the calling thread.",
            "The capability is its number in 0..63. Requires CAP_SETPCAP; a number the kernel does not define fails with EINVAL. The removal is irreversible and is inherited across fork and exec.",
            &["linux", "privileges", "privileged"],
        )),
        ("linux", "set_ambient_capability") => Some((
            "Raises or lowers one ambient capability of the calling thread.",
            "Raising requires the capability in both the permitted and inheritable sets (and the no_cap_ambient_raise securebit clear); otherwise the kernel fails with EPERM. Lowering a capability that is not raised succeeds. Ambient capabilities survive exec of a program without file capabilities.",
            &["linux", "privileges"],
        )),
        ("linux", "set_securebits") => Some((
            "Replaces the securebits of the calling thread with exactly the named flags.",
            "Flags are noroot, noroot_locked, no_setuid_fixup, no_setuid_fixup_locked, keep_caps, keep_caps_locked, no_cap_ambient_raise and no_cap_ambient_raise_locked; an unknown name is rejected before the kernel is called. Requires CAP_SETPCAP; a locked flag cannot be changed again, and the kernel clears keep_caps on exec.",
            &["linux", "privileges", "privileged"],
        )),
        ("linux", "set_no_new_privs") => Some((
            "Sets the no_new_privs attribute so that exec can never grant new privileges.",
            "The attribute is inherited across fork and exec and cannot be cleared. It stops setuid and setgid bits, file capabilities, and LSM transitions from adding privileges.",
            &["linux", "privileges"],
        )),
        ("linux", "set_keep_capabilities") => Some((
            "Sets whether the permitted capabilities survive a switch from UID 0 to a non-zero UID.",
            "This is the keep_caps securebit and needs no CAP_SETPCAP. The kernel clears it on exec, so it only affects UID changes made before the process is replaced.",
            &["linux", "privileges"],
        )),
        ("linux", "set_parent_death_signal") => Some((
            "Chooses the signal the calling thread receives when its parent thread exits.",
            "A signal number of 0 clears the request; an invalid number fails with EINVAL. The kernel clears the setting on fork and when a UID, GID or capability change reduces privileges, so set it after changing credentials.",
            &["linux", "privileges"],
        )),
        ("linux", "set_ptracer") => Some((
            "Names the process allowed to trace the calling process under the Yama policy.",
            "pid is a process ID, 0 for none, or -1 for any process. A host without Yama, or a process ID that does not exist, fails with EINVAL.",
            &["linux", "privileges"],
        )),
        ("linux", "namespaces") => Some((
            "Lists the namespaces held by running processes.",
            "One record per namespace, ordered by inode number. ns is the inode and type the /proc/PID/ns name (mnt, uts, ipc, net, pid, user, cgroup, time); path, pid, ppid, uid and command describe the lowest-numbered process holding it that the caller may inspect, and nprocs counts every such process. pns is the parent pid or user namespace and ons the owning user namespace, 0 when there is none or the caller cannot see it. netnsid is the network subsystem's ID of a net namespace as seen from the caller, null when none is assigned. nsfs lists the mount points where the namespace file is bound. Processes the caller may not inspect are left out. pid limits the list to the namespaces of that process while nprocs still counts every process; a pid that does not exist lists nothing. The command is the argument vector joined by spaces, or the process name in brackets when it has none, decoded lossily. The linux fake does not implement it: under test.linux_fake it fails with linux-fake-unsupported.",
            &["linux", "namespace", "process"],
        )),
        ("linux", "run_in_namespaces") => Some((
            "Runs a command in a child that first changes namespaces.",
            "Scripts run on one thread of a multithreaded process, which the kernel will not give a user namespace, so the changes are made in the forked child between fork and exec and the caller's own namespaces never change. In order the child unshares the kinds in unshare (mnt, uts, ipc, net, pid, user, cgroup, time); enters each namespace file in join, all opened before any change so paths resolve in the caller's mount namespace; with map_root_user maps the caller's effective user and group to 0 in the new user namespace and denies setgroups; with fork forks once more so the command is the first process of a pid namespace created or joined above, the intermediate process relaying the exit status and repeating a death by signal; applies propagation (private, shared, slave or unchanged) to the new mount tree; mounts a fresh procfs on mount_proc; enters root as the root directory and cwd as the working directory, both opened before any change; with drop_groups clears the supplementary groups, then sets gid and uid. mount_proc and propagation require mnt in unshare, and map_root_user requires user. A pid or time namespace applies to the children of the process that entered it, so without fork the command stays in the previous one. A failed step is a ProcessError.Spawn whose message is the util-linux wording of the step followed by the OS error text. The linux fake does not implement it: under test.linux_fake it fails with linux-fake-unsupported.",
            &["linux", "namespace", "process", "privileged"],
        )),
        ("linux", "run_confined") => Some((
            "Runs a command in a child the kernel confines to declared paths.",
            "Requires Landlock ABI 6 or newer; an older kernel, or one with Landlock disabled, fails with ProcessError.Spawn before anything is spawned, as does a declared path that cannot be opened. Each read or write entry may be a Path, opened when the policy is built, or an FsRoot whose retained directory descriptor supplies the authority without reopening its host path. Replacing that root path or its ancestors cannot retarget the policy; symlinks to undeclared trees cannot grant access. The child sets no_new_privs and enters a Landlock domain before exec: beneath each read path it may read files, list directories and execute; beneath each write path it may also create, write, truncate, rename and remove; every other filesystem access is denied, including executing the command itself unless a read or write path covers it and its loader and libraries. Unless tcp is true, TCP bind and connect are denied and the child and every process it starts can create Unix sockets only: any other family fails with EAFNOSUPPORT, and io_uring and 32-bit system calls fail with ENOSYS. A kernel without seccomp filters fails with ProcessError.Spawn. With tcp true the child can open every kind of socket. The child cannot signal, or connect to abstract unix sockets of, processes outside its domain, and every descriptor above standard error is closed at exec, so an inherited descriptor cannot reach an undeclared file. Descriptors the command redirects onto standard input, output and error stay usable. Not confined: connecting to existing pathname unix sockets, a socket already open as standard input, output or error, reading file metadata (stat) and resolving paths outside the declared trees, System V IPC, resource use, and what the kernel grants through the declared trees (such as /proc or device nodes beneath them). Linux only. Stored List[Path] and List[FsRoot] values are accepted; give a mixed list the explicit type List[Union[Path, FsRoot]]. The ruleset holds an FsRoot's directory even after the handle closes. Static effects stay separate: without proves nothing about the child, and confinement adds nothing to what without proves. The linux fake does not implement it.",
            &["linux", "process", "sandbox"],
        )),
        ("linux", "umount" | "blockdev_info" | "blockdev_set_read_only" | "blockdev_flush" | "blockdev_reread_partition_table" | "fstrim" | "fsfreeze") => Some(("Controls mounts, filesystems and block devices.", "Host errors retain errno. Mutations require the relevant kernel permissions. fstrim reports discarded bytes; freeze holds filesystem writes until explicitly thawed.", &["linux", "filesystem", "privileged"])),
        ("linux", "net_constants") => Some((
            "Returns the named Linux socket, option, netlink, and ioctl numbers.",
            "A pure table of Int values: AF_*, SOCK_*, IPPROTO_*, SOL_*, SO_*, IP_*, IPV6_*, ICMP_FILTER, TCP_*, MSG_*, SHUT_*, NETLINK_*, NLM_F_*, NLMSG_*, RTM_*, SOCK_DIAG_BY_FAMILY, GENL/CTRL ids, IFF_* and the ioctl requests the ioctl guard admits.",
            &["linux", "network", "constants"],
        )),
        ("linux", "socket") => Some((
            "Creates a socket and returns its descriptor number.",
            "The descriptor is close-on-exec and works with unix.read_fd, unix.write_fd, unix.poll_fd and unix.close_fd. kind may add SOCK_NONBLOCK. Failures such as EACCES for an unprivileged raw or ICMP socket keep their errno.",
            &["linux", "network", "socket"],
        )),
        ("linux", "connect" | "bind") => Some((
            "Connects or binds a socket to an address.",
            "The address is a record {family, address, port, scope_id} for inet, inet6, unix and netlink, or raw sockaddr bytes. Nonblocking sockets report EINPROGRESS as an error with its errno. Interruption by a signal is reported, not retried.",
            &["linux", "network", "socket"],
        )),
        ("linux", "listen") => Some((
            "Marks a stream socket as accepting connections.",
            "backlog defaults to 128 and is capped by the kernel.",
            &["linux", "network", "socket"],
        )),
        ("linux", "accept") => Some((
            "Accepts one pending connection.",
            "The new descriptor is close-on-exec; nonblock makes it nonblocking. A nonblocking listener with no pending connection fails with EAGAIN. Interruption is retried.",
            &["linux", "network", "socket"],
        )),
        ("linux", "sendto") => Some((
            "Sends one datagram or stream chunk, optionally to an address.",
            "Returns the byte count sent. For Unix sockets, rights borrows up to 253 open descriptors without closing them, and credentials sends the calling process’s real pid, uid, and gid. No raw control messages are accepted. MSG_NOSIGNAL is always set so a closed peer reports EPIPE instead of raising SIGPIPE. Interruption is retried.",
            &["linux", "network", "socket"],
        )),
        ("linux", "recvfrom") => Some((
            "Receives one datagram or stream chunk with its sender and ancillary messages.",
            "max_bytes bounds the data; a longer datagram is truncated and flags reports MSG_TRUNC. size is the real length of a datagram (the full length even when data was cut) and equals the length of data on a stream socket; an empty datagram has empty data and size 0, and is never end of stream, which is empty data from a stream. Up to 4096 bytes of control data are decoded into control messages; MSG_CTRUNC in flags means the kernel dropped control data that did not fit. MSG_ERRQUEUE reads the IP_RECVERR queue. With rights \"keep\" (the default) descriptors passed with SCM_RIGHTS arrive close-on-exec and are the script's to close. With rights \"close\" every installed descriptor is closed before the call returns, rights_closed counts them, and the SCM_RIGHTS messages are left out of control; descriptors the kernel could not install are counted in neither and are reported by MSG_CTRUNC. Interruption is retried. On a descriptor that netlink_open returned under a native-test linux fake with a netlink_fixture setting, the next recorded netlink_event for the groups the socket joined is returned, and EAGAIN once none is left. A received address carries its raw sockaddr bytes in raw.",
            &["linux", "network", "socket"],
        )),
        ("linux", "shutdown") => Some((
            "Shuts down one or both directions of a connected socket.",
            "how is SHUT_RD, SHUT_WR or SHUT_RDWR.",
            &["linux", "network", "socket"],
        )),
        ("linux", "getsockname" | "getpeername") => Some((
            "Reports the local or the connected peer address of a socket.",
            "getpeername fails with ENOTCONN on an unconnected socket.",
            &["linux", "network", "socket"],
        )),
        ("linux", "setsockopt_int" | "getsockopt_int" | "setsockopt_bytes" | "getsockopt_bytes") => Some((
            "Sets or reads a socket option as an integer or as raw bytes.",
            "level and option are SOL_*/IPPROTO_* and SO_*, IP_*, IPV6_*, ICMP_FILTER or TCP_* numbers from net_constants. The integer forms use a C int; getsockopt_int fails with EINVAL when the kernel returns another size. The bytes forms are limited to 65536 bytes; getsockopt_bytes returns the length the kernel filled.",
            &["linux", "network", "socket"],
        )),
        ("linux", "set_socket_timeout") => Some((
            "Sets the receive or send timeout of a socket in milliseconds.",
            "option is SO_RCVTIMEO or SO_SNDTIMEO; zero disables the timeout. The kernel struct timeval layout stays inside the host boundary.",
            &["linux", "network", "socket"],
        )),
        ("linux", "netlink_open") => Some((
            "Opens a close-on-exec netlink socket for a protocol and binds it.",
            "protocol is a NETLINK_* number; groups is the multicast group bitmask to join, default zero. The kernel assigns the port id. Under a native-test linux fake with a netlink_fixture setting no socket is opened: the call returns a descriptor of an anonymous file that the fixture's netlink_request, recvfrom and socket-option calls recognise.",
            &["linux", "network", "netlink"],
        )),
        ("linux", "netlink_request") => Some((
            "Sends one netlink request and collects the reply messages.",
            "Builds the 16-byte header from message_type, flags and payload, with seq 0 meaning a fresh sequence number, and reads until NLMSG_DONE, an acknowledgement, or a non-multipart reply. An NLMSG_ERROR with a negative code fails with that errno; timeout_ms defaults to 5000 and expiry fails with ETIMEDOUT. Under a native-test linux fake with a netlink_fixture setting a descriptor from netlink_open is answered by the matching recorded netlink_request line and the call is logged with its type, flags and base64 payload. A negative status carried by the closing NLMSG_DONE of a dump the kernel could not complete (such as a sock_diag dump for a protocol without a handler) is also the errno.",
            &["linux", "network", "netlink"],
        )),
        ("linux", "netlink_route_request") => Some((
            "Sends one acknowledged route-netlink request and returns the kernel's acknowledgement.",
            "Opens a private NETLINK_ROUTE socket and builds the header from message_type, flags, and payload. The call owns nlmsg_seq and nlmsg_pid, a fresh sequence and the socket's port id, validates both against the reply, and always sets NLM_F_REQUEST and NLM_F_ACK; flags may add only NLM_F_REPLACE, NLM_F_EXCL, NLM_F_CREATE, and NLM_F_APPEND, message_type must be a route-netlink type from 16 up, the whole request is limited to 16384 bytes, and timeout_ms is 1 to 60000 and bounds the whole exchange, or the call fails with invalid-argument. The first reply datagram must hold exactly one NLMSG_ERROR that echoes the request. Its error number is returned as data in errno, zero for an acknowledgement and otherwise the positive number the kernel refused with, so a refusal such as EEXIST or EPERM is a value. Every other outcome is an error, and unless the failure came before the send, whether the kernel applied the request is unknown: an operating-system failure or an expired deadline fails with the errno under linux-netlink-route-request (ETIMEDOUT on expiry), and linux-netlink-wrong-sequence, linux-netlink-wrong-port, linux-netlink-multipart-reply (a multipart flag, a terminator, or a second message), linux-netlink-malformed-reply (inconsistent headers, a positive code, a data message instead of an acknowledgement as a get request produces, or extended-acknowledgement attributes, which the call never requests), and linux-netlink-oversized-reply report the rest. The socket is closed on every path. Dumps belong to network_dump. Under a native-test linux fake with a netlink_fixture setting no socket is opened: the matching netlink_route_request line supplies the reply datagrams, and the request carries sequence 1 and port id 4242. The first reply datagram is read with at most 16404 bytes. The call needs the process effect like the other dedicated netlink operations.",
            &["linux", "network", "netlink", "mutation"],
        )),
        ("linux", "genl_family_id") => Some((
            "Resolves a generic-netlink family name to its numeric id.",
            "Opens a private NETLINK_GENERIC socket; an unknown family fails with ENOENT. Use the id as the message type of requests on a NETLINK_GENERIC socket. Under a native-test linux fake with a netlink_fixture setting the id comes from the recorded genl_family line.",
            &["linux", "network", "netlink"],
        )),
        ("linux", "kvm_set_memory") => Some((
            "Registers part of a shared mapping as guest memory of a KVM VM, or deletes a slot.",
            "vm is the descriptor KVM_CREATE_VM returned. guest_address, offset and length are multiples of the page size, and the range must lie within the mapping. Registering an existing slot again replaces its registration, moving it or changing its flags; length 0 deletes it. log_dirty records the pages the guest writes for linux.kvm_dirty_log, and read_only turns guest writes into MMIO exits. The registration belongs to the (vm, slot) pair and pins the mapping: while any slot names a mapping, memory.close fails with fs-map and the mapping stays mapped. Deleting the slot, replacing it with another mapping, or closing the VM descriptor ends the registration and releases the pin, after which close unmaps the mapping; a mapping whose handle is closed or dropped while a slot still names it stays mapped until that last slot ends and unmaps then. The run page of a vCPU is refused.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "kvm_dirty_log") => Some((
            "Takes the record of the guest-written pages of a slot registered with log_dirty.",
            "pages is the page count of the slot. Returns one bit for each page, the lowest page in the lowest bit of the first byte, and clears the record. A page the guest only read or executed may be reported as well. Writes made through the shared mapping are not guest writes and are not recorded.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "kvm_map_vcpu") => Some((
            "Maps the kvm_run page of a vCPU, which is the handle that runs it.",
            "kvm is an open /dev/kvm and vcpu the descriptor KVM_CREATE_VCPU returned. A vCPU has one such mapping at a time. Closing it stops the vCPU. Read the exit reason and its data from the mapping after linux.kvm_take_exit returns true, and write the reply to an exit there before the next linux.kvm_run.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "kvm_exit_fd") => Some((
            "Opens a descriptor that is readable while a vCPU has an exit to take.",
            "page is the mapping linux.kvm_map_vcpu returned. Pass the descriptor to unix.poll_fds, together with any others the monitor serves. Reading from it would hide an exit. The script owns it and closes it with unix.close_fd.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "kvm_run") => Some((
            "Resumes a vCPU on its own thread.",
            "page is the mapping linux.kvm_map_vcpu returned. The call does not wait: poll the descriptor of linux.kvm_exit_fd, then call linux.kvm_take_exit. A vCPU that is already running, or whose exit has not been taken, is left as it is. While a vCPU runs, linux.ioctl refuses requests on it. The runtime owns the immediate_exit byte of the page.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "kvm_take_exit") => Some((
            "Takes the exit of a vCPU that linux.kvm_run started.",
            "Returns true when the vCPU has stopped at an exit, which its kvm_run page describes, and false when it is still running or was stopped without one. A run the kernel refused fails with its errno.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "kvm_stop") => Some((
            "Stops a vCPU and finishes the I/O of its last exit.",
            "Returns true when an exit is waiting; take it with linux.kvm_take_exit, handle it and stop again. After false the vCPU is stopped and its registers are complete, so they can be saved. Stopping a stopped vCPU is allowed.",
            &["linux", "kvm", "virtualization"],
        )),
        ("linux", "set_seccomp_filter") => Some((
            "Installs a seccomp filter on every thread of the process.",
            "program is a classic BPF program of 8-byte struct sock_filter instructions in native order, which the kernel verifies. It needs linux.set_no_new_privs first or CAP_SYS_ADMIN, applies to children too, and cannot be removed. It fails without effect when a thread already has a filter that this one does not extend. A process that runs a vCPU must keep ioctl, futex, tgkill, sendto, recvfrom, mmap, munmap and kcmp, or linux.kvm_stop may wait forever.",
            &["linux", "seccomp", "security"],
        )),
        ("linux", "ioctl") => Some((
            "Issues a guarded ioctl on a network, TUN, sound, KVM or seat device.",
            "Only the SIOCGIF*, SIOCSIF*, SIOCGARP/SIOCSARP/SIOCDARP, SIOCETHTOOL, SIOCGIWNAME, SIOCINQ, SIOCOUTQ, SNDRV_CTL_IOCTL_*, SNDRV_PCM_IOCTL_*, DRM_IOCTL_*_MASTER, EVIOCREVOKE, TUNSETIFF, TUNSETOFFLOAD, TUNSETVNETHDRSZ, KVM_*, VT_* and KD* requests named by net_constants are admitted; any other number fails with invalid-argument. KVM_GET_API_VERSION, KVM_GET_VCPU_MMAP_SIZE and KVM_GET_TSC_KHZ take empty input, and KVM_CHECK_EXTENSION, KVM_CREATE_VM and KVM_CREATE_VCPU take a non-negative integer as 4 bytes; all six require out_len 4 and return the result of the ioctl, a new descriptor for the two that create one. KVM structures have the x86-64 layouts, and those with a table, such as KVM_SET_CPUID2 and KVM_GET_MSRS, start with its entry count, which sizes the structure. No KVM_* request that takes a pointer is admitted: linux.kvm_set_memory, linux.kvm_dirty_log and linux.kvm_run are those. A KVM request on a running vCPU fails with invalid-argument. For buffer requests, input is copied into a zeroed struct of the request's size and out_len bytes of it are returned. For SIOCETHTOOL, input is the 16-byte interface name followed by the ethtool structure, which the kernel updates in place. For SNDRV_CTL_IOCTL_TLV_READ and SNDRV_CTL_IOCTL_TLV_WRITE, input starts with the 8-byte snd_ctl_tlv header, whose length must fit the larger of input and out_len, at most 65536 bytes after the header. SNDRV_CTL_IOCTL_ELEM_ADD refuses enumerated elements, whose names the kernel reads through a pointer. VT_ACTIVATE, VT_WAITACTIVE, VT_RELDISP, KDSETMODE, KDSKBMODE, KVM_SET_TSS_ADDR, KVM_SET_TSC_KHZ and TUNSETOFFLOAD take a non-negative integer by value: input is its 4 bytes in native order and out_len is 0. KVM_CREATE_IRQCHIP, KVM_NMI, KVM_KVMCLOCK_CTRL, SNDRV_PCM_IOCTL_PREPARE, START, DROP and DRAIN, DRM_IOCTL_SET_MASTER, DRM_IOCTL_DROP_MASTER and EVIOCREVOKE take nothing: input is empty and out_len is 0. SNDRV_PCM_IOCTL_DRAIN on a blocking descriptor and VT_WAITACTIVE wait in the kernel without a deadline. PCM samples move through unix.read_fd and unix.write_fd in whole frames; open the device nonblocking and bound each wait with unix.poll_fd. Interface configuration needs the kernel's usual capability; nothing in the runtime grants it.",
            &["linux", "network", "ioctl", "sound", "seat"],
        )),
        ("regex", "captures_bytes") => Some(("Matches POSIX byte captures at an input offset.", "Returns an empty list for no match; a match has ten nullable ranges, index zero for the full match and one through nine for captures. Offsets are absolute byte positions. Basic syntax is default; extended and ignore_case select POSIX flags. Patterns are validated even for empty input; NUL input and GNU word boundary escapes are rejected. A nonzero offset does not create a new beginning-of-line anchor.", &["regex", "bytes"])),

        ("unix", "cpu_features") => Some(("Lists supported host CPU features used by hardware-accelerated utilities.", "Feature names are avx512 (AVX512F and AVX512BW together), avx2, avx, vpclmulqdq, pclmul and sse2 on x86; asimd and vmull on little-endian AArch64. Unsupported features are omitted. Android and other targets return an empty list.", &["unix", "cpu"])),
        ("unix", "connect_stream") => Some(("Connects a Unix stream socket before a deadline.", "Returns a nonblocking close-on-exec descriptor owned by the caller, who must close it with unix.close_fd. The timeout bounds connection establishment; use polling to bound subsequent I/O. The path names a filesystem socket and may be longer than a socket address holds, as for unix.listen_stream. Linux and macOS only; timeout is a finite Duration. Shutdown interrupts a pending connection and releases its descriptor. A listener whose backlog is full keeps a Linux connection waiting until the deadline (Timeout); macOS refuses it at once (HostIo, ECONNREFUSED).", &["unix", "net"])),
        ("unix", "listen_stream") => Some((
            "Creates a Unix stream socket file and listens on it.",
            "Returns a nonblocking close-on-exec listener owned by the caller, who must close it with unix.close_fd; pass it to unix.poll_fds and unix.accept_stream. The new file has mode 0600, less any owner bits the umask clears, before a client can connect, so only its owner and root can connect. An existing file of any kind fails with HostIo and errno EADDRINUSE and stays untouched, also when it is a socket whose server is gone: the caller decides that it is stale and removes it. The caller also removes the file after use, because closing the listener does not. The path may be longer than a socket address holds (107 bytes on Linux, 103 on macOS). Such a socket is bound under a temporary name in its directory and renamed into place, which needs /proc on Linux and an APFS or HFS+ volume on macOS; where that is missing the error names the limit. A relative path starts at the enclosing cd scope. The backlog is 128. Linux and macOS only.",
            &["unix", "net", "listen"],
        )),
        ("unix", "accept_stream") => Some((
            "Takes the next connection from a Unix listener before a deadline.",
            "fd comes from unix.listen_stream. Returns a nonblocking close-on-exec descriptor owned by the caller, who must close it with unix.close_fd. Fails with Timeout when no connection arrives in time; a zero timeout only takes one that is already waiting. A client that connected and left before this call may still be returned: its data is readable, then read_fd reports end of file. A closed fd fails with HostIo and errno EBADF. Shutdown interrupts the wait, but a signal captured by unix.signal_setup does not: poll the listener with unix.poll_fds first, then accept with a zero timeout.",
            &["unix", "net", "listen"],
        )),
        ("unix", "read_fd") => Some(("Reads one bounded chunk from a descriptor.", "max_bytes must be positive. A single descriptor read returns short reads as they occur and empty bytes at EOF, without read-ahead; EINTR retries and host errors retain errno.", &["unix", "io"])),
        ("unix", "write_fd") => Some(("Writes one chunk to a descriptor.", "Returns the number of bytes written, which may be less than data.len(); callers must handle short writes. EINTR retries and host errors retain errno.", &["unix", "io"])),
        ("unix", "write_all_fd") => Some(("Writes all of data to a descriptor.", "Retries short writes and EINTR, and waits while a nonblocking descriptor is full. Calls for one descriptor number in one process run one at a time, so records written by par-map workers do not interleave. After an error part of data may have been written. Host errors retain errno.", &["unix", "io"])),
        ("unix", "seek_fd") => Some(("Moves a descriptor relative to its start, current position, or end.", "whence defaults to start; current and end permit negative offsets. The resulting position must be nonnegative and representable by Int. Only seekable descriptors succeed; EINTR retries and host errors retain errno.", &["unix", "io", "file"])),
        ("unix", "read_at_fd") => Some(("Reads up to length bytes from a descriptor at an absolute offset.", "The offset must be nonnegative and length positive. One positioned read returns short reads as they occur and empty bytes at end of file, without moving the descriptor position; EINTR retries and host errors retain errno.", &["unix", "io", "file"])),
        ("unix", "write_at_fd") => Some(("Writes one chunk to a descriptor at an absolute offset.", "The offset must be nonnegative. Returns the number of bytes written, which may be less than data.len(); callers must handle short writes. The descriptor position does not move; EINTR retries and host errors retain errno.", &["unix", "io", "file"])),
        ("unix", "fsync_fd") => Some(("Synchronizes a descriptor's data and metadata to storage.", "EINTR retries and host errors retain errno, so an unsupported flush stays distinguishable from a failed one. The descriptor stays open and its position does not move.", &["unix", "io", "file"])),
        ("unix", "sync_disk_cache_fd") => Some(("Flushes a block descriptor's device cache to stable storage.", "On macOS this issues DKIOCSYNCHRONIZECACHE and on Linux BLKFLSBUF, by descriptor; other platforms fail with ENOSYS. EINTR retries and host errors retain errno. Success is persistence evidence only when the call confirms; an unsupported device fails with its errno.", &["unix", "io", "file"])),
        ("unix", "poll_fd") => Some((
            "Waits for descriptor readiness and reports terminal conditions.",
            "Requested events are readable and writable; returned events may also include error, hangup, and invalid. An empty request observes terminal conditions. Timeout defaults to zero, -1 waits indefinitely, and nonnegative millisecond deadlines survive interruptions that need no handling. A signal the evaluator handles (SIGINT, SIGTERM and signals with an on hook) ends the wait as in unix.poll_fds: the hook runs, and the script then stops with the shutdown status (or the canceled error when none is set); the call never reports success. A signal captured by unix.signal_setup also ends the wait: until unix.take_signals drains it, the call reports only what is ready now, which may be an empty result.",
            &["unix", "io", "poll", "signal"],
        )),
        ("unix", "poll_fds") => Some((
            "Waits for readiness on up to 64 descriptors and for a handled signal.",
            "Each entry names a distinct descriptor and requests readable and writable; an empty request observes terminal conditions. The result lists only entries that have events, in input order, with events ordered readable, writable, error, hangup, invalid. An empty result means the timeout elapsed or a captured signal waits; a null timeout waits indefinitely and a zero timeout only observes. A descriptor that is not open reports invalid. Duplicate descriptors, more than 64 entries, unknown events and a negative descriptor fail with unix-poll-fds. A signal the evaluator handles (SIGINT, SIGTERM and signals with an on hook) ends the wait through the same checkpoint as time.sleep: the hook runs, and the script then stops with the shutdown status (or the canceled error when none is set); the call never reports success. A signal captured by unix.signal_setup also ends the wait: until unix.take_signals drains it, the call reports only what is ready now, which may be an empty result. Any other signal does not end the wait, and EINTR resumes toward the original deadline. The wait uses no timer: an idle call makes no wakeups until a descriptor, the deadline or a signal fires. Readiness is level-triggered and a readable datagram or stream is not consumed by the poll. On macOS a wait that includes a FIFO re-polls every 20 ms, because Darwin does not wake a FIFO reader for a write larger than the FIFO's buffer, and end of file on a FIFO whose last writer closed is reported as hangup, as on Linux, although Darwin's poll omits it.",
            &["unix", "io", "poll", "signal"],
        )),
        ("set", "empty") => Some((
            "Creates the empty set.",
            "The element type comes from where the call is written: an annotated binding, a parameter, a field, or a return type that is a Set[T].",
            &["set", "collection"],
        )),
        ("set", "from") => Some((
            "Builds a set from a list.",
            "A repeated element is held once, and the list's order does not become the set's; the element type is the list's unless a Set[T] is expected.",
            &["set", "collection", "deduplication"],
        )),
        ("shlex", "quote") => Some((
            "Renders one value as a shell-safe word.",
            "The result is text for an external shell boundary; rendering never invokes a shell or performs expansion.",
            &["shlex", "quoting", "text"],
        )),
        ("shlex", "split") => Some((
            "Splits shell-like text into words without executing it.",
            "Matches Python shlex.split with POSIX quoting and comments disabled. Space, tab, CR and LF separate unquoted words; adjacent quote fragments join and empty quotes form an empty word. Operators, # and $ stay literal. In double quotes a backslash only escapes another backslash or a double quote. A trailing escape or unclosed quote returns an error.",
            &["shlex", "quoting", "argv", "split"],
        )),
        ("shlex", "join") => Some((
            "Renders argv values as a shell-safe command string.",
            "Each input remains one word in the rendered representation and the result is not executed implicitly.",
            &["shlex", "quoting", "argv"],
        )),
        ("system", "hostname") => Some((
            "Reads the host name.",
            "The value is host state and may require environment or platform support; it is not a process argument.",
            &["system", "identity", "host-state"],
        )),
        ("system", "uname") => Some((
            "Reads the host kernel identity record.",
            "The returned fields describe the running host at query time.",
            &["system", "identity", "host-state"],
        )),
        ("system", "memory") => Some((
            "Reads host memory statistics.",
            "The record is a point-in-time observation and values can change immediately after the call.",
            &["system", "memory", "host-state"],
        )),
        ("system", "os_release") => Some((
            "Reads the host operating-system release record.",
            "Missing or malformed release metadata remains an error rather than an invented version.",
            &["system", "os", "host-state"],
        )),
        ("syntax", "inspect") => Some((
            "Read declarations and optionally surface groups as typed findings.",
            "Malformed source returns diagnostics and no findings. Offsets are zero-based and half-open.",
            &[],
        )),
        ("test", "ok" | "eq" | "ne" | "error_kind") => Some((
            "Asserts one native-test condition.",
            "A failed assertion marks the owning XSH test as failed and preserves the reported value or error context.",
            &["test", "assertion", "native-tests"],
        )),
        ("test", "fail") => Some((
            "Fails the current native XSH test with an explicit message.",
            "The failure is intentional test control flow and is reported by the native-test harness.",
            &["test", "assertion", "native-tests"],
        )),
        ("test", "skip") => Some((
            "Skips the current native XSH test.",
            "Returns an Err of kind test-skip; a test whose body propagates it is reported as skipped, separately from passes and failures.",
            &["test", "native-tests", "control-flow"],
        )),
        ("test", "timeout") => Some((
            "Sets the current native XSH test's time limit.",
            "Each test runs under a time limit counted from its start: the run's `xsht test --timeout` limit (120s by default; 0 or none disables timeouts), or the limit this call sets, which replaces it unless the run disabled timeouts. On overrun the test's next evaluation checkpoint raises a canceled error, so its defers and other cleanup run, and the process groups it started are signaled to stop. A test that does not unwind within a grace period has its cancellation forced. Either way it is reported as a timeout failure.",
            &["test", "native-tests", "timeout"],
        )),
        ("test", "temp_path" | "temp_dir" | "temp_file") => Some((
            "Creates a test-owned temporary path or resource.",
            "The path is under ctx.temp_root, which the harness removes after the test.",
            &["test", "temporary", "native-tests"],
        )),
        ("test", "mock") => Some((
            "Installs a scoped host-effect mock for a native XSH test.",
            "Only these operations consult mocks: dns.lookup, dns.resolve_host, dns.reverse, dns.nameservers, net.start, net.request, net.request_many, net.download, net.download_many and net.upload; a mock for any other op is never used. A call matches a mock when every field of `matcher` equals the call's argument record, recursively, so a matcher is a partial record. Each mock answers at most `times` calls (default 1; fewer than 1 fails with test-mock), the first matching mock with calls left answers, and `result` must match the operation's return type. When an operation has mocks and none matches, the call fails with test-unmatched-mock; operations without mocks reach the real host. Mocks last for the rest of the test.",
            &["test", "mock", "native-tests"],
        )),
        ("test", "calls") => Some((
            "Reads recorded calls from a native-test mock.",
            "Only calls to operations that have mocks are recorded, matched or not. Call records are not a substitute for asserting the returned behavior.",
            &["test", "mock", "native-tests"],
        )),
        ("test", "linux_fake") => Some((
            "Replaces the `linux` module with fixed results for the rest of a native XSH test.",
            "The fake covers the rest of the test and the scripts it runs through `test.run_script` and `test.run_xsh`. Only the test harness installs it: no environment variable or xsh option enables it. Settings are `log`, `root_device`, `sysctl_value`, `file_attrs_flags`, `file_version`, `file_project` (a u32), `hwclock_epoch_ms`, `storage_fixture`, `netlink_fixture` and `network_replay`. Values are Str, Int or Path; an unknown setting or another value type fails with test-linux-fake. With `log` set, each faked call appends a JSON line with its `op` and its arguments as string fields, except byte fields, which are arrays of byte values: `linux.mount` logs `source` and a Path query to `linux.modinfo` logs `path` that way. A log that cannot be written raises linux-fake-log. The IPC observation functions (posix_semaphore_value, posix_message_queue_messages and system_v_semaphore_element) return linux-ipc-observation without writing a log entry. umount, the blockdev functions, fstrim, fsfreeze, block_signatures, wipe_block_signatures, namespaces, run_in_namespaces and run_confined fail with linux-fake-unsupported. Some functions still reach the host under the fake: socket primitives other than the netlink ones below, the capability and privilege functions, and storage_candidates. \
`storage_fixture` names a JSON Lines file of recorded device exchanges that answers the storage transport: under the fake no storage function reads its descriptor. The file is re-read on every call and the first matching line answers it. A command with no matching line, or a storage call under a fake with no fixture, fails with linux-storage-fake, so a test cannot reach a device by accident. A line that is not a JSON object, has a missing or unknown `op`, an unknown field or a binary field that is not base64 text is reported with its line number. Each line's `op` is one of these. `sg_io`: request `cdb`, `direction` (none, from_device or to_device; default none) and `data_len` or `data_out`; response `status`, `host_status`, `driver_status`, `sense`, `data` and `resid`, each defaulting to zero or empty, with `resid` defaulting to the length a from_device reply fell short by. `nvme_admin`: request `opcode`, which a line needs to match anything, `nsid` and `cdw10` through `cdw15` (default 0), `direction`, and `data_len` or `data_out`; response `status`, `result` and `data`, defaulting to zero or empty. `nvme_namespace_id`: response `nsid`. `cdb`, `data_out`, `sense` and `data` are base64 text. A line with `errno` fails the matching call with that kernel errno, as a real ioctl would, even when it also has response fields. The call log records each storage call by function name and `fd`, before validation, so it includes calls the function then refused. \
`netlink_fixture` names a JSON Lines file of recorded netlink exchanges. With it, genl_family_id, netlink_open and netlink_route_request never reach the kernel, and netlink_request, recvfrom, setsockopt_int and set_socket_timeout are answered from the file for the descriptors netlink_open returned under the fake (anonymous in-memory files that unix.close_fd releases). Any other descriptor takes the real path, and without the setting every netlink call does. The file is re-read on every call and the first matching line answers. A call that matches no line fails with linux-netlink-fake; a line with an unknown field or a `payload` that is not base64 text is reported with its line number. Each line's `op` is one of these. `genl_family`: request `name`; response `id` or `errno`. `netlink_request`: request `protocol`, `type`, `flags`, `cmd` (the first payload byte, the generic-netlink command) and `payload` (the exact request bytes), each matched only when present; response `replies`, a list of {type, flags, payload} data messages whose DONE or acknowledgement framing is implied and whose sequence number is the request's (1 when the request's is 0), or `errno` to fail the request as a negative NLMSG_ERROR would. `netlink_route_request`: request `type`, `flags` (as sent, including NLM_F_REQUEST and NLM_F_ACK) and `payload`, each matched only when present; response `datagrams`, the base64 reply datagrams of which the call reads the first, or `errno` to fail it with that operating-system error. No socket is opened: the request carries sequence 1 and port id 4242, so a reply validates only when it does too, and a line without datagrams fails the call with ETIMEDOUT. `netlink_event`: `type`, `flags` (default 0), `payload` and an optional multicast group id `group`. recvfrom on a fake socket returns the events in file order as whole netlink datagrams, skipping those of groups the socket has not joined (with NETLINK_ADD_MEMBERSHIP through setsockopt_int, or the legacy group mask of netlink_open, where bit n is group n+1); a line with no `group` reaches every socket. A line with `errno` instead of `payload` fails the receive at that position, and after the last event a receive fails with EAGAIN. `payload` is base64 text. The call log records genl_family_id with `name`, netlink_open with `protocol` and `groups`, netlink_request with `fd`, `type`, `flags` and base64 `payload`, netlink_route_request with `type`, `flags`, `payload`, `sequence` and `port_id`, recvfrom with `fd`, setsockopt with `fd`, `level`, `option` and `value`, and set_socket_timeout with `fd` and `timeout_ms`, so a test asserts exactly which requests a script sent. \
`network_replay` names a JSON Lines file that replaces the canned linux.network_dump and the netlink fixture with an ordered script of observations, one line per call: `network_dump` or `netlink_route_request`. Calls must arrive in line order. A `network_dump` line must give `links`, `addresses`, `routes` and `rules`, each the base64 reply datagrams of that dump (sequence 1 to 4, port id 4242) or an operating-system error number that fails the dump. The datagrams go through the decoder of a live dump, so a reply cut short is Truncated or Malformed, a missing terminator is ETIMEDOUT with state limited, an error number of 1 or 13 is a permission denial, and a dump the kernel marked interrupted is reported interrupted, without the live retry. A `netlink_route_request` line takes the optional `type`, `flags` and `payload` checks and the `datagrams` or `errno` reply of the fixture line of that name. netlink_open, netlink_request, genl_family_id, recvfrom, setsockopt_int and set_socket_timeout fail with linux-netlink-replay on any descriptor. A call that is not the next line, a request that fails a check, or a call past the last line fails with linux-netlink-replay. A script run under the fake that ends with lines unconsumed exits non-zero with a linux-netlink-replay message on stderr; the test body itself is not checked for unconsumed lines.",
            &["test", "native-tests", "linux"],
        )),
        ("test", "unix_fake") => Some((
            "Replaces the host-touching `unix` entries with fixed results for the rest of a native XSH test.",
            "The fake covers the rest of the test and the scripts it runs through `test.run_script` and `test.run_xsh`, and like `test.linux_fake` only the test harness installs it. The faked entries are tty, tty_attrs, set_tty_attrs, id, set_hostname, exec, exec_env, pid1_setup, wait_pid1_event, reap_child_events, notify_ready, notify_close, spawn_process_group, spawn_process_group_log, spawn_logged_process_group, spawn_with_tty, kill_process_group and shutdown_process_groups. Every other entry still reaches the host, including kill_all, uptime_seconds, daemon_start, connect_stream, poll_fds, signal_setup, take_signals, the credential setters, the descriptor operations, the other tty helpers, read_utmp and load_average. Settings are `log`, `replay`, `tty`, `event_kind`, `signal`, `pid`, `child_pid`, `status_kind`, `status_code` and `ready`; the value settings choose what faked entries report, and `ready` also decides whether wait_pid1_event lists its ready_fds. Values are Str, Int or Path; an unknown setting or another value type fails with test-unix-fake. Each faked call appends a JSON line to `log`, and a log that cannot be written raises unix-fake-log. \
`replay` names a text file that replaces the fixed values with an ordered, complete, redacted script, one line per expected faked call: `OP [KEY=VALUE]... [?KEY=VALUE]...`. Plain pairs are the results the call reports (any setting except `log` and `replay`); `?` pairs must equal the call's logged field, and a check of a field the call does not log fails. The operation name, keys and values use [A-Za-z0-9_.,-] and at most 32 bytes, so paths, hostnames and free text are refused. A duplicate key and a file with no observations are refused. Blank lines and lines starting with # are skipped. A missing file, and replay combined with another value setting in either order, fail with test-unix-fake. Calls must arrive in line order: a call that is not the next line, a mismatched check, a missing result, or a call past the last line fails with unix-fake-replay. tty needs `tty`, notify_ready needs `ready`, reap_child_events needs `child_pid` (and `status_kind` and `status_code` when it is not 0), and wait_pid1_event needs `event_kind` (and `pid`, `status_kind` and `status_code` for child or children events, `signal` for signal events); other results fall back to the fixed defaults. Under replay, kill_all, daemon_start, connect_stream, poll_fds, signal_setup, take_signals and uptime_seconds fail with unix-fake-replay instead of reaching the host. A script run under the fake that ends with lines unconsumed exits non-zero; the test body itself is not checked for unconsumed lines.",
            &["test", "native-tests", "unix"],
        )),
        ("test", "run_script" | "run_xsh" | "run_xsht_trace") => Some((
            "Runs a nested XSH or tracing fixture from a native test.",
            "The nested process receives explicit arguments and its status/output remain test data for assertions. While `test.linux_fake` or `test.unix_fake` is installed, run_script and run_xsh run the script under the same fake, run_xsh refuses xsh options, and run_xsht_trace fails because test fakes do not cover xsht trace runs.",
            &["test", "native-tests", "process"],
        )),
        ("test", "expect") => Some((
            "Runs a nested XSH script and requires its exit status and output fragments.",
            "Runs the script as `test.run_script` does, with the same `args`, `env`, `stdin` and `name` arguments. `status` is required (0 for success); `stderr` and `stdout` list fragments the captured text must contain and default to none. A status other than `status`, or a fragment the captured text does not contain, is a failed assertion whose message names every mismatch and then gives the script's status, stdout and stderr in full; otherwise the output record of `test.run_script` is returned for further assertions. The record is discardable: `test.expect(...)?` is a statement.",
            &["test", "native-tests", "process"],
        )),
        ("template", "render") => Some((
            "Renders a Go text/template-style template against data.",
            "The language is a small subset of Go text/template. Rendering is pure: a template reads data and cannot call XSH functions, read the environment, or reach the host. Actions are delimited by {{ and }}. {{.}} is the current value and {{.a.b}} reads fields; {{$}} is the root data and {{$name.a}} reads a declared variable. {{if P}}, {{else if P}}, {{else}} and {{end}} choose a branch. {{range P}}...{{else}}...{{end}} rebinds . to each item, and {{range $v := P}} and {{range $i, $v := P}} also bind the index or key and the item: lists iterate in order, maps and records in sorted key order, null ranges as empty, and any other value is an error. {{with P}}...{{else}}...{{end}} rebinds . when the value is truthy, and {{with $v := P}} also binds it. {{define \"name\"}}...{{end}} declares a named template at top level only, and {{template \"name\" P}} renders it with . and $ bound to the value of P, or null when P is omitted; calls nest at most 64 deep. {{/* comment */}} renders nothing. {{- with a space trims white space before the action and -}} after it; the space is required, so {{-3}} is the number -3. Operands are fields, variables, double-quoted strings with the escapes \\\\ \\\" \\n \\t \\r, backquoted raw strings, decimal integers, true, false and null. A pipeline joins stages with |, and passes each stage's value as the last argument of the next stage, which must be a function. The functions are fixed and no XSH function is callable: len, upper, lower, trim, default DEFAULT X (X when truthy, else DEFAULT), join SEP LIST, quote (the JSON string of a scalar's text), json, not, and A B and or A B (Go's operand-returning semantics), and eq A B and ne A B (same-type scalars; null compares with anything and equals only null). Parentheses and {{$x := ...}} assignment actions are not supported. false, null, 0, 0.0 and empty Str, List, Map and record values are falsy; every other value is truthy. Only Str, Int, Float and Bool render directly: emitting null, a List or a Map is an error, so use default, join or json. The whole template parses before anything renders, so a syntax error in an unexecuted branch still fails. Syntax errors (an unclosed action or block, an unknown function, a wrong argument count, a stray {{end}} or {{else}}, an unknown {{template}} name) report kind template-syntax. Rendering errors (a missing field, a field of a non-map, an undefined variable, a wrong function operand type, an unrenderable value) report template-render. A missing field is always an error, including inside if; represent optional data as null. Messages start with template:LINE:COLUMN:, 1-based, with the column counted in characters.",
            &["template", "text", "configuration"],
        )),
        ("time", "now") => Some((
            "Reads the current wall-clock time.",
            "The value is a host clock observation and is not a monotonic duration source. It is wall-clock epoch milliseconds and may step in either direction; use time.format_ms for text or time.to_calendar_ms for calendar fields. The unsuffixed conversion functions expect nanoseconds.",
            &["time", "clock", "host-state"],
        )),
        ("time", "monotonic") => Some((
            "Reads a monotonic clock for measuring elapsed durations.",
            "Returns nanoseconds from an opaque, process-local origin. Only differences between readings are meaningful; the value is never wall-clock time and must not be persisted as an epoch timestamp. The clock does not move backward during a process run.",
            &["time", "clock", "duration", "host-state"],
        )),
        ("time", "boottime") => Some((
            "Reads the boot clock, which keeps counting while the host is suspended.",
            "Returns integer nanoseconds since the host booted (CLOCK_BOOTTIME on Linux; CLOCK_MONOTONIC, which includes sleep, on macOS); other hosts fail. Unlike time.monotonic, the origin is the host boot and is shared by every process, so readings from separate processes on one boot compare and a reading survives a restart of the same boot. It is not wall-clock time and moves only forward, but a restart after a reboot has a different origin: persist the boot identity with a reading. Use it for lease and expiry deadlines that must account for suspend; use time.monotonic for in-process elapsed measurement and time.now only for display.",
            &["time", "clock", "duration", "host-state"],
        )),
        ("time", "format") => Some((
            "Formats an epoch nanosecond timestamp as calendar text.",
            "Uses the process TZ and system timezone rules unless utc is true. Supports strftime directives plus nanoseconds (%N), epoch seconds (%s), quarter (%q), and colon timezone offsets. Format widths and total output are limited to 65536 bytes; embedded NUL and non-UTF-8 output are errors.",
            &["time", "calendar", "timezone"],
        )),
        ("time", "format_ms") => Some((
            "Formats an epoch millisecond timestamp as calendar text.",
            "Accepts the milliseconds returned by time.now. Uses the same timezone, directives, and output limits as time.format. The %N directive renders millisecond precision with six trailing zeroes at its default width.",
            &["time", "calendar", "timezone"],
        )),
        ("time", "to_calendar") => Some(("Converts a Unix nanosecond timestamp into calendar fields.", "utc false selects the host local timezone. weekday uses Sunday zero and offset_seconds is the UTC offset. Native calendar conversion errors remain Result data.", &["time", "calendar"])),
        ("time", "to_calendar_ms") => Some((
            "Converts a Unix millisecond timestamp into calendar fields.",
            "Accepts the milliseconds returned by time.now. Uses the same fields and timezone selection as time.to_calendar. The nanosecond field represents the millisecond remainder in nanoseconds.",
            &["time", "calendar", "timezone"],
        )),
        ("time", "from_calendar") => Some((
            "Converts typed calendar fields to nanoseconds since the Unix epoch.",
            "Month is 1 through 12; day is validated against the month and leap year. Hour, minute and second default to zero. Local TZ and DST rules apply unless utc is true; impossible dates and missing DST hours are rejected. Ambiguous DST hours follow the host calendar library. The signed Int nanosecond range is approximately 1677 through 2262. By default, nonexistent local times and invalid calendar fields fail. normalize true explicitly permits libc calendar normalization, including DST gaps.",
            &["time", "calendar", "timezone"],
        )),
        ("time", "clock_resolution") => Some((
            "Reads the host wall-clock resolution in nanoseconds.",
            "Queries CLOCK_REALTIME; resolution describes the clock's supported precision rather than the accuracy of the current time.",
            &["time", "clock", "host-state"],
        )),
        ("time", "sleep") => Some((
            "Suspends the current XSH operation for a duration.",
            "Sleep is interruptible host work and consumes the declared time effect.",
            &["time", "sleep", "effect"],
        )),
        ("time", "millis" | "seconds") => Some((
            "Converts an Int count of milliseconds or seconds into Duration.",
            "Negative counts clamp to zero; seconds saturate at the largest representable Duration. Checked Duration arithmetic instead rejects negative factors and overflow. Conversion does not query the wall clock.",
            &["time", "duration", "conversion"],
        )),
        ("time", "measure") => Some((
            "Measures a command or block and returns structured timing data.",
            "The measured operation still owns its normal status and error contract; timing is additional data.",
            &["time", "measurement", "process"],
        )),
        ("time", "duration_compact") => Some((
            "Formats a duration using compact fixed-width units.",
            "Negative inputs clamp to zero before display.",
            &["time", "duration", "display"],
        )),
        (
            "tui",
            "reset" | "bold" | "dim" | "red" | "green" | "yellow" | "blue" | "magenta" | "cyan"
            | "white" | "gray" | "clear" | "home" | "erase_line" | "hide_cursor" | "show_cursor",
        ) => Some((
            "Returns a terminal control sequence for the selected display operation.",
            "The value is output text; callers choose when to write it and the API does not mutate terminal state by itself.",
            &["tui", "terminal", "control-sequence"],
        )),
        ("tui", "left_pad" | "right_pad") => Some((
            "Pads text using the legacy Unicode-scalar width count.",
            "The count excludes CR, LF, and CSI sequences beginning with ESC [. It is not terminal-cell width: wide characters and combining marks each count as one scalar. Text is never truncated, and negative widths act as zero.",
            &["tui", "terminal", "legacy-width"],
        )),
        ("tui", "cell_width") => Some((
            "Returns the terminal-cell width of safe single-line text.",
            "Sanitizes the input with tui.safe_single_line, then measures it with unicode-width 0.2.2 (Unicode 16.0.0 data): East Asian Ambiguous characters are narrow, combining marks are zero-width when attached to a base, and recognized emoji sequences use their sequence width. A leading zero-width scalar is shown as U+FFFD so it cannot attach to text before the value.",
            &["tui", "terminal", "unicode", "cell-width"],
        )),
        ("tui", "cell_clip") => Some((
            "Clips safe single-line text to a terminal-cell width.",
            "Sanitizes the input with tui.safe_single_line. Negative widths act as zero. Clipping keeps combining and variation marks, emoji modifiers, regional-indicator pairs, and recognized emoji ZWJ sequences intact, and never emits a partial two-cell cluster. Other multi-scalar shaping is clipped at scalar boundaries.",
            &["tui", "terminal", "unicode", "cell-width"],
        )),
        ("tui", "cell_slice") => Some((
            "Extracts a safe single-line range measured in terminal cells.",
            "Sanitizes the input with tui.safe_single_line. Negative start and width values act as zero. A cluster wholly inside the requested range is copied; a cluster crossed by either boundary is represented by spaces for its intersecting cells, so a wide glyph is never split and following text keeps its cell position. Text past the end of the input is not padded.",
            &["tui", "terminal", "unicode", "cell-width", "slice"],
        )),
        ("tui", "cell_left_pad" | "cell_right_pad") => Some((
            "Pads safe single-line text using terminal-cell width.",
            "Sanitizes the input with tui.safe_single_line, then adds spaces on the requested side until the display is at least the requested width. Negative widths act as zero. Text that already meets or exceeds the width is not truncated.",
            &["tui", "terminal", "unicode", "cell-width"],
        )),
        ("tui", "safe_single_line") => Some((
            "Makes untrusted text inert and safe for one terminal display line.",
            "Maps ESC and all other C0/C1 controls to spaces, so CSI and OSC payload text stays ordinary text. Unicode line/paragraph separators also become spaces; bidi formatting controls become U+FFFD. A leading zero-width scalar becomes U+FFFD, while combining marks and emoji joiners are preserved.",
            &["tui", "terminal", "text-safety"],
        )),
        ("tui", "read_secret") => Some((
            "Reads a secret from a terminal without echoing it.",
            "The operation requires an interactive or supplied terminal boundary and returns input as explicit text data.",
            &["tui", "terminal", "secret"],
        )),
        ("unix", "daemon_start") => Some((
            "Starts a daemon worker and waits for its readiness acknowledgment or exit.",
            "Inherits stdio and the command cwd and environment, without changing its session or process group. Rejects command redirections, timeouts, CPU limits, namespace changes, accepted-exit policies, and nondefault lifecycle options. NOTIFY_FD names an inherited writer. A byte acknowledges readiness and transfers daemon ownership to the caller's service policy; null reports that transfer. A Status is the actual child exit before acknowledgment. Rejects entry-script signal hooks before spawning or changing handlers. Requested catchable signals are retained distinctly and forwarded during startup. Requires SIGCHLD to retain child status, rejecting ignore and SA_NOCLDWAIT before spawning. Child-status retention stays locked through startup handoff or wait; only this child is observed or reaped. Close the original readiness writer after duplicating it with duplicate_fd so rule commands cannot inherit it.",
            &["unix", "process", "ownership", "signals"],
        )),
        ("unix", "signal_setup") => Some((
            "Captures selected signals for a daemon worker before unblocking them.",
            "Installs capture before unblocking inherited signals on the evaluator thread. Captured signal kinds coalesce individually until take_signals drains them. A captured signal ends a unix.poll_fds or unix.poll_fd wait, so a service loop polls, then calls take_signals. Capture belongs to the evaluator and restores previous dispositions and its thread signal mask when it ends. Rejects uncatchable signals, CHLD, an existing capture, and entry-script signal hooks. Names use the process.signal_info parser.",
            &["unix", "signals", "lifecycle"],
        )),
        ("unix", "take_signals") => Some((
            "Drains the distinct pending signals installed by signal_setup.",
            "Returns canonical names in setup order. Repeated occurrences of one signal coalesce; different signal kinds remain distinct. Returns Result[List[Str]]; calling before signal_setup returns Err with kind unix-signal, without installing handlers. Capture APIs cannot be combined with entry-script signal hooks.",
            &["unix", "signals"],
        )),
        ("unix", "reap_child_events") => Some((
            "Reaps available Unix child events.",
            "Reaps every child that has ended, such as one from unix.spawn_process_group or an orphan that a subreaper adopted. A child that a live process handle still waits for is left to that handle.",
            &["unix", "process", "reaping"],
        )),
        ("unix", "wait_pid1_event") => Some((
            "Waits for Unix supervisor lifecycle events or for readable descriptors.",
            "With ready_fds, such as the notify_fd of spawned services, an event lists in ready every one of them that has data or whose writer closed; its kind is ready, or poll when wake_fd is readable too. No data is consumed and a closed writer stays ready, so read it with notify_ready, which says whether a byte arrived, and leave it out of the next wait when none did. A child exit or a signal is returned first, with ready empty; the next wait returns the descriptors. An entry that is not an open descriptor fails. With wake_fd, readability returns kind poll without consuming data. The caller retains and closes the descriptor; closed, hung-up or errored descriptors fail, except that macOS never reports hangup for a FIFO, which there reads as idle. Pending children and signals are checked with the existing 100 ms lifecycle bound. Without wake_fd, existing timeout and one-poll behavior is preserved.",
            &["unix", "process", "lifecycle", "privileged"],
        )),
        ("unix", "shutdown_process_groups") => Some((
            "Stops process groups with TERM, then KILL, reaping children while it waits.",
            "Sends TERM, reaps available children while waiting up to term_timeout, then sends KILL to the groups that still exist and reaps for up to kill_timeout. Each phase returns early when all named groups are gone, so the timeouts are maximum grace periods, not fixed delays. An unreaped zombie still keeps its group present. The result keeps signal counts, every reaped child exit and the remaining groups. Reaping can consume exits of other owned children, so a supervisor must reconcile every returned exit against its child state.",
            &["unix", "process", "lifecycle", "privileged"],
        )),
        ("unix", "pid1_setup") => Some((
            "Coordinates Unix PID 1 or process-group lifecycle state.",
            "The operation owns a process-lifecycle boundary and can affect descendants outside the immediate call.",
            &["unix", "process", "lifecycle", "privileged"],
        )),
        (
            "unix",
            "spawn_process_group" | "spawn_with_tty",
        ) => Some((
            "Starts a Unix process group with explicit lifecycle and terminal options.",
            "A CPU-limited command requires retained child status: ignored SIGCHLD or SA_NOCLDWAIT is rejected before launch. Setup retains the exact child identity until success transfers PID ownership to the caller. A setup failure attempts to terminate and reap owned children. Cleanup failures accompany the primary error.",
            &["unix", "process", "ownership", "tty"],
        )),
        ("unix", "spawn_process_group_log") => Some((
            "Starts a Unix process group whose output is appended to files.",
            "Both paths are opened for appending before launch, with missing parent directories, and mode 0600 for a file it creates. Without stderr, or with null, both streams share the open log. With stderr, stdout goes to log and stderr to that path, so two FIFOs keep the streams apart. Opening a FIFO blocks until it has a reader. A path that cannot be opened is an Err with kind unix-spawn-log, and nothing starts. A CPU-limited command requires retained child status: ignored SIGCHLD or SA_NOCLDWAIT is rejected before launch. A setup failure attempts to terminate and reap owned children.",
            &["unix", "process", "ownership", "logging"],
        )),
        ("unix", "spawn_logged_process_group") => Some((
            "Starts a Unix process group and a logger.",
            "Requires retained child status: ignored SIGCHLD or SA_NOCLDWAIT is rejected before launch. Setup retains exact child identities until success transfers PID ownership to the caller. A setup failure attempts to terminate and reap owned children. Cleanup failures accompany the primary error.",
            &["unix", "process", "ownership", "tty"],
        )),
        ("unix", "notify_ready" | "notify_close") => Some((
            "Signals readiness or closes a Unix service notification channel.",
            "Notification is an external service boundary and success does not imply that the supervisor accepted the service state.",
            &["unix", "service", "notification"],
        )),
        ("unix", "kill_process_group" | "kill_all") => Some((
            "Sends a signal to a Unix process group or selected process set.",
            "Target selection and signal are explicit host effects; permission and liveness failures remain visible.",
            &["unix", "process", "signal", "privileged"],
        )),
        ("unix", "exec_env") => Some(("Replaces the current process with an explicit environment and optional argv0.", "The supplied map replaces both inherited and command environment completely. Keys must be nonempty and contain neither NUL nor equals; values and argv0 must contain no NUL. Command cwd and ordered redirections apply. Successful exec does not return; validation, setup and host exec failures remain Result data. argv0, when given, replaces the command's argv[0], subject to kernel interpreter handling for scripts. Values may be Str or Bytes. block_signals names signals the new image starts with blocked; the host empties the signal mask of a started command, so only the named signals are blocked, and KILL and STOP cannot be. With no command-plan cwd and no active cd scope, the new program inherits the kernel's held working directory without re-entering its pathname, so this works after its permissions change or it is removed; an explicit cwd or a cd scope selects the directory.", &["unix", "process", "exec"])),
        ("unix", "exec") => Some((
            "Replaces the current Unix process with a typed command.",
            "Successful execution does not return. Command cwd, environment and ordered file or byte redirections are applied; descriptors without a redirection are inherited. Byte input is materialized before replacement. Setup and exec failures remain errors in the calling process. Replacement preserves descriptor and signal state. With no command-plan cwd and no active cd scope, the new program inherits the kernel's held working directory without re-entering its pathname, so this works after its permissions change or it is removed; an explicit cwd or a cd scope selects the directory. A plan from FsRoot.command fails with rooted-executable-unsupported.",
            &["unix", "process", "exec", "privileged"],
        )),
        ("unix", "redirect_fd") => Some((
            "Replaces a current process descriptor with an opened path.",
            "fd must be in 0..2147483647. Read mode never creates a file; write creates and truncates, or appends when append is true. append requires write. mode defaults to 438 (0666), must be in 0..4095, and is filtered by the process umask only on creation. exact_create_mode requires write and sets a newly created file to mode independently of umask; existing file permissions stay unchanged, and a concurrent removal while reopening fails with a host error. The descriptor survives exec; write-only stdin refuses reads. This mutates process state beyond the current scope. Buffered output is flushed before its descriptor is replaced.",
            &["unix", "descriptor", "process"],
        )),
        ("unix", "dup_fd") => Some((
            "Duplicates a current process descriptor onto another descriptor.",
            "source and target must be in 0..2147483647. Replaces target, shares the open file offset and clears close-on-exec even when source equals target. Invalid or closed descriptors remain host errors. Buffered output is flushed before its descriptor is replaced.",
            &["unix", "descriptor", "process"],
        )),
        ("unix", "duplicate_fd") => Some((
            "Saves a current process descriptor as a new close-on-exec descriptor.",
            "source and min_fd must be in 0..2147483647. Returns the lowest available descriptor at or above min_fd (default 3), sharing the open file offset. The caller owns the returned descriptor and closes it with unix.close_fd; it is automatically closed by exec. Invalid or closed sources remain host errors.",
            &["unix", "descriptor", "process"],
        )),
        ("unix", "set_uid" | "set_gid") => Some((
            "Changes an explicit current process user or primary group ID.",
            "The ID must be in 0..4294967294; the all-ones unchanged sentinel is rejected. Calls the host setuid or setgid operation and leaves supplementary groups unchanged. Permission failures remain host errors. Callers dropping privileges must set supplementary groups and GID before UID.",
            &["unix", "credentials", "privileged"],
        )),
        ("unix", "set_groups") => Some((
            "Replaces the current process supplementary groups with explicit numeric IDs.",
            "Every ID must be in 0..4294967294. An empty list clears supplementary groups. All IDs are validated before changing state; host permission failures remain errors. No account lookup or inherited-group default is applied.",
            &["unix", "credentials", "privileged"],
        )),
        ("unix", "set_resuid" | "set_resgid") => Some((
            "Sets the real, effective and saved user or group ID of the current process independently.",
            "real, effective and saved are named arguments; null leaves that ID as it is, so an explicit ID is never confused with the kernel's unchanged sentinel. IDs must be in 0..4294967294. Supplementary groups are untouched; callers dropping privileges set groups and GID before UID. Permission failures remain host errors. Implemented on Linux; other platforms report unsupported-platform.",
            &["unix", "credentials", "privileged"],
        )),
        ("unix", "set_credentials") => Some((
            "Changes current process credentials using explicit numeric UID, GID and supplementary groups.",
            "uid, gid and groups require named arguments. All IDs must be in 0..4294967294 and are validated before mutation. Replaces supplementary groups first, then primary GID, then UID. Empty groups clears supplementary groups. A host failure can retain completed earlier changes; callers must abort after any error. No account lookup or inherited-group default is applied.",
            &["unix", "credentials", "privileged"],
        )),
        ("unix", "set_hostname") => Some((
            "Changes the Unix host name.",
            "This is host-global privileged state and is not limited to the current XSH scope.",
            &["unix", "hostname", "privileged", "host-global"],
        )),
        ("unix", "id") => Some((
            "Returns Unix identity information for the selected process or user.",
            "The record reflects host account and process state at lookup time and does not grant privileges. groups is the sorted membership set with the primary GID added; supplementary is the kernel's own list in the order getgroups(2) returns it, which is what a privilege dump must show.",
            &["unix", "identity", "host-state"],
        )),
        ("unix", "uptime_seconds") => Some((
            "Reads Unix host uptime in seconds.",
            "The result is host clock state and is not the elapsed time of the current evaluator.",
            &["unix", "uptime", "host-state"],
        )),
        ("unix", "isatty" | "ttyname" | "controlling_tty") => Some((
            "Identifies a terminal: whether a descriptor is one, its device name, or the controlling one.",
            "The answer is host descriptor state; ttyname fails with ENOTTY for a descriptor that is not a terminal and controlling_tty with ENXIO when the process has none.",
            &["unix", "tty", "identity"],
        )),
        ("unix", "open_fd" | "close_fd") => Some((
            "Opens a path as a bare descriptor number, or closes one.",
            "The descriptor is for the termios, window-size, and raw read and write calls, never becomes the controlling terminal, and is closed on exec; it is not owned by any scope, so the script must close it, and the standard streams cannot be closed. flags adds open flags by name (direct, noatime, nofollow, directory, dsync, sync, append, nonblock, noctty); read_fd and write_fd move the bytes of a direct descriptor through an aligned buffer.",
            &["unix", "fd", "host-resource"],
        )),
        ("unix", "fd_info") => Some((
            "Reads a descriptor's access mode, status flags and identity.",
            "Returns access as read, write or read_write, flags using the open_fd vocabulary, and the fs.stat kind, device and inode from fstat, so a standard stream's type needs no path lookup through /dev/fd.",
            &["unix", "fd", "host-resource"],
        )),
        ("unix", "fd_stat") => Some((
            "Reads complete metadata for an open descriptor.",
            "Returns the same record as fs.stat, from fstat of the descriptor itself, so a file, directory, pipe or socket needs no path and cannot be swapped by a rename between open and stat. Paths under /dev/fd are no substitute: on macOS they report the fdesc device and a mode derived from the open flags.",
            &["unix", "fd", "metadata", "host-resource"],
        )),
        ("unix", "set_fd_flags") => Some((
            "Sets descriptor status flags by name.",
            "Uses F_SETFL with the open_fd vocabulary; the kernel determines which flags can change.",
            &["unix", "fd", "host-resource"],
        )),
        ("unix", "fadvise") => Some((
            "Tells the kernel how a byte range of an open descriptor will be used.",
            "The advice is one of normal, sequential, random, noreuse, willneed, or dontneed, and a length of zero covers the rest of the file; dontneed asks for the cached pages to be dropped. Only a regular file or block device holds a cache the advice can act on: a pipe, character device, or socket fails with ESPIPE, and a host without posix_fadvise fails with ENOSYS.",
            &["unix", "fd", "host-resource"],
        )),
        ("unix", "open_pty") => Some((
            "Opens a pseudo-terminal pair.",
            "The two descriptors and the replica's path are host resources the script must close with unix.close_fd.",
            &["unix", "tty", "host-resource"],
        )),
        ("unix", "tty_table") => Some((
            "Returns the termios flag, control character, and baud rate names of the host.",
            "The table is constant for a host; it lets a script edit UnixTtyAttrs words by name without hard-coding platform bit values. On Darwin the table includes dsusp and status.",
            &["unix", "tty", "pure"],
        )),
        ("unix", "tty_mode") => Some((
            "Applies raw, cooked, cbreak, or sane to a terminal attributes record.",
            "The result is a changed copy that follows stty's definitions of the modes; the terminal changes only when the copy is passed to set_tty_attrs. On Darwin sane uses the host's disabled value for eol and eol2.",
            &["unix", "tty", "pure"],
        )),
        ("unix", "window_size" | "set_window_size") => Some((
            "Reads or sets a terminal's window size.",
            "Setting it makes the kernel signal the foreground process group with SIGWINCH.",
            &["unix", "tty", "terminal"],
        )),
        ("unix", "foreground_group" | "set_foreground_group" | "tty_session") => Some((
            "Reads or changes the foreground process group of a terminal, or its session.",
            "These are host terminal state; a background process group that calls set_foreground_group receives SIGTTOU, and a descriptor that is not a terminal fails with ENOTTY.",
            &["unix", "tty", "job-control"],
        )),
        ("unix", "read_utmp") => Some((
            "Reads the login session records of a utmp or wtmp file.",
            "The default file is /var/run/utmp; a missing file is an error and a file with no whole records is an empty list. Linux only; other hosts fail with an unsupported error. A trailing partial record is ignored.",
            &["unix", "sessions", "host-state"],
        )),
        ("unix", "load_average") => Some((
            "Reads the system load averages.",
            "The values are a point-in-time host observation.",
            &["unix", "system", "host-state"],
        )),
        ("unix", "set_tty_attrs") => Some((
            "Reads or changes Unix terminal state.",
            "Terminal descriptors and attributes are host resources; mutation must preserve the caller's restoration policy. when is now, drain or flush. On Darwin it changes extproc through TIOCEXT.",
            &["unix", "tty", "terminal"],
        )),
        ("unix", "tty" | "tty_attrs") => Some((
            "Reads or changes Unix terminal state.",
            "Terminal descriptors and attributes are host resources; mutation must preserve the caller's restoration policy.",
            &["unix", "tty", "terminal"],
        )),
        ("user", "groups") => Some((
            "Looks up all Unix group IDs for a named user through the host account database.",
            "Includes supplementary memberships and the selected primary GID, sorted and deduplicated. primary_gid defaults to null, selecting the account primary GID; an explicit ID must be in 0..4294967294 and is validated before account lookup. With an override, the account primary GID is included only when NSS independently lists membership. Uses the host NSS group lookup; it does not report the current process group set or mutate credentials. Missing accounts, invalid names and lookup failures remain errors.",
            &["user", "identity", "lookup"],
        )),
        ("user", "current") => Some((
            "Returns the current process user record.",
            "The record reflects host account state at lookup time and does not grant the script that user's privileges.",
            &["user", "identity", "host-state"],
        )),
        ("user", "lookup" | "by_uid") => Some((
            "Looks up a Unix user by name or numeric ID.",
            "Missing entries and NSS failures remain typed lookup results.",
            &["user", "identity", "lookup"],
        )),
        ("user", "add" | "remove") => Some((
            "Adds or removes a Unix user entry.",
            "The mutation is privilege-sensitive and changes host account state; inspect the returned status explicitly.",
            &["user", "identity", "privileged"],
        )),
        ("utils", "cache") => Some((
            "Reads or writes a process-scoped utility cache entry.",
            "Cache state belongs to the current process and is not a durable configuration or cross-process store.",
            &["utils", "cache", "process-state"],
        )),
        ("darwin", "hv_vm_create") => Some((
            "Creates the process's VM and returns its handle.",
            "At most one VM exists per process. A second call while one exists fails with HvError.Busy. Without the com.apple.security.hypervisor entitlement the call fails with HvError.Denied; another host refusal is HvError.Host with the return code.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_vm_destroy") => Some((
            "Destroys a VM and any vCPU it still has.",
            "Running vCPUs are stopped first, every guest mapping is unmapped and released, and the GIC ends with the VM. The handle and every vCPU handle of that VM are then HvError.Closed.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_max_vcpu_count") => Some((
            "Returns the maximum number of vCPUs the host allows.",
            "Read from Hypervisor.framework; it is fixed for the machine.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_page_size") => Some((
            "Returns the host page size guest mappings must align to.",
            "16384 on Apple Silicon. Guest addresses, host offsets and lengths of hv_vm_map and hv_vm_unmap are multiples of it.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_vm_map") => Some((
            "Maps a range of a shared mapping into the guest physical address space.",
            "memory is a SharedMap from fs.map_shared; offset and length select the host range inside it, ipa is the guest physical address and perms selects read, write and execute access. length is a positive multiple of the page size, offset and ipa are multiples of it (zero is allowed, the start of the mapping or of the guest address space), the range lies inside the mapping, neither address arithmetic wraps, and the guest range and host range must not overlap a live mapping of the VM; otherwise the call fails with HvError.Invalid. The mapping stays pinned until hv_vm_unmap, hv_vm_destroy or the VM's end: memory.close fails with fs-map while a guest mapping names it, and dropping the map handle while pinned keeps it mapped until the pin ends.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_vm_unmap") => Some((
            "Unmaps a guest physical range and releases its pin.",
            "The range must be exactly one that hv_vm_map mapped, or the call fails with HvError.Invalid. The pinned SharedMap is released with the mapping.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_vcpu_create") => Some((
            "Creates a vCPU and the host thread that owns it and returns its handle.",
            "Hypervisor.framework binds a vCPU to its creating thread, so XSH creates it on a dedicated thread and runs every vCPU operation there. A VM may fail to create a vCPU when the GIC was created afterwards or the host's vCPU limit is reached.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_vcpu_destroy") => Some((
            "Destroys a vCPU and joins its thread.",
            "A running vCPU is stopped first and its untaken exit is discarded. The handle is HvError.Closed afterwards.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_resume") => Some((
            "Arms a stopped vCPU to run the guest on its thread without waiting.",
            "The call returns at once; poll hv_exited and call hv_take_exit to receive the exit. A vCPU whose exit has not been taken fails with HvError.Invalid; a vCPU that is already running is left as it is.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_exited") => Some((
            "Opens a descriptor that becomes readable when a vCPU has an exit to take.",
            "Pass the descriptor to unix.poll_fds together with any others the monitor serves. Reading from it would hide an exit. The script owns the descriptor and closes it with unix.close_fd.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_take_exit") => Some((
            "Takes the exit of a stopped vCPU once and clears it.",
            "Returns .Canceled after hv_stop, .Exception with the syndrome (ESR), faulting virtual address (FAR) and faulting physical address for an exception such as HVC, WFI, MMIO or a stage-2 abort, .VtimerActivated when the virtual timer became pending, or .Unknown. A vCPU that is running or has no untaken exit fails with HvError.Invalid; a run that Hypervisor.framework refused fails with HvError.Host and its code.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_stop") => Some((
            "Stops every running vCPU of a VM.",
            "Calls hv_vcpus_exit for each running vCPU and waits for each to leave the guest. Each then reports .Canceled from hv_take_exit. Stopped vCPUs are not disturbed and their next hv_resume enters the guest.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_get_reg") => Some((
            "Reads a general-purpose register of a stopped vCPU.",
            "reg selects X0 to X30, PC, CPSR, FPCR or FPSR. Reading a running vCPU fails with HvError.Invalid.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_reg") => Some((
            "Writes a general-purpose register of a stopped vCPU.",
            "reg selects X0 to X30, PC, CPSR, FPCR or FPSR; value is the register's 64-bit pattern as a signed integer, so a negative value keeps its two's-complement bits. Writing a running vCPU fails with HvError.Invalid.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_get_sys_reg") => Some((
            "Reads a system register of a stopped vCPU.",
            "reg names a register from hv_sys_registers. A register the host does not support, such as the physical timer without a GIC, fails with HvError.Unsupported.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_sys_reg") => Some((
            "Writes a system register of a stopped vCPU.",
            "reg names a register from hv_sys_registers; writing an identification register marked read-only, such as MIDR_EL1 or ID_AA64PFR0_EL1, fails with HvError.Invalid before Hypervisor.framework is called. The physical timer registers need a GIC.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_get_simd_reg") => Some((
            "Reads a SIMD and floating-point register of a stopped vCPU.",
            "reg selects Q0 to Q31. Returns its 16 bytes.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_simd_reg") => Some((
            "Writes a SIMD and floating-point register of a stopped vCPU.",
            "reg selects Q0 to Q31; value must be exactly 16 bytes, or the call fails with HvError.Invalid.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_registers") => Some((
            "Lists the general-purpose register names hv_get_reg and hv_set_reg accept.",
            "Requires Hypervisor.framework like the rest of the module; off Apple Silicon it fails with HvError.Unsupported.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_sys_registers") => Some((
            "Lists the system register names hv_get_sys_reg and hv_set_sys_reg accept.",
            "Requires Hypervisor.framework like the rest of the module; off Apple Silicon it fails with HvError.Unsupported.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_simd_registers") => Some((
            "Lists the SIMD register names hv_get_simd_reg and hv_set_simd_reg accept.",
            "Requires Hypervisor.framework like the rest of the module; off Apple Silicon it fails with HvError.Unsupported.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_pending_interrupt") => Some((
            "Sets the pending state of a virtual interrupt line of a vCPU.",
            "Hypervisor.framework clears a pending interrupt after hv_resume returns, so set it before each resume. The call fails with HvError.Unsupported once the VM has a GIC, whose lines are driven by hv_set_spi and the guest's GIC registers instead.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_get_vtimer_mask") => Some((
            "Returns whether a vCPU's virtual timer is masked.",
            "The mask suppresses exits when the virtual timer becomes pending.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_vtimer_mask") => Some((
            "Masks or unmasks a vCPU's virtual timer.",
            "A .VtimerActivated exit sets the mask; clear it once the guest's virtual timer interrupt has been acknowledged so the timer can exit again.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_get_vtimer_offset") => Some((
            "Returns the offset between the guest virtual counter and the host counter.",
            "CNTVCT_EL0 = mach_absolute_time() - offset.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_vtimer_offset") => Some((
            "Sets the offset between the guest virtual counter and the host counter.",
            "CNTVCT_EL0 = mach_absolute_time() - offset, so the difference of two readings is unaffected and a snapshot restores the guest clock by restoring the offset.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_get_exec_time") => Some((
            "Returns the cumulative execution time of a vCPU in mach_absolute_time units.",
            "The value is monotonic while the vCPU exists.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_config") => Some((
            "Returns the GIC v3 geometry a device tree needs.",
            "Reports the distributor size and alignment, the per-vCPU redistributor size and the redistributor region size and alignment, the SPI interrupt range and the guest virtual timer's interrupt id. Fails with HvError.Unsupported when the host has no GIC v3 device.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_create") => Some((
            "Creates the VM's GIC v3 device.",
            "Call it after hv_vm_create and before hv_vcpu_create. distributor_base and redistributor_base are guest physical addresses aligned to the values hv_gic_config reports, and the GIC regions must not overlap guest memory. A VM has one GIC; creating it twice or on a VM with vCPUs fails with HvError.Invalid or the host's refusal.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_destroy") => Some((
            "Releases the VM's GIC.",
            "Hypervisor.framework has no destroy for the GIC device: it lives until hv_vm_destroy. This call releases XSH's claim, refuses an unknown or GIC-less VM, and a second call fails with HvError.Invalid. It does not reset the guest-visible distributor state.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_spi") => Some((
            "Sets the level of a Shared Peripheral Interrupt of the VM's GIC.",
            "intid must lie in the SPI range hv_gic_config reports; any other interrupt id fails with HvError.Invalid. The VM must have a GIC.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_set_irq") => Some((
            "Sets the level of an SPI interrupt line, an alias of hv_set_spi.",
            "Hypervisor.framework drives only SPI lines through the host, so intid is validated against the SPI range exactly as hv_set_spi does.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_get_distributor_reg") => Some((
            "Reads a GIC distributor register of the VM's GIC v3 device.",
            "reg is a GICD MMIO offset: 0..0x10000 and 4-byte aligned, with 8-byte alignment required in the 64-bit IROUTER range 0x6000..0x8000; any other offset fails with HvError.Invalid before Hypervisor.framework is called. GICD_CTLR is 0x0000 and GICD_IROUTERn is 0x6100 plus eight times (intid - 32). The VM must have a GIC created with hv_gic_create; reading an unknown register reports the framework's error, and a host without a GIC v3 device fails with HvError.Unsupported.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_set_distributor_reg") => Some((
            "Writes a GIC distributor register of the VM's GIC v3 device.",
            "reg follows the same 0..0x10000 offset and 4-byte or 8-byte alignment rules as hv_gic_get_distributor_reg, and value is the register's 64-bit pattern as a signed integer, so a negative value keeps its two's-complement bits. Writes to read-only or unknown registers fail with the framework's HvError.Invalid or HvError.Unsupported, which a snapshot restore may ignore; the VM must have a GIC created with hv_gic_create.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_get_redistributor_reg") => Some((
            "Reads a GIC redistributor register of a vCPU.",
            "vcpu is a live vCPU handle created after hv_gic_create, and reg is a byte offset into its 128 KiB redistributor frame: 0..0x20000 and 4-byte aligned; any other offset or an unknown vCPU handle fails with HvError.Invalid before Hypervisor.framework is called. The frame covers GICR_TYPER 0x0008, GICR_PIDR2 0xffe8 and the SGI_base registers 0x10080 IGROUPR0, 0x10100 ISENABLER0, 0x10180 ICENABLER0, 0x10200 ISPENDR0, 0x10280 ICPENDR0, 0x10300 ISACTIVER0, 0x10380 ICACTIVER0, 0x10400..0x1041c IPRIORITYR0-7 and 0x10c00/0x10c04 ICFGR0/1; an unknown register inside the frame reports the framework's HvError.Invalid or HvError.Unsupported. Hypervisor.framework requires the vCPU to exist with its MPIDR_EL1 affinity set (hv_set_sys_reg with .MpidrEl1), and runs the access on the vCPU's own thread; before the affinity is set the framework refuses redistributor access with HvError.Denied.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_set_redistributor_reg") => Some((
            "Writes a GIC redistributor register of a vCPU.",
            "vcpu and reg follow the same rules as hv_gic_get_redistributor_reg, and value is the register's 64-bit pattern as a signed integer, so a negative value keeps its two's-complement bits. Writes to read-only or unknown registers fail with the framework's HvError.Invalid or HvError.Unsupported, which a snapshot restore may ignore; the vCPU must have been created after hv_gic_create with its MPIDR_EL1 affinity set, and the access runs on its own thread.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_get_icc_reg") => Some((
            "Reads a GIC ICC CPU-interface system register of a vCPU.",
            "vcpu is a live vCPU handle created after hv_gic_create, and reg is an ARM ICC system register encoding: 0xc665 SRE_EL1, 0xc664 CTLR_EL1, 0xc666 IGRPEN0_EL1, 0xc667 IGRPEN1_EL1, 0xc230 PMR_EL1, 0xc643 BPR0_EL1, 0xc663 BPR1_EL1, 0xc644 AP0R0_EL1 or 0xc648 AP1R0_EL1; any other encoding or an unknown vCPU handle fails with HvError.Invalid before Hypervisor.framework is called. The vCPU must exist with the GIC, and the access runs on the vCPU's own thread.",
            &["darwin", "hv", "virtualization"],
        )),
        ("darwin", "hv_gic_set_icc_reg") => Some((
            "Writes a GIC ICC CPU-interface system register of a vCPU.",
            "vcpu and reg follow the same rules as hv_gic_get_icc_reg, and value is the register's 64-bit pattern as a signed integer, so a negative value keeps its two's-complement bits. Writes to read-only registers such as SRE_EL1 or CTLR_EL1 may fail and surface the framework's HvError.Invalid or HvError.Unsupported, which a snapshot restore may ignore; the vCPU must exist with the GIC and the access runs on its own thread.",
            &["darwin", "hv", "virtualization"],
        )),
        _ => None,
    };
    docs.map(|(summary, contract, tags)| DocRow {
        summary,
        contract,
        tags,
    })
}

fn method_doc(receiver: &str, method: &str) -> Option<DocRow> {
    if receiver == "FsRoot" && method == "extract" {
        return Some(DocRow {
            summary: "Extracts an archive into a destination below a retained filesystem root.",
            contract: "Staging, per-entry publication and rollback all resolve beneath the root's descriptor, so replacing the root path or an ancestor after the root is opened cannot redirect a write. The destination is a RelPath whose ancestors and final component may not be symbolic links; missing directories are created and removed again if extraction fails. Policy, limits and errors are those of archive.extract.",
            tags: &["archive", "extraction", "rooted"],
        });
    }
    if receiver == "FsRoot" && method == "read_chunks" {
        return Some(DocRow {
            summary: "Streams one regular file below a rooted filesystem capability in bounded byte chunks.",
            contract: "The path resolves beneath the root as read_bytes does, so absolute paths and escapes through `..` or symbolic links are refused, and it is opened without waiting for a peer. An opened entry that is not a regular file fails with kind not-regular-file before any chunk is produced. Each pull reads at most 64 KiB from that one descriptor and the stream ends at end of file; a host read failure ends the stream with kind fs-root-read and the kernel's errno. Pass the stream to hash.digest_stream to hash a confined file without materializing it.",
            tags: &["filesystem", "rooted", "read", "stream", "bounded"],
        });
    }
    if receiver == "FsRoot" && method == "command" {
        return Some(DocRow {
            summary: "Builds a command plan that runs an executable resolved beneath a retained filesystem root.",
            contract: "The executable is resolved beneath the root's descriptor, refusing escapes, and opened when the plan is built; the child starts that open file with execveat, so replacing the path, an ancestor or the root path afterwards cannot change what runs. It must be a readable executable regular file; an interpreter script (#!) is refused. The child's argv[0] is path; cwd, env and the other arguments are those of process.command_argv. Run the plan with spawn, process.run or process.spawn. Linux only. The kernel still resolves an ELF interpreter by host path, and the program resolves its own arguments and libraries by host path. It returns Result[Command]. argv includes argv[0]. A #! interpreter script fails with interpreted-executable, because the kernel would resolve its interpreter by host path, and any other entry that is not a readable executable regular file fails with not-executable. time.measure also starts the plan; a consumer that would resolve the executable by pathname, such as unix.exec, fails with rooted-executable-unsupported. Other hosts fail with unsupported-platform.",
            tags: &["process", "rooted", "exec"],
        });
    }
    if receiver == "FsFile" {
        let (summary, contract, tags): (&'static str, &'static str, &'static [&'static str]) = match method {
            "close" => (
                "Closes the open file descriptor and releases every byte-range lock on it.",
                "Close consumes the handle's live slot and releases every range on the open file description. A second close, a released handle or a handle from another evaluator fails with fs-file; a with scope's release tolerates an already closed handle. Host close failures keep errno and the host facet.",
                &["filesystem", "locking", "ownership"],
            ),
            "read_at" => (
                "Reads at most length bytes at a byte offset through the handle's descriptor.",
                "The positioned read uses the open descriptor and never reopens the path: offset and length are nonnegative byte counts and length bounds the request. Short reads before end of file are retried and end of file returns fewer bytes, or an empty Bytes value past it. EINTR is retried. A read-only or closed handle and other host failures keep errno and facets under fs-file. Renaming or unlinking the path keeps the open file.",
                &["filesystem", "read", "positioned"],
            ),
            "write_at" => (
                "Writes all bytes at a byte offset through the handle's descriptor.",
                "The positioned write uses the open descriptor and never reopens the path, retrying EINTR and short writes until all bytes are written and extending the file when needed. A negative offset is rejected. A read-only handle fails with EBADF and the host errno; every host failure keeps errno and facets under fs-file. Renaming or unlinking the path keeps the open file.",
                &["filesystem", "write", "positioned"],
            ),
            "size" => (
                "Reads the current byte size of the open file.",
                "The size comes from the open descriptor, not the path, and reflects writes and resize. Renaming or unlinking the path keeps the same inode and size. Host failures keep errno and facets under fs-file.",
                &["filesystem", "metadata"],
            ),
            "identity" => (
                "Reads the device and inode of the open file.",
                "dev and ino come from the open descriptor and do not change when the path is renamed or unlinked; compare them with FsRoot.stat or fs.stat. Host failures keep errno and facets under fs-file.",
                &["filesystem", "identity"],
            ),
            "resize" => (
                "Resizes the open file to size bytes through the handle's descriptor.",
                "The resize truncates or extends through the open descriptor, never reopening the path; extending fills with zero bytes. A negative size is rejected. A read-only handle fails with the host errno under fs-file, and renaming or unlinking the path keeps the inode.",
                &["filesystem", "write", "metadata"],
            ),
            "sync" => (
                "Syncs the open file's data and metadata with the requested durability.",
                "Uses fs.Durability meanings on the open descriptor: Barrier is F_BARRIERFSYNC and Full is F_FULLFSYNC on macOS, both are fsync elsewhere, and Full is the default. EINTR is retried. Host failures keep errno and facets under fs-file, and the path may be renamed or unlinked while open.",
                &["filesystem", "durability"],
            ),
            "sync_data" => (
                "Syncs the open file's data without requiring metadata durability.",
                "Calls fdatasync on the open descriptor and retries EINTR. Host failures keep errno and facets under fs-file, and the path may be renamed or unlinked while open.",
                &["filesystem", "durability"],
            ),
            _ => return None,
        };
        return Some(DocRow { summary, contract, tags });
    }
    if receiver == "SharedMap" {
        let (summary, contract, tags): (&'static str, &'static str, &'static [&'static str]) = match method {
            "close" => (
                "Unmaps the shared mapping and releases its live-map registration.",
                "Close removes the mapping from the process's live-map registry and consumes the handle's live slot. While a linux.kvm_set_memory slot names the mapping, close fails with fs-map, keeps the handle active and leaves the mapping mapped; the last slot's end releases the pin, and a later close unmaps it. A second close, a released handle or a handle from another evaluator fails with fs-map; a with scope's release tolerates an already closed handle. Host failures keep errno and the host facet under fs-map.",
                &["filesystem", "memory", "mapping"],
            ),
            "length" => (
                "Returns the mapped byte length.",
                "The length is the one bound at fs.map_shared and does not change; a closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping"],
            ),
            "read_at" => (
                "Copies bytes from the mapping into Bytes.",
                "offset and length are byte counts from the start of the mapping; offset plus length must not exceed length(), and overflow or a range past it fails with fs-map without touching memory. Reads copy the mapped bytes; use load_u16, load_u32 or fence for cross-process ordering. A closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "read"],
            ),
            "write_at" => (
                "Copies all bytes into the mapping.",
                "offset is a byte offset from the start of the mapping; offset plus the data length must not exceed length(), and overflow or a range past it fails with fs-map without touching memory. Writes store directly into the shared mapping, so other mappings of the file observe them; use store_u16, store_u32 or fence for ordering. A closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "write"],
            ),
            "load_u16" => (
                "Atomically loads a 16-bit halfword at an aligned offset with the given memory order.",
                "offset must be a multiple of 2 and offset plus 2 must not exceed length(); otherwise the call fails with fs-map without touching memory. order is fs.MemoryOrder: Relaxed, Acquire or SeqCst; Release and AcqRel fail with fs-map. The halfword is read with a 16-bit atomic load and returned as UInt in 0..65535. A closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "atomics"],
            ),
            "store_u16" => (
                "Atomically stores a 16-bit halfword at an aligned offset with the given memory order.",
                "offset must be a multiple of 2 and offset plus 2 must not exceed length(); otherwise the call fails with fs-map without touching memory. value must be at most 65535. order is fs.MemoryOrder: Relaxed, Release or SeqCst; Acquire and AcqRel fail with fs-map. The halfword is written with a 16-bit atomic store. A closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "atomics"],
            ),
            "load_u32" => (
                "Atomically loads a 32-bit word at an aligned offset with the given memory order.",
                "offset must be a multiple of 4 and offset plus 4 must not exceed length(); otherwise the call fails with fs-map without touching memory. order is fs.MemoryOrder: Relaxed, Acquire or SeqCst; Release and AcqRel fail with fs-map. The word is read with a 32-bit atomic load and returned as UInt in 0..4294967295. A closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "atomics"],
            ),
            "store_u32" => (
                "Atomically stores a 32-bit word at an aligned offset with the given memory order.",
                "offset must be a multiple of 4 and offset plus 4 must not exceed length(); otherwise the call fails with fs-map without touching memory. value must be at most 4294967295. order is fs.MemoryOrder: Relaxed, Release or SeqCst; Acquire and AcqRel fail with fs-map. The word is written with a 32-bit atomic store. A closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "atomics"],
            ),
            "fence" => (
                "Issues a memory fence with the given memory order.",
                "order is fs.MemoryOrder: Acquire, Release, AcqRel or SeqCst; Relaxed is rejected because a relaxed fence is no barrier. The fence orders this process's loads and stores as the chosen order specifies; a closed, released or foreign handle fails with fs-map.",
                &["filesystem", "memory", "mapping", "atomics"],
            ),
            _ => return None,
        };
        return Some(DocRow { summary, contract, tags });
    }
    if receiver == "FsRoot" {
        let legacy = match method {
            "close" => "close_root",
            "host_path" => "root_path",
            "open_root" => "root",
            "read_bytes" => "root_read",
            "read_text" => "root_read_text",
            "read_result" => "root_read_result",
            "read_regular" => "root_read_regular",
            "filesystem_stats" => "root_filesystem_stats",
            "children" => "root_children",
            "write" => "root_write",
            "write_atomic" => "root_write_atomic",
            "metadata" => "root_metadata",
            "stat" => "root_stat",
            "exists" => "root_exists",
            "mkdir" => "root_mkdir",
            "remove" => "root_remove",
            "readlink" => "root_readlink",
            "readlink_result" => "root_readlink_result",
            "symlink" => "root_symlink",
            "chmod" => "root_chmod",
            "rename" => "root_rename",
            "fsync" => "root_fsync",
            "syncfs" => "root_syncfs",
            "tempdir" => "root_tempdir",
            _ => return None,
        };
        return function_doc("fs", legacy);
    }
    let docs: Option<(&'static str, &'static str, &'static [&'static str])> = match (
        receiver, method,
    ) {
        ("SqliteDb", "execute") => Some((
            "Executes one statement without result columns.",
            "params defaults to an empty list. Values bind to ? and ?NNN; named placeholders and incorrect counts fail. SQLite counts through the highest parameter index, including gaps. NULL, Int, finite Float, Str, Bytes and Bool are accepted; Bool binds as 0 or 1. Result columns are rejected before stepping. The result is SQLite's latest INSERT, UPDATE or DELETE change count; other statements leave it unchanged. The SQL must prepare exactly one statement; only whitespace and comments may follow it. Repeated numbered parameters share one binding. null, Int, finite Float, Str and Bytes bind as NULL, INTEGER, REAL, TEXT and BLOB; unsupported values and non-finite floats fail.",
            &["sqlite", "sql", "binding"],
        )),
        ("SqliteDb", "query") => Some((
            "Executes one statement with result columns and materializes its rows.",
            "The result is {columns: List[Str], rows: List[List[SqlCell]]}, including duplicate column names and metadata for zero rows. Rows follow SQLite order. INTEGER, REAL, TEXT, BLOB and NULL become Int, Float, Str, Bytes and null. Invalid UTF-8 and non-finite REAL fail. Results are limited to one million cells and 16 MiB of text, blob and column-name bytes. Parameter rules are the same as execute. The SQL must prepare exactly one statement; only whitespace and comments may follow it, and the statement runs to completion. Column and row order are preserved, and every row has one cell per column. Empty text, empty blobs, embedded NUL bytes and null remain distinct. Exceeding either result limit fails.",
            &["sqlite", "sql", "query"],
        )),
        ("SqliteDb", "begin") => Some((
            "Begins a transaction.",
            "mode defaults to .Deferred; .Immediate and .Exclusive acquire write locks earlier. Nested begin fails. A statement failure does not necessarily end the transaction.",
            &["sqlite", "transaction"],
        )),
        ("SqliteDb", "commit") => Some((
            "Commits the active transaction.",
            "A failed commit can leave the transaction active; check in_transaction or roll back.",
            &["sqlite", "transaction"],
        )),
        ("SqliteDb", "rollback") => Some((
            "Rolls back the active transaction.",
            "Closing a connection with unfinished work also rolls it back.",
            &["sqlite", "transaction"],
        )),
        ("SqliteDb", "in_transaction") => Some((
            "Reports SQLite's actual transaction state.",
            "The result is true while SQLite autocommit is off.",
            &["sqlite", "transaction"],
        )),
        ("SqliteDb", "close") => Some((
            "Closes the database and rolls back unfinished work.",
            "Close can fail. A failed close retains the live connection. Closing an alias closes all aliases. with cleanup accepts a connection already closed explicitly.",
            &["sqlite", "resource", "cleanup"],
        )),
        ("Path", "resolve") => Some((
            "Resolves a path through the filesystem.",
            "Use resolve only when symlink-aware canonical host resolution is required; it may fail for missing paths.",
            &["path", "filesystem", "resolution"],
        )),
        ("Path", "resolve_lenient") => Some((
            "Resolves an existing prefix before appending missing path components.",
            "Use for a path planned for later creation. Existing prefixes are resolved like resolve. A dangling symlink, non-directory, loop, permission error, or parent component in the missing suffix is an error. The result is not proof of containment or authorization.",
            &["path", "filesystem", "resolution"],
        )),
        ("Path", "read_text") => Some((
            "Reads a UTF-8 file into Str.",
            "Use read_bytes when invalid or opaque byte content is valid input.",
            &["path", "filesystem", "utf8"],
        )),
        ("Path", "write_new") => Some((
            "Creates a new file and writes text or bytes without replacing an entry.",
            "Fails with EEXIST for any existing final entry, including a dangling symlink. Exclusive creation is atomic, but the file is visible while data is written. This does not synchronize data or the parent directory.",
            &["path", "filesystem", "exclusive"],
        )),
        ("Path", "write_atomic") => Some((
            "Atomically replaces a path with text or bytes.",
            "Use when readers must not observe a partial update. An existing file keeps its mode, and a new one gets 0666 under the umask. A symlink at the path is replaced rather than followed: the link becomes a regular file with its target's mode, and the target is untouched; a directory there fails. The data is synchronized before the rename publishes it; the parent directory is not, so fs.fsync it when the rename itself must survive a crash. The staged file is `.NAME.RANDOM.tmp` beside the path (NAME is shortened when the full name would not fit). durability (fs.Durability) defaults to .Full, a device flush through power loss (F_FULLFSYNC on macOS); .Barrier only orders the data before later writes (F_BARRIERFSYNC on macOS). Both are fsync on Linux.",
            &["path", "filesystem", "atomic"],
        )),
        ("Path", "relative_to") => Some((
            "Removes a matching base prefix or returns the original path.",
            "Compares whole path components without accessing the filesystem. Equal paths yield `.`. Use `strip_prefix` when the remainder must be confined beneath the base.",
            &["path", "filesystem", "relative"],
        )),
        ("Result", "context") => Some((
            "Adds a domain-specific error context before propagation.",
            "Use at a boundary where the caller needs a stable error kind and message, not at every call site.",
            &["result", "error", "context"],
        )),
        ("Stream", "collect") => Some((
            "Materializes a stream into a list.",
            "Collect only at a random-access boundary; preserve streaming for large or unbounded sources.",
            &["stream", "materialization", "ownership"],
        )),
        ("Stream", "push") => Some((
            "Adds an item to the end of a queue.",
            "Only a queue from List.to_queue accepts items, and only from the code that owns it: any other stream, a queue that a consumer has already drained to its end, and a call from inside a par-map callback fail. Items leave in the order they were pushed; aliases of the queue share its items.",
            &["stream", "queue", "work-list"],
        )),
        ("Bytes", "decode_lossy") => Some((
            "Decodes UTF-8 text, replacing malformed subsequences with U+FFFD.",
            "Valid UTF-8, including NUL and an existing U+FFFD, is preserved. A truncated but otherwise valid prefix at the end yields one replacement. Use utf8() to reject malformed input instead.",
            &["bytes", "utf8", "conversion", "replace"],
        )),
        ("Bytes", "hex") => Some((
            "Encodes bytes as lowercase hexadecimal.",
            "Each byte yields exactly two digits without a prefix or separators.",
            &["bytes", "hex", "encoding"],
        )),
        ("Bytes" | "Str", "repeat") => Some((
            "Repeats the receiver count times.",
            "Nonpositive counts and empty receivers yield an empty value. The method returns an error if the requested output exceeds available capacity.",
            &["bytes", "text", "repeat"],
        )),
        ("Bytes", "utf8") => Some((
            "Decodes bytes as UTF-8 text.",
            "Invalid byte sequences are an error; keep Bytes when text validity is not guaranteed.",
            &["bytes", "utf8", "conversion"],
        )),
        ("Path", "display") => Some((
            "Formats a path for display.",
            "Display text is not a filesystem operation and must not be parsed back as an implicit path.",
            &["path", "display"],
        )),
        ("Path", "name") => Some((
            "Returns the final path component using native path semantics.",
            "The result is text derived from the path spelling and may be empty for a root-like path; use basename for POSIX basename semantics. Invalid UTF-8 is replaced with U+FFFD; name_bytes preserves the raw bytes.",
            &["path", "component"],
        )),
        ("Path", "name_bytes") => Some((
            "Returns the raw bytes of the final path component using native path semantics.",
            "The result preserves native filename bytes, including bytes that are not valid UTF-8, and is empty for a root-like path; name returns the same component as lossy text.",
            &["path", "component", "bytes"],
        )),
        ("Path", "basename") => Some((
            "Returns the final component using POSIX basename semantics.",
            "Trailing slashes are ignored, and a root-only path returns `/`. Invalid UTF-8 is replaced with U+FFFD; basename_bytes preserves the raw bytes.",
            &["path", "component", "posix"],
        )),
        ("Path", "basename_bytes") => Some((
            "Returns the raw bytes of the final component using POSIX basename semantics.",
            "Trailing slashes are ignored, and a root-only path yields `/`. Native filename bytes, including bytes that are not valid UTF-8, are preserved; basename returns the same component as lossy text.",
            &["path", "component", "posix", "bytes"],
        )),
        ("Path", "dirname") => Some((
            "Returns the directory component using POSIX dirname semantics.",
            "Trailing slashes are ignored and the result is a Path; this is lexical and does not inspect the filesystem.",
            &["path", "component", "posix"],
        )),
        ("Path", "ext") => Some((
            "Returns the path extension.",
            "Extension parsing follows native path component rules and returns an empty string when no extension is present; use ext_or to distinguish no extension from an empty trailing-dot extension. Invalid UTF-8 is replaced with U+FFFD; ext_bytes preserves the raw bytes.",
            &["path", "component"],
        )),
        ("Path", "ext_bytes") => Some((
            "Returns the raw bytes of the path extension.",
            "Extension parsing follows native path component rules and returns empty bytes when no extension is present; ext_bytes_or distinguishes no extension from an empty trailing-dot extension. Native extension bytes are preserved.",
            &["path", "component", "bytes"],
        )),
        ("Path", "ext_or") => Some((
            "Returns the path extension, or a fallback when there is no extension.",
            "Unlike ext(), this distinguishes a missing extension from an empty extension after a trailing dot; a leading dot alone is not an extension. Invalid UTF-8 is replaced with U+FFFD; ext_bytes_or preserves the raw bytes.",
            &["path", "component"],
        )),
        ("Path", "ext_bytes_or") => Some((
            "Returns the raw bytes of the path extension, or a fallback when there is no extension.",
            "Unlike ext_bytes(), this distinguishes a missing extension from an empty extension after a trailing dot; a leading dot alone is not an extension. Native extension bytes are preserved.",
            &["path", "component", "bytes"],
        )),
        ("Path", "normalize") => Some((
            "Normalizes lexical path components.",
            "Normalization is lexical and does not resolve symlinks or require the path to exist.",
            &["path", "normalization"],
        )),
        ("Path", "parent") => Some((
            "Returns the lexical parent path.",
            "The operation does not query the filesystem or resolve symlinks.",
            &["path", "component"],
        )),
        ("Path", "strip_prefix") => Some((
            "Removes an explicit path prefix.",
            "The prefix must be a leading run of whole components. The result is a RelPath, `.` when the path equals the prefix; an unrelated path, an empty prefix, and a remainder whose `..` climbs above the prefix are errors. Lexical, with no filesystem access.",
            &["path", "relative"],
        )),
        ("Path", "starts_with") => Some((
            "Tests whether a path begins with the components of another path.",
            "Whole components are compared, never bytes: `/usr/lib` starts with `/usr` and not with `/us`, and `starts_with(p\"/\")` holds exactly for absolute paths. strip_prefix succeeds only where this holds; lexical, with no filesystem access.",
            &["path", "component", "prefix"],
        )),
        ("Path", "ends_with") => Some((
            "Tests whether a path ends with the components of another path.",
            "Whole components are compared, never bytes: `a/b.txt` ends with `b.txt` and not with `txt`, and an absolute suffix matches only an equal path. Use ext for an extension test; lexical, with no filesystem access.",
            &["path", "component", "suffix"],
        )),
        ("Path", "components") => Some((
            "Splits a path into its components, each a Path.",
            "The components starts_with, ends_with, and strip_prefix compare: a root is the component `/`, repeated and trailing separators and a `.` after the first component yield nothing, `..` is kept, and the empty path has none. Native bytes are preserved; lexical, with no filesystem access.",
            &["path", "component", "split"],
        )),
        ("Path", "bytes") => Some((
            "Returns the native bytes of a path.",
            "Lossless: Path.parse_bytes of the result is the same path. Use it where bytes are wanted (hashing, binary formats) instead of encoding display text, which replaces bytes that are not UTF-8.",
            &["path", "bytes", "conversion"],
        )),
        ("Path", "with_ext") => Some((
            "Replaces a path extension.",
            "The operation changes spelling only and does not rename or touch the filesystem path. An extension containing `/` or NUL is rejected with `path-extension`; the empty string removes the extension. Invalid UTF-8 in the receiver is preserved; with_ext_bytes takes raw extension bytes.",
            &["path", "component"],
        )),
        ("Path", "with_ext_bytes") => Some((
            "Replaces a path extension with raw bytes.",
            "The operation changes spelling only and does not rename or touch the filesystem path. An extension containing `/` or NUL is rejected with `path-extension`; empty bytes remove the extension. The receiver's native bytes, including bytes that are not valid UTF-8, are preserved.",
            &["path", "component", "bytes"],
        )),
        ("Path", "exists") => Some((
            "Tests whether a path exists, following symbolic links unless asked not to.",
            "Like test -e: a link to a missing path, and a link loop, do not exist, so the result is false. A missing path is false; permission and other lookup failures remain errors. With follow_symlinks: false the entry itself is tested: a dangling link and a link loop exist, and only a missing path is false.",
            &["path", "filesystem", "metadata"],
        )),
        ("Path", "executable") => Some((
            "Checks a filesystem property for a path.",
            "True for a regular file with any execute bit set. It follows symbolic links, as test -x does, so a link answers for what it names; a dangling link and a link loop are false. Unlike test -x it reads the mode bits and does not ask whether this process may execute the file. The result describes the host at lookup time; permission and other lookup failures remain errors. A missing path fails with kind fs-executable. is_dir, is_file, is_symlink and metadata do not follow a link in the last component.",
            &["path", "filesystem", "metadata"],
        )),
        ("Path", "kind") => Some((
            "Returns the entry kind or null for a missing path.",
            "One lookup returns the kind from fs.stat: file, dir, symlink, fifo, socket, block, char or other. By default it inspects the final link itself, even if dangling. With follow_symlinks: true it inspects the target. A missing component (ENOENT) or a non-directory prefix (ENOTDIR) gives null. Other failures, including permission errors and link loops during lookup, remain fs-stat errors.",
            &["path", "filesystem", "metadata", "kind"],
        )),
        ("Path", "is_dir" | "is_file" | "is_symlink") => Some((
            "Tests what kind of filesystem entry a path is.",
            "The answer is the kind metadata reports for the path itself: a symbolic link in the last component is not followed, so only is_symlink is true for a link. A path that does not exist is an error, as it is for metadata. p.is_dir() is exactly p.metadata()?.kind == \"dir\", and likewise for \"file\" and \"symlink\", without building the entry. A missing path fails with kind fs-metadata, not false; ask kind() when absence is expected. Every other kind of entry, such as a socket or a device, is false for all three. lint.prefer-path-kind rewrites a kind comparison to the call, and != to the negated call.",
            &["path", "filesystem", "metadata", "kind"],
        )),
        ("Path", "du") => Some((
            "Calculates disk usage for a path.",
            "The count follows host allocation semantics rather than only logical file length.",
            &["path", "filesystem", "usage"],
        )),
        ("Path", "metadata") => Some((
            "Reads a path's filesystem metadata record.",
            "Metadata is a host snapshot and follows the path's permissions and symlink behavior. It answers for the entry itself and does not follow a symbolic link in the last component: a missing path fails with NotFound, and a dangling link has kind symlink.",
            &["path", "filesystem", "metadata"],
        )),
        ("Path", "read_bytes") => Some((
            "Reads a file as Bytes.",
            "The operation preserves arbitrary file bytes and does not perform UTF-8 validation. It reads through end of file even when the reported file size is zero, as for procfs files and FIFOs: the size is an allocation hint, not proof of end of file.",
            &["path", "filesystem", "bytes"],
        )),
        ("Path", "read_prefix") => Some((
            "Reads at most count bytes from the start of a file as Bytes.",
            "Opens the path as read_bytes does and reads until count bytes or end of file, so a shorter file gives fewer bytes and an empty file gives none; it never reads past count, so a magic number can be tested without reading the whole file. A negative count fails with kind fs-read; a directory and any other failure to read fail as for read_bytes. A FIFO is waited for as read_bytes waits for it, and the result ends at the writer's end of file if that comes first.",
            &["path", "filesystem", "bytes"],
        )),
        ("Path", "read_lines") => Some((
            "Reads a UTF-8 file into a list of its lines.",
            "Exactly read_text()?.lines(): the whole file is read and decoded at the call, and lines carry no terminators. Use lines for a lazy stream consumed once. It fails as read_text fails, including on bytes that are not UTF-8. It returns what write_lines wrote when no element contains a line feed or ends with a carriage return.",
            &["path", "filesystem", "utf8", "lines"],
        )),
        ("Path", "lines") => Some((
            "Streams UTF-8 file lines.",
            "Line production is lazy and invalid UTF-8 remains an error at the text boundary.",
            &["path", "filesystem", "streaming"],
        )),
        ("Path", "bytes_lines") => Some((
            "Streams file lines as Bytes.",
            "The byte stream preserves non-UTF-8 content and remains lazy until consumed.",
            &["path", "filesystem", "streaming", "bytes"],
        )),
        ("Path", "write") => Some((
            "Writes text or bytes to a path.",
            "The input type selects the boundary explicitly and the destination policy is owned by the filesystem call. With a mode the file has exactly those permission bits before any data is in it: a new file is never wider than the mode, and an existing file has its bits set before it is truncated. mode is 0 through 0o7777, as chmod sets it. A new file is created with the mode narrowed by the process umask and then set to the mode. An existing file is not replaced: its bits are set first, then it is truncated and written, so a process that already has it open keeps that access, and a failure to set the bits (fs-chmod) leaves its contents alone. A mode out of range fails with fs-chmod before the file is opened. Without mode a new file gets 0o666 narrowed by the umask and an existing file keeps its bits. lint.prefer-write-mode merges a write that is directly followed by a chmod of the same path.",
            &["path", "filesystem", "write"],
        )),
        ("Path", "write_lines") => Some((
            "Writes a list of text lines to a path, each followed by a newline.",
            "Every element is terminated, so an empty list writes an empty file; elements are written as given. Creating, replacing, the file mode, and failures are those of write.",
            &["path", "filesystem", "write", "lines"],
        )),
        ("Path", "glob") => Some((
            "Expands a relative glob pattern below a path.",
            "Each match is the receiver joined with the matched components, in byte order without duplicates, using the matcher of glob literals; the receiver is never read as a pattern. A missing root matches nothing; an empty or absolute pattern and an unreadable directory are errors. The pattern is an ordinary Str computed at run time. *, ? and [...] match inside one component and never match a leading . unless the pattern component starts with one; ** as a whole component matches any depth of directories, hidden ones included, and does not follow a symbolic link to a directory. A root that is not a directory also matches nothing. Unlike fs.walk, fs.files and fs.dirs, which stream entries lazily in traversal order and skip hidden and git-ignored entries by default, a glob is eager and sorted, returns paths alone, and never reads .gitignore.",
            &["path", "filesystem", "glob", "pattern"],
        )),
        ("Path", "rglob") => Some((
            "Expands a relative glob pattern at any depth below a path.",
            "Exactly glob with `**/` before the pattern: hidden directories are entered and symbolic links to directories are not followed.",
            &["path", "filesystem", "glob", "pattern", "recursive"],
        )),
        ("Path", "copy") => Some((
            "Copies a path to an explicit destination.",
            "Overwrite behavior is explicit and filesystem failures remain errors. A new destination gets the source's permission bits less the umask, as fs.copy_file does without a mode; an existing destination keeps its own mode. Setuid, setgid and sticky bits are not copied. The destination takes the required label to:; passing it by position is rejected with check.named-arg.",
            &["path", "filesystem", "copy"],
        )),
        ("Path", "rename") => Some((
            "Renames a path to an explicit destination.",
            "The overwrite option defaults to false. An existing destination, including a dangling symbolic link, is an error. Use overwrite: true to replace the destination entry itself. The existence check and the host rename are separate operations. A cross-filesystem rename fails without copying. Pass the destination by name with to: or the checker reports check.named-arg.",
            &["path", "filesystem", "rename", "overwrite", "replace"],
        )),
        ("Path", "mkdir") => Some((
            "Creates a directory at a path.",
            "The parents option defaults to true. Missing ancestors are created and an existing directory succeeds. With parents: false the parent must already exist and the destination must be absent. An existing non-directory is an error in either mode.",
            &["path", "filesystem", "directory", "parents"],
        )),
        ("Path", "remove") => Some((
            "Removes a file, symlink, or directory tree, leaving the path gone.",
            "A directory is removed with everything below it; a symlink is removed itself and never followed. A missing path is success by default; missing_ok: false makes it an error. Use remove_dir to remove only an empty directory. lint.redundant-default removes a written missing_ok: true.",
            &["path", "filesystem", "remove"],
        )),
        ("Path", "remove_dir") => Some((
            "Removes an empty directory.",
            "Non-empty directories and missing paths remain errors.",
            &["path", "filesystem", "remove"],
        )),
        ("Path", "touch" | "touch_from") => Some((
            "Creates or updates a path timestamp.",
            "Creation and reference-path policy are explicit; timestamp mutation is a filesystem effect.",
            &["path", "filesystem", "metadata"],
        )),
        ("Path", "truncate") => Some((
            "Changes a file's length.",
            "The requested size is explicit and truncation can discard data, so failures and size policy remain visible. Opening is nonblocking so a FIFO without a reader fails with ENXIO instead of waiting.",
            &["path", "filesystem", "destructive"],
        )),
        ("Path", "chmod") => Some((
            "Changes permission bits on a path.",
            "The mode is an explicit host permission value and the operation may require privilege. A final symlink is followed unless `follow_symlinks: false`, which changes the link itself; Linux cannot change a symlink's mode, so there that call fails with `EOPNOTSUPP` and leaves the target alone. macOS applies the process umask to symlink mode bits at creation; Linux symlinks report mode 0777.",
            &["path", "filesystem", "permissions"],
        )),
        ("Path", "hardlink") => Some((
            "Creates a hard link to the path at another path.",
            "The target must satisfy host filesystem link rules and remains a shared inode, not a copied file. The receiver is the file that exists and the new name takes the required label at:; passing it by position is rejected with check.named-arg.",
            &["path", "filesystem", "link"],
        )),
        ("Path", "symlink") => Some((
            "Creates a symbolic link at the path that names a target.",
            "The target is stored as written and is not resolved or required to exist; an existing entry at the path is an error. The receiver is the link and the target takes the required label to:; passing it by position is rejected with check.named-arg.",
            &["path", "filesystem", "symlink"],
        )),
        ("Path", "unlink") => Some((
            "Removes one directory entry.",
            "Unlink changes the directory entry while open handles may continue to own the inode.",
            &["path", "filesystem", "remove"],
        )),
        ("Path", "readlink") => Some((
            "Reads a symbolic link target.",
            "The returned path is link text; it is not canonicalized or required to exist.",
            &["path", "filesystem", "symlink"],
        )),
        ("Path", "parse_bytes") => Some((
            "Parses Bytes as a filesystem path.",
            "Invalid path encoding is an error and no implicit lossy text conversion is performed.",
            &["path", "bytes", "parsing"],
        )),
        ("EnvPathList", "prepend" | "append") => Some((
            "Adds a path to an environment path list.",
            "The mutation is scoped to the path-list value and preserves explicit component ordering.",
            &["env", "path", "mutation"],
        )),
        ("EnvPathList", "pop") => Some((
            "Removes one path from an environment path list.",
            "The returned path owns the removed component and an empty list reports an error.",
            &["env", "path", "ownership"],
        )),
        ("Int", "float") => Some((
            "Converts an integer to Float.",
            "The conversion follows the host numeric representation and does not parse display text.",
            &["numeric", "conversion"],
        )),
        ("Int", "word_and" | "word_or" | "word_xor") => Some((
            "Combines all 64 bits of two signed integers.",
            "word_and keeps shared bits, word_or sets either bit, and word_xor keeps differing bits. The high bit is the sign bit.",
            &["numeric", "bitwise"],
        )),
        ("Int", "word_shl" | "word_shr" | "word_sar") => Some((
            "Shifts a 64-bit two's complement word.",
            "word_shl discards high bits. word_shr zero-fills and word_sar sign-extends. Counts outside 0 through 63 fail with integer-bitset.",
            &["numeric", "bitwise"],
        )),
        ("Int", "bit_and" | "bit_or" | "clear_bits") => Some((
            "Combines a non-negative integer bitset with a mask.",
            "Both operands must be non-negative; bit_and keeps shared bits, bit_or sets mask bits, and clear_bits removes mask bits.",
            &["numeric", "bitset"],
        )),
        ("Float", "floor" | "ceil" | "round") => Some((
            "Rounds a floating-point value to an integer.",
            "Non-finite values and values outside the integer range return an error.",
            &["numeric", "rounding"],
        )),
        ("Float", "atan2") => Some(("Returns the angle of a Cartesian coordinate pair.", "The receiver is y and other is x; the result is radians, preserving IEEE floating behavior including signed zero and NaN.", &["numeric", "math"])),
        ("Float", "format_number") => Some(("Formats one numeric value using a portable conversion.", "Conversions are g/G, e/E, f/F, d/i, o/u and x/X. Precision defaults to six and is bounded to 0..1000000. Floating conversions use libc rounding. Integer conversions truncate toward zero and require finite signed 64-bit range; unsigned conversions render the resulting two-complement bit pattern. Width, padding and format-string parsing belong to the caller.", &["text", "numeric"])),
        ("Float", "format") => Some((
            "Formats a floating-point value with an optional precision.",
            "For fixed decimal precision inside an interpolated string, use value.format(precision: n) within the interpolation. The result is display text, not a lossless numeric serialization contract.",
            &["numeric", "display"],
        )),
        ("Float", "sqrt" | "pow" | "exp" | "ln" | "log" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs") => Some((
            "Computes a floating-point mathematical function.",
            "Domain errors follow the numeric result contract rather than being hidden as text or status values.",
            &["numeric", "math"],
        )),
        ("Record", "get") => Some((
            "Reads a record field, retaining its checked type for a known constant key.",
            "Missing fields return an error result distinct from Ok(null). Dynamic keys and fields outside the checked receiver contract keep a dynamic success type.",
            &["record", "lookup", "dynamic"],
        )),
        ("Record", "keys") => Some((
            "Lists the field names in a record.",
            "The returned names describe the record value and are ordered by the record map contract.",
            &["record", "collection"],
        )),
        ("Str" | "Bytes" | "List" | "Map" | "Set", "is_empty") => Some((
            "Tests whether a value has no elements.",
            "True for the empty string, empty bytes, a list with no items, a map with no entries, and a set with no elements; it is `len() == 0` (for `Str`, `byte_len() == 0`) said directly.",
            &["collection", "text"],
        )),
        ("List", "to_queue") => Some((
            "Returns a queue stream that starts with the list's items.",
            "A queue is a Stream that push extends. A pull takes the oldest item, and a pull from an empty queue ends it. A for loop over the queue followed by one par-map stage runs the queue as a work list: each result reaches the loop body as its item completes, the body may push more items, and the loop ends when the queue is empty and no item is running.",
            &["list", "stream", "queue", "work-list"],
        )),
        ("List", "to_set") => Some((
            "Returns the set of a list's elements.",
            "A repeated element is held once, and the set iterates in key order whatever order the list had. The element type must be one a set can hold.",
            &["list", "set", "conversion"],
        )),
        ("Set", "len") => Some((
            "Returns the number of elements in a set.",
            "A set holds each element once, so this counts distinct elements.",
            &["set", "collection"],
        )),
        ("Set", "add") => Some((
            "Returns the set with one more element.",
            "Adding an element the set already holds returns an equal set. The receiver is not changed; assign the result back to a mutable binding to update it.",
            &["set", "collection", "update"],
        )),
        ("Set", "remove") => Some((
            "Returns the set without one element.",
            "Removing an element the set does not hold returns an equal set and is not a failure.",
            &["set", "collection", "update"],
        )),
        ("Set", "to_list") => Some((
            "Lists the elements of a set in its iteration order.",
            "The order is key order: numbers numerically, `false` before `true`, strings in ordinary string order, and bytes and paths by native byte order.",
            &["set", "collection", "conversion"],
        )),
        ("Map", "len") => Some((
            "Returns the number of entries in a map.",
            "The count is a pure snapshot of the map value.",
            &["map", "collection"],
        )),
        ("Map", "get") => Some((
            "Reads a map value as Result.",
            "Missing keys return map-missing; present null values return Ok(null). Use ?? for explicit recovery; the two-argument fallback overload is removed.",
            &["map", "lookup", "fallback"],
        )),
        ("Map", "set") => Some((
            "Returns a map with one key replaced.",
            "The operation returns the updated value rather than mutating an unrelated alias.",
            &["map", "mutation"],
        )),
        ("Map", "push") => Some((
            "Appends a value to a map entry list.",
            "The entry is treated as a list and the returned map owns the updated list value.",
            &["map", "mutation", "collection"],
        )),
        ("Map", "remove") => Some((
            "Returns a map without one key.",
            "Removing a missing key leaves the map value unchanged.",
            &["map", "mutation"],
        )),
        ("Map", "keys" | "values") => Some((
            "Lists map keys or values.",
            "The result is a snapshot collection in canonical scalar key order. Key types remain the receiver key domain; native Bytes and Path keys preserve byte identity.",
            &["map", "collection"],
        )),
        ("List", "collect") => Some((
            "Returns an already materialized list.",
            "Elements keep their existing checked domain and order; no live source is pulled.",
            &["list", "materialization", "ownership"],
        )),
        ("List", "len") => Some((
            "Returns the number of list elements.",
            "The count is a pure snapshot of the list value.",
            &["list", "collection"],
        )),
        ("List", "get") => Some((
            "Reads a list element as Result.",
            "Out-of-range indices return index-out-of-bounds; present null values return Ok(null). Use ?? for explicit recovery; the two-argument fallback overload is removed.",
            &["list", "lookup", "fallback"],
        )),
        ("List", "push") => Some((
            "Returns a list with one value appended.",
            "The operation produces an updated list value rather than relying on hidden mutable collection state. Use `items += [item]` for a local update; `push` remains useful in expression chains.",
            &["list", "mutation"],
        )),
        ("List", "extend") => Some((
            "Returns a list with another list appended.",
            "Elements are copied in input order and the source list remains independently owned. Use `items += more` for a local update or `items + more` for concatenation; `extend` remains useful in expression chains.",
            &["list", "mutation", "collection"],
        )),
        ("List", "join") => Some((
            "Joins list values into text.",
            "Conversion is explicit at the text boundary and does not invoke shell word splitting.",
            &["list", "text"],
        )),
        ("NonEmpty", "first") => Some((
            "Returns the first element.",
            "The receiver is known to hold an element, so there is no failure to handle. A plain list has no `first()`: validate it with `.require(NonEmpty[T])?`, or read `.get(0)`.",
            &["list", "non-empty", "lookup"],
        )),
        ("NonEmpty", "last") => Some((
            "Returns the last element.",
            "The receiver is known to hold an element, so there is no failure to handle. A plain list has no `last()`: validate it with `.require(NonEmpty[T])?`.",
            &["list", "non-empty", "lookup"],
        )),
        ("NonEmpty", "push") => Some((
            "Returns a non-empty list with one value appended.",
            "Appending cannot empty a list, so the result keeps the `NonEmpty[T]` type.",
            &["list", "non-empty", "mutation"],
        )),
        ("NonEmpty", "extend") => Some((
            "Returns a non-empty list with another list appended.",
            "Appending cannot empty a list, so the result keeps the `NonEmpty[T]` type whatever the other list holds.",
            &["list", "non-empty", "mutation", "collection"],
        )),
        ("RelPath", "parent") => Some((
            "Returns the lexical parent path, still a RelPath.",
            "Dropping the last component of a path that never climbs above its start cannot make it climb, and the parent of a single component is `.`, so the result keeps the `RelPath` type.",
            &["path", "rel-path", "component"],
        )),
        ("RelPath", "normalize") => Some((
            "Normalizes lexical path components, still a RelPath.",
            "Every `..` of a RelPath has a component before it to cancel, so the normalized path holds no `..` and is `.` when nothing is left.",
            &["path", "rel-path", "normalization"],
        )),
        ("Str", "trim_end") => Some((
            "Removes trailing Unicode whitespace.",
            "Uses the same whitespace as trim(), but preserves leading and internal characters.",
            &["text", "unicode", "whitespace"],
        )),
        ("Str", "ord") => Some((
            "Returns the Unicode scalar value of a single character.",
            "Returns null unless the receiver contains exactly one Unicode scalar, not one grapheme cluster. This is not the first UTF-8 byte.",
            &["text", "unicode", "code-point"],
        )),
        ("Str", "trim") => Some((
            "Removes surrounding Unicode whitespace.",
            "Only the boundary is changed; interior characters remain in order.",
            &["text", "unicode"],
        )),
        ("Str", "starts_with" | "ends_with") => Some((
            "Checks a text relationship.",
            "Matching operates on UTF-8 text values and returns a pure boolean.",
            &["text", "lookup"],
        )),
        ("Str", "lines" | "words" | "fields") => Some((
            "Splits text into a structured list.",
            "The selected delimiter and whitespace policy define the boundary; no shell parsing is implied.",
            &["text", "split", "collection"],
        )),
        ("Str", "split") => Some((
            "Splits text at an explicit separator.",
            "Separator handling is literal API behavior and does not invoke a regular expression or shell parser.",
            &["text", "split"],
        )),
        ("Str", "replace") => Some((
            "Replaces text occurrences.",
            "Replacement is literal according to the method contract and returns a new Str value. The replacement takes the required label with:; passing it by position is rejected with check.named-arg.",
            &["text", "replace"],
        )),
        ("Str", "wrap") => Some((
            "Wraps text to a requested width.",
            "Width and line boundaries are explicit; the method returns presentation text rather than terminal output.",
            &["text", "layout"],
        )),
        ("Str", "translate") => Some((
            "Translates characters through an explicit mapping.",
            "Unmapped characters follow the method's deletion or preservation policy and are not silently re-encoded.",
            &["text", "transform"],
        )),
        ("Str", "lower" | "upper") => Some((
            "Changes text case.",
            "Case conversion follows Unicode text rules and returns a new Str value.",
            &["text", "unicode", "transform"],
        )),
        ("Str", "nfc" | "nfd" | "nfkc" | "nfkd") => Some((
            "Normalizes text to the Unicode form the method names.",
            "Returns a new Str in Normalization Form C, D, KC or KD, from Unicode 18 tables. nfc() and nfd() preserve canonical equivalence; nfkc() and nfkd() also replace compatibility characters such as ligatures, circled digits and full-width letters, which loses the distinction. ASCII text is returned unchanged.",
            &["text", "unicode", "normalize", "transform"],
        )),
        ("Str", "remove_combining") => Some((
            "Drops combining marks.",
            "Removes every character whose canonical combining class is not zero, as filtering on Python's unicodedata.combining() does. Apply nfd() or nfkd() first to strip accents from precomposed letters. Spacing and enclosing marks with combining class zero are kept, including many vowel signs of Indic scripts.",
            &["text", "unicode", "normalize", "accent", "slug"],
        )),
        ("Str", "close_matches") => Some((
            "Lists the candidates that are most similar to the text.",
            "Returns what Python's difflib.get_close_matches returns for the text as word: candidates whose SequenceMatcher ratio is at least cutoff (default 0.6), best first and at most limit (default 3, Python's n). Either option may be given alone: a lone Int is the limit and a lone Float the cutoff. Equal scores are ordered by descending text, repeated candidates are kept, comparison is by code point and case-sensitive, and for a word of 200 characters or more its frequent characters cannot start a match. A limit below 1 or a cutoff outside 0.0 to 1.0 is an error. Comparing one candidate takes time at least proportional to the product of the two lengths, unless length and character counts already rule it out.",
            &["text", "similarity", "suggestion", "search"],
        )),
        ("Str", "delete" | "squeeze" | "reverse") => Some((
            "Transforms text characters.",
            "The method returns a new value and applies its character policy without changing byte data in place.",
            &["text", "transform"],
        )),
        ("Str", "count_lines" | "count_words" | "count_chars" | "byte_len") => Some((
            "Counts a text property.",
            "Character, byte, and line counts are distinct UTF-8 measurements; select the method that matches the boundary.",
            &["text", "count", "utf8"],
        )),
        ("Str", "byte_at") => Some((
            "Reads one byte as Int or null.",
            "The index is a nonnegative byte offset, independent of UTF-8 scalar boundaries. Negative and out-of-range indices return null; there is no configurable fallback argument.",
            &["text", "utf8", "absence"],
        )),
        ("Str", "byte_slice") => Some((
            "Reads a byte position or range from UTF-8 text.",
            "Indices are byte offsets and must land on valid UTF-8 boundaries where a Str result is required.",
            &["text", "utf8", "bounds"],
        )),
        ("Str", "find") => Some((
            "Finds a text substring position.",
            "The result is Int? with successful byte offsets, including zero, and null on a miss or invalid start. An empty needle matches at the start, including the end; negative starts do not count from the end.",
            &["text", "lookup", "offset"],
        )),
        ("Str", "parse_int") => Some((
            "Parses text as an integer.",
            "The accepted radix and syntax are explicit; malformed or out-of-range text returns an error.",
            &["text", "parsing", "numeric"],
        )),
        ("Str", "parse_int_decimal") => Some((
            "Parses text as a strict decimal integer.",
            "Only nonempty decimal digits without leading zeros (except `0`) are accepted; malformed or out-of-range text returns an error.",
            &["text", "parsing", "decimal", "numeric"],
        )),
        ("Str", "parse_uint") => Some((
            "Parses text as a non-negative decimal integer, trimming surrounding whitespace.",
            "Signs, radix prefixes, malformed text, and out-of-range values return an error.",
            &["text", "parsing", "decimal", "numeric", "unsigned"],
        )),
        ("Str", "parse_uint_positive") => Some((
            "Parses text as a positive decimal integer, trimming surrounding whitespace.",
            "Only decimal digits representing a value greater than zero are accepted; zero, signs, malformed, and out-of-range text return an error.",
            &["text", "parsing", "decimal", "numeric", "positive"],
        )),
        ("Str", "parse_float") => Some((
            "Parses text as a floating-point value.",
            "Malformed or non-finite input follows the numeric parser contract and returns an error.",
            &["text", "parsing", "numeric"],
        )),
        ("Str", "base64_decode" | "base32_decode") => Some((
            "Decodes text from a base encoding into Bytes.",
            "Invalid alphabet or padding returns an error rather than partially decoded bytes.",
            &["text", "encoding", "bytes"],
        )),
        ("Str", "percent_decode") => Some((
            "Decodes percent escapes in URL text.",
            "Decodes one layer of %HH escapes, leaving malformed escapes literal. A literal plus becomes a space only with plus_as_space: true (form encoding). Invalid decoded UTF-8 returns an error.",
            &["text", "encoding", "url"],
        )),
        ("Str", "percent_encode") => Some((
            "Percent-escapes text for use inside a URL component.",
            "Writes each UTF-8 byte as an uppercase %HH escape, except ASCII letters, digits, the unreserved characters - . _ ~ and every character listed in keep. A space becomes %20 and a percent sign %25, so percent_decode() returns the original text. Encode each path segment or query value on its own, before joining them.",
            &["text", "encoding", "url"],
        )),
        ("Bytes", "len") => Some((
            "Returns the number of bytes.",
            "The count is a pure snapshot and is not a character count.",
            &["bytes", "count"],
        )),
        ("Bytes", "slice") => Some((
            "Returns a byte range.",
            "Uses offset/count with nonnegative bounds; an offset past the end is an error and the count clamps to remaining bytes. Bracket slices use half-open, normalized bounds instead.",
            &["bytes", "bounds"],
        )),
        ("Bytes", "dump") => Some((
            "Formats bytes as a diagnostic dump.",
            "The result is display text and must not be used as an implicit binary round trip.",
            &["bytes", "display"],
        )),
        ("Bytes", "strings") => Some((
            "Extracts printable strings from bytes.",
            "The extraction is a diagnostic view and does not assert that all input bytes are UTF-8.",
            &["bytes", "inspection", "text"],
        )),
        ("Bytes", "base64" | "base32") => Some((
            "Encodes bytes using a base alphabet.",
            "The result is text for an explicit interchange boundary and preserves all input bytes.",
            &["bytes", "encoding", "text"],
        )),
        ("Bytes", "md5" | "sha1" | "sha256" | "sha512") => Some((
            "Calculates a digest for the byte value.",
            "The digest method consumes bytes directly; choose an algorithm appropriate to the integrity or compatibility boundary.",
            &["bytes", "hash", "digest"],
        )),
        ("Bytes", "chunks") => Some((
            "Splits bytes into fixed-size chunks.",
            "Chunk size and final remainder behavior are explicit; the result is a collection of owned byte values.",
            &["bytes", "chunks", "collection"],
        )),
        ("Bytes", "compare") => Some((
            "Compares two byte buffers.",
            "Comparison is bytewise and independent of UTF-8 decoding.",
            &["bytes", "comparison"],
        )),
        ("Bytes", "byte_at") => Some((
            "Reads one byte at an explicit offset.",
            "The result is Int?; negative and out-of-range offsets return null. There is no configurable fallback argument and no UTF-8 decoding.",
            &["bytes", "lookup", "bounds"],
        )),
        ("Bytes", "find") => Some((
            "Finds a byte substring position.",
            "The result is Int? with successful byte offsets, including zero, and null on a miss or invalid start. An empty needle matches at the start, including the end; negative starts do not count from the end. Matching is bytewise and does not require valid UTF-8.",
            &["bytes", "lookup", "offset"],
        )),
        ("Bytes", "split") => Some((
            "Splits bytes at an explicit separator.",
            "Separator handling is literal and bytewise and does not require valid UTF-8. Every separator ends a piece, so separators at either end yield empty pieces; an empty separator yields each byte, and empty bytes split by an empty separator yield no pieces.",
            &["bytes", "split", "collection"],
        )),
        ("Bytes", "count_lines") => Some((
            "Counts line separators in bytes.",
            "The operation is byte-oriented and does not require valid UTF-8.",
            &["bytes", "count", "lines"],
        )),
        ("Bytes", "lines") => Some((
            "Splits bytes into line-oriented chunks.",
            "The operation materializes a List[Bytes] from the existing buffer and does not require valid UTF-8.",
            &["bytes", "lines", "streaming"],
        )),
        ("Bytes", "lower") => Some((
            "Lowercases ASCII-compatible bytes.",
            "Only the method's byte-level case policy applies; arbitrary binary data remains binary.",
            &["bytes", "transform"],
        )),
        ("Bytes", "trim") => Some((
            "Trims the byte boundary.",
            "Trimming follows the byte whitespace policy and does not decode arbitrary input as text.",
            &["bytes", "transform"],
        )),
        ("Bytes", "starts_with" | "ends_with") => Some((
            "Checks a byte-prefix or suffix relationship.",
            "Matching is bytewise and returns a pure boolean.",
            &["bytes", "lookup"],
        )),
        ("Status", "exited" | "signaled") => Some((
            "Checks how a process status completed.",
            "The predicate distinguishes normal exit from signal termination without discarding the original status.",
            &["process", "status-data"],
        )),
        ("Status", "exited_with") => Some((
            "Checks a process exit code.",
            "The comparison applies only to normal exits; signaled statuses remain distinct.",
            &["process", "status-data", "comparison"],
        )),
        ("Status", "usage") => Some((
            "Reports the CPU time and peak memory of the finished command.",
            "user_ns and system_ns are CPU time in nanoseconds, with microsecond resolution. max_rss_bytes is the largest resident set, in bytes on every platform. The figures include the descendants the command waited for; a pipeline adds the CPU times of its segments and takes the largest resident set. On Linux the kernel also counts the interpreter's memory against a command it starts, so max_rss_bytes is never below the interpreter's resident size at that moment, and may reflect its earlier peak; it measures the command only when the command is the larger of the two. A status without usage fails: the command never started, or the status came from a unix module child event.",
            &["process", "status-data", "resource"],
        )),
        ("Status", "shell_code") => Some((
            "Reports a status the way a shell does: the exit code, or 128 plus the signal.",
            "A status whose command never started fails; the value is pure data over the completed status.",
            &["process", "status-data"],
        )),
        ("Status", "exit_code" | "signal_number") => Some((
            "Reads one field from a process status.",
            "The field is optional by process outcome and callers must use the matching outcome predicate first.",
            &["process", "status-data"],
        )),
        ("Digest", "hex") => Some((
            "Formats a digest as hexadecimal text.",
            "Formatting is deterministic display/interchange output and does not recalculate the digest.",
            &["hash", "digest", "hex"],
        )),
        ("Digest", "base64") => Some((
            "Formats a digest as base64 text.",
            "Formatting preserves the digest bytes and does not add a verification step.",
            &["hash", "digest", "base64"],
        )),
        ("FsTree", "summary") => Some((
            "Counts the entries of a scanned tree and what the scan left out.",
            "entries counts what is still in the tree below its root. unread counts entries the scan could not read, mounts the directories on another filesystem or mount, and aliases the directories reached a second time; the totals of the directories above leave out their contents.",
            &["filesystem", "scan", "sizes"],
        )),
        ("FsTree", "nodes") => Some((
            "Reads the entries of a scanned tree with the given identifiers, in the given order.",
            "The root is entry 0. apparent and allocated are bytes and, for a directory, add up everything below it; descendants counts what is below it. modified is in seconds since the Unix epoch. kind is root, dir, file, symlink or other. state is complete, incomplete when the scan left something out, mount or alias for a directory that was not entered, stale when a removal below it failed, or removed. error is the first reason the entry could not be read. An identifier the tree does not have is an error, like a list index out of range.",
            &["filesystem", "scan", "sizes"],
        )),
        ("FsTree", "children") => Some((
            "Lists the identifiers of the entries directly inside a scanned directory, sorted.",
            "by is name, in byte order, or allocated, apparent or modified, with the largest or newest first and equal ones by name. A filter keeps the names that contain it, ignoring case. Removed entries are left out.",
            &["filesystem", "scan", "sorting"],
        )),
        ("FsTree", "ancestors") => Some((
            "Lists the identifiers of the directories above a scanned entry, nearest first.",
            "The last one is the root, entry 0, which has none above it.",
            &["filesystem", "scan", "path"],
        )),
        ("FsTree", "removal") => Some((
            "Tells what fs.remove_scanned would do with the given entries.",
            "entries counts what would be removed, directories and everything below them included, and apparent and allocated are its bytes. An entry is removed only when the scan read it in full, and a directory only when everything in it is removed. skipped lists what stays, with one directory standing for everything below it when all of that stays. The root, a repeated entry and one below another given entry add nothing.",
            &["filesystem", "scan", "remove", "preview"],
        )),
        ("Regex", "matches") => Some((
            "Tests whether a regex matches text.",
            "The compiled expression is reused without changing the input text.",
            &["regex", "matching"],
        )),
        ("Regex", "find") => Some((
            "Finds regex matches in text.",
            "Match positions and text are returned as structured values; no replacement occurs.",
            &["regex", "matching", "search"],
        )),
        ("Regex", "captures") => Some((
            "Extracts regex capture groups.",
            "Capture absence remains distinguishable from an empty capture and the input is not mutated.",
            &["regex", "captures"],
        )),
        ("Regex", "replace") => Some((
            "Replaces regex matches in text.",
            "Replacement syntax follows the regex method contract and returns a new string. The replacement takes the required label with:; passing it by position is rejected with check.named-arg.",
            &["regex", "replace"],
        )),
        ("ProcessHandle", "write_stdin") => Some((
            "Writes up to 65536 bytes to a live duplex child's stdin and returns the number written.",
            "Short writes are successful; retry the remaining suffix. A zero-length input returns zero and does not close stdin. A closed pipe is an error and the two output pipes may still be read. An optional shorter timeout limits this operation without consuming the handle; zero polls once. The child lifetime still applies.",
            &["process", "stdio", "bytes", "ownership"],
        )),
        ("ProcessHandle", "read_stdout" | "read_stderr") => Some((
            "Reads between one byte and max_bytes from one owned duplex output pipe, or returns null at EOF.",
            "max_bytes must be between 1 and 65536. A short read is not EOF. An optional shorter timeout limits this operation without consuming the handle; zero polls once. A timeout or pipe error is not EOF. The child lifetime still applies.",
            &["process", "stdio", "bytes", "ownership"],
        )),
        ("ProcessHandle", "read_stdout_line") => Some((
            "Reads one LF-terminated line from an owned duplex stdout pipe without its LF, or returns null at EOF.",
            "max_bytes bounds the line without its LF and must be positive. A longer line fails with ProcessError.CaptureLimit, and output that ends inside a line with ProcessError.Io. Bytes read past the line stay with the handle, and no failure loses any: the next read_stdout_line or read_stdout starts with them. A CR before the LF is part of the line. An optional shorter timeout limits this operation without consuming the handle; zero takes only what has arrived. The child lifetime still applies.",
            &["process", "stdio", "bytes", "line", "ownership"],
        )),
        ("ProcessHandle", "close_stdin") => Some((
            "Half-closes stdin on a live duplex child without closing either output pipe.",
            "Repeated calls on the same live duplex handle succeed. Read any final output and wait to reap the child.",
            &["process", "stdio", "ownership"],
        )),
        ("ProcessHandle", "cancel") => Some((
            "Requests cancellation of an owned process handle.",
            "Cancel signals, escalates, and reaps the owned child. It succeeds after a same-evaluator handle was waited for, cancelled, or released by its scope, but fails for a foreign evaluator's handle. An invalid signal remains an error. When the handle leads a process group (group_id is not null) cancel signals the whole group, and returns only once no member is alive: after kill_after it sends SIGKILL to the group if any member remains, also when the leader already exited. A group that exits on the first signal is not held until kill_after. The leader is reaped last, so the group id cannot name another group while it is signalled. A handle started with same_group leads no group and cancel signals its pid alone.",
            &["process", "ownership", "cancellation"],
        )),
        ("NetJob", "wait") => Some((
            "Consumes an owned network job and returns its buffered response.",
            "A wait consumes every terminal result, including an error, so aliases cannot observe it again.",
            &["net", "http", "ownership", "wait"],
        )),
        ("UdpSocket", "send_to") => Some((
            "Sends data as one datagram and returns the bytes sent.",
            "host is resolved to an address of the socket's family. Delivery is not acknowledged. Sending to a broadcast address needs a socket bound with broadcast: true.",
            &["net", "udp", "write", "broadcast"],
        )),
        ("UdpSocket", "recv_from") => Some((
            "Waits for one datagram and returns it with its sender.",
            "The whole datagram is returned in data, so nothing is cut off. Without timeout the call waits indefinitely; with one it fails with NetError.Timeout.",
            &["net", "udp", "read"],
        )),
        ("UdpSocket", "close") => Some((
            "Closes the socket.",
            "A second close fails with NetError.Io.",
            &["net", "udp", "ownership", "cleanup"],
        )),
        ("Http2Connection", "next_event") => Some((
            "Returns the next thing the peer did on any stream, or the end of the connection.",
            "The id of an event names its stream in every other call. Streams and new requests take turns. On each stream a Request or Response comes first, then Data, then Trailers if there are any; once the peer has ended its side only a Reset can follow, and only while this side is open or something it queued has not left. A server that ends a whole response with RST_STREAM and code 0 has not failed, so a Reset with that code is reported only if it discarded queued data. Closed is the last event. With code 0 it means that everything sent on every stream, up to its end, went to the host's socket, apart from streams that were reset; not that the peer's program read or handled it, which only its answer shows, such as the status of a gRPC call. A connection that ends in any other way without a code of the peer, or whose client dropped it with answers unread, fails with NetError.Io instead, once the events before that are taken, and so does every call after either; this call alone tells that a connection is gone. Without timeout it waits as long as it takes, and NetError.Timeout means that nothing happened. Taking Data lets the peer send as much again: at most 256 KiB wait unread for one stream and 1 MiB for the connection. The peer may have 100 streams open; one counts until its last event is taken. A peer that resets more than 20 streams the script has not seen ends the connection with code 11. Headers of one message may take 64 KiB. Interim 1xx answers are skipped, and header bytes that are not UTF-8 arrive as U+FFFD. The connection answers pings and moves on only inside its calls and in net.wait_ready.",
            &["net", "http2", "event", "stream", "server", "client"],
        )),
        ("Http2Connection", "request") => Some((
            "Opens a stream with a request head and returns its id.",
            "path begins with / and holds any query. The scheme is https on TLS and http otherwise. end says that no body follows; otherwise go on with send and end it there or with send_trailers. Waits while the server allows no more streams, where a stream counts until its last event is taken, so pass a timeout: NetError.Timeout means that no stream was opened. After the server's GOAWAY or a lost connection it fails with NetError.Io; next_event says which. A header HTTP/2 forbids, such as connection, or a method, path or authority that is not valid fails with NetError.Other. CONNECT is not supported.",
            &["net", "http2", "client", "request"],
        )),
        ("Http2Connection", "respond") => Some((
            "Sends the response head of a stream.",
            "status is a final one, 200 or above. end says that no body follows. Success means that the head is queued, not that it was sent. When the client reset the stream the call fails with NetError.Io: drop that stream and go on, as for every call on a stream. A server that answers before the request has ended frees the stream with reset(id, code: 0) after the whole answer; the client still gets all of it.",
            &["net", "http2", "server", "response"],
        )),
        ("Http2Connection", "send") => Some((
            "Sends all of data on a stream, waiting for the peer to take it.",
            "The peer decides how much it takes, for the stream and for the connection, so a slow peer holds the call up. If it does not finish, by timeout, a signal, cancellation or an enclosing within block, the stream is reset with code 8 (CANCEL), so part of a message is never left on an open stream. end ends this side after data. Success means that the bytes are queued. To serve several connections use send_some. NetError.Io means that this stream has ended; next_event says whether the connection has.",
            &["net", "http2", "write"],
        )),
        ("Http2Connection", "send_some") => Some((
            "Sends the start of data on a stream and returns how many bytes were taken.",
            "Takes what the peer's flow control and a queue of 256 KiB for the stream allow. NetError.Timeout means that nothing was taken. When less than all was taken, a Writable event says when to go on. end counts only once all of data is taken; empty data with end ends this side.",
            &["net", "http2", "write", "nonblocking"],
        )),
        ("Http2Connection", "send_trailers") => Some((
            "Sends headers after the body and ends this side of the stream.",
            "Success means that they are queued. A header HTTP/2 forbids fails with NetError.Other and leaves the stream open.",
            &["net", "http2", "trailers", "grpc"],
        )),
        ("Http2Connection", "reset") => Some((
            "Ends a stream at once in both directions.",
            "code is an HTTP/2 error code, 8 (CANCEL) by default. No event of the stream follows. What was queued is dropped, except with code 0. A stream that the script forgets instead stays open and keeps its share of the limits.",
            &["net", "http2", "cancel"],
        )),
        ("Http2Connection", "pause") => Some((
            "Holds back a stream's events, or lets them come again with paused: false.",
            "The peer can then send at most the 256 KiB the stream may hold. Those bytes count against the connection's 1 MiB: four paused streams that are full stop every other stream of the connection from receiving until one goes on or is reset. A Reset or Writable still arrives.",
            &["net", "http2", "flow-control", "backpressure"],
        )),
        ("Http2Connection", "finish") => Some((
            "Opens no more streams and lets the connection end once those open are done.",
            "A server tells the client, whose later requests are refused. Go on with next_event until Closed: with code 0 everything queued has been sent. Sent is not received; only an answer of the peer shows that. close alone can cut off the end of a response.",
            &["net", "http2", "shutdown", "graceful"],
        )),
        ("Http2Connection", "close") => Some((
            "Closes the connection at once.",
            "Open streams are reset and the peer is told, as far as the socket takes it without waiting. A second close fails with NetError.Io.",
            &["net", "http2", "cleanup"],
        )),
        ("HttpStream", "read") => Some((
            "Reads the next bytes of the response body, or null at its end.",
            "Waits until some bytes arrive and returns at most max_bytes of them without waiting for more; chunked framing is removed. max_bytes must be positive; one call returns at most 1 MiB. timeout bounds this wait only: it fails with NetError.Timeout, loses no bytes, and the response can be read again. A body the server cut short, or that a limit of the request ended, fails with a NetError after the bytes that arrived before it.",
            &["net", "http", "stream", "read"],
        )),
        ("HttpStream", "close") => Some((
            "Abandons the response and closes its connection.",
            "A connection with an unread body is closed, not returned to the pool. A second close fails with NetError.Io.",
            &["net", "http", "stream", "cleanup"],
        )),
        ("TcpListener", "accept") => Some((
            "Waits for the next connection and returns it as an owned TcpConnection.",
            "Without timeout the call waits until a connection arrives; with one it fails with NetError.Timeout, and a zero timeout takes only a connection that is already waiting. A signal, cancellation or an enclosing within block ends the wait. par-map workers may accept on one listener at the same time; each connection goes to one worker, which owns it, and a connection cannot be used from another worker. Closing the listener ends every waiting accept with NetError.Io.",
            &["net", "tcp", "server", "parallel"],
        )),
        ("TcpListener", "close") => Some((
            "Closes the listening socket.",
            "Connections already accepted stay open. A par-map worker may close a listener its caller opened, which closes it for every worker. A second close fails with NetError.Io.",
            &["net", "tcp", "ownership", "cleanup"],
        )),
        ("TcpConnection", "recv") => Some((
            "Receives up to max_bytes bytes, waiting until some arrive.",
            "Returns as soon as any bytes are available, so one call need not return a whole message. An empty result means the peer finished sending. max_bytes must be positive; one call returns at most 1 MiB. Without timeout the call waits indefinitely; with one it fails with NetError.Timeout.",
            &["net", "tcp", "read"],
        )),
        ("TcpConnection", "send") => Some((
            "Sends all of data on the connection.",
            "Returns once the host has accepted every byte, which does not mean the peer has read them. timeout bounds the whole call and fails with NetError.Timeout; some of data may then have been sent. Each call goes out at once rather than waiting to be joined with the next, so put small pieces together before sending. Sending on a connection the peer has closed fails with NetError.Io.",
            &["net", "tcp", "write"],
        )),
        ("TcpConnection", "send_some") => Some((
            "Sends the start of data and returns how many bytes were taken.",
            "Waits until the host takes at least one byte and never for more, so a caller can keep the rest and go on with other connections. A zero timeout sends only what fits now. A call that fails with NetError.Timeout has sent nothing. On a TLS connection the session has taken the bytes that count, and the host may still have to accept their last records: later calls on the connection, net.wait_ready with it in either list and net.wait_any with it in tls_readable or tls_writable go on with them, and shutdown waits for them, so call it before close. Empty data returns 0 at once.",
            &["net", "tcp", "write", "nonblocking"],
        )),
        ("TcpConnection", "shutdown") => Some((
            "Ends one or both directions without releasing the connection.",
            "how defaults to .Write, which lets the peer receive end of stream while this side keeps receiving.",
            &["net", "tcp", "shutdown"],
        )),
        ("TcpConnection", "tls_accept") => Some((
            "Takes the server side of a TLS handshake on the connection.",
            "cert_chain is a PEM file of certificates, the server's own first, and key is the PEM private key of that certificate. After success recv, send, shutdown and close work as before and carry TLS. Without client_ca no client certificate is requested; with client_ca, a PEM CA bundle, the handshake requests a client certificate and refuses a client that sends none or one not signed by a certificate in the bundle. version limits the handshake to one protocol version; by default the client chooses between TLS 1.2 and TLS 1.3. alpn names the application protocols to agree on one of, most wanted first; a client that offers only others is refused, and one that offers none is not. recv returns an empty result when the client ends the TLS session, and fails with NetError.Io when the connection closes without that. An unusable cert_chain or key fails with NetError.Credentials, and an unusable client_ca with NetError.TrustStore; both leave the connection as it was. A connection that already uses TLS fails with NetError.Tls and keeps its session. A handshake that does not finish closes the connection: NetError.Tls when either side refuses it, NetError.Io when the client leaves during it, and NetError.Timeout when timeout passes.",
            &["net", "tcp", "tls", "server", "mtls"],
        )),
        ("TcpConnection", "tls_connect") => Some((
            "Takes the client side of a TLS handshake on the connection.",
            "server_name is the host name or IP address the server's certificate must be valid for, and the name the server is asked for. The certificate is checked as net.request checks it, against the system's roots or only those in the PEM file ca_certificate; there is no way to skip the check. After success recv, send, shutdown and close work as before and carry TLS 1.2 or 1.3. Call it when the protocol allows TLS to start, such as after the server accepts a STARTTLS command, and with no bytes received past that point: bytes read earlier were not protected. alpn names the application protocols to offer, most wanted first. A server with none in common may refuse, which is NetError.Tls, or ignore the offer; alpn() then returns null. A name that is not valid fails with NetError.Tls and an unusable CA file with NetError.TrustStore, and both leave the connection as it was. A connection that already uses TLS fails with NetError.Tls and keeps its session. A handshake that does not finish closes the connection: NetError.Certificate when the certificate is rejected, NetError.Tls for another TLS failure, NetError.Io when the server leaves during it, and NetError.Timeout when timeout passes.",
            &["net", "tcp", "tls", "client", "starttls"],
        )),
        ("TcpConnection", "alpn") => Some((
            "Returns the application protocol the TLS handshake agreed on.",
            "The result is null when the handshake agreed on none, before a handshake and without TLS.",
            &["net", "tcp", "tls", "alpn", "http2"],
        )),
        ("TcpConnection", "http2_client") => Some((
            "Hands the connection over to HTTP/2 and takes the client side.",
            "Returns at once; the greeting goes out as far as the socket takes it, and the peer's is awaited by the calls that need it. On TLS the handshake must have agreed on h2, so pass alpn: [\"h2\"] to tls_connect; otherwise the call fails with NetError.Tls. Without TLS the server must be known to speak HTTP/2. After success the TcpConnection is closed to the script, as after close, and the scope that receives the Http2Connection owns the socket. A call that fails leaves it open.",
            &["net", "http2", "client", "grpc"],
        )),
        ("TcpConnection", "http2_server") => Some((
            "Hands an accepted connection over to HTTP/2 and takes the server side.",
            "Works as http2_client does, with alpn: [\"h2\"] passed to tls_accept. A peer that does not speak HTTP/2 ends the connection: next_event returns Closed with code 1.",
            &["net", "http2", "server", "grpc"],
        )),
        ("TcpConnection", "close") => Some((
            "Closes the connection.",
            "A second close fails with NetError.Io.",
            &["net", "tcp", "ownership", "cleanup"],
        )),
        ("NetJob", "cancel") => Some((
            "Cancels and consumes an owned network job.",
            "Cancel waits for a terminal transport state before releasing the job's evaluator-owned capacity.",
            &["net", "http", "ownership", "cancel"],
        )),
        _ => None,
    };
    docs.map(|(summary, contract, tags)| DocRow {
        summary,
        contract,
        tags,
    })
}

fn method_docs(receiver: MethodReceiver, method: &str) -> ApiDocs {
    let receiver = receiver_name(receiver);
    let doc = method_doc(receiver, method)
        .unwrap_or_else(|| panic!("missing method documentation for {receiver}.{method}"));
    ApiDocs {
        summary: doc.summary.to_string(),
        contract: doc.contract.to_string(),
        example: crate::examples::source(&format!("method.{receiver}.{method}")),
        tags: api_tags(&receiver.to_ascii_lowercase(), method, doc.tags),
    }
}
