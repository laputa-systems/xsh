//! Build one static program against an explicitly prebuilt native runtime.
//! Cargo builds that runtime outside this command; only the generated unit is
//! compiled here, and a verified unchanged output does not invoke rustc.

use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

type Outcome<T> = Result<T, String>;

fn describe(error: io::Error) -> String { error.to_string() }

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes { let _ = write!(output, "{byte:02x}"); }
    output
}

fn hash_file(path: &Path) -> Outcome<String> {
    let mut file = BufReader::new(fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?);
    let mut sha = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(describe)?;
        if count == 0 { break; }
        sha.update(&buffer[..count]);
    }
    Ok(hex(&sha.finalize()))
}

fn flag(name: &str) -> Outcome<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty()).ok_or_else(|| format!("{name} must name a pinned build input"))
}

fn input(tag: &str, value: &[u8], hash: &mut Sha256) {
    hash.update(tag.as_bytes());
    hash.update((value.len() as u64).to_le_bytes());
    hash.update(value);
}

fn prepare(script: &str, directory: &Path) -> Outcome<Vec<String>> {
    let xsh::native_lex::NativeSource { entry, sources, image, functions } =
        xsh::execution::script::on_preparation_stack(|| xsh::native_lex::prepare_script(script))?;
    let (source, coverage) = super::translate::translate_program(&functions)?;
    let mut source = format!("#![allow(unused, clippy::all, clippy::pedantic)]\n{source}\n");
    source.push_str("#[global_allocator]\nstatic ALLOCATOR: xsh::product_allocator::Allocator = xsh::product_allocator::Allocator;\n");
    source.push_str("const SOURCES: &[(u32, &str, &str)] = &[\n");
    for (id, name, text) in sources {
        let _ = writeln!(source, "    ({id}, {name:?}, {text:?}),");
    }
    source.push_str("];\n");
    let _ = writeln!(source,
        "fn main() -> std::process::ExitCode {{ xsh::native_lex::run_embedded({script:?}, {entry}, include_bytes!(\"program.image\"), SOURCES, Image::new, ENTRIES) }}");
    fs::write(directory.join("program.rs"), source).map_err(describe)?;
    fs::write(directory.join("program.image"), image).map_err(describe)?;
    Ok(coverage)
}

pub(super) fn emit(script: &str, directory: &Path) -> Outcome<()> {
    for line in prepare(script, directory)? { println!("{line}"); }
    Ok(())
}

/// The caller provisions the image and runtime from the fleet's pinned
/// Forge/musl toolchain; this compiler never silently builds or upgrades it.
struct Runtime {
    directory: PathBuf,
    revision: &'static str,
    target: &'static str,
    backend: PathBuf,
    rustc: OsString,
    identity: Vec<u8>,
    digest: String,
    artifacts: Artifacts,
}

fn native_target() -> Outcome<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH, cfg!(target_env = "musl")) {
        ("linux", "x86_64", true) => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64", true) => Ok("aarch64-unknown-linux-musl"),
        _ => Err("the native builder requires a pinned native Linux musl runtime".into()),
    }
}

#[derive(deser::Deserialize)]
struct BuildTarget { name: String, kind: Vec<String> }

#[derive(deser::Deserialize)]
struct BuildProfile { opt_level: String, debug_assertions: bool, test: bool }

#[derive(deser::Deserialize)]
struct CargoMessage {
    reason: String,
    target: Option<BuildTarget>,
    profile: Option<BuildProfile>,
    features: Option<Vec<String>>,
    filenames: Option<Vec<PathBuf>>,
    executable: Option<PathBuf>,
    linked_paths: Option<Vec<String>>,
    success: Option<bool>,
}

struct Artifacts {
    runtime: PathBuf,
    metadata: PathBuf,
    dependency: BTreeSet<PathBuf>,
    native: BTreeSet<PathBuf>,
}

impl Artifacts {
    fn read(directory: &Path, bytes: &str) -> Outcome<Self> {
        let mut runtime = None;
        let mut metadata = None;
        let mut dependency = BTreeSet::new();
        let mut native = BTreeSet::new();
        let mut builder = false;
        let mut interpreter = false;
        let mut finished = false;
        for line in bytes.lines().filter(|line| line.trim_start().starts_with('{')) {
            let message: CargoMessage = deser_json::from_str(line).map_err(|error| format!("invalid Cargo receipt: {error}"))?;
            if message.reason == "build-finished" { finished = message.success == Some(true); }
            if message.reason == "build-script-executed" {
                for path in message.linked_paths.unwrap_or_default() {
                    let path = Path::new(path.strip_prefix("native=").unwrap_or(&path));
                    if path.starts_with(directory) {
                        let path = path.canonicalize().map_err(describe)?;
                        if !path.starts_with(directory) { return Err("C search path escaped the pinned runtime".into()); }
                        native.insert(path);
                    }
                }
            }
            if message.reason != "compiler-artifact" { continue; }
            let Some(target) = message.target else { return Err("Cargo omitted artifact target".into()); };
            let sealed = message.profile.is_some_and(|profile| profile.opt_level == "2" && !profile.debug_assertions && !profile.test)
                && message.features.is_some_and(|features| features.iter().any(|feature| feature == "native-lex"));
            if matches!(target.name.as_str(), "native-lex" | "xsh") && target.kind.iter().any(|kind| kind == "bin") {
                if !sealed || message.executable.as_ref() != Some(&directory.join(&target.name)) {
                    return Err(format!("{} is not the pinned verification executable", target.name));
                }
                if target.name == "xsh" { interpreter = true; } else { builder = true; }
            }
            for path in message.filenames.unwrap_or_default() {
                if !path.starts_with(directory) { continue; }
                let extension = path.extension().and_then(|value| value.to_str());
                if !matches!(extension, Some("rlib" | "rmeta")) { continue; }
                let path = path.canonicalize().map_err(describe)?;
                if !path.starts_with(directory) { return Err("Rust artifact escaped the pinned runtime".into()); }
                dependency.insert(path.parent().ok_or("artifact has no parent")?.to_owned());
                if target.name != "xsh" || !target.kind.iter().any(|kind| kind == "lib") { continue; }
                if !sealed { return Err("xsh library was not built in the pinned verification profile".into()); }
                let entry = if extension == Some("rlib") { &mut runtime } else { &mut metadata };
                if entry.replace(path).is_some() { return Err("Cargo named multiple XSH libraries of one kind".into()); }
            }
        }
        if !finished || !builder || !interpreter { return Err("incomplete paired Cargo build receipt".into()); }
        let runtime = runtime.ok_or("Cargo did not report the prebuilt XSH rlib")?;
        let metadata = metadata.ok_or("Cargo did not report the matching XSH rmeta")?;
        if runtime.file_stem() != metadata.file_stem() { return Err("XSH rlib and rmeta are from different builds".into()); }
        Ok(Self { runtime, metadata, dependency, native })
    }
}

impl Runtime {
    fn current() -> Outcome<Self> {
        let directory = PathBuf::from(flag("XSH_NATIVE_RUNTIME")?).canonicalize().map_err(describe)?;
        let executable = std::env::current_exe().map_err(describe)?.canonicalize().map_err(describe)?;
        if executable != directory.join("native-lex") {
            return Err("the builder must be the native-lex executable of the pinned runtime".into());
        }
        let revision = option_env!("XSH_SOURCE_REVISION").filter(|revision| !revision.is_empty())
            .ok_or("build the runtime with its exact XSH_SOURCE_REVISION")?;
        if option_env!("XSH_SOURCE_DIRTY").is_some_and(|dirty| !dirty.is_empty()) {
            return Err("a dirty XSH runtime is not a pinned native build input".into());
        }
        let target = native_target()?;
        let manifest = fs::read_to_string(directory.join("native-cargo.jsonl"))
            .map_err(|error| format!("missing exact Cargo artifact evidence: {error}"))?;
        let artifacts = Artifacts::read(&directory, &manifest)?;
        let backend = PathBuf::from(flag("FORGE_BACKEND")?).canonicalize().map_err(describe)?;
        if !backend.is_absolute() || std::env::var("FORGE_NO_LLVM_FALLBACK").as_deref() != Ok("1") {
            return Err("native compilation requires pinned Forge without an LLVM fallback".into());
        }
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let version = Command::new(&rustc).arg("-vV").output().map_err(describe)?;
        if !version.status.success() { return Err("read the pinned rustc identity before native compilation".into()); }
        let mut hash = Sha256::new();
        input("revision", revision.as_bytes(), &mut hash);
        input("target", target.as_bytes(), &mut hash);
        input("rustc", &version.stdout, &mut hash);
        input("builder", hash_file(&executable)?.as_bytes(), &mut hash);
        input("interpreter", hash_file(&directory.join("xsh"))?.as_bytes(), &mut hash);
        input("cargo", manifest.as_bytes(), &mut hash);
        input("runtime", hash_file(&artifacts.runtime)?.as_bytes(), &mut hash);
        input("metadata", hash_file(&artifacts.metadata)?.as_bytes(), &mut hash);
        input("forge", hash_file(&backend)?.as_bytes(), &mut hash);
        let digest = hex(&hash.finalize());
        let identity = version.stdout;
        Ok(Self { directory, revision, target, backend, rustc, identity, digest, artifacts })
    }

    fn link(&self, source: &Path, output: &Path) -> Outcome<()> {
        let mut command = Command::new(&self.rustc);
        command.arg("--edition=2024").arg("--crate-name=xsh_native_program")
            .arg("--target").arg(self.target)
            .arg("-Z").arg(format!("codegen-backend={}", self.backend.display()))
            .args(["-C", "opt-level=2", "-C", "target-feature=+crt-static", "-C", "linker=rust-lld",
                "-C", "link-arg=--defsym=__isoc23_sscanf=sscanf", "-C", "link-arg=--defsym=__isoc23_strtol=strtol"])
            .arg("--extern").arg(format!("xsh={}", self.artifacts.runtime.display()))
            .arg("--extern").arg(format!("xsh={}", self.artifacts.metadata.display()));
        for directory in &self.artifacts.dependency {
            command.arg("-L").arg(format!("dependency={}", directory.display()));
        }
        for directory in &self.artifacts.native {
            command.arg("-L").arg(format!("native={}", directory.display()));
        }
        let result = command.arg(source).arg("-o").arg(output).status().map_err(describe)?;
        if result.success() { Ok(()) } else { Err(format!("the pinned native linker failed: {result}")) }
    }

    fn receipt(&self) -> String {
        format!("{revision}\n{target}\n{digest}\n{rustc}", revision=self.revision, target=self.target,
            digest=self.digest, rustc=String::from_utf8_lossy(&self.identity))
    }
}

pub(super) fn seal() -> Outcome<()> {
    let runtime = Runtime::current()?;
    let receipt = runtime.receipt();
    let mut staged = tempfile::NamedTempFile::new_in(&runtime.directory).map_err(describe)?;
    use std::io::Write;
    staged.write_all(receipt.as_bytes()).map_err(describe)?;
    staged.persist(runtime.directory.join("native-runtime.receipt")).map_err(|error| error.to_string())?;
    println!("native-runtime\t{}\t{}\t{}", runtime.revision, runtime.target, runtime.digest);
    Ok(())
}

pub(super) fn build(script: &str, output: &Path) -> Outcome<()> {
    let runtime = Runtime::current()?;
    let receipt = runtime.receipt();
    let pinned = fs::read_to_string(runtime.directory.join("native-runtime.receipt"))
        .map_err(|error| format!("the prebuilt native runtime has no receipt: {error}"))?;
    if receipt != pinned { return Err("the prebuilt runtime or pinned toolchain has changed; refuse to build".into()); }
    let parent = output.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    // Someone compiling a file a.xsh cannot accidentally publish over a.xsh,
    // even when the same source was named by a relative path or symlink.
    if output.canonicalize().is_ok_and(|path| Path::new(script).canonicalize().as_ref().is_ok_and(|script| *script == path)) {
        return Err("native output would overwrite the source program".into());
    }
    let basename = output.file_name().ok_or("native output must name an executable file")?;
    let mut receipt_name = basename.to_os_string();
    receipt_name.push(".native-receipt");
    let output_receipt = parent.join(receipt_name);
    let work = tempfile::tempdir_in(parent).map_err(describe)?;
    let proved = prepare(script, work.path())?;
    let mut hash = Sha256::new();
    input("runtime", receipt.as_bytes(), &mut hash);
    for name in ["program.rs", "program.image"] {
        input(name, hash_file(&work.path().join(name))?.as_bytes(), &mut hash);
    }
    let key = hex(&hash.finalize());
    let cached = match fs::symlink_metadata(&output_receipt) {
        Ok(metadata) if metadata.is_file() && metadata.len() == 130 => {
            Some(fs::read_to_string(&output_receipt).map_err(describe)?)
        }
        Ok(_) => return Err("refuse to overwrite an unrelated output receipt".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(describe(error)),
    };
    let hash_text = |text: &str| text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    let cached_entry = cached.as_deref().and_then(|receipt| receipt.strip_suffix('\n')?.split_once('\t'))
        .filter(|(key, digest)| hash_text(key) && hash_text(digest));
    if cached.is_some() && cached_entry.is_none() { return Err("invalid prior output receipt".into()); }
    let output_intact = match fs::symlink_metadata(output) {
        Ok(metadata) => {
            let owned = metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
                && cached_entry.is_some_and(|(_, digest)| hash_file(output).is_ok_and(|actual| actual == digest));
            if !owned { return Err("refuse to overwrite an output not attested by its native receipt".into()); }
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(describe(error)),
    };
    let intact = output_intact && cached_entry.is_some_and(|(cached, _)| cached == key);
    let outcome = if intact {
        "cache-hit"
    } else {
        let binary = work.path().join("program");
        runtime.link(&work.path().join("program.rs"), &binary)?;
        let digest = hash_file(&binary)?;
        let key_file = work.path().join("receipt");
        fs::write(&key_file, format!("{key}\t{digest}\n")).map_err(describe)?;
        // Publish last, from a private directory on the output filesystem.
        // A failed compile leaves the prior good binary and receipt alone.
        fs::rename(binary, output).map_err(describe)?;
        fs::rename(key_file, output_receipt).map_err(describe)?;
        "compiled"
    };
    println!("native-program\t{outcome}\t{key}\t{}\t{}", runtime.revision, runtime.target);
    for line in proved { println!("{line}"); }
    Ok(())
}
