//! `xsht profile --native|--hybrid`: builds the native program under the profiling profile,
//! runs it with the runtime's sampler, and turns its `xsht-native-profile/1` output into the
//! unified `xsht-profile/1` report.

use super::{
    AllocationReport, AllocationSiteReport, BoundaryKind, BoundaryReport, BoundarySiteReport, Completeness, CowKindReport, CowReport,
    CowSiteReport, CriticalSite, Edge, ExecutionReport, FunctionKind, Location, NativeCowKind, NativeFunction, NativeProfile, PhaseReport,
    LinuxExecutableIdentity, NativeProfileIdentity, NativeProvenance, PackageMember, ProfileMode, ProfileOptions, ProfileProvenance, Report, SampleAccounting,
    Site, Stage, TimingPhase, PROFILE_FORMAT, SAMPLE_CLOCK, sha256_reader, write_json_report,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

fn failure(status: u8, message: String) -> super::CliOutput {
    super::CliOutput { status, stdout: Vec::new(), stderr: super::text_bytes(message), trace_text: String::new(), syscall_summary: None }
}

fn observed_failure(run: std::process::Output, message: &str) -> super::CliOutput {
    let mut stderr = run.stderr;
    super::push_text(&mut stderr, &format!("xsht profile: {message}\n"));
    super::CliOutput { status: 2, stdout: run.stdout, stderr, trace_text: String::new(), syscall_summary: None }
}

/// The checkout whose `experiments/native-lex` translator and `xsh` crate build the native program.
fn source_root() -> Result<PathBuf, String> {
    let usable = |path: &Path| path.join("experiments/native-lex/main.rs").is_file() && path.join("Cargo.toml").is_file();
    if let Some(root) = std::env::var_os("XSH_SOURCE_ROOT") {
        let root = PathBuf::from(root);
        if usable(&root) {
            return Ok(root);
        }
        return Err(format!("XSH_SOURCE_ROOT={} is not an XSH checkout", root.display()));
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest.parent().and_then(|path| path.parent())
        && usable(root)
    {
        return Ok(root.to_path_buf());
    }
    let mut current = std::env::current_dir().map_err(|error| format!("cannot read the working directory: {error}"))?;
    loop {
        if usable(&current) {
            return Ok(current);
        }
        if !current.pop() {
            return Err("xsht profile --native needs an XSH checkout: set XSH_SOURCE_ROOT or run it inside one".into());
        }
    }
}

fn cargo_path(root: &Path, cargo: &str) -> String {
    if let Some(cargo) = std::env::var_os("CARGO") {
        return PathBuf::from(cargo).display().to_string();
    }
    if let Ok(path) = std::env::var("PATH")
        && std::env::split_paths(&path).any(|directory| directory.join("cargo").is_file())
    {
        return "cargo".to_string();
    }
    if let Some(home) = std::env::var_os("HOME") {
        let shim = PathBuf::from(&home).join(".cargo/bin/cargo");
        if shim.is_file() {
            return shim.display().to_string();
        }
        // A shell without rustup's shims on PATH still has the pinned toolchain installed.
        let channel = fs::read_to_string(root.join("rust-toolchain.toml"))
            .ok()
            .and_then(|text| text.lines().find_map(|line| {
                let line = line.trim();
                let value = line.strip_prefix("channel")?.trim().trim_start_matches('=').trim().trim_matches('"').to_string();
                (!value.is_empty()).then_some(value)
            }));
        let toolchains = PathBuf::from(&home).join(".rustup/toolchains");
        if let Ok(entries) = fs::read_dir(&toolchains) {
            let mut candidates: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| {
                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
                channel.as_deref().is_none_or(|channel| name.starts_with(channel))
                    && path.join("bin/cargo").is_file()
            }).collect();
            candidates.sort();
            if let Some(toolchain) = candidates.first() {
                return toolchain.join("bin/cargo").display().to_string();
            }
        }
    }
    cargo.to_string()
}

fn child_path(cargo: &str) -> Option<std::ffi::OsString> {
    let directory = Path::new(cargo).parent().filter(|directory| !directory.as_os_str().is_empty());
    let existing = std::env::var_os("PATH").unwrap_or_default();
    let mut parts: Vec<PathBuf> = directory.map(Path::to_path_buf).into_iter().collect();
    parts.extend(std::env::split_paths(&existing));
    std::env::join_paths(parts).ok()
}

/// A clean checkout revision observed from Git itself. A caller-supplied
/// XSH_SOURCE_REVISION is never accepted as evidence about the compiler.
fn clean_revision(root: &Path) -> Option<String> {
    let git = |args: &[&str]| {
        let output = Command::new("git").current_dir(root).env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").env_remove("GIT_INDEX_FILE").args(args).output().ok()?;
        if !output.status.success() { return None; }
        String::from_utf8(output.stdout).ok()
    };
    let top = git(&["rev-parse", "--show-toplevel"])?;
    if Path::new(top.trim()).canonicalize().ok()? != root.canonicalize().ok()? { return None; }
    if !git(&["status", "--porcelain=v1", "--untracked-files=normal"])?.is_empty() { return None; }
    let revision = git(&["rev-parse", "HEAD"])?.trim().to_owned();
    (revision.len() == 40 && revision.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))).then_some(revision)
}

#[derive(deser::Deserialize)]
struct CargoMessage {
    reason: String,
    target: Option<CargoTarget>,
    executable: Option<String>,
}

#[derive(deser::Deserialize)]
struct CargoTarget { name: String }

/// Select the executable Cargo actually reported for this build, never the
/// first existing file in a target directory (which can be from an older build).
fn built_executable(stdout: &[u8], name: &str, root: &Path, target_dir: &Path) -> Result<PathBuf, String> {
    let text = std::str::from_utf8(stdout).map_err(|error| format!("invalid cargo artifact output: {error}"))?;
    let mut candidates = std::collections::BTreeSet::new();
    for line in text.lines() {
        let Ok(message) = deser_json::from_str::<CargoMessage>(line) else { continue };
        if message.reason != "compiler-artifact" || !message.target.is_some_and(|target| target.name == name) { continue; }
        if let Some(executable) = message.executable {
            let path = root.join(executable).canonicalize().map_err(|error| format!("cannot resolve Cargo executable: {error}"))?;
            candidates.insert(path);
        }
    }
    let target = root.join(target_dir).canonicalize().map_err(|error| format!("cannot resolve Cargo target directory: {error}"))?;
    if candidates.len() != 1 { return Err(format!("Cargo did not report exactly one executable for {name}")); }
    let path = candidates.pop_first().expect("one executable");
    let relative = path.strip_prefix(&target).map_err(|_| format!("Cargo reported an executable outside its target directory for {name}"))?;
    if !path.is_file() { return Err(format!("Cargo did not report a regular executable for {name}")); }
    // A debug/release artifact, even if freshly reported, is not the shared
    // profiling build. Cargo places host and explicit-target binaries at
    // <target>/profiling/<name> or <target>/<triple>/profiling/<name>.
    if !matches!(relative.components().count(), 2 | 3)
        || relative.parent().and_then(Path::file_name) != Some(std::ffi::OsStr::new("profiling"))
        || relative.file_name() != Some(std::ffi::OsStr::new(name))
    {
        return Err(format!("Cargo reported an executable outside the profiling profile for {name}"));
    }
    Ok(path)
}

/// Optional diagnostic output for a separately owned qualification run. The
/// directory must be fresh: interrupted builds leave their actual child logs
/// and an unmatched begin record rather than an invented completed phase.
struct StageReceipt {
    directory: PathBuf,
    started: Instant,
}

impl StageReceipt {
    fn create(directory: PathBuf) -> std::io::Result<Self> {
        use std::io::Write;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&directory)?;
        fs::OpenOptions::new().write(true).create_new(true).open(directory.join("stages.tsv"))?
            .write_all(b"xsht-native-profile-stages/1\n")?;
        Ok(Self { directory, started: Instant::now() })
    }

    fn from_env() -> std::io::Result<Option<Self>> {
        std::env::var_os("XSH_PROFILE_STAGE_DIR").map(|path| Self::create(PathBuf::from(path))).transpose()
    }

    fn record(&self, stage: &str, event: &str, status: &str) -> std::io::Result<()> {
        use std::io::Write;
        let mut journal = fs::OpenOptions::new().append(true).open(self.directory.join("stages.tsv"))?;
        writeln!(journal, "{stage}\t{event}\t{}\t{status}", self.started.elapsed().as_nanos())
    }

    fn capture(&self, stage: &str, command: &mut Command) -> std::io::Result<Output> {
        let stdout_path = self.directory.join(format!("{stage}.stdout"));
        let stderr_path = self.directory.join(format!("{stage}.stderr"));
        let stdout = fs::OpenOptions::new().write(true).create_new(true).open(&stdout_path)?;
        let stderr = fs::OpenOptions::new().write(true).create_new(true).open(&stderr_path)?;
        self.record(stage, "begin", "-")?;
        let status = match command.env_remove("XSH_PROFILE_STAGE_DIR").stdin(Stdio::null()).stdout(Stdio::from(stdout)).stderr(Stdio::from(stderr)).status() {
            Ok(status) => status,
            Err(error) => {
                self.record(stage, "spawn-error", "-")?;
                return Err(error);
            }
        };
        let code = status.code().map_or_else(|| "signal".to_string(), |code| code.to_string());
        self.record(stage, "end", &code)?;
        Ok(Output { status, stdout: fs::read(stdout_path)?, stderr: fs::read(stderr_path)? })
    }
}

fn capture_command(command: &mut Command, receipt: Option<&StageReceipt>, stage: &str) -> std::io::Result<Output> {
    if let Some(receipt) = receipt {
        receipt.capture(stage, command)
    } else {
        command.output()
    }
}

fn profiling_build_args(name: &str) -> [&str; 8] {
    ["--profile", "profiling", "-p", "xsh", "--features", "native-lex", "--bin", name]
}

fn profiling_rustflags(inherited: Option<&str>, encoded_present: bool) -> Result<String, &'static str> {
    // Cargo gives encoded flags precedence over RUSTFLAGS; neither build
    // may silently lose the requested frame pointers or diverge in flags.
    if encoded_present { return Err("CARGO_ENCODED_RUSTFLAGS supersedes profiling RUSTFLAGS"); }
    Ok(match inherited {
        Some(existing) if !existing.trim().is_empty() => format!("{existing} -C force-frame-pointers=yes"),
        _ => "-C force-frame-pointers=yes".to_string(),
    })
}

fn profiling_build_command(cargo: &str, root: &Path, target_dir: &Path, rustflags: &str, package: Option<&Path>, revision: Option<&str>, name: &str) -> Command {
    let mut command = Command::new(cargo);
    command.current_dir(root).arg("build").arg("--locked").arg("--target-dir").arg(target_dir);
    command.args(profiling_build_args(name)).arg("--message-format=json-render-diagnostics");
    if let Some(path) = child_path(cargo) {
        command.env("PATH", path);
    }
    command.env("RUSTFLAGS", rustflags).env_remove("CARGO_ENCODED_RUSTFLAGS");
    if let Some(package) = package {
        command.env("XSH_NATIVE_PROGRAM", package);
    } else {
        command.env_remove("XSH_NATIVE_PROGRAM");
    }
    // Override an inherited label even for dirty or exported source trees.
    command.env("XSH_SOURCE_REVISION", revision.unwrap_or("")).env("XSH_SOURCE_DIRTY", "");
    command
}

fn run_build(cargo: &str, root: &Path, target_dir: &Path, rustflags: &str, package: Option<&Path>, revision: Option<&str>, name: &str, receipt: Option<&StageReceipt>) -> Result<PathBuf, String> {
    let args = profiling_build_args(name);
    let mut command = profiling_build_command(cargo, root, target_dir, rustflags, package, revision, name);
    let output = capture_command(&mut command, receipt, name).map_err(|error| format!("failed to run `{cargo} build {}`: {error}", args.join(" ")))?;
    if output.status.success() {
        return built_executable(&output.stdout, name, root, target_dir);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("`cargo build {}` failed:\n{}", args.join(" "), stderr.trim_end()))
}

#[derive(Debug, Eq, PartialEq)]
struct FileFingerprint {
    identity: LinuxExecutableIdentity,
    sha256: String,
}

fn file_identity(metadata: &fs::Metadata) -> LinuxExecutableIdentity {
    use std::os::unix::fs::MetadataExt;
    LinuxExecutableIdentity { device: metadata.dev(), inode: metadata.ino(), size: metadata.len() }
}

/// Record bytes through one open file, refusing a file replaced/modified
/// during hashing. The process inode from the raw report later binds Linux's
/// actual mapped executable to this observation.
fn fingerprint(path: &Path) -> Result<FileFingerprint, String> {
    let read = || -> std::io::Result<FileFingerprint> {
        let file = fs::File::open(path)?;
        let before = file.metadata()?;
        if !before.is_file() { return Err(std::io::Error::other("not a regular file")); }
        let sha256 = sha256_reader(&file)?;
        let after = file.metadata()?;
        let current = fs::metadata(path)?;
        if file_identity(&before) != file_identity(&after) || file_identity(&after) != file_identity(&current)
            || before.modified()? != after.modified()? || after.modified()? != current.modified()?
        { return Err(std::io::Error::other("file changed while measuring its identity")); }
        Ok(FileFingerprint { identity: file_identity(&after), sha256 })
    };
    read().map_err(|error| format!("cannot verify {}: {error}", path.display()))
}

fn verify_runtime_identity(identity: &NativeProfileIdentity, source_sha256: &str, revision: Option<&str>, binary: LinuxExecutableIdentity, require_linux: bool) -> Result<bool, &'static str> {
    if identity.source_bundle_sha256 != source_sha256 || identity.runtime_source_revision.as_deref() != revision {
        return Err("sampled runtime source or revision differs from the built package");
    }
    let linux_verified = identity.linux_executable == Some(binary);
    if require_linux && !linux_verified {
        return Err("sampled process executable differs from Cargo's reported binary");
    }
    Ok(linux_verified)
}

fn package_members(package: &Path) -> Result<Vec<PackageMember>, String> {
    let read = fs::read_dir(package).map_err(|error| format!("cannot read package {}: {error}", package.display()))?;
    let mut members = Vec::new();
    for entry in read {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry.file_type().map_err(|error| error.to_string())?.is_file() { return Err("nonregular member in generated package".into()); }
        let f = fingerprint(&entry.path())?;
        let name = entry.file_name().into_string().map_err(|_| "non-UTF8 package member")?;
        members.push(PackageMember { name, bytes: f.identity.size, sha256: f.sha256 });
    }
    members.sort_by(|left, right| left.name.cmp(&right.name));
    for name in ["compiled.rs", "image", "sources"] {
        if !members.iter().any(|member| member.name == name && member.bytes > 0) { return Err(format!("package omitted {name}")); }
    }
    Ok(members)
}

/// Which line of `file` byte offset `offset` sits on, or 0 when the file cannot be read.
fn source_line(cache: &mut HashMap<String, Option<Vec<u8>>>, file: &str, offset: usize) -> usize {
    if file.is_empty() {
        return 0;
    }
    let bytes = cache.entry(file.to_string()).or_insert_with(|| fs::read(file).ok());
    let Some(bytes) = bytes.as_ref() else { return 0 };
    if offset > bytes.len() {
        return 0;
    }
    bytes[..offset].iter().filter(|byte| **byte == b'\n').count() + 1
}

#[derive(deser::Deserialize)]
struct ReceiptPhase {
    count: u64,
    ns: u64,
}

#[derive(deser::Deserialize)]
struct ReceiptLine {
    phases: Option<BTreeMap<String, ReceiptPhase>>,
}

fn read_receipt_phases(path: &Path) -> Option<Vec<PhaseReport>> {
    let text = fs::read_to_string(path).ok()?;
    let line = text.lines().rev().find(|line| !line.trim().is_empty())?;
    let receipt: ReceiptLine = deser_json::from_str(line).ok()?;
    let phases = receipt.phases?;
    Some(phases.into_iter().map(|(name, phase)| PhaseReport { name, count: phase.count, ns: phase.ns }).collect())
}

fn parse_xsh_token(token: &str) -> Option<u32> {
    token.strip_prefix("xsh:")?.parse().ok()
}

/// Validate the raw report before mapping function indices to sites. Periodic
/// sampling estimates elapsed time, not CPU time; every recorded sample has
/// exactly one leaf category even if its stack could not be symbolized.
fn account_samples(raw: &NativeProfile, expected_rate: u32) -> Result<SampleAccounting, &'static str> {
    if raw.rate_hz == 0 || raw.rate_hz > 10_000 || raw.rate_hz != expected_rate {
        return Err("native profile sampling rate does not match the requested rate");
    }
    let functions: std::collections::BTreeSet<u32> = raw.functions.iter().map(|function| function.index).collect();
    if functions.len() != raw.functions.len() { return Err("duplicate function index in native profile"); }
    let known = |token: &str| {
        parse_xsh_token(token).is_some_and(|index| functions.contains(&index))
    };
    let mut result = SampleAccounting::default();
    for stack in &raw.stacks {
        if stack.count == 0 || (stack.leaf.is_none() && stack.frames.is_empty()) {
            return Err("empty stack or zero-count sample in native profile");
        }
        if stack.leaf.as_deref().is_some_and(|token| !known(token))
            || stack.frames.iter().any(|token| token.starts_with("xsh:") && !known(token))
        { return Err("unknown XSH function index in native profile"); }
        let category = if stack.leaf.is_some() {
            &mut result.direct_leaf_samples
        } else if stack.frames.iter().any(|frame| known(frame)) {
            &mut result.frame_fallback_samples
        } else {
            &mut result.unattributed_samples
        };
        *category = category.checked_add(stack.count).ok_or("native profile sample count overflow")?;
        if stack.frames.iter().any(|frame| frame == "unknown" || frame.starts_with("unknown:")) {
            result.unresolved_frame_samples = result.unresolved_frame_samples.checked_add(stack.count).ok_or("native profile sample count overflow")?;
        }
    }
    if result.recorded() != Some(raw.samples) || raw.samples.checked_add(raw.dropped).is_none() {
        return Err("native profile sample totals do not reconcile");
    }
    Ok(result)
}

/// Reads the program's own timing marks: `PHASE\t<name>\t<monotonic_ns>\t<cpu_ticks>\t<rss_kb>\t<hwm_kb>`
/// lines, where consecutive marks bound a phase. Returns `None` when no timing file exists or
/// has no marks.
fn read_timing_phases(path: &Path) -> Option<Vec<TimingPhase>> {
    let text = fs::read_to_string(path).ok()?;
    let marks: Vec<(String, u64, u64, u64, u64)> = text.lines().filter_map(|line| {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 6 || fields[0] != "PHASE" {
            return None;
        }
        Some((
            fields[1].to_string(),
            fields[2].parse().ok()?,
            fields[3].parse().ok()?,
            fields[4].parse().ok()?,
            fields[5].parse().ok()?,
        ))
    }).collect();
    if marks.len() < 2 {
        return None;
    }
    let mut phases = Vec::with_capacity(marks.len());
    // Each mark is written after its phase completes, so the interval between two marks is the
    // later mark's phase.
    for pair in marks.windows(2) {
        let (_, previous, previous_cpu, _, _) = &pair[0];
        let (name, current, current_cpu, rss_kb, hwm_kb) = &pair[1];
        phases.push(TimingPhase {
            name: name.clone(),
            wall_ns: current.saturating_sub(*previous),
            cpu_ticks: current_cpu.saturating_sub(*previous_cpu),
            rss_kb: *rss_kb,
            hwm_kb: *hwm_kb,
        });
    }
    Some(phases)
}

pub(super) fn profile_native(options: ProfileOptions) -> super::CliOutput {
    let mode: &'static str = options.mode.name();
    let stage_receipt = match StageReceipt::from_env() {
        Ok(receipt) => receipt,
        Err(error) => return failure(2, format!("xsht profile: cannot create stage receipt: {error}\n")),
    };
    let root = match source_root().and_then(|root| root.canonicalize().map_err(|error| format!("cannot resolve XSH source root: {error}"))) {
        Ok(root) => root,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    let cargo = cargo_path(&root, "cargo");
    let target_dir = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("target"));
    let revision = clean_revision(&root);
    let temp = match tempfile::Builder::new().prefix("xsht-profile-").tempdir() {
        Ok(temp) => temp,
        Err(error) => return failure(2, format!("xsht profile: cannot create a private build directory: {error}\n")),
    };
    let package = temp.path().join("package");
    if let Err(error) = fs::create_dir_all(&package) {
        return failure(2, format!("xsht profile: cannot create {}: {error}\n", package.display()));
    }
    let rustflags = match std::env::var("RUSTFLAGS") {
        Ok(existing) => profiling_rustflags(Some(&existing), std::env::var_os("CARGO_ENCODED_RUSTFLAGS").is_some()),
        Err(std::env::VarError::NotPresent) => profiling_rustflags(None, std::env::var_os("CARGO_ENCODED_RUSTFLAGS").is_some()),
        Err(std::env::VarError::NotUnicode(_)) => Err("RUSTFLAGS is not Unicode"),
    };
    let rustflags = match rustflags {
        Ok(flags) => flags,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    // 1. Build the translator in the same profiling profile and with the
    // same flags as the generated executable, so dependencies can be reused.
    let translator = match run_build(&cargo, &root, &target_dir, &rustflags, None, revision.as_deref(), "native-lex", stage_receipt.as_ref()) {
        Ok(path) => path,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    let translator_identity = match fingerprint(&translator) {
        Ok(identity) => identity,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    if xsh::process::cancellation_requested_signal().is_some() {
        return super::super::cancellation_output().unwrap_or_else(|| failure(1, "xsht profile: interrupted\n".into()));
    }
    // 2. Package the script and the functions the translator covers.
    let mut package_command = Command::new(&translator);
    package_command.arg("package");
    if options.mode == ProfileMode::Hybrid {
        package_command.arg("--hybrid");
    }
    package_command.arg(&options.script).arg(&package);
    let packaged = match capture_command(&mut package_command, stage_receipt.as_ref(), "package") {
        Ok(output) => output,
        Err(error) => return failure(2, format!("xsht profile: cannot run {}: {error}\n", translator.display())),
    };
    if !packaged.status.success() {
        let mut detail = String::from_utf8_lossy(&packaged.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&packaged.stdout);
        if detail.trim().is_empty() {
            detail = stdout.into_owned();
        }
        return failure(2, format!("xsht profile: native packaging failed:\n{}", detail.trim_end()));
    }
    let packaged_members = match package_members(&package) {
        Ok(members) => members,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    if fingerprint(&translator).ok().as_ref() != Some(&translator_identity) {
        return failure(2, "xsht profile: translator changed during packaging\n".into());
    }
    // 3. The executable under the profiling profile: frame pointers for unwinding, line tables
    //    and symbols kept for symbolization.
    let binary = match run_build(&cargo, &root, &target_dir, &rustflags, Some(&package), revision.as_deref(), "native-program", stage_receipt.as_ref()) {
        Ok(path) => path,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    if xsh::process::cancellation_requested_signal().is_some() {
        return super::super::cancellation_output().unwrap_or_else(|| failure(1, "xsht profile: interrupted\n".into()));
    }
    let binary_identity = match fingerprint(&binary) {
        Ok(identity) => identity,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    if clean_revision(&root) != revision || package_members(&package).ok().as_ref() != Some(&packaged_members) {
        return failure(2, "xsht profile: checkout or package changed during compilation\n".into());
    }
    // 4. Run it under the sampler from the caller's working directory.
    let raw_path = temp.path().join("native-profile.json");
    let receipt_path = temp.path().join("receipt.jsonl");
    let rate_hz = std::env::var("XSH_PROFILE_RATE_HZ").ok().and_then(|value| value.parse::<u32>().ok()).filter(|rate| *rate > 0 && *rate <= 10_000).unwrap_or(100);
    // A program that keeps its own phase marks (xld writes them under `XLD_TIMING`) writes them
    // into a private file, or the caller's chosen one, read back after the run so the report's
    // phases match its marks. Programs that do not read the variable ignore it.
    let timing_path = std::env::var_os("XLD_TIMING").map(PathBuf::from).filter(|path| !path.as_os_str().is_empty()).unwrap_or_else(|| temp.path().join("timing.tsv"));
    let mut run = Command::new(&binary);
    run.args(&options.args)
        .env("XSH_NATIVE_PROFILE", &raw_path)
        .env("XSH_NATIVE_PROFILE_MODE", mode)
        .env("XSH_NATIVE_PROFILE_HZ", rate_hz.to_string())
        .env("XSH_PREPARED_CACHE_RECEIPT", &receipt_path)
        .env("XLD_TIMING", &timing_path);
    let started = Instant::now();
    let ran = match capture_command(&mut run, stage_receipt.as_ref(), "execute") {
        Ok(output) => output,
        Err(error) => return failure(2, format!("xsht profile: cannot run {}: {error}\n", binary.display())),
    };
    let wall_ns = started.elapsed().as_nanos().try_into().unwrap_or(u64::MAX);
    if xsh::process::cancellation_requested_signal().is_some() {
        return super::super::cancellation_output().unwrap_or_else(|| failure(1, "xsht profile: interrupted\n".into()));
    }
    let status = ran.status.code().and_then(|code| u8::try_from(code).ok()).unwrap_or(1);
    let raw_text = match fs::read_to_string(&raw_path) {
        Ok(text) => text,
        // A program that failed before running (a check error, for instance) leaves the user's
        // own diagnostics alone; a successful run never writes a profile only if the sampler
        // failed to start on this target.
        Err(_) if status != 0 => {
            return super::CliOutput { status, stdout: ran.stdout, stderr: ran.stderr, trace_text: String::new(), syscall_summary: None };
        }
        Err(error) => {
            return failure(2, format!("xsht profile: the sampled program wrote no native profile: {error}\n"));
        }
    };
    let raw: NativeProfile = match deser_json::from_str(&raw_text) {
        Ok(raw) => raw,
        Err(error) => return failure(2, format!("xsht profile: cannot read the native profile: {error}\n")),
    };
    if raw.format != "xsht-native-profile/1" {
        return failure(2, format!("xsht profile: unsupported native profile format `{}`\n", raw.format));
    }
    if raw.mode != mode {
        return failure(2, format!("xsht profile: the native profile was written for `{}` mode, not `{mode}`\n", raw.mode));
    }
    if fingerprint(&binary).ok().as_ref() != Some(&binary_identity)
        || fingerprint(&translator).ok().as_ref() != Some(&translator_identity)
        || package_members(&package).ok().as_ref() != Some(&packaged_members)
        || clean_revision(&root) != revision
    {
        return observed_failure(ran, "compiler, executable, package or checkout changed during sampling");
    }
    let Some(identity) = raw.identity.as_ref() else {
        return observed_failure(ran, "sampled runtime did not report its observed source and executable identity");
    };
    let embedded_sources = packaged_members.iter().find(|member| member.name == "sources").expect("verified sources");
    let linux_executable_verified = match verify_runtime_identity(identity, &embedded_sources.sha256, revision.as_deref(), binary_identity.identity, cfg!(target_os = "linux")) {
        Ok(verified) => verified,
        Err(error) => return observed_failure(ran, error),
    };
    let provenance = ProfileProvenance {
        source_bundle_kind: "embedded-source-map",
        source_bundle_sha256: identity.source_bundle_sha256.clone(),
        runtime_source_revision: identity.runtime_source_revision.clone(),
        runtime_binary_sha256: Some(binary_identity.sha256),
        linux_executable_verified,
        native: Some(NativeProvenance { clean_checkout_revision: revision, translator_sha256: translator_identity.sha256, package_members: packaged_members }),
    };
    let sample_accounting = match account_samples(&raw, rate_hz) {
        Ok(accounting) => accounting,
        Err(error) => return failure(2, format!("xsht profile: {error}\n")),
    };
    let phases = read_receipt_phases(&receipt_path);
    let timing_phases = read_timing_phases(&timing_path);
    let mut source_cache: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    let period_ns = 1_000_000_000u64 / u64::from(raw.rate_hz);

    let functions_by_index: HashMap<u32, &NativeFunction> = raw.functions.iter().map(|function| (function.index, function)).collect();
    let allocations_by_index: HashMap<u32, &super::NativeFunctionAllocation> = raw.allocations.by_function.iter().map(|alloc| (alloc.index, alloc)).collect();
    let cow_by_index: HashMap<u32, &super::NativeFunctionCow> = raw.cow.by_function.iter().map(|cow| (cow.index, cow)).collect();

    // Samples: the leaf is the compiled function the thread was in; the frames are the unwound
    // call stack, innermost first. Inclusive time counts every XSH function on the stack.
    let mut exclusive_samples: BTreeMap<u32, u64> = BTreeMap::new();
    let mut inclusive_samples: BTreeMap<u32, u64> = BTreeMap::new();
    let mut edge_samples: BTreeMap<(u32, u32), u64> = BTreeMap::new();
    let mut hot_stack: Option<&super::NativeStack> = None;
    for stack in &raw.stacks {
        let mut chain: Vec<u32> = Vec::new();
        if let Some(leaf) = stack.leaf.as_deref().and_then(parse_xsh_token) {
            chain.push(leaf);
        }
        for frame in &stack.frames {
            if let Some(index) = parse_xsh_token(frame) {
                if chain.last() != Some(&index) {
                    chain.push(index);
                }
            }
        }
        if let Some(&leaf) = chain.first() {
            *exclusive_samples.entry(leaf).or_default() += stack.count;
        }
        let mut seen = std::collections::BTreeSet::new();
        for &index in &chain {
            if seen.insert(index) {
                *inclusive_samples.entry(index).or_default() += stack.count;
            }
        }
        for pair in chain.windows(2) {
            *edge_samples.entry((pair[1], pair[0])).or_default() += stack.count;
        }
        if hot_stack.is_none_or(|hot| stack.count > hot.count) {
            hot_stack = Some(stack);
        }
    }

    let mut sites: Vec<Site> = Vec::new();
    let mut site_of: HashMap<u32, u32> = HashMap::new();
    for function in &raw.functions {
        let Some(kind) = FunctionKind::parse(&function.kind) else {
            return failure(2, format!("xsht profile: unknown function kind `{}` in the native profile\n", function.kind));
        };
        let exclusive = exclusive_samples.get(&function.index).copied().unwrap_or(0);
        let inclusive = inclusive_samples.get(&function.index).copied().unwrap_or(0);
        let allocation = allocations_by_index.get(&function.index);
        let cow = cow_by_index.get(&function.index);
        let alloc_count = allocation.map_or(0, |allocation| allocation.alloc_count);
        let alloc_bytes = allocation.map_or(0, |allocation| allocation.alloc_bytes);
        let cow_events = cow.map_or(0, |cow| cow.events);
        if exclusive == 0 && inclusive == 0 && function.calls == 0 && alloc_count == 0 && cow_events == 0 {
            continue;
        }
        let definition_span = (function.has_definition && !function.file.is_empty())
            .then(|| Location { file: function.file.clone(), start: function.start, end: function.end });
        site_of.insert(function.index, sites.len() as u32);
        sites.push(Site {
            kind: kind.name().to_string(),
            name: function.name.clone(),
            file: function.file.clone(),
            line: function.line,
            definition_span,
            call_site_span: None,
            calls: function.calls,
            scalar_plan_calls: 0,
            inclusive_ns: inclusive.saturating_mul(period_ns),
            exclusive_ns: exclusive.saturating_mul(period_ns),
            blocked_ns: 0,
            alloc_count,
            alloc_bytes,
            samples: Some(exclusive),
            inclusive_samples: Some(inclusive),
        });
    }
    let mut edges: Vec<Edge> = edge_samples.into_iter().filter_map(|((caller, callee), calls)| {
        Some(Edge { caller: *site_of.get(&caller)?, callee: *site_of.get(&callee)?, calls })
    }).collect();
    edges.sort_by_key(|edge| (edge.caller, edge.callee));

    let mut hot_chain: Vec<u32> = Vec::new();
    if let Some(stack) = hot_stack {
        if let Some(leaf) = stack.leaf.as_deref().and_then(parse_xsh_token) {
            hot_chain.push(leaf);
        }
        for frame in &stack.frames {
            if let Some(index) = parse_xsh_token(frame) {
                if hot_chain.last() != Some(&index) {
                    hot_chain.push(index);
                }
            }
        }
    }
    let hot_inclusive = hot_stack.map_or(0u64, |stack| stack.count.saturating_mul(period_ns));
    let mut critical_path: Vec<CriticalSite<'_>> = Vec::new();
    for index in hot_chain.iter().rev() {
        if let Some(&site_index) = site_of.get(index) {
            let site = &sites[site_index as usize];
            critical_path.push(CriticalSite { name: Cow::Borrowed(&site.name), kind: &site.kind, file: &site.file, line: site.line, inclusive_ns: hot_inclusive });
        }
    }

    // Allocations and copy-on-write events per site.
    let mut allocation_sites = Vec::new();
    let mut cow_sites = Vec::new();
    for function in &raw.functions {
        if let Some(allocation) = allocations_by_index.get(&function.index)
            && (allocation.alloc_count > 0 || allocation.alloc_bytes > 0 || allocation.peak_bytes > 0)
        {
            allocation_sites.push(AllocationSiteReport {
                name: function.name.clone(),
                file: function.file.clone(),
                line: function.line,
                alloc_count: allocation.alloc_count,
                alloc_bytes: allocation.alloc_bytes,
                live_bytes: allocation.live_bytes,
                peak_live_bytes: allocation.peak_bytes,
            });
        }
        if let Some(cow) = cow_by_index.get(&function.index)
            && cow.events > 0
        {
            cow_sites.push(CowSiteReport { name: function.name.clone(), file: function.file.clone(), line: function.line, events: cow.events, items: cow.items, bytes: cow.bytes });
        }
    }
    allocation_sites.sort_by_key(|site| std::cmp::Reverse(site.alloc_bytes));
    cow_sites.sort_by_key(|site| std::cmp::Reverse(site.bytes));

    let mut native_calls = 0u64;
    let mut native_ns = 0u64;
    let mut interpreted_calls = 0u64;
    let mut interpreted_ns = 0u64;
    let mut boundary_sites = Vec::new();
    for boundary in &raw.boundaries {
        let Some(kind) = BoundaryKind::parse(&boundary.kind) else {
            return failure(2, format!("xsht profile: unknown boundary kind `{}` in the native profile\n", boundary.kind));
        };
        match kind {
            BoundaryKind::Native => {
                native_calls = native_calls.saturating_add(boundary.calls);
                native_ns = native_ns.saturating_add(boundary.ns);
            }
            BoundaryKind::Interpreted => {
                interpreted_calls = interpreted_calls.saturating_add(boundary.calls);
                interpreted_ns = interpreted_ns.saturating_add(boundary.ns);
            }
        }
        let name = match functions_by_index.get(&boundary.function) {
            Some(function) => function.name.clone(),
            None => format!("function {}", boundary.function),
        };
        boundary_sites.push(BoundarySiteReport {
            kind: kind.name(),
            name,
            file: boundary.file.clone(),
            line: source_line(&mut source_cache, &boundary.file, boundary.start as usize),
            call_site_span: (!boundary.file.is_empty()).then(|| Location { file: boundary.file.clone(), start: boundary.start as usize, end: boundary.end as usize }),
            calls: boundary.calls,
            ns: boundary.ns,
        });
    }
    boundary_sites.sort_by_key(|site| std::cmp::Reverse(site.ns));

    let compiled_functions = raw.functions.iter().filter(|function| function.compiled).count();
    let interpreted_functions = raw.functions.len().saturating_sub(compiled_functions);
    let complete = raw.dropped == 0 && raw.samples > 0;
    let execution = ExecutionReport {
        mode,
        compiled_functions,
        interpreted_functions,
        rate_hz: raw.rate_hz,
        samples: raw.samples,
        dropped: raw.dropped,
        sample_clock: SAMPLE_CLOCK,
        sample_accounting,
        wall_ns,
        boundary: BoundaryReport { native_calls, native_ns, interpreted_calls, interpreted_ns, sites: boundary_sites },
        prepared_cache_phases: phases,
        timing_phases,
    };
    let allocations = AllocationReport {
        total_count: raw.allocations.alloc_count,
        total_bytes: raw.allocations.alloc_bytes,
        live_bytes: raw.allocations.live_bytes,
        peak_live_bytes: raw.allocations.peak_live_bytes,
        sites: allocation_sites,
    };
    let mut cow_kinds = Vec::with_capacity(raw.cow.by_kind.len());
    for kind in &raw.cow.by_kind {
        let Some(parsed) = NativeCowKind::parse(&kind.kind) else {
            return failure(2, format!("xsht profile: unknown copy kind `{}` in the native profile\n", kind.kind));
        };
        cow_kinds.push(CowKindReport { kind: parsed.name(), events: kind.events, items: kind.items, bytes: kind.bytes });
    }
    let cow = CowReport {
        events: raw.cow.events,
        items: raw.cow.items,
        bytes: raw.cow.bytes,
        kinds: cow_kinds,
        sites: cow_sites,
    };
    let report = Report {
        complete,
        execution_status: status,
        format: PROFILE_FORMAT,
        completeness: Completeness {
            mode: "sampling",
            overhead_ns_per_hook: 0,
            dropped: raw.dropped,
            omitted_path_calls: 0,
            blocked_time_rule: "Signals sample wall-clock time; blocked time is not separated and is charged to whichever function was running.",
            opaque_regions: Vec::new(),
        },
        sites: &sites,
        edges,
        stages: Vec::<Stage>::new(),
        critical_path,
        critical_path_kind: "sample-hot-stack",
        unobserved: vec![
            "runtime time outside any XSH function",
            "worker threads other than the evaluating thread",
            "inlined XSH functions are missing from unwound stack frames, though call counts and leaf attribution keep them",
            "cross-thread frees debit the freeing thread's current function",
        ],
        provenance: Some(provenance),
        execution: Some(execution),
        allocations: Some(allocations),
        cow: Some(cow),
    };
    let mut stderr = ran.stderr;
    if let Some(path) = options.json.as_deref() {
        if let Err(error) = write_json_report(path, &report) {
            return super::CliOutput { status: 4, stdout: ran.stdout, stderr: super::text_bytes(format!("{}xsht profile: failed to write '{path}': {error}\n", String::from_utf8_lossy(&stderr))), trace_text: String::new(), syscall_summary: None };
        }
    }
    if let Some(path) = options.folded.as_deref() {
        let result = write_folded(path, &raw, &functions_by_index, period_ns);
        if let Err(error) = result {
            super::push_text(&mut stderr, &format!("xsht profile: failed to write '{path}': {error}\n"));
            return super::CliOutput { status: 4, stdout: ran.stdout, stderr, trace_text: String::new(), syscall_summary: None };
        }
    }
    if options.quiet {
        return super::CliOutput { status, stdout: ran.stdout, stderr, trace_text: String::new(), syscall_summary: None };
    }
    let mut stdout = ran.stdout;
    super::push_text(&mut stdout, &format!("profile: mode: {mode} ({compiled_functions} compiled, {interpreted_functions} interpreted functions)\n"));
    super::push_text(&mut stdout, &format!("profile: elapsed samples: {} at {} Hz, dropped {}, wall {}\n", raw.samples, raw.rate_hz, raw.dropped, seconds(wall_ns)));
    super::push_text(&mut stdout, &format!("profile: sample accounting: direct leaf {}, frame fallback {}, unattributed {}, unresolved frames {}\n", sample_accounting.direct_leaf_samples, sample_accounting.frame_fallback_samples, sample_accounting.unattributed_samples, sample_accounting.unresolved_frame_samples));
    super::push_text(&mut stdout, &format!("profile: complete: {complete}\n"));
    super::push_text(&mut stdout, "profile: estimated elapsed ns  samples  calls  site\n");
    let mut ranked: Vec<&Site> = sites.iter().collect();
    ranked.sort_by_key(|site| std::cmp::Reverse(site.exclusive_ns));
    for site in ranked.iter().take(20) {
        super::push_text(&mut stdout, &format!("{:>20} {:>6} {:>6}  {} {}:{}\n", site.exclusive_ns, site.samples.unwrap_or(0), site.calls, site.name, site.file, site.line));
    }
    if let Some(allocations) = report.allocations.as_ref() {
        super::push_text(&mut stdout, &format!(
            "profile: allocations: {} events  {} bytes  peak live {} bytes\n",
            allocations.total_count, allocations.total_bytes, allocations.peak_live_bytes,
        ));
        super::push_text(&mut stdout, "profile: allocation bytes  count  peak  site\n");
        for site in allocations.sites.iter().take(10) {
            super::push_text(&mut stdout, &format!("{:>20} {:>8} {:>8}  {} {}:{}\n", site.alloc_bytes, site.alloc_count, site.peak_live_bytes, site.name, site.file, site.line));
        }
    }
    if let Some(cow) = report.cow.as_ref() {
        super::push_text(&mut stdout, &format!("profile: cow: {} events  {} items  {} bytes\n", cow.events, cow.items, cow.bytes));
        for kind in cow.kinds.iter().filter(|kind| kind.events > 0) {
            super::push_text(&mut stdout, &format!("profile: cow kind {}: {} events  {} items  {} bytes\n", kind.kind, kind.events, kind.items, kind.bytes));
        }
        super::push_text(&mut stdout, "profile: cow bytes  events  site\n");
        for site in cow.sites.iter().take(10) {
            super::push_text(&mut stdout, &format!("{:>20} {:>8}  {} {}:{}\n", site.bytes, site.events, site.name, site.file, site.line));
        }
    }
    if let Some(execution) = report.execution.as_ref() {
        let boundary = &execution.boundary;
        super::push_text(&mut stdout, &format!(
            "profile: boundary: interpreted calls={} ns={}, native calls={} ns={}\n",
            boundary.interpreted_calls, boundary.interpreted_ns, boundary.native_calls, boundary.native_ns,
        ));
        super::push_text(&mut stdout, "profile: boundary ns  calls  kind  callee  call site\n");
        for site in boundary.sites.iter().take(16) {
            super::push_text(&mut stdout, &format!("{:>20} {:>6}  {}  {}  {}:{}\n", site.ns, site.calls, site.kind, site.name, site.file, site.line));
        }
        if let Some(phases) = execution.timing_phases.as_ref() {
            super::push_text(&mut stdout, "profile: phases (program timing marks)\n");
            for phase in phases {
                super::push_text(&mut stdout, &format!("profile: phase {}: wall {:.1} ms  cpu ticks {}  rss {} kB  hwm {} kB\n", phase.name, phase.wall_ns as f64 / 1_000_000.0, phase.cpu_ticks, phase.rss_kb, phase.hwm_kb));
            }
        }
    }
    super::CliOutput { status, stdout, stderr, trace_text: String::new(), syscall_summary: None }
}

fn seconds(ns: u64) -> String {
    format!("{:.2}s", ns as f64 / 1_000_000_000.0)
}

fn write_folded(path: &str, raw: &NativeProfile, functions: &HashMap<u32, &NativeFunction>, period_ns: u64) -> std::io::Result<()> {
    use std::io::Write;
    let file = fs::File::create(path)?;
    let mut writer = std::io::BufWriter::new(file);
    let name_of = |index: u32| functions.get(&index).map(|function| function.name.replace(';', "_")).unwrap_or_else(|| format!("function-{index}"));
    for stack in &raw.stacks {
        // Innermost first: the attributed compiled function, then the unwound stack.
        let mut names: Vec<String> = Vec::new();
        if let Some(leaf) = stack.leaf.as_deref().and_then(parse_xsh_token) {
            names.push(name_of(leaf));
        }
        for frame in &stack.frames {
            let name = match parse_xsh_token(frame) {
                Some(index) => name_of(index),
                None => match frame.split_once(':') {
                    Some((_, name)) => name.replace(';', "_"),
                    None => frame.replace(';', "_"),
                },
            };
            if names.last() != Some(&name) {
                names.push(name);
            }
        }
        if names.is_empty() {
            continue;
        }
        names.reverse();
        let weight = stack.count.saturating_mul(period_ns).max(1);
        writeln!(writer, "{} {}", names.join(";"), weight)?;
    }
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{NativeAllocations, NativeBoundary, NativeCow, NativeFunction, NativeFunctionAllocation, NativeKindCow, NativeProfile, NativeStack};
    use std::fs;

    fn sample_profile() -> NativeProfile {
        NativeProfile {
            format: "xsht-native-profile/1".into(),
            mode: "hybrid".into(),
            rate_hz: 100,
            samples: 4,
            dropped: 0,
            identity: None,
            functions: vec![
                NativeFunction { index: 0, name: "version/assign.xsh.assign".into(), file: "src/version/assign.xsh".into(), line: 3, start: 10, end: 200, kind: "proc".into(), has_definition: true, compiled: true, calls: 12 },
                NativeFunction { index: 1, name: "reloc/apply.xsh.relocated".into(), file: "src/reloc/apply.xsh".into(), line: 9, start: 300, end: 500, kind: "pure".into(), has_definition: true, compiled: true, calls: 7 },
                NativeFunction { index: 2, name: "codec/inflate.xsh.decode".into(), file: "src/codec/inflate.xsh".into(), line: 4, start: 600, end: 700, kind: "pure".into(), has_definition: true, compiled: false, calls: 2 },
            ],
            stacks: vec![
                NativeStack { leaf: Some("xsh:0".into()), frames: vec!["helper:Runtime::list_store".into(), "xsh:0".into(), "xsh:1".into()], count: 3 },
                NativeStack { leaf: Some("xsh:2".into()), frames: vec!["helper:eval::eval_indexed_boundary".into(), "helper:Runtime::call_interpreted".into(), "xsh:0".into()], count: 1 },
            ],
            allocations: NativeAllocations {
                alloc_count: 9,
                alloc_bytes: 900,
                live_bytes: 300,
                peak_live_bytes: 600,
                by_function: vec![
                    NativeFunctionAllocation { index: 0, alloc_count: 8, alloc_bytes: 800, live_bytes: 200, peak_bytes: 500 },
                    NativeFunctionAllocation { index: 1, alloc_count: 1, alloc_bytes: 100, live_bytes: 100, peak_bytes: 100 },
                ],
            },
            cow: NativeCow {
                events: 2,
                items: 8,
                bytes: 128,
                by_kind: vec![NativeKindCow { kind: "list-copy-on-write".into(), events: 2, items: 8, bytes: 128 }],
                by_function: vec![super::super::NativeFunctionCow { index: 0, events: 2, items: 8, bytes: 128 }],
            },
            boundaries: vec![NativeBoundary { kind: "interpreted".into(), function: 2, file: "src/version/assign.xsh".into(), start: 50, end: 60, calls: 4, ns: 5000 }],
        }
    }

    #[test]
    fn sample_tokens_map_to_xsh_function_indices() {
        assert_eq!(parse_xsh_token("xsh:693"), Some(693));
        assert_eq!(parse_xsh_token("helper:Runtime::list_store"), None);
        assert_eq!(parse_xsh_token("lib:memcpy"), None);
    }

    #[test]
    fn timing_marks_are_deltas_between_consecutive_phases() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("timing.tsv");
        fs::write(&path, "PHASE\tenter\t1000\t1\t100\t100\nPHASE\tload\t4000\t4\t110\t120\nPHASE\tselect\t10000\t7\t130\t150\n").unwrap();
        let phases = read_timing_phases(&path).expect("phases");
        assert_eq!(phases.len(), 2);
        assert_eq!(phases[0].name, "load");
        assert_eq!(phases[0].wall_ns, 3000);
        assert_eq!(phases[0].cpu_ticks, 3);
        assert_eq!(phases[0].rss_kb, 110);
        assert_eq!(phases[0].hwm_kb, 120);
        assert_eq!(phases[1].name, "select");
        assert_eq!(phases[1].wall_ns, 6000);
        assert_eq!(phases[1].cpu_ticks, 3);
        assert!(read_timing_phases(temp.path()).is_none());
    }

    #[test]
    fn call_site_lines_count_newlines_before_the_offset() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("source.xsh");
        fs::write(&path, "line one\nline two\nline three\n").unwrap();
        let name = path.to_string_lossy().into_owned();
        let mut cache = HashMap::new();
        assert_eq!(source_line(&mut cache, &name, 0), 1);
        assert_eq!(source_line(&mut cache, &name, 8), 1);
        assert_eq!(source_line(&mut cache, &name, 9), 2);
        assert_eq!(source_line(&mut cache, &name, 18), 3);
        assert_eq!(source_line(&mut cache, "missing.xsh", 10), 0);
    }

    #[test]
    fn receipt_phases_parse_from_the_last_line() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("receipt.jsonl");
        fs::write(&path, "{\"phases\":{\"decode\":{\"count\":1,\"ns\":10}}}\n{\"phases\":{\"decode\":{\"count\":2,\"ns\":20},\"full\":{\"count\":1,\"ns\":5}}}\n").unwrap();
        let phases = read_receipt_phases(&path).expect("phases");
        assert_eq!(phases.len(), 2);
        assert_eq!(phases.iter().find(|phase| phase.name == "decode").unwrap().ns, 20);
        assert_eq!(phases.iter().find(|phase| phase.name == "full").unwrap().count, 1);
    }

    #[test]
    fn native_report_shape_matches_the_unified_format() {
        let profile = sample_profile();
        let text = deser_json::to_string(&profile).expect("raw profile encodes");
        let report: NativeProfile = deser_json::from_str(&text).expect("raw profile decodes");
        assert_eq!(report.stacks[0].leaf.as_deref(), Some("xsh:0"));
        assert!(!report.functions[2].compiled);
    }
    #[test]
    fn native_sample_accounting_reconciles_direct_fallback_unknown_and_dropped() {
        let mut profile = sample_profile();
        let all_direct = account_samples(&profile, 100).unwrap();
        assert_eq!(all_direct.direct_leaf_samples, 4);
        assert_eq!(all_direct.recorded(), Some(4));
        profile.stacks.push(NativeStack { leaf: None, frames: vec!["unknown:1".into(), "xsh:1".into()], count: 2 });
        profile.stacks.push(NativeStack { leaf: None, frames: vec!["unknown:2".into()], count: 1 });
        profile.samples = 7;
        profile.dropped = 1;
        let accounting = account_samples(&profile, 100).unwrap();
        assert_eq!(accounting, SampleAccounting { direct_leaf_samples: 4, frame_fallback_samples: 2, unattributed_samples: 1, unresolved_frame_samples: 3 });
        assert_eq!(accounting.recorded(), Some(profile.samples));
        assert_eq!(accounting.attributed(), Some(6));
    }

    #[test]
    fn native_sample_accounting_rejects_wrong_rate_missing_counts_and_unknown_indices() {
        let mut profile = sample_profile();
        assert!(account_samples(&profile, 200).is_err());
        profile.samples += 1;
        assert!(account_samples(&profile, 100).is_err());
        profile.samples -= 1;
        profile.stacks[0].frames.push("xsh:99".into());
        assert!(account_samples(&profile, 100).is_err());
        profile.stacks[0].frames.pop();
        profile.stacks[0].leaf = Some("xsh:99".into());
        assert!(account_samples(&profile, 100).is_err());
        profile.stacks[0].leaf = Some("xsh:0".into());
        profile.functions[1].index = 0;
        assert!(account_samples(&profile, 100).is_err());
        profile.functions[1].index = 1;
        profile.stacks[0].count = 0;
        assert!(account_samples(&profile, 100).is_err());
        profile.stacks[0].count = u64::MAX;
        assert!(account_samples(&profile, 100).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn stage_receipt_keeps_actual_child_output_and_refuses_stale_logs() {
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("stages");
        let receipt = StageReceipt::create(directory.clone()).unwrap();
        let output = capture_command(Command::new("printf").args(["%s", "profile"]), Some(&receipt), "native-lex").unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"profile");
        assert_eq!(fs::read(directory.join("native-lex.stdout")).unwrap(), output.stdout);
        let output = capture_command(Command::new("ls").arg(temp.path().join("missing")), Some(&receipt), "package").unwrap();
        assert!(!output.status.success());
        assert!(!output.stderr.is_empty());
        assert_eq!(fs::read(directory.join("package.stderr")).unwrap(), output.stderr);
        assert!(StageReceipt::create(directory.clone()).is_err());
        assert!(capture_command(&mut Command::new("false"), Some(&receipt), "package").is_err());
        assert!(capture_command(&mut Command::new(temp.path().join("missing-command")), Some(&receipt), "execute").is_err());
        let journal = fs::read_to_string(directory.join("stages.tsv")).unwrap();
        let rows: Vec<_> = journal.lines().collect();
        assert_eq!(rows[0], "xsht-native-profile-stages/1");
        assert_eq!(rows.len(), 7);
        assert!(rows[1].starts_with("native-lex\tbegin\t"));
        assert!(rows[2].starts_with("native-lex\tend\t") && rows[2].ends_with("\t0"));
        assert!(rows[3].starts_with("package\tbegin\t"));
        assert!(rows[4].starts_with("package\tend\t"));
        assert!(rows[5].starts_with("execute\tbegin\t"));
        assert!(rows[6].starts_with("execute\tspawn-error\t"));
        assert_eq!(capture_command(Command::new("printf").args(["%s", "profile"]), None, "ignored").unwrap().stdout, b"profile");
    }

    #[test]
    fn profile_builds_share_profile_and_flags() {
        let translator = profiling_build_args("native-lex");
        let executable = profiling_build_args("native-program");
        assert_eq!(&translator[..7], &["--profile", "profiling", "-p", "xsh", "--features", "native-lex", "--bin"]);
        assert_eq!(&translator[..7], &executable[..7]);
        assert_eq!(translator[7], "native-lex");
        assert_eq!(executable[7], "native-program");
        assert_eq!(profiling_rustflags(None, false).unwrap(), "-C force-frame-pointers=yes");
        assert_eq!(profiling_rustflags(Some("  "), false).unwrap(), "-C force-frame-pointers=yes");
        assert_eq!(profiling_rustflags(Some("-C target-feature=+crt-static"), false).unwrap(), "-C target-feature=+crt-static -C force-frame-pointers=yes");
        assert!(profiling_rustflags(None, true).is_err());
        assert!(profiling_rustflags(Some("-C target-feature=+crt-static"), true).is_err());

        let flags = profiling_rustflags(Some("-C target-feature=+crt-static"), false).unwrap();
        let root = Path::new("/source");
        let target = Path::new("/target");
        let package = Path::new("/package");
        let translator = profiling_build_command("cargo", root, target, &flags, None, Some("revision"), "native-lex");
        let executable = profiling_build_command("cargo", root, target, &flags, Some(package), Some("revision"), "native-program");
        let command_args = |command: &Command| command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let command_env = |command: &Command| command.get_envs().map(|(key, value)| (key.to_string_lossy().into_owned(), value.map(|v| v.to_string_lossy().into_owned()))).collect::<std::collections::BTreeMap<_, _>>();
        let ta = command_args(&translator);
        let ea = command_args(&executable);
        assert_eq!(ta, ["build", "--locked", "--target-dir", "/target", "--profile", "profiling", "-p", "xsh", "--features", "native-lex", "--bin", "native-lex", "--message-format=json-render-diagnostics"]);
        assert_eq!(&ta[..11], &ea[..11]);
        assert_eq!(ea[11], "native-program");
        assert_eq!(ta[12], ea[12]);
        let mut te = command_env(&translator);
        let mut ee = command_env(&executable);
        assert_eq!(te.get("RUSTFLAGS"), Some(&Some(flags)));
        assert_eq!(te.get("CARGO_ENCODED_RUSTFLAGS"), Some(&None));
        assert_eq!(te.remove("XSH_NATIVE_PROGRAM"), Some(None));
        assert_eq!(ee.remove("XSH_NATIVE_PROGRAM"), Some(Some("/package".to_string())));
        assert_eq!(te, ee);
    }

    #[test]
    fn cargo_artifact_selection_ignores_stale_files_and_refuses_ambiguous_or_foreign_artifacts() {
        let temp = tempfile::tempdir().expect("tempdir");
        let target = temp.path().join("target");
        let direct = target.join("profiling/native-lex");
        let built = target.join("x86_64-unknown-linux-musl/profiling/native-lex");
        let stale = target.join("x86_64-unknown-linux-musl/debug/native-lex");
        let wrong_profile = target.join("x86_64-unknown-linux-musl/verification/native-lex");
        let wrong_name = target.join("x86_64-unknown-linux-musl/profiling/native-program");
        let outside = temp.path().join("native-lex");
        for path in [&direct, &built, &stale, &wrong_profile, &wrong_name, &outside] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "fixture").unwrap();
        }
        let message = |path: &Path| format!(r#"{{"reason":"compiler-artifact","target":{{"name":"native-lex"}},"executable":{:?}}}"#, path.display().to_string());
        assert_eq!(built_executable(message(&built).as_bytes(), "native-lex", temp.path(), &target).unwrap(), built.canonicalize().unwrap());
        assert!(built_executable(format!("{}\n{}", message(&built), message(&direct)).as_bytes(), "native-lex", temp.path(), &target).is_err());
        assert!(built_executable(message(&stale).as_bytes(), "native-lex", temp.path(), &target).is_err());
        assert!(built_executable(message(&wrong_profile).as_bytes(), "native-lex", temp.path(), &target).is_err());
        assert!(built_executable(message(&wrong_name).as_bytes(), "native-lex", temp.path(), &target).is_err());
        assert_eq!(built_executable(message(&direct).as_bytes(), "native-lex", temp.path(), &target).unwrap(), direct.canonicalize().unwrap());
        assert!(built_executable(message(&outside).as_bytes(), "native-lex", temp.path(), &target).is_err());
        assert!(built_executable(b"", "native-lex", temp.path(), &target).is_err());
    }

    #[test]
    fn package_and_process_identity_checks_refuse_changed_sources_binaries_and_revision() {
        let temp = tempfile::tempdir().expect("tempdir");
        for name in ["image", "compiled.rs", "sources"] { fs::write(temp.path().join(name), name).unwrap(); }
        let members = package_members(temp.path()).unwrap();
        assert_eq!(members.iter().map(|member| member.name.as_str()).collect::<Vec<_>>(), ["compiled.rs", "image", "sources"]);
        let binary = fingerprint(&temp.path().join("compiled.rs")).unwrap();
        let mut identity = NativeProfileIdentity {
            source_bundle_sha256: members[2].sha256.clone(),
            runtime_source_revision: Some("revision".into()),
            linux_executable: Some(binary.identity),
        };
        assert!(verify_runtime_identity(&identity, &members[2].sha256, Some("revision"), binary.identity, true).unwrap());
        assert!(verify_runtime_identity(&identity, "different", Some("revision"), binary.identity, true).is_err());
        assert!(verify_runtime_identity(&identity, &members[2].sha256, None, binary.identity, true).is_err());
        identity.linux_executable = None;
        assert!(verify_runtime_identity(&identity, &members[2].sha256, Some("revision"), binary.identity, true).is_err());
        assert!(!verify_runtime_identity(&identity, &members[2].sha256, Some("revision"), binary.identity, false).unwrap());
        fs::write(temp.path().join("source"), "extra").unwrap();
        assert_ne!(package_members(temp.path()).unwrap(), members);
        fs::write(temp.path().join("compiled.rs"), "changed").unwrap();
        assert_ne!(fingerprint(&temp.path().join("compiled.rs")).unwrap(), binary);
    }

}
