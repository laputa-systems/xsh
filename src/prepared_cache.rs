use crate::loader::{EntryOperand, EntryProbes, EntryScope};
use crate::modules::bytes::hex_encode;
use crate::runtime::eval::{ImageProof, PreparedImageBytes, PreparedImageSelection, ProofPolicy, SourceDigests, source_digests};
use crate::source::{SourceId, SourceMap};
use crate::syntax::arena::{ArenaProgram, CliEntryProjection};
use rustix::fd::OwnedFd;
use rustix::fs::{AtFlags, FileType, Mode, OFlags};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::ffi::CString;
use std::fs::File;
use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::io::{Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub(crate) mod receipt;

use receipt::Proof;

pub(crate) const PREPARED_CACHE_ENV: &str = "XSH_PREPARED_CACHE";
/// `full` makes every hit run the full verifier, as any value but an empty one does.
pub(crate) const PREPARED_CACHE_VERIFY_ENV: &str = "XSH_PREPARED_CACHE_VERIFY";
/// `1` makes a hit check the proof it trusts or derives against the full verifier.
pub(crate) const PREPARED_CACHE_ORACLE_ENV: &str = "XSH_PREPARED_CACHE_ORACLE";

const ENTRY_MAGIC: &[u8; 8] = b"XSHPREP1";
const KEY_DOMAIN: &[u8] = b"xsh prepared entry v3\0";
const MODULE_KEY_DOMAIN: &[u8] = b"xsh prepared module closure v2\0";
const CACHE_SUBDIRECTORY: &str = "xsh/prepared";
const ENTRY_LIMIT_BYTES: u64 = 64 << 20;
const DIRECTORY_LIMIT_BYTES: u64 = 512 << 20;
const MODULE_TAG: &str = "module";
const UNIT_TAG: &str = "unit";
const PROOF_TAG_PREFIX: &str = "proof-";
const UNIT_KEY_DOMAIN: &[u8] = b"xsh prepared unit v2\0";
const ENTRY_SUFFIX: &str = ".xshprep";
const EXECUTABLE_SUFFIX: &str = ".xshexe";
const TEMPORARY_SUFFIX: &str = ".tmp";
const CHECKSUM_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EntryKind {
    Image(ImageKind),
    /// The proof section the first hit derived from the image of that kind.
    Proof(ImageKind),
    CliIndex,
    Manifest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ImageKind {
    Entry(PreparedImageSelection),
    Module,
    Unit,
}

impl EntryKind {
    fn file_tag(self) -> String {
        match self {
            Self::Image(ImageKind::Entry(PreparedImageSelection::WholeEntry)) => "whole".to_owned(),
            Self::Image(ImageKind::Entry(PreparedImageSelection::Command(None))) => "command-none".to_owned(),
            Self::Image(ImageKind::Entry(PreparedImageSelection::Command(Some(index)))) => format!("command-{index}"),
            Self::Image(ImageKind::Module) => MODULE_TAG.to_owned(),
            Self::Image(ImageKind::Unit) => UNIT_TAG.to_owned(),
            Self::Proof(image) => format!("{PROOF_TAG_PREFIX}{}", Self::Image(image).file_tag()),
            Self::Manifest => "manifest".to_owned(),
            Self::CliIndex => "cli".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Unread {
    Absent,
    Refused,
}

pub(crate) struct PreparedCache {
    directory: CacheDirectory,
    identity: Vec<u8>,
    proofs: Proofs,
}

/// Whether hits trust persisted proofs, and the executable fingerprint a
/// proof binds.
enum Proofs {
    Full,
    Trust { fingerprint: Fingerprint, oracle: bool },
}

enum Fingerprint {
    Executable,
    #[cfg(test)]
    Fixed([u8; 32]),
}

/// `home` is the user's home when `path` derives from `$HOME`; the cache never creates a missing home.
#[derive(Debug, Eq, PartialEq)]
struct CacheDirectory {
    path: PathBuf,
    home: Option<PathBuf>,
}

impl PreparedCache {
    pub(crate) fn from_env() -> Option<Self> {
        static IDENTITY: OnceLock<Option<Vec<u8>>> = OnceLock::new();
        let directory = cache_directory(std::env::var_os(PREPARED_CACHE_ENV).as_deref(), |name| std::env::var_os(name))?;
        let identity = IDENTITY.get_or_init(|| runtime_identity(&directory)).clone()?;
        let oracle = std::env::var_os(PREPARED_CACHE_ORACLE_ENV).is_some_and(|value| value == "1");
        let proofs = match std::env::var_os(PREPARED_CACHE_VERIFY_ENV) {
            Some(value) if !value.is_empty() => Proofs::Full,
            _ => Proofs::Trust { fingerprint: Fingerprint::Executable, oracle },
        };
        Some(Self { directory, identity, proofs })
    }

    #[cfg(test)]
    pub(crate) fn in_directory(directory: PathBuf) -> Self {
        Self { directory: CacheDirectory { path: directory, home: None }, identity: b"test".to_vec(), proofs: Proofs::Full }
    }

    /// Hits trust persisted proofs, each compared with the full verifier's.
    #[cfg(test)]
    pub(crate) fn proving_in_directory(directory: PathBuf) -> Self {
        Self { proofs: Proofs::Trust { fingerprint: Fingerprint::Fixed([7; 32]), oracle: true }, ..Self::in_directory(directory) }
    }

    pub(crate) fn manifest(&self, operand: &EntryOperand<'_>, roots: &[PathBuf], requested: EntryScope, sources: &SourceMap) -> Option<PreparedCacheEntry<'_>> {
        self.locator(b"xsh entry manifest v1\0", operand, roots, requested, None, sources)
    }

    pub(crate) fn module_manifest(&self, operand: &EntryOperand<'_>, roots: &[PathBuf], byte_script_arguments: bool, sources: &SourceMap) -> Option<PreparedCacheEntry<'_>> {
        self.locator(MODULE_KEY_DOMAIN, operand, roots, EntryScope::Complete, Some(byte_script_arguments), sources)
    }

    /// The entry of one module's unit, whose `key` already binds the unit's
    /// sources, their resolution and the program state its lowering read.
    pub(crate) fn unit_entry(&self, key: &[u8; 32]) -> PreparedCacheEntry<'_> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(UNIT_KEY_DOMAIN);
        hash_bytes(&mut hasher, &self.identity);
        hasher.update(key);
        PreparedCacheEntry { cache: self, key: *hasher.finalize().as_bytes(), digests: SourceDigests::new() }
    }

    fn locator(
        &self, domain: &[u8], operand: &EntryOperand<'_>, roots: &[PathBuf], requested: EntryScope,
        byte_script_arguments: Option<bool>, sources: &SourceMap,
    ) -> Option<PreparedCacheEntry<'_>> {
        let mut hasher = blake3::Hasher::new();
        let canonical = operand.cache_path()?;
        hasher.update(domain);
        hash_bytes(&mut hasher, &self.identity);
        hash_bytes(&mut hasher, operand.path.as_os_str().as_bytes());
        hash_bytes(&mut hasher, canonical.as_os_str().as_bytes());
        hash_bytes(&mut hasher, operand.importer.as_os_str().as_bytes());
        hash_module_roots(&mut hasher, operand, roots)?;
        let projection = match requested {
            EntryScope::Complete => [0, 0, 0, 0],
            EntryScope::Cli(CliEntryProjection::DeclaredHelp) => [1, 0, 0, 0],
            EntryScope::Cli(CliEntryProjection::Interface) => [2, 0, 0, 0],
            EntryScope::Cli(CliEntryProjection::Command(span)) => {
                [3, span.source_id.raw() as u64, span.start() as u64, span.end() as u64]
            }
        };
        for word in projection {
            hasher.update(&word.to_le_bytes());
        }
        if let Some(byte_script_arguments) = byte_script_arguments {
            hasher.update(&[u8::from(byte_script_arguments)]);
        }
        let digests = source_digests(sources);
        hash_sources(&mut hasher, &digests);
        Some(PreparedCacheEntry { cache: self, key: *hasher.finalize().as_bytes(), digests })
    }

    /// How a hit may verify a stored image: trusting a proof bound to the
    /// executable's fingerprint unless `XSH_PREPARED_CACHE_VERIFY` is set or
    /// the fingerprint is unavailable.
    pub(crate) fn proof_policy(&self) -> ProofPolicy<'_> {
        let Proofs::Trust { fingerprint, oracle } = &self.proofs else { return ProofPolicy::Full };
        let executable = match fingerprint {
            Fingerprint::Executable => {
                static EXECUTABLE: OnceLock<Option<[u8; 32]>> = OnceLock::new();
                EXECUTABLE.get_or_init(|| executable_fingerprint(&self.directory)).as_ref()
            }
            #[cfg(test)]
            Fingerprint::Fixed(fingerprint) => Some(fingerprint),
        };
        executable.map_or(ProofPolicy::Full, |executable| ProofPolicy::Trust { executable, oracle: *oracle })
    }

    fn open_directory(&self) -> Option<OwnedFd> {
        open_private_directory(&self.directory.path)
    }

    fn create_directory(&self) -> Option<OwnedFd> {
        create_private_directory(&self.directory)
    }
}

fn open_private_directory(path: &Path) -> Option<OwnedFd> {
    let leaf = path.components().collect::<PathBuf>();
    if !matches!(leaf.components().next_back(), Some(Component::Normal(_))) {
        return None;
    }
    let directory = rustix::fs::open(&leaf, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty()).ok()?;
    let stat = rustix::fs::fstat(&directory).ok()?;
    (stat.st_uid == rustix::process::geteuid().as_raw() && stat.st_mode & 0o077 == 0).then_some(directory)
}

fn create_private_directory(directory: &CacheDirectory) -> Option<OwnedFd> {
    if directory.home.as_deref().is_some_and(|home| !home.is_dir()) {
        return None;
    }
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&directory.path);
    open_private_directory(&directory.path)
}

fn read_private_file(directory: &OwnedFd, name: &str) -> Result<Vec<u8>, Unread> {
    let file = rustix::fs::openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ).map_err(|error| if error == rustix::io::Errno::NOENT { Unread::Absent } else { Unread::Refused })?;
    read_opened_file(file)
}

fn read_opened_file(file: OwnedFd) -> Result<Vec<u8>, Unread> {
    let stat = rustix::fs::fstat(&file).map_err(|_| Unread::Refused)?;
    let size = u64::try_from(stat.st_size).map_err(|_| Unread::Refused)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != rustix::process::geteuid().as_raw()
        || stat.st_mode & 0o022 != 0
        || stat.st_nlink > 1
        || size > ENTRY_LIMIT_BYTES
    {
        return Err(Unread::Refused);
    }
    // One spare byte lets read_to_end observe EOF without growing the buffer,
    // which would copy the whole file again.
    let mut bytes = Vec::with_capacity(usize::try_from(size).map_err(|_| Unread::Refused)?.saturating_add(1));
    File::from(file).take(ENTRY_LIMIT_BYTES + 1).read_to_end(&mut bytes).map_err(|_| Unread::Refused)?;
    Ok(bytes)
}

fn unseal(bytes: &[u8]) -> Option<&[u8]> {
    let (body, checksum) = bytes.split_last_chunk::<CHECKSUM_BYTES>()?;
    (blake3::hash(body).as_bytes() == checksum).then_some(body)
}

/// Writes `header || payload || BLAKE3(payload)`. The header names the
/// identity, key, tag and payload length, and readers compare it with the
/// header they expect, so the payload digest both seals the file and serves
/// as the image digest a proof binds.
fn publish_sealed_file(directory: &OwnedFd, name: &str, header: Vec<u8>, payload: &[u8]) -> bool {
    let total = header.len() + payload.len() + CHECKSUM_BYTES;
    if total as u64 > ENTRY_LIMIT_BYTES {
        return false;
    }
    let checksum = blake3::hash(payload);
    let mut body = header;
    body.reserve(payload.len() + CHECKSUM_BYTES);
    body.extend_from_slice(payload);
    body.extend_from_slice(checksum.as_bytes());
    let temporary = temporary_name(name);
    let Ok(file) = rustix::fs::openat(
        directory,
        &temporary,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    ) else {
        return false;
    };
    let stored = File::from(file).write_all(&body).is_ok()
        && rustix::fs::renameat(directory, &temporary, directory, name).is_ok();
    if !stored {
        let _ = rustix::fs::unlinkat(directory, &temporary, AtFlags::empty());
    }
    stored
}

fn temporary_name(name: &str) -> String {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_nanos());
    format!(".{name}.{}.{nonce}{TEMPORARY_SUFFIX}", std::process::id())
}

fn cache_directory(setting: Option<&std::ffi::OsStr>, environment: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<CacheDirectory> {
    if let Some(setting) = setting {
        let directory = Path::new(setting);
        return directory.is_absolute().then(|| CacheDirectory { path: directory.to_path_buf(), home: None });
    }
    let absolute = |name: &str| environment(name).map(PathBuf::from).filter(|path| path.is_absolute());
    if !cfg!(target_os = "macos")
        && let Some(base) = absolute("XDG_CACHE_HOME")
    {
        return Some(CacheDirectory { path: base.join(CACHE_SUBDIRECTORY), home: None });
    }
    let home = absolute("HOME")?;
    let base = home.join(if cfg!(target_os = "macos") { "Library/Caches" } else { ".cache" });
    Some(CacheDirectory { path: base.join(CACHE_SUBDIRECTORY), home: Some(home) })
}

fn hash_module_roots(hasher: &mut blake3::Hasher, operand: &EntryOperand<'_>, roots: &[PathBuf]) -> Option<()> {
    let search = std::env::var_os("XSH_MODULE_PATH");
    let relative = !operand.path.is_absolute()
        || !operand.importer.is_absolute()
        || search.as_deref().is_some_and(|value| std::env::split_paths(value).any(|base| !base.is_absolute()))
        || roots.iter().any(|root| !root.is_absolute());
    if relative {
        hasher.update(&[1]);
        hash_bytes(hasher, std::env::current_dir().ok()?.as_os_str().as_bytes());
    } else {
        hasher.update(&[0]);
    }
    match search {
        Some(value) => { hasher.update(&[1]); hash_bytes(hasher, value.as_bytes()); }
        None => { hasher.update(&[0]); }
    }
    hasher.update(&(roots.len() as u64).to_le_bytes());
    for root in roots {
        hash_bytes(hasher, root.as_os_str().as_bytes());
    }
    Some(())
}

fn hash_sources(hasher: &mut blake3::Hasher, digests: &SourceDigests) {
    hasher.update(&(digests.len() as u64).to_le_bytes());
    for (name, digest) in digests {
        hash_bytes(hasher, name.as_bytes());
        hasher.update(digest);
    }
}

fn hash_module_layout(hasher: &mut blake3::Hasher, sources: &SourceMap, program: &ArenaProgram) -> Option<()> {
    hasher.update(&(program.modules.len() as u64).to_le_bytes());
    for module in &program.modules {
        hash_bytes(hasher, module.key.as_bytes());
        hasher.update(&source_ordinal(sources, module.source_id)?.to_le_bytes());
        hasher.update(&[u8::from(module.internal)]);
    }
    hasher.update(&(program.arena.use_stmts.len() as u64).to_le_bytes());
    for use_stmt in &program.arena.use_stmts {
        match &use_stmt.resolved {
            Some(key) => {
                hasher.update(&[1]);
                hash_bytes(hasher, key.as_bytes());
            }
            None => {
                hasher.update(&[0]);
            }
        }
    }
    Some(())
}

fn source_ordinal(sources: &SourceMap, id: SourceId) -> Option<u64> {
    sources.files().binary_search_by_key(&id, crate::source::SourceFile::id).ok().map(|ordinal| ordinal as u64)
}

fn hash_bytes(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

pub(crate) fn entry_manifest(
    sources: &SourceMap, program: &ArenaProgram, probes: &EntryProbes, scope: EntryScope,
) -> Option<Vec<u8>> {
    let mut layout = blake3::Hasher::new();
    hash_module_layout(&mut layout, sources, program)?;
    let order = sources.files().iter().skip(1).map(|source| source.id());
    manifest_bytes(layout.finalize(), sources, program, order, probes, scope)
}

fn manifest_bytes(
    layout: blake3::Hash, sources: &SourceMap, program: &ArenaProgram, order: impl Iterator<Item = SourceId>,
    probes: &EntryProbes, scope: EntryScope,
) -> Option<Vec<u8>> {
    if probes.uncacheable { return None; }
    let mut bytes = layout.as_bytes().to_vec();
    bytes.push(u8::from(matches!(scope, EntryScope::Cli(_))));
    for path in &probes.missing {
        bytes.push(b'-');
        put_path(&mut bytes, path);
    }
    for (path, library) in &probes.library_copies {
        bytes.push(b'c');
        put_path(&mut bytes, path);
        put_path(&mut bytes, Path::new(library));
    }
    let mut files = std::collections::BTreeMap::new();
    let mut repeated = Vec::new();
    for observation in &probes.found {
        if probes.missing.contains(&observation.path) {
            return None;
        }
        let name = crate::loader::workspace_source_name(&observation.path);
        match files.entry(name) {
            Entry::Vacant(first) => { first.insert(observation); }
            Entry::Occupied(first) if first.get().same_source(observation) => repeated.push(observation),
            Entry::Occupied(_) => return None,
        }
    }
    let modules = program.modules.iter().map(|module| (module.source_id, module)).collect::<rustc_hash::FxHashMap<_, _>>();
    for id in order {
        let source = sources.get(id)?;
        let module = modules.get(&id)?;
        if module.internal {
            crate::stdlib::find_by_namespace(source.name())?;
            bytes.push(b's');
            put_path(&mut bytes, Path::new(source.name()));
        } else if let Some(library) = crate::stdlib::library_by_key(source.name()) {
            bytes.push(b'l');
            put_path(&mut bytes, Path::new(library.key));
        } else {
            let winner = files.remove(source.name())?;
            if winner.canonical.to_string_lossy() != module.key {
                return None;
            }
            bytes.push(b'f');
            put_path(&mut bytes, &winner.path);
            put_path(&mut bytes, &winner.canonical);
        }
    }
    for winner in files.into_values().chain(repeated) {
        bytes.push(b'a');
        put_path(&mut bytes, &winner.path);
        put_path(&mut bytes, &winner.canonical);
    }
    Some(bytes)
}

fn put_path(bytes: &mut Vec<u8>, path: &Path) {
    bytes.extend_from_slice(path.as_os_str().as_bytes());
    bytes.push(0);
}

fn take_path<'a>(bytes: &mut &'a [u8]) -> Option<&'a Path> {
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let (path, tail) = bytes.split_at(end);
    *bytes = &tail[1..];
    Some(Path::new(std::ffi::OsStr::from_bytes(path)))
}

// Require exact absolute path spelling without performing a filesystem lookup.
#[cfg(feature = "native-lex")]
pub(crate) fn entry_observation_absolute_spelling(path: &Path) -> bool {
    if !path.is_absolute() { return false; }
    let mut components = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Normal(_) => components.push(component.as_os_str()),
            _ => return false,
        }
    }
    components.as_os_str() == path.as_os_str()
}

// An intentionally narrower export scope than ordinary manifest replay.
// Do not infer strict negative-path identity from the old manifest's merged
// NotFound/NotADirectory rows, or byte identity of alias/copy rows. The raw
// witness remains available to research callers; this export does not admit it.
#[cfg(feature = "native-lex")]
pub(crate) fn entry_manifest_observation_supported(bytes: &[u8], module_count: usize) -> bool {
    let Some((&0, mut rows)) = bytes.get(32..).and_then(|tail| tail.split_first()) else { return false };
    let mut found = std::collections::BTreeSet::new();
    while let Some((&kind, tail)) = rows.split_first() {
        rows = tail;
        let Some(path) = take_path(&mut rows) else { return false };
        let Some(name) = path.to_str().filter(|name| !name.is_empty()) else { return false };
        if !found.insert(path.as_os_str()) { return false; }
        match kind {
            b'f' => {
                let Some(canonical) = take_path(&mut rows) else { return false };
                if !entry_observation_absolute_spelling(path)
                    || path.as_os_str() != canonical.as_os_str()
                {
                    return false;
                }
            }
            b's' if crate::stdlib::find_by_namespace(name).is_some() => {}
            b'l' if crate::stdlib::library_by_key(name).is_some() => {}
            // Negative import lookup, alias, library copy, unknown kind.
            _ => return false,
        }
    }
    found.len() == module_count
}

pub(crate) fn replay_manifest(sources: SourceMap, bytes: &[u8], requested: EntryScope) -> Option<(SourceMap, EntryScope)> {
    replay_sources(sources, bytes, requested, None)
}

pub(crate) fn replay_module_manifest(sources: SourceMap, manifest: &[u8], reads: &crate::loader::ModuleSourceReads) -> Option<SourceMap> {
    replay_sources(sources, manifest, EntryScope::Complete, Some(reads)).map(|(sources, _)| sources)
}

fn replay_sources(mut sources: SourceMap, bytes: &[u8], requested: EntryScope, reads: Option<&crate::loader::ModuleSourceReads>) -> Option<(SourceMap, EntryScope)> {
    let (&projected, mut rows) = bytes.get(32..)?.split_first()?;
    let scope = match projected {
        0 => EntryScope::Complete,
        1 if matches!(requested, EntryScope::Cli(_)) => requested,
        _ => return None,
    };
    let mut module_files = rustc_hash::FxHashMap::default();
    while let Some((&kind, tail)) = rows.split_first() {
        rows = tail;
        let path = take_path(&mut rows)?;
        match kind {
            b'-' => match std::fs::metadata(path) {
                Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {}
                _ => return None,
            },
            b'f' | b'a' => {
                let canonical = take_path(&mut rows)?;
                let expected = std::fs::metadata(canonical).ok()?;
                if !expected.is_file() || path.canonicalize().ok()? != canonical {
                    return None;
                }
                let fd = rustix::fs::open(path, OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK, Mode::empty()).ok()?;
                let mut file = File::from(fd);
                let actual = file.metadata().ok()?;
                if !actual.is_file() || (actual.dev(), actual.ino()) != (expected.dev(), expected.ino()) {
                    return None;
                }
                if let Some(reads) = reads {
                    if kind == b'f' {
                        let content = reads.with_opened_regular_bytes(path, file, &actual, <[u8]>::to_vec)?;
                        let id = sources.add_file_from_utf8(path.to_string_lossy(), content).ok()?;
                        sources.record_origin(id, canonical.to_owned());
                        if module_files.insert(canonical, id).is_some() { return None; }
                    } else {
                        let matches = reads.with_opened_regular_bytes(path, file, &actual, |content| {
                            Some(sources.get(*module_files.get(canonical)?)?.text().as_bytes() == content)
                        })??;
                        if !matches { return None; }
                    }
                } else if kind == b'f' {
                    let mut content = Vec::with_capacity(usize::try_from(actual.len()).ok()?.saturating_add(1));
                    file.read_to_end(&mut content).ok()?;
                    let id = sources.add_file_from_utf8(path.to_string_lossy(), content).ok()?;
                    sources.record_origin(id, canonical.to_owned());
                }
            }
            b'c' => {
                let library = crate::stdlib::library_by_key(take_path(&mut rows)?.to_str()?)?;
                if !std::fs::metadata(path).ok()?.is_file() || std::fs::read(path).ok()? != library.source.as_bytes() {
                    return None;
                }
            }
            b's' => {
                let module = crate::stdlib::find_by_namespace(path.to_str()?)?;
                sources.add_file(module.label, module.source);
            }
            b'l' => {
                let library = crate::stdlib::library_by_key(path.to_str()?)?;
                sources.add_file(library.key, library.source);
            }
            _ => return None,
        }
    }
    Some((sources, scope))
}

/// The payload of a sealed entry, inside the bytes of its file.
#[derive(Default)]
struct Payload {
    bytes: Vec<u8>,
    range: std::ops::Range<usize>,
    /// The BLAKE3 of the payload bytes, verified as the file's seal.
    digest: [u8; 32],
}

impl Payload {
    fn as_slice(&self) -> &[u8] {
        &self.bytes[self.range.clone()]
    }
}

/// A stored image, and its proof section once a hit promoted it.
pub(crate) struct StoredImage {
    kind: ImageKind,
    image: Payload,
    proof: Option<Payload>,
}

impl StoredImage {
    pub(crate) fn image(&self) -> &[u8] {
        self.image.as_slice()
    }

    /// The BLAKE3 of the image payload, already established by its seal.
    pub(crate) fn image_digest(&self) -> [u8; 32] {
        self.image.digest
    }

    pub(crate) fn proof(&self) -> Option<&[u8]> {
        self.proof.as_ref().map(Payload::as_slice)
    }
}

pub(crate) struct PreparedCacheEntry<'cache> {
    cache: &'cache PreparedCache,
    key: [u8; 32],
    digests: SourceDigests,
}

impl<'cache> PreparedCacheEntry<'cache> {
    pub(crate) fn read_manifest(&self) -> Result<Vec<u8>, Unread> {
        self.read(EntryKind::Manifest)
    }

    pub(crate) fn prepare_store(self, sources: &SourceMap, program: &ArenaProgram, probes: &EntryProbes,
        scope: EntryScope, previous: Option<&[u8]>) -> Option<PreparedEntryStore<'cache>> {
        let bytes = entry_manifest(sources, program, probes, scope)?;
        let image = self.closure_entry(sources, &bytes);
        let manifest = (previous != Some(&bytes)).then_some((self, bytes));
        Some(PreparedEntryStore { image, manifest })
    }

    pub(crate) fn prepare_module_store(
        self, sources: &SourceMap, program: &ArenaProgram, order: &[SourceId], probes: &EntryProbes,
        imports: &[crate::loader::ImportResolutionSnapshot], previous: Option<&[u8]>,
    ) -> Option<PreparedEntryStore<'cache>> {
        if !probes.consistent_winner_contents() { return None; }
        let mut layout = blake3::Hasher::new();
        for import in imports {
            hash_bytes(&mut layout, import.importer.as_os_str().as_bytes());
            layout.update(&(import.path.len() as u64).to_le_bytes());
            for name in &import.path { hash_bytes(&mut layout, name.as_str().as_bytes()); }
            hash_bytes(&mut layout, import.candidate.as_os_str().as_bytes());
            hash_bytes(&mut layout, import.key.as_bytes());
        }
        let bytes = manifest_bytes(layout.finalize(), sources, program, order.iter().skip(1).copied(), probes, EntryScope::Complete)?;
        let mut digests = self.digests.clone();
        for &id in order.iter().skip(1) {
            let file = sources.get(id)?;
            digests.push((file.name().to_owned(), *blake3::hash(file.text().as_bytes()).as_bytes()));
        }
        let image = self.with_closure_digests(digests, &bytes);
        let manifest = (previous != Some(&bytes)).then_some((self, bytes));
        Some(PreparedEntryStore { image, manifest })
    }

    pub(crate) fn closure_entry(&self, sources: &SourceMap, manifest: &[u8]) -> PreparedCacheEntry<'cache> {
        let mut digests = self.digests.clone();
        digests.extend(sources.files().iter().skip(digests.len()).map(|file| {
            (file.name().to_owned(), *blake3::hash(file.text().as_bytes()).as_bytes())
        }));
        self.with_closure_digests(digests, manifest)
    }

    fn with_closure_digests(&self, digests: SourceDigests, manifest: &[u8]) -> PreparedCacheEntry<'cache> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(KEY_DOMAIN);
        hasher.update(&self.key);
        hash_bytes(&mut hasher, manifest);
        hash_sources(&mut hasher, &digests);
        PreparedCacheEntry { cache: self.cache, key: *hasher.finalize().as_bytes(), digests }
    }

    pub(crate) fn digests(&self) -> &SourceDigests {
        &self.digests
    }

    pub(crate) fn proof_policy(&self) -> ProofPolicy<'cache> {
        self.cache.proof_policy()
    }

    pub(crate) fn read_image(&self, selection: PreparedImageSelection) -> Result<StoredImage, Unread> {
        self.read_proven(ImageKind::Entry(selection))
    }

    pub(crate) fn read_module_image(&self) -> Result<StoredImage, Unread> {
        self.read_proven(ImageKind::Module)
    }

    pub(crate) fn read_unit_image(&self) -> Result<StoredImage, Unread> {
        self.read_proven(ImageKind::Unit)
    }

    /// The stored image of `kind`, with the proof section a hit stored beside
    /// it. A proof file that is not a sealed entry of this image's name reads
    /// as an empty section, which the verifier refuses and the hit replaces.
    fn read_proven(&self, kind: ImageKind) -> Result<StoredImage, Unread> {
        let directory = self.cache.open_directory().ok_or(Unread::Absent)?;
        let image = self.read_payload(&directory, EntryKind::Image(kind))?;
        let proof = match self.cache.proof_policy() {
            ProofPolicy::Full => None,
            ProofPolicy::Trust { .. } => match self.read_payload(&directory, EntryKind::Proof(kind)) {
                Ok(proof) => Some(proof),
                Err(Unread::Absent) => None,
                Err(Unread::Refused) => Some(Payload::default()),
            },
        };
        Ok(StoredImage { kind, image, proof })
    }

    /// Keeps the proof a hit derived from the image it read.
    pub(crate) fn keep_proof(&self, stored: &StoredImage, proof: ImageProof) -> Proof {
        let promote = |proof: &[u8], promoted| if self.promote(stored.kind, proof) { promoted } else { Proof::PromoteFailed };
        match proof {
            ImageProof::Absent => Proof::Absent,
            ImageProof::Trusted => Proof::Trusted,
            ImageProof::Derived(proof) => promote(&proof, Proof::Promoted),
            ImageProof::Refused(Some(proof)) => promote(&proof, Proof::Refused),
            ImageProof::Refused(None) | ImageProof::Foreign => Proof::Refused,
        }
    }

    /// Stores the proof section a hit derived from the image of `kind` in a
    /// sealed file of its own, leaving the image as it is.
    fn promote(&self, kind: ImageKind, proof: &[u8]) -> bool {
        let Some(directory) = self.cache.open_directory() else { return false };
        let promoted = self.write(&directory, EntryKind::Proof(kind), proof);
        evict_oldest(&directory, DIRECTORY_LIMIT_BYTES);
        promoted
    }

    pub(crate) fn read_cli_index(&self) -> Result<Vec<u8>, Unread> {
        self.read(EntryKind::CliIndex)
    }

    pub(crate) fn store_unit_image(&self, image: &[u8]) -> bool {
        let Some(directory) = self.cache.create_directory() else { return false };
        let stored = self.write(&directory, EntryKind::Image(ImageKind::Unit), image);
        evict_oldest(&directory, DIRECTORY_LIMIT_BYTES);
        stored
    }

    pub(crate) fn same_image(&self, other: &Self) -> bool {
        self.key == other.key
    }

    fn file_name(&self, kind: EntryKind) -> String {
        format!("{}.{}{ENTRY_SUFFIX}", hex_encode(&self.key), kind.file_tag())
    }

    fn header(&self, kind: EntryKind, payload_len: u64) -> Vec<u8> {
        let tag = kind.file_tag();
        let mut header = Vec::with_capacity(64 + self.cache.identity.len() + tag.len());
        header.extend_from_slice(ENTRY_MAGIC);
        header.extend_from_slice(&(self.cache.identity.len() as u64).to_le_bytes());
        header.extend_from_slice(&self.cache.identity);
        header.extend_from_slice(&self.key);
        header.extend_from_slice(&(tag.len() as u64).to_le_bytes());
        header.extend_from_slice(tag.as_bytes());
        header.extend_from_slice(&payload_len.to_le_bytes());
        header
    }

    fn read(&self, kind: EntryKind) -> Result<Vec<u8>, Unread> {
        let directory = self.cache.open_directory().ok_or(Unread::Absent)?;
        Ok(self.read_payload(&directory, kind)?.as_slice().to_vec())
    }

    fn read_payload(&self, directory: &OwnedFd, kind: EntryKind) -> Result<Payload, Unread> {
        let bytes = read_private_file(directory, &self.file_name(kind))?;
        let end = bytes.len().checked_sub(CHECKSUM_BYTES).ok_or(Unread::Refused)?;
        let mut header = self.header(kind, 0);
        let start = header.len();
        let payload_len = end.checked_sub(start).ok_or(Unread::Refused)? as u64;
        header[start - 8..].copy_from_slice(&payload_len.to_le_bytes());
        if !bytes.get(..start).is_some_and(|head| head == header.as_slice()) {
            return Err(Unread::Refused);
        }
        let payload = &bytes[start..end];
        let digest = *blake3::hash(payload).as_bytes();
        if bytes[end..] != digest[..] {
            return Err(Unread::Refused);
        }
        Ok(Payload { bytes, range: start..end, digest })
    }

    fn write(&self, directory: &OwnedFd, kind: EntryKind, payload: &[u8]) -> bool {
        let header = self.header(kind, payload.len() as u64);
        publish_sealed_file(directory, &self.file_name(kind), header, payload)
    }
}

pub(crate) struct PreparedEntryStore<'cache> {
    pub(crate) image: PreparedCacheEntry<'cache>,
    manifest: Option<(PreparedCacheEntry<'cache>, Vec<u8>)>,
}

impl PreparedEntryStore<'_> {
    pub(crate) fn restore_manifest(&self) {
        if let Some((locator, bytes)) = &self.manifest
            && let Some(directory) = self.image.cache.open_directory()
            && locator.write(&directory, EntryKind::Manifest, bytes)
        {
            evict_oldest(&directory, DIRECTORY_LIMIT_BYTES);
        }
    }

    pub(crate) fn store_module(self, image: &[u8]) -> bool {
        let Some(directory) = self.image.cache.create_directory() else { return false };
        self.image.write(&directory, EntryKind::Image(ImageKind::Module), image) && self.publish_manifest(&directory)
    }

    fn publish_manifest(self, directory: &OwnedFd) -> bool {
        let published = self.manifest.is_none_or(|(locator, bytes)| locator.write(directory, EntryKind::Manifest, &bytes));
        evict_oldest(directory, DIRECTORY_LIMIT_BYTES);
        published
    }

    pub(crate) fn store(self, prepared: PreparedImageBytes) -> bool {
        let Some(directory) = self.image.cache.create_directory() else { return false };
        if let Some(index) = &prepared.cli_index
            && !self.image.write(&directory, EntryKind::CliIndex, index)
        {
            return false;
        }
        self.image.write(&directory, EntryKind::Image(ImageKind::Entry(prepared.selection)), &prepared.image) && self.publish_manifest(&directory)
    }
}

struct Evictable {
    /// The name of the image a proof is of, or the file's own.
    image: Vec<u8>,
    modified: (i64, i64),
    size: u64,
    name: CString,
}

/// Removes the least recently written files until the cache is under `limit`.
/// An image is as recent as its proof and is removed after it.
fn evict_oldest(directory: &OwnedFd, limit: u64) {
    let Ok(entries) = rustix::fs::Dir::read_from(directory) else { return };
    let mut files = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else { return };
        let name = entry.file_name();
        if !is_generated_name(name.to_bytes()) {
            continue;
        }
        let Ok(stat) = rustix::fs::statat(directory, name, AtFlags::SYMLINK_NOFOLLOW) else { continue };
        if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile {
            files.push(Evictable {
                image: proven_image_name(name.to_bytes()),
                modified: (stat.st_mtime, stat.st_mtime_nsec as i64),
                size: u64::try_from(stat.st_size).unwrap_or(0),
                name: name.to_owned(),
            });
        }
    }
    let mut total = files.iter().map(|file| file.size).sum::<u64>();
    if total <= limit {
        return;
    }
    let mut recency = BTreeMap::<Vec<u8>, (i64, i64)>::new();
    for file in &files {
        let latest = recency.entry(file.image.clone()).or_insert(file.modified);
        *latest = file.modified.max(*latest);
    }
    files.sort_unstable_by_key(|file| (recency[&file.image], file.image.clone(), file.name.as_bytes() == file.image));
    for file in files {
        if total <= limit {
            break;
        }
        if rustix::fs::unlinkat(directory, file.name.as_c_str(), AtFlags::empty()).is_ok() {
            total -= file.size;
        }
    }
}

fn proven_image_name(name: &[u8]) -> Vec<u8> {
    match name.split_at_checked(65) {
        Some((key, tag)) => [key, tag.strip_prefix(PROOF_TAG_PREFIX.as_bytes()).unwrap_or(tag)].concat(),
        None => name.to_vec(),
    }
}

fn is_generated_name(name: &[u8]) -> bool {
    let Some(temporary) = name.strip_prefix(b".").and_then(|name| name.strip_suffix(TEMPORARY_SUFFIX.as_bytes())) else {
        return is_published_name(name);
    };
    let mut parts = temporary.rsplitn(3, |byte| *byte == b'.');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(nonce), Some(process), Some(published)) if is_decimal(nonce) && is_decimal(process) && is_published_name(published)
    )
}

fn is_published_name(name: &[u8]) -> bool {
    let Some((key, rest)) = name.split_at_checked(64) else { return false };
    if !key.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
        return false;
    }
    if rest == EXECUTABLE_SUFFIX.as_bytes() {
        return true;
    }
    rest.strip_prefix(b".").and_then(|rest| rest.strip_suffix(ENTRY_SUFFIX.as_bytes())).is_some_and(|tag| {
        matches!(tag, b"cli" | b"manifest") || is_image_tag(tag.strip_prefix(PROOF_TAG_PREFIX.as_bytes()).unwrap_or(tag))
    })
}

fn is_image_tag(tag: &[u8]) -> bool {
    matches!(tag, b"whole" | b"command-none")
        || tag == MODULE_TAG.as_bytes()
        || tag == UNIT_TAG.as_bytes()
        || tag.strip_prefix(b"command-").is_some_and(is_decimal)
}

fn is_decimal(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit)
}

/// The BLAKE3 of the running executable, which a stored proof binds so that
/// a toolchain stamping one build id on two builds cannot share proofs.
#[cfg(target_os = "linux")]
fn executable_fingerprint(directory: &CacheDirectory) -> Option<[u8; 32]> {
    memoized_executable_digest(File::open("/proc/self/exe").ok()?, directory)
}

/// The executable path the kernel reports for the running process; a
/// replacement on disk at this path is a different executable.
#[cfg(target_os = "macos")]
fn executable_fingerprint(directory: &CacheDirectory) -> Option<[u8; 32]> {
    memoized_executable_digest(File::open(std::env::current_exe().ok()?).ok()?, directory)
}

/// Until this platform's executable digest is qualified, its hits keep the
/// full verifier.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn executable_fingerprint(_directory: &CacheDirectory) -> Option<[u8; 32]> {
    None
}

#[cfg(target_os = "linux")]
fn runtime_identity(directory: &CacheDirectory) -> Option<Vec<u8>> {
    let mut file = File::open("/proc/self/exe").ok()?;
    if let Some(build_id) = elf_build_id(&mut file) {
        return Some([b"elf-build-id:".as_slice(), &build_id].concat());
    }
    file.seek(SeekFrom::Start(0)).ok()?;
    let digest = memoized_executable_digest(file, directory)?;
    Some([b"executable-blake3:".as_slice(), &digest].concat())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn memoized_executable_digest(mut file: File, directory: &CacheDirectory) -> Option<[u8; 32]> {
    let stat = rustix::fs::fstat(&file).ok()?;
    let mut stamp = blake3::Hasher::new();
    stamp.update(b"xsh executable stamp v1\0");
    for word in [
        stat.st_dev as u64,
        stat.st_ino as u64,
        stat.st_size as u64,
        stat.st_mtime as u64,
        stat.st_mtime_nsec as u64,
        stat.st_ctime as u64,
        stat.st_ctime_nsec as u64,
    ] {
        stamp.update(&word.to_le_bytes());
    }
    let name = format!("{}{EXECUTABLE_SUFFIX}", hex_encode(stamp.finalize().as_bytes()));
    if let Some(directory) = open_private_directory(&directory.path)
        && let Ok(bytes) = read_private_file(&directory, &name)
        && let Some(digest) = unseal(&bytes).and_then(|body| <[u8; 32]>::try_from(body).ok())
    {
        return Some(digest);
    }
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hasher).ok()?;
    let digest = *hasher.finalize().as_bytes();
    if let Some(directory) = create_private_directory(directory) {
        publish_sealed_file(&directory, &name, Vec::new(), &digest);
    }
    Some(digest)
}

#[cfg(target_os = "linux")]
fn elf_build_id(file: &mut File) -> Option<Vec<u8>> {
    const PT_NOTE: u32 = 4;
    const NT_GNU_BUILD_ID: u32 = 3;
    const NOTE_LIMIT_BYTES: u64 = 1 << 16;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).ok()?;
    if header[..4] != *b"\x7fELF" || header[4] != 2 || header[5] != 1 {
        return None;
    }
    let word = |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    let quad = |bytes: &[u8], at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
    let program_headers = quad(&header, 0x20);
    let entry_size = usize::from(u16::from_le_bytes([header[0x36], header[0x37]]));
    let entry_count = usize::from(u16::from_le_bytes([header[0x38], header[0x39]]));
    if entry_size < 56 {
        return None;
    }
    let mut table = vec![0u8; entry_size.checked_mul(entry_count)?];
    file.seek(SeekFrom::Start(program_headers)).ok()?;
    file.read_exact(&mut table).ok()?;
    for entry in table.chunks_exact(entry_size) {
        if word(entry, 0) != PT_NOTE {
            continue;
        }
        let (offset, size) = (quad(entry, 8), quad(entry, 32));
        if size > NOTE_LIMIT_BYTES {
            continue;
        }
        let mut notes = vec![0u8; usize::try_from(size).ok()?];
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(&mut notes).ok()?;
        let mut cursor = 0usize;
        while cursor + 12 <= notes.len() {
            let name_size = word(&notes, cursor) as usize;
            let description_size = word(&notes, cursor + 4) as usize;
            let kind = word(&notes, cursor + 8);
            let name_start = cursor + 12;
            let description_start = name_start.checked_add(name_size.next_multiple_of(4))?;
            let next = description_start.checked_add(description_size.next_multiple_of(4))?;
            if description_start + description_size > notes.len() {
                break;
            }
            if kind == NT_GNU_BUILD_ID && notes.get(name_start..name_start + name_size) == Some(b"GNU\0".as_slice()) && description_size > 0 {
                return Some(notes[description_start..description_start + description_size].to_vec());
            }
            cursor = next;
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn runtime_identity(_directory: &CacheDirectory) -> Option<Vec<u8>> {
    unsafe extern "C" {
        unsafe fn _dyld_get_image_header(image_index: u32) -> *const u8;
    }
    // SAFETY: dyld keeps image 0, the main executable, mapped for the life of the process.
    let header = unsafe { _dyld_get_image_header(0) };
    if header.is_null() {
        return None;
    }
    // SAFETY: the fixed 64-bit Mach-O header at `header` is mapped.
    let fixed = unsafe { std::slice::from_raw_parts(header, MACH_HEADER_64_BYTES) };
    let commands = mach_o_commands_size(fixed)?;
    // SAFETY: the header's `sizeofcmds` bytes of load commands are mapped directly after it.
    let image = unsafe { std::slice::from_raw_parts(header, MACH_HEADER_64_BYTES + commands) };
    mach_o_uuid(image).map(|uuid| [b"mach-o-uuid:".as_slice(), &uuid].concat())
}

#[cfg(any(test, target_os = "macos"))]
const MACH_HEADER_64_BYTES: usize = 32;

#[cfg(any(test, target_os = "macos"))]
fn mach_o_commands_size(header: &[u8]) -> Option<usize> {
    const MH_MAGIC_64: u32 = 0xfeed_facf;
    const COMMANDS_LIMIT_BYTES: usize = 1 << 20;
    let word = |at: usize| Some(u32::from_ne_bytes(header.get(at..at + 4)?.try_into().ok()?));
    if word(0)? != MH_MAGIC_64 {
        return None;
    }
    usize::try_from(word(20)?).ok().filter(|size| *size <= COMMANDS_LIMIT_BYTES)
}

#[cfg(any(test, target_os = "macos"))]
fn mach_o_uuid(image: &[u8]) -> Option<[u8; 16]> {
    const LC_UUID: u32 = 0x1b;
    let word = |at: usize| Some(u32::from_ne_bytes(image.get(at..at + 4)?.try_into().ok()?));
    let end = MACH_HEADER_64_BYTES.checked_add(mach_o_commands_size(image)?)?;
    if image.len() < end {
        return None;
    }
    let mut offset = MACH_HEADER_64_BYTES;
    for _ in 0..word(16)? {
        let command = word(offset)?;
        let size = usize::try_from(word(offset + 4)?).ok()?;
        let next = offset.checked_add(size)?;
        if size < 8 || next > end {
            return None;
        }
        if command == LC_UUID && size >= 24 {
            return image.get(offset + 8..offset + 24)?.try_into().ok();
        }
        offset = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        CACHE_SUBDIRECTORY, CacheDirectory, EXECUTABLE_SUFFIX, EntryKind, ImageKind, MACH_HEADER_64_BYTES, cache_directory, hex_encode, is_generated_name,
        mach_o_uuid, temporary_name,
    };
    use crate::runtime::eval::PreparedImageSelection;
    use rustix::fs::{Mode, OFlags};
    use std::ffi::{OsStr, OsString};
    use std::path::{Path, PathBuf};

    #[test]
    fn manifest_locator_and_loader_share_the_entry_operand() {
        use crate::loader::{EntryProbes, EntryScope, entry_source_from_bytes, load_entry_for_run};
        let tempdir = tempfile::tempdir().unwrap();
        let root = tempdir.path().canonicalize().unwrap();
        let operand = root.join("entry.xsh");
        let entry = "use helper\nprint (helper.value())\n";
        let a = root.join("a");
        let b = root.join("b");
        for (dir, value) in [(&a, 1), (&b, 2)] {
            std::fs::create_dir(dir).unwrap();
            std::fs::write(dir.join("main.xsh"), entry).unwrap();
            std::fs::write(dir.join("helper.xsh"), format!("export pure value() -> Int {{ {value} }}\n")).unwrap();
        }
        std::os::unix::fs::symlink(a.join("main.xsh"), &operand).unwrap();
        let file = operand.to_str().unwrap();
        let mut opened = std::fs::File::open(&operand).unwrap();
        let observed = super::EntryOperand::from_file(&operand, &opened);
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut opened, &mut bytes).unwrap();
        let source = entry_source_from_bytes(file, bytes);
        let cache = super::PreparedCache::in_directory(root.join("cache"));
        let locator = cache.manifest(&observed, &[], EntryScope::Complete, &source.sources).unwrap();
        std::fs::remove_file(&operand).unwrap();
        std::os::unix::fs::symlink(b.join("main.xsh"), &operand).unwrap();
        let mut probes = EntryProbes::default();
        let (sources, parsed, scope) = load_entry_for_run(&observed, source, Vec::new(), EntryScope::Complete, Some(&mut probes));
        assert!(parsed.diagnostics.is_empty());
        let first_helper = a.join("helper.xsh");
        assert!(locator.prepare_store(&sources, &parsed.arena, &probes, scope, None).is_none()
            || sources.files().iter().any(|source| source.name() == first_helper.to_str().unwrap()),
            "the locator for A accepted a closure resolved beside B");
    }

    #[test]
    fn a_changed_shipped_library_selects_another_prepared_program() {
        use crate::loader::{EntryProbes, EntryScope, entry_source_from_bytes, load_entry_for_run};
        let tempdir = tempfile::tempdir().unwrap();
        let root = tempdir.path().canonicalize().unwrap();
        let path = root.join("entry.xsh");
        let entry = "use stdlib.git\nprint (git.tree(p\".\", \"x\") is Err(_))\n";
        std::fs::write(&path, entry).unwrap();
        let opened = std::fs::File::open(&path).unwrap();
        let operand = super::EntryOperand::from_file(&path, &opened);
        let source = entry_source_from_bytes(path.to_str().unwrap(), entry.into());
        let entry_only = source.sources.clone();
        let cache = super::PreparedCache::in_directory(root.join("cache"));
        let locator = cache.manifest(&operand, &[], EntryScope::Complete, &entry_only).unwrap();
        let mut probes = EntryProbes::default();
        let (sources, parsed, scope) = load_entry_for_run(&operand, source, Vec::new(), EntryScope::Complete, Some(&mut probes));
        assert!(parsed.diagnostics.is_empty());
        let manifest = super::entry_manifest(&sources, &parsed.arena, &probes, scope).expect("an import of a library is cacheable");

        let (replayed, _) = super::replay_manifest(entry_only.clone(), &manifest, EntryScope::Complete).expect("replay");
        let library = crate::stdlib::library_by_key("<xsh-library:git>").unwrap();
        assert!(replayed.files().iter().any(|file| file.name() == library.key && file.text() == library.source));
        let current = locator.closure_entry(&replayed, &manifest);
        assert_eq!(current.key, locator.closure_entry(&sources, &manifest).key);

        let mut older = entry_only;
        older.add_file(library.key, "##! An older build's library.\n");
        assert_ne!(current.key, locator.closure_entry(&older, &manifest).key);

        std::fs::create_dir(root.join("stdlib")).unwrap();
        std::fs::write(root.join("stdlib/git.xsh"), "##! Another module.\n").unwrap();
        assert!(super::replay_manifest(sources, &manifest, EntryScope::Complete).is_none(), "a clash that appeared later went unnoticed");
    }

    fn mach_o(commands: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let body = commands.iter().map(|(command, payload)| {
            let mut bytes = command.to_ne_bytes().to_vec();
            bytes.extend_from_slice(&(8 + payload.len() as u32).to_ne_bytes());
            bytes.extend_from_slice(payload);
            bytes
        }).collect::<Vec<_>>().concat();
        let mut image = vec![0u8; MACH_HEADER_64_BYTES];
        image[..4].copy_from_slice(&0xfeed_facf_u32.to_ne_bytes());
        image[16..20].copy_from_slice(&(commands.len() as u32).to_ne_bytes());
        image[20..24].copy_from_slice(&(body.len() as u32).to_ne_bytes());
        image.extend_from_slice(&body);
        image
    }

    #[test]
    fn mach_o_uuid_is_read_after_other_load_commands_and_rejects_damaged_headers() {
        let uuid = *b"0123456789abcdef";
        let image = mach_o(&[(0x19, vec![0; 64]), (0x1b, uuid.to_vec()), (0x2, vec![0; 16])]);
        assert_eq!(mach_o_uuid(&image), Some(uuid));
        assert_eq!(mach_o_uuid(&mach_o(&[(0x19, vec![0; 64])])), None);
        let mut wrong_magic = image.clone();
        wrong_magic[0] ^= 1;
        assert_eq!(mach_o_uuid(&wrong_magic), None);
        assert_eq!(mach_o_uuid(&image[..image.len() - 20]), None);
        let mut overlong = image.clone();
        overlong[MACH_HEADER_64_BYTES + 4..MACH_HEADER_64_BYTES + 8].copy_from_slice(&u32::MAX.to_ne_bytes());
        assert_eq!(mach_o_uuid(&overlong), None);
        let mut zero_size = image;
        zero_size[MACH_HEADER_64_BYTES + 4..MACH_HEADER_64_BYTES + 8].copy_from_slice(&0u32.to_ne_bytes());
        assert_eq!(mach_o_uuid(&zero_size), None);
    }

    #[test]
    fn an_entry_replaced_after_it_was_opened_is_still_read_whole() {
        let root = tempfile::tempdir().expect("create fixture directory");
        let entry = root.path().join("entry");
        let open = || rustix::fs::open(&entry, OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty()).expect("open entry");
        std::fs::write(&entry, b"first").expect("write entry");
        let opened = open();
        std::fs::write(root.path().join("next"), b"second").expect("write replacement");
        std::fs::rename(root.path().join("next"), &entry).expect("replace entry");
        assert_eq!(super::read_opened_file(opened), Ok(b"first".to_vec()));
        std::fs::hard_link(&entry, root.path().join("outside")).expect("link entry");
        assert_eq!(super::read_opened_file(open()), Err(super::Unread::Refused));
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn executable_digest_is_memoized_by_the_executable_file_identity() {
        let root = tempfile::tempdir().expect("create fixture directory");
        let executable = root.path().join("program");
        let cache = root.path().join("cache");
        let directory = CacheDirectory { path: cache.clone(), home: None };
        let open = || std::fs::File::open(&executable).expect("open executable");
        let memos = || -> Vec<PathBuf> {
            std::fs::read_dir(&cache).expect("list cache").map(|entry| entry.expect("cache entry").path())
                .filter(|path| path.extension() == Some(OsStr::new("xshexe"))).collect()
        };
        std::fs::write(&executable, b"first build").expect("write executable");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(*blake3::hash(b"first build").as_bytes()));
        let [memo] = memos().try_into().expect("one memo for one executable");
        let forged = *blake3::hash(b"forged").as_bytes();
        std::fs::write(&memo, [forged.as_slice(), blake3::hash(&forged).as_bytes()].concat()).expect("forge memo");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(forged), "the memo was not consulted");
        std::fs::write(&executable, b"second build!").expect("rewrite executable");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(*blake3::hash(b"second build!").as_bytes()));
        let current = memos().into_iter().find(|path| *path != memo).expect("a memo for the rewritten executable");
        std::fs::write(&current, b"damaged").expect("damage memo");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(*blake3::hash(b"second build!").as_bytes()));
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_same_size_replacement_does_not_reuse_the_memoized_digest() {
        use std::os::unix::fs::MetadataExt;
        let root = tempfile::tempdir().expect("create fixture directory");
        let executable = root.path().join("program");
        let cache = root.path().join("cache");
        let directory = CacheDirectory { path: cache.clone(), home: None };
        let open = || std::fs::File::open(&executable).expect("open executable");
        let forged = *blake3::hash(b"forged").as_bytes();
        let forge_memos = || {
            for entry in std::fs::read_dir(&cache).expect("list cache") {
                let path = entry.expect("cache entry").path();
                std::fs::write(&path, [forged.as_slice(), blake3::hash(&forged).as_bytes()].concat()).expect("forge memo");
            }
        };
        let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let install = |path: &Path, contents: &[u8]| {
            std::fs::write(path, contents).expect("write executable");
            let file = std::fs::File::options().write(true).open(path).expect("open executable for dating");
            file.set_times(std::fs::FileTimes::new().set_accessed(modified).set_modified(modified)).expect("date executable");
        };
        let identity = || {
            let metadata = std::fs::metadata(&executable).expect("stat executable");
            (metadata.dev(), metadata.ino(), metadata.size(), metadata.mtime(), metadata.mtime_nsec(), metadata.ctime(), metadata.ctime_nsec())
        };
        install(&executable, b"first build");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(*blake3::hash(b"first build").as_bytes()));
        forge_memos();
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(forged), "the memo was not consulted");

        let first = identity();
        std::thread::sleep(std::time::Duration::from_millis(50));
        install(&executable, b"other build");
        let rewritten = identity();
        assert_eq!((rewritten.0, rewritten.1, rewritten.2, rewritten.3, rewritten.4), (first.0, first.1, first.2, first.3, first.4));
        assert_ne!((rewritten.5, rewritten.6), (first.5, first.6), "the rewrite landed in the same ctime tick");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(*blake3::hash(b"other build").as_bytes()), "an in-place rewrite reused the memo");

        forge_memos();
        let staged = root.path().join("program.new");
        install(&staged, b"third build");
        std::fs::rename(&staged, &executable).expect("replace executable");
        let replaced = identity();
        assert_eq!((replaced.0, replaced.2, replaced.3, replaced.4), (first.0, first.2, first.3, first.4));
        assert_ne!(replaced.1, rewritten.1, "the replacement kept its inode");
        assert_eq!(super::memoized_executable_digest(open(), &directory), Some(*blake3::hash(b"third build").as_bytes()), "a renamed replacement reused the memo");
    }

    #[test]
    fn only_names_this_cache_generates_are_eviction_candidates() {
        let key = hex_encode(&[0xa5; 32]);
        let kinds = [
            ImageKind::Entry(PreparedImageSelection::WholeEntry),
            ImageKind::Entry(PreparedImageSelection::Command(None)),
            ImageKind::Entry(PreparedImageSelection::Command(Some(12))),
            ImageKind::Module,
            ImageKind::Unit,
        ].into_iter().flat_map(|image| [EntryKind::Image(image), EntryKind::Proof(image)]).chain([EntryKind::CliIndex, EntryKind::Manifest]);
        let published = kinds.map(|kind| format!("{key}.{}.xshprep", kind.file_tag()))
            .chain([format!("{key}{EXECUTABLE_SUFFIX}")]).collect::<Vec<_>>();
        for name in &published {
            assert!(is_generated_name(name.as_bytes()), "{name}");
            assert!(is_generated_name(temporary_name(name).as_bytes()), "temporary for {name}");
        }
        let short = &key[1..];
        for foreign in [
            "x.tmp".to_owned(),
            "y.xshprep".to_owned(),
            "z.xshexe".to_owned(),
            format!("{short}.whole.xshprep"),
            format!("{}.whole.xshprep", key.to_uppercase()),
            format!("{key}.other.xshprep"),
            format!("{key}.backup.module.xshprep"),
            format!("{short}.module.xshprep"),
            format!("{}.module.xshprep", key.to_uppercase()),
            format!(".{key}.backup.module.xshprep.42.7.tmp"),
            format!("{key}.command-.xshprep"),
            format!("{key}.proof-command-.xshprep"),
            format!("{key}.proof-manifest.xshprep"),
            format!("{key}.proof-proof-whole.xshprep"),
            format!("{key}.proof.xshprep"),
            format!("{key}.whole.xshprep.tmp"),
            format!(".{key}.whole.xshprep.1.tmp"),
            format!(".{key}.whole.xshprep.x.2.tmp"),
            ".notes.1.2.tmp".to_owned(),
            format!("{key}.whole.xshprep.1.2.tmp"),
        ] {
            assert!(!is_generated_name(foreign.as_bytes()), "{foreign}");
        }
    }

    #[test]
    fn cache_directory_takes_an_absolute_setting_and_otherwise_the_user_cache() {
        let environment = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| OsString::from(value))
        };
        let under = |base: &str, home: Option<&str>| {
            Some(CacheDirectory { path: PathBuf::from(base).join(CACHE_SUBDIRECTORY), home: home.map(PathBuf::from) })
        };
        let full = environment(&[("HOME", "/home/user"), ("XDG_CACHE_HOME", "/var/cache/user")]);
        assert_eq!(
            cache_directory(Some(OsStr::new("/srv/prepared")), full),
            Some(CacheDirectory { path: PathBuf::from("/srv/prepared"), home: None }),
        );
        for disabled in ["off", "", "relative/dir"] {
            assert_eq!(cache_directory(Some(OsStr::new(disabled)), full), None, "{disabled:?}");
        }
        let expected = if cfg!(target_os = "macos") {
            under("/home/user/Library/Caches", Some("/home/user"))
        } else {
            under("/var/cache/user", None)
        };
        assert_eq!(cache_directory(None, full), expected);
        let relative_xdg = environment(&[("HOME", "/home/user"), ("XDG_CACHE_HOME", "cache")]);
        let base = if cfg!(target_os = "macos") { "/home/user/Library/Caches" } else { "/home/user/.cache" };
        assert_eq!(cache_directory(None, relative_xdg), under(base, Some("/home/user")));
        assert_eq!(cache_directory(None, environment(&[("HOME", "relative")])), None);
        assert_eq!(cache_directory(None, environment(&[])), None);
    }
}
