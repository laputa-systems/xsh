use crate::archive::Archive;
use crate::budget::Budget;
use crate::cursor::{Completion, Entry};
use crate::entry::{EntryKind, EntryMeta};
use crate::error::{Error, ErrorKind, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use xsh_root::{FileKind, NodeKind, OpenOptions, RenameMode, Root};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Collision {
    Refuse,
    Replace,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Links {
    Refuse,
    Contained,
    Verbatim,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Special {
    Refuse,
    Create,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Modes {
    Plain,
    Exact,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Ownership {
    Ignore,
    Apply,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Policy {
    pub collision: Collision,
    pub links: Links,
    pub special: Special,
    pub modes: Modes,
    pub ownership: Ownership,
    pub strip_components: usize,
    pub members: Vec<Vec<u8>>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            collision: Collision::Refuse,
            links: Links::Contained,
            special: Special::Refuse,
            modes: Modes::Plain,
            ownership: Ownership::Ignore,
            strip_components: 0,
            members: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    pub entries: u64,
    pub files: u64,
    pub bytes: u64,
    pub completion: Completion,
}

type Components = Vec<Vec<u8>>;

// Linux resolves at most 40 symbolic links in one path and macOS 32.
const MAX_FOLLOWED_LINKS: usize = 40;

pub fn normalize(name: &[u8]) -> Result<Components> {
    if name.first() == Some(&b'/') {
        return Err(Error::unsafe_entry(name, "member name is absolute"));
    }
    let mut parts = Vec::new();
    for part in name.split(|byte| *byte == b'/') {
        match part {
            b"" | b"." => {}
            b".." => {
                return Err(Error::unsafe_entry(name, "member name contains `..`"));
            }
            part if part.contains(&0) => {
                return Err(Error::unsafe_entry(name, "member name contains a NUL byte"));
            }
            part => parts.push(part.to_vec()),
        }
    }
    Ok(parts)
}

fn to_path(components: &[Vec<u8>]) -> PathBuf {
    let mut path = PathBuf::new();
    for part in components {
        path.push(OsStr::from_bytes(part));
    }
    path
}

fn io_error(error: &io::Error, entry: &[u8]) -> Error {
    Error::from_host(error).with_entry(entry)
}

pub fn extract(
    archive: &mut Archive,
    dest: &Path,
    policy: &Policy,
    budget: &Arc<Budget>,
) -> Result<Report> {
    let (anchor, relative) = anchor_for(dest)?;
    extract_beneath(archive, &anchor, &relative, policy, budget)
}

pub fn extract_beneath(
    archive: &mut Archive,
    root: &Root,
    dest: &Path,
    policy: &Policy,
    budget: &Arc<Budget>,
) -> Result<Report> {
    let filters = policy
        .members
        .iter()
        .map(|member| normalize(member))
        .collect::<Result<Vec<_>>>()?;
    let mut placement = Placement::prepare(root, dest)?;
    let outcome = placement
        .open_stage()
        .and_then(|stage| run(archive, &stage, &mut placement, policy, &filters, budget));
    match outcome {
        Ok(report) => Ok(report),
        Err(error) => match placement.abort() {
            Ok(()) => Err(error),
            Err(cleanup) => Err(error.with_cleanup(&cleanup)),
        },
    }
}

fn anchor_for(dest: &Path) -> Result<(Root, PathBuf)> {
    let open = |error: io::Error| Error::from_open(&error);
    let not_a_directory = || Error::new(ErrorKind::Collision, "destination exists and is not a directory");
    match fs::symlink_metadata(dest) {
        Ok(metadata) if metadata.is_dir() => {
            return Ok((Root::open(dest).map_err(open)?, PathBuf::from(".")));
        }
        Ok(metadata) if metadata.file_type().is_symlink() => {
            let resolved = fs::metadata(dest).map_err(open)?;
            if resolved.is_dir() {
                return Ok((Root::open(dest).map_err(open)?, PathBuf::from(".")));
            }
            return Err(not_a_directory());
        }
        Ok(_) => return Err(not_a_directory()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(open(error)),
    }
    let mut missing = Vec::new();
    let mut existing = dest;
    while !existing.as_os_str().is_empty() && fs::symlink_metadata(existing).is_err() {
        let Some(name) = existing.file_name() else { break };
        missing.push(name);
        existing = existing.parent().unwrap_or(Path::new(""));
    }
    if missing.is_empty() {
        return Err(Error::options("destination has no final name"));
    }
    let anchor = Root::open(if existing.as_os_str().is_empty() { Path::new(".") } else { existing })
        .map_err(open)?;
    let relative = missing.iter().rev().collect::<PathBuf>();
    Ok((anchor, relative))
}

struct Stage {
    root: Root,
}

enum Target {
    Fresh {
        parent: Root,
        leaf: OsString,
        directory_mode: u32,
    },
    Existing {
        destination: Root,
    },
}

struct CreatedAncestors {
    anchor: Root,
    relative: Vec<PathBuf>,
}

struct Placement {
    target: Target,
    created_ancestors: Option<CreatedAncestors>,
    stage_name: Option<OsString>,
}

/// A name for a directory that goes away again. An archive that could guess it
/// could hold a link through it, and a later extraction could take the name.
fn temporary_name(kind: &str) -> OsString {
    OsString::from(format!(".xsh-archive-{kind}{:016x}", RandomState::new().hash_one(())))
}

impl Placement {
    fn prepare(root: &Root, dest: &Path) -> Result<Self> {
        let open = |error: io::Error| Error::from_open(&error);
        let mut components = beneath_components(dest)?;
        let Some(leaf) = components.pop() else {
            return Ok(Self {
                target: Target::Existing {
                    destination: root.open_dir_strict(".").map_err(open)?,
                },
                created_ancestors: None,
                stage_name: None,
            });
        };
        let parent_path = components.iter().collect::<PathBuf>();
        let relative = parent_path.join(&leaf);
        match root.metadata(&relative) {
            Ok(metadata) if metadata.kind == FileKind::Directory => {
                return Ok(Self {
                    target: Target::Existing {
                        destination: root.open_dir_strict(&relative).map_err(open)?,
                    },
                    created_ancestors: None,
                    stage_name: None,
                });
            }
            Ok(_) => {
                return Err(Error::new(
                    ErrorKind::Collision,
                    "destination exists and is not a directory",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(open(error)),
        }
        let (created_ancestors, parent) = create_parent(root, &parent_path)?;
        let directory_mode = probe_directory_mode(&parent)?;
        Ok(Self {
            target: Target::Fresh {
                parent,
                leaf,
                directory_mode,
            },
            created_ancestors,
            stage_name: None,
        })
    }

    fn holder(&self) -> &Root {
        match &self.target {
            Target::Fresh { parent, .. } => parent,
            Target::Existing { destination } => destination,
        }
    }

    fn open_stage(&mut self) -> Result<Stage> {
        for _ in 0..16 {
            let name = temporary_name("");
            match self.holder().mkdir(&name, 0o700) {
                Ok(()) => {
                    self.stage_name = Some(name.clone());
                    let root = self
                        .holder()
                        .open_dir_strict(&name)
                        .map_err(|error| Error::from_host(&error))?;
                    return Ok(Stage { root });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(Error::from_host(&error).with_context("creating the staging directory")),
            }
        }
        Err(Error::new(
            ErrorKind::Io,
            "could not create a unique staging directory",
        ))
    }

    fn abort(&mut self) -> Result<()> {
        let mut failures = Vec::new();
        if let Some(name) = self.stage_name.take()
            && let Err(error) = remove_tree(self.holder(), Path::new(&name))
        {
            failures.push(format!("removing the staging directory: {error}"));
        }
        if let Some(created) = self.created_ancestors.take()
            && let Err(error) = rollback(&created)
        {
            failures.push(error.to_string());
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(Error::new(ErrorKind::Io, failures.join("; ")))
        }
    }
}

fn beneath_components(dest: &Path) -> Result<Vec<OsString>> {
    let mut components = Vec::new();
    for component in dest.components() {
        match component {
            Component::Normal(part) => components.push(part.to_os_string()),
            Component::CurDir => {}
            _ => {
                return Err(Error::options(
                    "destination must be relative and contain no `..`",
                ));
            }
        }
    }
    Ok(components)
}

fn create_parent(root: &Root, parent_path: &Path) -> Result<(Option<CreatedAncestors>, Root)> {
    let open = |error: io::Error| Error::from_open(&error);
    let mut missing = Vec::new();
    let mut existing = parent_path;
    while !existing.as_os_str().is_empty() {
        match root.metadata(existing) {
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(open(error)),
        }
        let Some(name) = existing.file_name() else { break };
        missing.push(name);
        existing = existing.parent().unwrap_or(Path::new(""));
    }
    let existing = if existing.as_os_str().is_empty() { Path::new(".") } else { existing };
    if missing.is_empty() {
        return Ok((None, root.open_dir_strict(existing).map_err(open)?));
    }
    missing.reverse();
    let anchor = root.open_dir_strict(existing).map_err(open)?;
    let mut prefix = PathBuf::new();
    let mut created = CreatedAncestors { anchor, relative: Vec::new() };
    for part in missing {
        prefix.push(part);
        if let Err(error) = created.anchor.mkdir(&prefix, 0o777) {
            let failure = Error::from_open(&error);
            return Err(match rollback(&created) {
                Ok(()) => failure,
                Err(cleanup) => failure.with_cleanup(&cleanup),
            });
        }
        created.relative.push(prefix.clone());
    }
    let parent = created.anchor.open_dir_strict(&prefix).map_err(open);
    match parent {
        Ok(parent) => Ok((Some(created), parent)),
        Err(failure) => Err(match rollback(&created) {
            Ok(()) => failure,
            Err(cleanup) => failure.with_cleanup(&cleanup),
        }),
    }
}

fn rollback(created: &CreatedAncestors) -> Result<()> {
    let mut failures = Vec::new();
    for ancestor in created.relative.iter().rev() {
        if let Err(error) = created.anchor.remove_dir(ancestor) {
            failures.push(format!("removing {}: {error}", ancestor.display()));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(Error::new(ErrorKind::Io, failures.join("; ")))
    }
}

fn probe_directory_mode(parent: &Root) -> Result<u32> {
    let name = temporary_name("mode-");
    parent
        .mkdir(&name, 0o777)
        .map_err(|error| Error::from_host(&error))?;
    let mode = parent.metadata(&name).map(|metadata| metadata.mode);
    let removed = parent.remove_dir(&name);
    let mode = mode.map_err(|error| Error::from_host(&error))?;
    removed.map_err(|error| Error::from_host(&error))?;
    Ok(mode & (0o777 | SET_GROUP_ID))
}

const SET_GROUP_ID: u32 = 0o2000;

pub fn remove_tree(root: &Root, path: &Path) -> io::Result<()> {
    match root.metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(metadata) if metadata.kind != FileKind::Directory => return root.remove_file(path),
        Ok(_) => {}
    }
    let _ = root.set_mode(path, 0o700);
    for entry in root.read_dir(path)? {
        remove_tree(root, &path.join(&entry.name))?;
    }
    root.remove_dir(path)
}

enum Node {
    Directory,
    Link(OsString),
    Other,
}

/// Where the target of a symbolic link leads, from safe to unsafe.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Lead {
    Inside,
    /// It has `..` after a name that is not a directory. A later extraction could put a link there.
    Unknown,
    Outside,
}

struct State<'a> {
    stage: &'a Stage,
    policy: &'a Policy,
    filters: &'a [Components],
    known_dirs: BTreeSet<Components>,
    explicit_dirs: BTreeMap<Components, u32>,
    implicit_dirs: BTreeSet<Components>,
    seen: BTreeSet<Components>,
    files: BTreeSet<Components>,
    /// Links are created after their check, so a killed extraction leaves none that lead out.
    links: BTreeMap<Components, EntryMeta>,
    entries: u64,
    file_count: u64,
    bytes: u64,
}

fn run(
    archive: &mut Archive,
    stage: &Stage,
    placement: &mut Placement,
    policy: &Policy,
    filters: &[Components],
    budget: &Arc<Budget>,
) -> Result<Report> {
    let mut state = State {
        stage,
        policy,
        filters,
        known_dirs: BTreeSet::new(),
        explicit_dirs: BTreeMap::new(),
        implicit_dirs: BTreeSet::new(),
        seen: BTreeSet::new(),
        files: BTreeSet::new(),
        links: BTreeMap::new(),
        entries: 0,
        file_count: 0,
        bytes: 0,
    };
    while let Some(mut entry) = archive.next_entry()? {
        budget.checkpoint()?;
        let meta = entry.meta().clone();
        state.apply(&meta, &mut entry, budget)?;
    }
    let completion = archive.finish(true)?;
    if !completion.contains(Completion::STRUCTURE_COMPLETE)
        || !completion.contains(Completion::OUTER_COMPLETE)
    {
        return Err(Error::truncated("archive did not reach its end"));
    }
    budget.checkpoint()?;
    state.publishable_links(placement, budget)?;
    let report = Report {
        entries: state.entries,
        files: state.file_count,
        bytes: state.bytes,
        completion,
    };
    state.finish_directories(placement)?;
    publish(&state, placement, budget)?;
    Ok(report)
}

impl State<'_> {
    fn selected(&self, components: &Components) -> bool {
        self.filters.is_empty()
            || self
                .filters
                .iter()
                .any(|filter| components.starts_with(filter))
    }

    fn apply(&mut self, meta: &EntryMeta, entry: &mut Entry<'_>, budget: &Arc<Budget>) -> Result<()> {
        let full = normalize(&meta.name)?;
        if !self.selected(&full) {
            return Ok(());
        }
        if full.len() <= self.policy.strip_components {
            return Ok(());
        }
        let components: Components = full[self.policy.strip_components..].to_vec();
        self.entries += 1;
        match meta.kind {
            EntryKind::Directory => self.directory(meta, &components),
            EntryKind::File => self.file(meta, &components, entry, budget),
            EntryKind::Symlink => self.symlink(meta, &components),
            EntryKind::Hardlink => self.hardlink(meta, &components),
            EntryKind::Fifo | EntryKind::CharDevice | EntryKind::BlockDevice => {
                self.special(meta, &components)
            }
            EntryKind::Other => Err(Error::unsupported("member has an unsupported entry type")
                .with_entry(&meta.name)),
        }
    }

    fn fail<T>(&self, meta: &EntryMeta, error: &io::Error) -> Result<T> {
        Err(io_error(error, &meta.name))
    }

    fn ensure_parents(&mut self, meta: &EntryMeta, components: &Components) -> Result<()> {
        let mut prefix: Components = Vec::new();
        for part in &components[..components.len().saturating_sub(1)] {
            prefix.push(part.clone());
            if self.known_dirs.contains(&prefix) {
                continue;
            }
            if self.links.contains_key(&prefix) {
                return Err(Error::unsafe_entry(&meta.name, "a parent of the member is a symbolic link"));
            }
            let path = to_path(&prefix);
            match self.stage.root.mkdir(&path, 0o700) {
                Ok(()) => {
                    self.implicit_dirs.insert(prefix.clone());
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let existing = self
                        .stage
                        .root
                        .metadata(&path)
                        .map_err(|error| io_error(&error, &meta.name))?;
                    match existing.kind {
                        FileKind::Directory => {}
                        _ => {
                            return Err(Error::new(
                                ErrorKind::Collision,
                                "a parent of the member is not a directory",
                            )
                            .with_entry(&meta.name));
                        }
                    }
                }
                Err(error) => return self.fail(meta, &error),
            }
            self.known_dirs.insert(prefix.clone());
        }
        Ok(())
    }

    fn claim(&mut self, meta: &EntryMeta, components: &Components) -> Result<bool> {
        let replacing = !self.seen.insert(components.clone());
        if replacing && self.policy.collision == Collision::Refuse {
            return Err(Error::new(ErrorKind::Collision, "member name appears twice")
                .with_entry(&meta.name));
        }
        Ok(replacing)
    }

    fn directory(&mut self, meta: &EntryMeta, components: &Components) -> Result<()> {
        if components.is_empty() {
            return Ok(());
        }
        self.ensure_parents(meta, components)?;
        let path = to_path(components);
        if !self.known_dirs.contains(components) {
            if self.links.contains_key(components) {
                if self.policy.collision == Collision::Refuse {
                    return Err(Error::new(ErrorKind::Collision, "a directory member collides with a non-directory")
                        .with_entry(&meta.name));
                }
                self.clear(meta, components)?;
            }
            match self.stage.root.mkdir(&path, 0o700) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let existing = self
                        .stage
                        .root
                        .metadata(&path)
                        .map_err(|error| io_error(&error, &meta.name))?;
                    if existing.kind != FileKind::Directory {
                        if self.policy.collision == Collision::Replace {
                            self.stage
                                .root
                                .remove_file(&path)
                                .map_err(|error| io_error(&error, &meta.name))?;
                            self.files.remove(components);
                            self.stage
                                .root
                                .mkdir(&path, 0o700)
                                .map_err(|error| io_error(&error, &meta.name))?;
                        } else {
                            return Err(Error::new(
                                ErrorKind::Collision,
                                "a directory member collides with a non-directory",
                            )
                            .with_entry(&meta.name));
                        }
                    }
                }
                Err(error) => return self.fail(meta, &error),
            }
            self.known_dirs.insert(components.clone());
        }
        self.implicit_dirs.remove(components);
        self.explicit_dirs
            .insert(components.clone(), self.directory_mode(meta, 0o755));
        self.apply_owner(meta, &path)?;
        Ok(())
    }

    fn directory_mode(&self, meta: &EntryMeta, default: u32) -> u32 {
        self.permission_bits(meta.mode.unwrap_or(default))
    }

    fn permission_bits(&self, mode: u32) -> u32 {
        match self.policy.modes {
            Modes::Plain => mode & 0o777,
            Modes::Exact => mode & 0o7777,
        }
    }

    fn apply_owner(&self, meta: &EntryMeta, path: &Path) -> Result<()> {
        if self.policy.ownership == Ownership::Apply
            && let (Some(uid), Some(gid)) = (meta.uid, meta.gid)
        {
            self.stage
                .root
                .set_owner(path, uid, gid)
                .map_err(|error| io_error(&error, &meta.name))?;
        }
        Ok(())
    }

    fn prepare_leaf(&mut self, meta: &EntryMeta, components: &Components) -> Result<bool> {
        if components.is_empty() {
            return Err(Error::unsafe_entry(&meta.name, "member names the extraction root"));
        }
        self.ensure_parents(meta, components)?;
        let replacing = self.claim(meta, components)?;
        if self.known_dirs.contains(components) {
            return Err(Error::new(
                ErrorKind::Collision,
                "a member collides with a directory of the same name",
            )
            .with_entry(&meta.name));
        }
        Ok(replacing)
    }

    fn clear(&mut self, meta: &EntryMeta, components: &Components) -> Result<()> {
        self.files.remove(components);
        self.links.remove(components);
        match self.stage.root.remove_file(to_path(components)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => self.fail(meta, &error),
        }
    }

    fn file(
        &mut self,
        meta: &EntryMeta,
        components: &Components,
        body: &mut Entry<'_>,
        budget: &Arc<Budget>,
    ) -> Result<()> {
        if meta.link_count.is_some_and(|count| count > 1) && meta.size == Some(0) {
            return Err(Error::unsupported(
                "cpio hard-link sets store their data with the last link and are not supported",
            )
            .with_entry(&meta.name));
        }
        let replacing = self.prepare_leaf(meta, components)?;
        let path = to_path(components);
        if replacing {
            self.clear(meta, components)?;
        }
        let mut file = self
            .stage
            .root
            .open_with(
                &path,
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .no_symlinks(true)
                    .mode(0o600),
            )
            .map_err(|error| io_error(&error, &meta.name))?;
        let mut buffer = vec![0_u8; 64 * 1024];
        if let Some(bytes) = body.write_sparse_to(&mut file, &mut buffer, budget)
            .map_err(|error| error.with_entry(&meta.name))?
        {
            self.bytes = self.bytes.checked_add(bytes)
                .ok_or_else(|| Error::limit("extracted byte count overflows").with_entry(&meta.name))?;
        } else {
            loop {
                budget.checkpoint()?;
                let count = match body.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => count,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(Error::from_read(&error).with_entry(&meta.name)),
                };
                file.write_all(&buffer[..count])
                    .map_err(|error| io_error(&error, &meta.name))?;
                self.bytes += count as u64;
            }
        }
        if self.policy.ownership == Ownership::Apply
            && let (Some(uid), Some(gid)) = (meta.uid, meta.gid)
        {
            std::os::unix::fs::fchown(&file, Some(uid), Some(gid))
                .map_err(|error| io_error(&error, &meta.name))?;
        }
        let mode = self.permission_bits(meta.mode.unwrap_or(0o644));
        file.set_permissions(fs::Permissions::from_mode(mode))
            .map_err(|error| io_error(&error, &meta.name))?;
        self.files.insert(components.clone());
        self.file_count += 1;
        Ok(())
    }

    fn symlink(&mut self, meta: &EntryMeta, components: &Components) -> Result<()> {
        let Some(target) = meta.link.as_deref().filter(|target| !target.is_empty()) else {
            return Err(Error::corrupt("symbolic link has no target").with_entry(&meta.name));
        };
        match self.policy.links {
            Links::Refuse => {
                return Err(Error::unsafe_entry(
                    &meta.name,
                    "symbolic links are refused by the extraction policy",
                ));
            }
            Links::Contained => contained(&meta.name, components, target)?,
            Links::Verbatim => {}
        }
        if target.contains(&0) {
            return Err(Error::unsafe_entry(&meta.name, "link target contains a NUL byte"));
        }
        let replacing = self.prepare_leaf(meta, components)?;
        if replacing {
            self.clear(meta, components)?;
        }
        self.files.insert(components.clone());
        self.links.insert(components.clone(), meta.clone());
        Ok(())
    }

    fn create_links(&self, budget: &Arc<Budget>) -> Result<()> {
        for (components, meta) in &self.links {
            budget.checkpoint()?;
            let path = to_path(components);
            self.stage
                .root
                .symlink(OsStr::from_bytes(meta.link.as_deref().unwrap_or_default()), &path)
                .map_err(|error| io_error(&error, &meta.name))?;
            self.apply_owner(meta, &path)?;
        }
        Ok(())
    }

    fn publishable_links(&self, placement: &Placement, budget: &Arc<Budget>) -> Result<()> {
        if self.policy.links == Links::Verbatim {
            return self.create_links(budget);
        }
        let destination = match &placement.target {
            Target::Fresh { .. } => None,
            Target::Existing { destination } => Some(destination),
        };
        let mut published = Published {
            links: Some(&self.links),
            roots: std::iter::once(&self.stage.root).chain(destination).collect(),
        };
        self.check_links(&published, budget)?;
        self.create_links(budget)?;
        // On a file system that ignores letter case, a created link can answer to another name too.
        published.links = None;
        self.check_links(&published, budget)?;
        if let Some(destination) = destination
            && self.policy.collision == Collision::Replace
            && self.replaces_link(destination, budget)?
        {
            let stage = placement.stage_name.as_ref().expect("a stage exists while extracting");
            check_kept_links(destination, stage, &published, budget)?;
        }
        Ok(())
    }

    fn check_links(&self, published: &Published<'_>, budget: &Arc<Budget>) -> Result<()> {
        for (link, EntryMeta { name: entry, .. }) in &self.links {
            budget.checkpoint()?;
            match published.follow(link).map_err(|error| io_error(&error, entry))? {
                Lead::Inside => {}
                Lead::Unknown => {
                    return Err(Error::unsafe_entry(
                        entry,
                        "symbolic link target has `..` after a name that is not a directory",
                    ));
                }
                Lead::Outside => {
                    return Err(Error::unsafe_entry(
                        entry,
                        "symbolic link target escapes the extraction root through another link",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether a link of the destination gives way to anything but the same link.
    fn replaces_link(&self, destination: &Root, budget: &Arc<Budget>) -> Result<bool> {
        let mut pending = vec![PathBuf::new()];
        while let Some(directory) = pending.pop() {
            for (name, kind) in destination_entries(&self.stage.root, listed(&directory))? {
                budget.checkpoint()?;
                let path = directory.join(name);
                match destination.metadata(&path) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(Error::from_host(&error)),
                    Ok(existing) if existing.kind == FileKind::Symlink => {
                        let target = |root: &Root| root.read_link(&path).map_err(|error| Error::from_host(&error));
                        if kind != FileKind::Symlink || target(&self.stage.root)? != target(destination)? {
                            return Ok(true);
                        }
                    }
                    Ok(existing) => {
                        if kind == FileKind::Directory && existing.kind == FileKind::Directory {
                            pending.push(path);
                        }
                    }
                }
            }
        }
        Ok(false)
    }

    fn hardlink(&mut self, meta: &EntryMeta, components: &Components) -> Result<()> {
        if self.policy.links == Links::Refuse {
            return Err(Error::unsafe_entry(
                &meta.name,
                "hard links are refused by the extraction policy",
            ));
        }
        let Some(target_name) = meta.link.as_deref() else {
            return Err(Error::corrupt("hard link has no target").with_entry(&meta.name));
        };
        let target_full = normalize(target_name)?;
        if target_full.len() <= self.policy.strip_components {
            return Err(Error::unsafe_entry(
                &meta.name,
                "hard link target is stripped out of the extracted tree",
            ));
        }
        let target: Components = target_full[self.policy.strip_components..].to_vec();
        if !self.files.contains(&target) {
            return Err(Error::unsafe_entry(
                &meta.name,
                "hard link target is not an earlier regular file of this extraction",
            ));
        }
        if self.links.contains_key(&target) {
            return Err(Error::unsafe_entry(&meta.name, "hard link target is not a regular file"));
        }
        let target_path = to_path(&target);
        let info = self
            .stage
            .root
            .metadata(&target_path)
            .map_err(|error| io_error(&error, &meta.name))?;
        if info.kind != FileKind::File {
            return Err(Error::unsafe_entry(
                &meta.name,
                "hard link target is not a regular file",
            ));
        }
        let replacing = self.prepare_leaf(meta, components)?;
        let path = to_path(components);
        if replacing {
            self.clear(meta, components)?;
        }
        self.stage
            .root
            .hard_link(&target_path, &path)
            .map_err(|error| io_error(&error, &meta.name))?;
        self.files.insert(components.clone());
        Ok(())
    }

    fn special(&mut self, meta: &EntryMeta, components: &Components) -> Result<()> {
        if self.policy.special == Special::Refuse {
            return Err(Error::unsafe_entry(
                &meta.name,
                "special files are refused by the extraction policy",
            ));
        }
        let kind = match meta.kind {
            EntryKind::Fifo => NodeKind::Fifo,
            EntryKind::CharDevice => NodeKind::CharDevice,
            _ => NodeKind::BlockDevice,
        };
        let (major, minor) = meta.device.unwrap_or((0, 0));
        let replacing = self.prepare_leaf(meta, components)?;
        let path = to_path(components);
        if replacing {
            self.clear(meta, components)?;
        }
        let mode = self.permission_bits(meta.mode.unwrap_or(0o600));
        self.stage
            .root
            .make_node(&path, kind, mode, major, minor)
            .map_err(|error| io_error(&error, &meta.name))?;
        self.apply_owner(meta, &path)?;
        if self.policy.ownership == Ownership::Apply && mode & 0o6000 != 0 {
            self.stage.root.set_node_mode(&path, mode)
                .map_err(|error| io_error(&error, &meta.name))?;
        }
        self.files.insert(components.clone());
        Ok(())
    }

    fn finish_directories(&mut self, placement: &Placement) -> Result<()> {
        let mut modes: Vec<(Components, u32)> = self
            .implicit_dirs
            .iter()
            .map(|path| (path.clone(), 0o755))
            .chain(self.explicit_dirs.iter().map(|(path, mode)| (path.clone(), *mode)))
            .collect();
        let merged = match &placement.target {
            Target::Existing { destination } => existing_directories(destination, &modes),
            Target::Fresh { .. } => BTreeSet::new(),
        };
        modes.sort_by(|left, right| right.0.len().cmp(&left.0.len()).then_with(|| right.0.cmp(&left.0)));
        let inherited = match self.policy.modes {
            Modes::Plain => self
                .stage
                .root
                .metadata(Path::new("."))
                .map_err(|error| Error::from_host(&error).with_context("reading the staging directory mode"))?
                .mode
                & SET_GROUP_ID,
            Modes::Exact => 0,
        };
        for (path, mode) in modes {
            if merged.contains(&path) {
                continue;
            }
            self.stage
                .root
                .set_mode(to_path(&path), mode | inherited)
                .map_err(|error| Error::from_host(&error).with_context("setting a directory mode"))?;
        }
        if let Target::Fresh { directory_mode, .. } = &placement.target {
            let name = placement
                .stage_name
                .as_ref()
                .expect("a stage exists while extracting");
            placement
                .holder()
                .set_mode(Path::new(name), *directory_mode)
                .map_err(|error| Error::from_host(&error).with_context("setting the destination mode"))?;
        }
        Ok(())
    }
}

fn existing_directories(destination: &Root, directories: &[(Components, u32)]) -> BTreeSet<Components> {
    directories
        .iter()
        .filter(|(path, _)| {
            destination
                .metadata(to_path(path))
                .is_ok_and(|metadata| metadata.kind == FileKind::Directory)
        })
        .map(|(path, _)| path.clone())
        .collect()
}

/// Refuses when a link that stays in the destination would lead further out than it does now.
fn check_kept_links(destination: &Root, stage: &OsStr, published: &Published<'_>, budget: &Arc<Budget>) -> Result<()> {
    let current = Published { links: None, roots: vec![destination] };
    let mut pending = vec![Components::new()];
    while let Some(directory) = pending.pop() {
        for (name, kind) in destination_entries(destination, listed(&to_path(&directory)))? {
            budget.checkpoint()?;
            if directory.is_empty() && name == stage {
                continue;
            }
            let mut path = directory.clone();
            path.push(name.into_vec());
            match kind {
                FileKind::Directory => pending.push(path),
                FileKind::Symlink => {
                    let entry = to_path(&path);
                    let lead = |tree: &Published<'_>| {
                        tree.follow(&path).map_err(|error| io_error(&error, entry.as_os_str().as_bytes()))
                    };
                    let after = lead(published)?;
                    if after != Lead::Inside && after > lead(&current)? {
                        return Err(Error::unsafe_entry(
                            entry.as_os_str().as_bytes(),
                            "symbolic link in the destination would escape it through a replaced link",
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// A tree as it will be: links that are not created yet, then the first root that has a path.
struct Published<'a> {
    links: Option<&'a BTreeMap<Components, EntryMeta>>,
    roots: Vec<&'a Root>,
}

impl Published<'_> {
    /// Follows `link` to its end.
    fn follow(&self, link: &Components) -> io::Result<Lead> {
        let mut pending: Components = link.iter().rev().cloned().collect();
        let mut reached: Components = Vec::new();
        let mut followed = 0;
        while let Some(part) = pending.pop() {
            match part.as_slice() {
                b"" | b"." => {}
                b".." => {
                    if reached.pop().is_none() {
                        return Ok(Lead::Outside);
                    }
                }
                _ => {
                    reached.push(part);
                    match self.node(&reached)? {
                        Node::Directory => {}
                        // Nothing is below a name that is not a directory.
                        Node::Other => {
                            let climbs = pending.iter().any(|part| part == b"..");
                            return Ok(if climbs { Lead::Unknown } else { Lead::Inside });
                        }
                        Node::Link(target) => {
                            // Only a link that was in the destination can be absolute.
                            if target.as_bytes().first() == Some(&b'/') {
                                return Ok(Lead::Outside);
                            }
                            followed += 1;
                            if followed > MAX_FOLLOWED_LINKS {
                                return Ok(Lead::Inside);
                            }
                            reached.pop();
                            pending.extend(target.as_bytes().rsplit(|byte| *byte == b'/').map(<[u8]>::to_vec));
                        }
                    }
                }
            }
        }
        Ok(Lead::Inside)
    }

    fn node(&self, components: &Components) -> io::Result<Node> {
        #[cfg(test)]
        tests::LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
        if let Some(meta) = self.links.and_then(|links| links.get(components)) {
            return Ok(Node::Link(OsStr::from_bytes(meta.link.as_deref().unwrap_or_default()).to_os_string()));
        }
        let path = &to_path(components);
        for root in &self.roots {
            match root.metadata(path) {
                Ok(metadata) => {
                    return Ok(match metadata.kind {
                        FileKind::Directory => Node::Directory,
                        FileKind::Symlink => Node::Link(root.read_link(path)?),
                        _ => Node::Other,
                    });
                }
                // The destination can have a link where the stage has a directory.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory | io::ErrorKind::InvalidFilename
                    ) || error.raw_os_error() == Some(libc::ELOOP) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Node::Other)
    }
}

fn contained(entry: &[u8], link: &Components, target: &[u8]) -> Result<()> {
    if target.first() == Some(&b'/') {
        return Err(Error::unsafe_entry(entry, "symbolic link target is absolute"));
    }
    let mut depth = link.len().saturating_sub(1);
    for part in target.split(|byte| *byte == b'/') {
        match part {
            b"" | b"." => {}
            b".." => {
                if depth == 0 {
                    return Err(Error::unsafe_entry(
                        entry,
                        "symbolic link target escapes the extraction root",
                    ));
                }
                depth -= 1;
            }
            _ => depth += 1,
        }
    }
    Ok(())
}

fn publish(state: &State<'_>, placement: &mut Placement, budget: &Arc<Budget>) -> Result<()> {
    let name = placement
        .stage_name
        .clone()
        .expect("a stage exists while extracting");
    match &placement.target {
        Target::Fresh { parent, leaf, .. } => parent
            .rename(Path::new(&name), Path::new(leaf), RenameMode::NoReplace)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    Error::new(ErrorKind::Collision, "destination appeared during extraction")
                } else {
                    Error::from_host(&error).with_context("publishing the extracted tree")
                }
            }),
        Target::Existing { destination } => {
            let stage = Path::new(&name);
            check_conflicts(destination, stage, Path::new(""), state.policy.collision, budget)?;
            let mut merge = Merge { destination, stage, budget, can_exchange: true, done: Vec::new() };
            if let Err(error) = merge.directory(Path::new("")) {
                let undone = merge.undo();
                if undone.failed.is_empty() {
                    return Err(error);
                }
                let mut context = format!("entries that could not be put back: {}", undone.failed.len());
                if !undone.replaced.is_empty() {
                    context.push_str(&format!("; what they replaced is in {} in the destination", stage.display()));
                    if let Err(error) = merge.keep(&undone.replaced) {
                        context.push_str(&format!(", with new entries whose links can lead out of it ({error})"));
                    }
                    // Cleaning up must not remove it.
                    placement.stage_name = None;
                }
                return Err(error.with_context(&context));
            }
            remove_tree(destination, stage).map_err(|error| Error::from_host(&error))
        }
    }
}

fn join(base: &Path, name: &OsStr) -> PathBuf {
    if base.as_os_str().is_empty() {
        PathBuf::from(name)
    } else {
        base.join(name)
    }
}

fn check_conflicts(
    destination: &Root,
    stage: &Path,
    relative: &Path,
    collision: Collision,
    budget: &Arc<Budget>,
) -> Result<()> {
    let staged = join(stage, relative.as_os_str());
    let entries = destination_entries(destination, &staged)?;
    for entry in entries {
        budget.checkpoint()?;
        let relative_path = join(relative, &entry.0);
        let target = relative_path.clone();
        match destination.metadata(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::from_host(&error)),
            Ok(existing) => {
                if entry.1 == FileKind::Directory && existing.kind == FileKind::Directory {
                    check_conflicts(destination, stage, &relative_path, collision, budget)?;
                } else if collision == Collision::Refuse || existing.kind == FileKind::Directory {
                    return Err(already_there(&relative_path));
                }
            }
        }
    }
    Ok(())
}

fn listed(directory: &Path) -> &Path {
    if directory.as_os_str().is_empty() { Path::new(".") } else { directory }
}

fn destination_entries(destination: &Root, path: &Path) -> Result<Vec<(OsString, FileKind)>> {
    destination
        .read_dir(path)
        .map(|entries| entries.into_iter().map(|entry| (entry.name, entry.kind)).collect())
        .map_err(|error| Error::from_host(&error))
}

fn already_there(path: &Path) -> Error {
    Error::new(ErrorKind::Collision, format!("destination already has {}", path.display()))
        .with_entry(path.as_os_str().as_bytes())
}

/// Tells an entry from one that another program puts in its place, which can
/// get the same inode. It holds device, inode, size, link count and last change,
/// without the last when there are more links, since a rename of one changes it for all.
type Identity = (u64, u64, u64, u64, Option<(i64, i64)>);

/// One change of the destination, with what undoes it.
enum Step {
    /// Moved from the stage to this name.
    Added(PathBuf, Option<Identity>),
    /// Swapped with what had this name, which is in the stage now.
    Exchanged(PathBuf, Option<Identity>),
    /// What had the first name is at the second, in the stage.
    SetAside(PathBuf, PathBuf),
}

/// Moves the stage into the destination. The links were checked for the whole
/// result, and a part of it can hold one that leads outside, so a merge that
/// stops puts everything back.
struct Merge<'a> {
    destination: &'a Root,
    stage: &'a Path,
    budget: &'a Arc<Budget>,
    can_exchange: bool,
    done: Vec<Step>,
}

impl Merge<'_> {
    fn directory(&mut self, relative: &Path) -> Result<()> {
        for (name, kind) in destination_entries(self.destination, &join(self.stage, relative.as_os_str()))? {
            self.budget.checkpoint()?;
            let path = join(relative, &name);
            match self.destination.metadata(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => self.add(path)?,
                Err(error) => return Err(Error::from_host(&error)),
                Ok(existing) if existing.kind != FileKind::Directory => self.replace(path)?,
                Ok(_) if kind == FileKind::Directory => self.directory(&path)?,
                Ok(_) => return Err(already_there(&path)),
            }
        }
        Ok(())
    }

    fn identity(&self, path: &Path) -> io::Result<Identity> {
        let now = self.destination.metadata(path)?;
        let changed = (now.kind == FileKind::Directory || now.link_count == 1).then_some(now.changed);
        Ok((now.device, now.inode, now.size, now.link_count, changed))
    }

    fn add(&mut self, path: PathBuf) -> Result<()> {
        self.destination
            .rename(self.stage.join(&path), &path, RenameMode::NoReplace)
            .map_err(|error| rename_error(&error, &path))?;
        let identity = self.identity(&path);
        self.done.push(Step::Added(path, identity.as_ref().ok().copied()));
        identity.map(drop).map_err(|error| Error::from_host(&error))
    }

    fn replace(&mut self, path: PathBuf) -> Result<()> {
        if self.can_exchange {
            match self.destination.rename(self.stage.join(&path), &path, RenameMode::Exchange) {
                Ok(()) => {
                    self.done.push(Step::Exchanged(path.clone(), self.identity(&path).ok()));
                    return self.took_no_directory(&self.stage.join(&path), &path);
                }
                Err(error)
                    if matches!(
                        error.raw_os_error(),
                        Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)
                    ) =>
                {
                    self.can_exchange = false;
                }
                Err(error) => return Err(rename_error(&error, &path)),
            }
        }
        let aside = self.stage.join(temporary_name("old-"));
        self.destination
            .rename(&path, &aside, RenameMode::NoReplace)
            .map_err(|error| rename_error(&error, &path))?;
        self.done.push(Step::SetAside(path.clone(), aside.clone()));
        self.took_no_directory(&aside, &path)?;
        self.add(path)
    }

    /// The stage is removed in the end. A directory that came in the meantime must not go with it.
    fn took_no_directory(&self, taken: &Path, path: &Path) -> Result<()> {
        match self.destination.metadata(taken) {
            Ok(metadata) if metadata.kind != FileKind::Directory => Ok(()),
            Ok(_) => Err(already_there(path)),
            Err(error) => Err(Error::from_host(&error)),
        }
    }

    fn undo(&mut self) -> Undone {
        let mut undone = Undone { failed: BTreeSet::new(), replaced: Vec::new() };
        while let Some(step) = self.done.pop() {
            let (path, replaced) = match step {
                Step::Added(path, identity) => {
                    let back = self.take_back(&path, identity, RenameMode::NoReplace);
                    if back.is_ok_and(|back| back != Back::Occupied) {
                        continue;
                    }
                    (path, None)
                }
                Step::Exchanged(path, identity) => {
                    let taken = self.stage.join(&path);
                    let back = match self.take_back(&path, identity, RenameMode::Exchange) {
                        Ok(Back::Gone) => self
                            .destination
                            .rename(&taken, &path, RenameMode::NoReplace)
                            .map(|()| Back::Done),
                        back => back,
                    };
                    if back.is_ok_and(|back| back == Back::Done) {
                        continue;
                    }
                    (path, Some(taken))
                }
                Step::SetAside(path, aside) => {
                    if self.destination.rename(&aside, &path, RenameMode::NoReplace).is_ok() {
                        continue;
                    }
                    (path, Some(aside))
                }
            };
            undone.replaced.extend(replaced.map(|taken| (taken, path.clone())));
            undone.failed.insert(path);
        }
        undone
    }

    fn take_back(&self, path: &Path, identity: Option<Identity>, mode: RenameMode) -> io::Result<Back> {
        match self.identity(path) {
            Ok(found) if Some(found) == identity => {
                self.destination.rename(path, self.stage.join(path), mode).map(|()| Back::Done)
            }
            Ok(_) => Ok(Back::Occupied),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Back::Gone),
            Err(error) => Err(error),
        }
    }

    /// Leaves only what was replaced in the stage, each at its old path. The new
    /// links are only known to be safe in the destination. The old ones lead no
    /// further out than before, since they are deeper down now, and what they go
    /// through is a directory as it was or is not there.
    fn keep(&self, replaced: &[(PathBuf, PathBuf)]) -> io::Result<()> {
        let taken = replaced.iter().map(|(taken, _)| taken.clone()).collect();
        let above = replaced
            .iter()
            .flat_map(|(_, path)| path.ancestors().skip(1))
            .map(|directory| self.stage.join(directory))
            .collect();
        self.prune(self.stage, &taken, &above)?;
        for (taken, path) in replaced {
            let place = self.stage.join(path);
            if *taken != place {
                self.destination.rename(taken, place, RenameMode::NoReplace)?;
            }
        }
        Ok(())
    }

    fn prune(&self, directory: &Path, taken: &BTreeSet<PathBuf>, above: &BTreeSet<PathBuf>) -> io::Result<()> {
        self.destination.set_mode(directory, 0o700)?;
        for entry in self.destination.read_dir(directory)? {
            let path = directory.join(entry.name);
            if above.contains(&path) {
                self.prune(&path, taken, above)?;
            } else if !taken.contains(&path) {
                remove_tree(self.destination, &path)?;
            }
        }
        Ok(())
    }
}

#[derive(Eq, PartialEq)]
enum Back {
    Done,
    /// Another program has removed the new entry.
    Gone,
    /// Another program has put its own entry there.
    Occupied,
}

struct Undone {
    failed: BTreeSet<PathBuf>,
    /// Where each entry is now that could not go back, and the path it had.
    replaced: Vec<(PathBuf, PathBuf)>,
}

fn rename_error(error: &io::Error, path: &Path) -> Error {
    if error.kind() == io::ErrorKind::AlreadyExists {
        Error::new(
            ErrorKind::Collision,
            format!("{} appeared in the destination during publication", path.display()),
        )
        .with_entry(path.as_os_str().as_bytes())
    } else {
        Error::from_host(error).with_entry(path.as_os_str().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsh_codec::Limits;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    thread_local! {
        pub(super) static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn long_links_are_followed_to_the_first_name_that_is_not_a_directory() {
        let base = tempfile::tempdir().unwrap();
        fs::create_dir_all(base.path().join("d/sub")).unwrap();
        fs::write(base.path().join("d/file"), "").unwrap();
        let root = Root::open(base.path()).unwrap();
        let tree = Published { links: None, roots: vec![&root] };
        let below = "/x".repeat(400);
        for (name, target, lead, lookups) in [
            ("missing", format!("d/none{below}"), Lead::Inside, 3),
            ("file", format!("d/file{below}"), Lead::Inside, 3),
            ("climbs", format!("d/none{below}/.."), Lead::Unknown, 3),
            ("real", "d/sub/..".to_owned(), Lead::Inside, 3),
            ("out", "d/../..".to_owned(), Lead::Outside, 2),
        ] {
            symlink(&target, base.path().join(name)).unwrap();
            LOOKUPS.set(0);
            assert!(tree.follow(&vec![name.as_bytes().to_vec()]).unwrap() == lead, "{name}");
            assert_eq!(LOOKUPS.get(), lookups, "{name}");
        }
        LOOKUPS.set(0);
        for index in 0..200 {
            let name = format!("many{index}");
            symlink(format!("none{index}{below}"), base.path().join(&name)).unwrap();
            tree.follow(&vec![name.into_bytes()]).unwrap();
        }
        assert_eq!(LOOKUPS.get(), 400);
    }

    fn tree(directory: &Path) -> BTreeMap<PathBuf, String> {
        let mut found = BTreeMap::new();
        let mut pending = vec![directory.to_path_buf()];
        while let Some(next) = pending.pop() {
            for entry in fs::read_dir(next).unwrap() {
                let path = entry.unwrap().path();
                let kind = fs::symlink_metadata(&path).unwrap().file_type();
                let what = if kind.is_symlink() {
                    format!("link {}", fs::read_link(&path).unwrap().display())
                } else if kind.is_dir() {
                    pending.push(path.clone());
                    "directory".to_owned()
                } else {
                    fs::read_to_string(&path).unwrap()
                };
                found.insert(path.strip_prefix(directory).unwrap().to_path_buf(), what);
            }
        }
        found
    }

    #[test]
    fn a_merge_that_stops_puts_everything_back_with_and_without_exchange() {
        for can_exchange in [true, false] {
            for steps in 0.. {
                let base = tempfile::tempdir().unwrap();
                let dest = base.path();
                fs::create_dir_all(dest.join("both/kept")).unwrap();
                fs::create_dir_all(dest.join("stage/both/new/deep")).unwrap();
                fs::create_dir_all(dest.join("stage/was-link")).unwrap();
                for (name, text) in [
                    ("file", "old"),
                    ("both/file", "old"),
                    ("stage/file", "new"),
                    ("stage/both/file", "new"),
                    ("stage/both/new/deep/file", "new"),
                    ("stage/was-link/file", "new"),
                    ("stage/link", "new"),
                ] {
                    fs::write(dest.join(name), text).unwrap();
                }
                fs::hard_link(dest.join("stage/file"), dest.join("stage/both/new/hard")).unwrap();
                fs::hard_link(dest.join("stage/file"), dest.join("stage/hard")).unwrap();
                symlink("both", dest.join("link")).unwrap();
                symlink("both", dest.join("was-link")).unwrap();
                symlink("file", dest.join("stage/both/link")).unwrap();
                let before = tree(dest);
                let checks = AtomicUsize::new(0);
                let budget = Budget::new(Limits::default(), move || checks.fetch_add(1, Ordering::Relaxed) == steps);
                let root = Root::open(dest).unwrap();
                let stage = Path::new("stage");
                let mut merge = Merge { destination: &root, stage, budget: &budget, can_exchange, done: Vec::new() };
                if merge.directory(Path::new("")).is_err() {
                    // The first two stops can come before any change, if `both` is listed first.
                    assert!(steps < 2 || !merge.done.is_empty());
                    assert_eq!(merge.undo().failed.len(), 0);
                    assert_eq!(tree(dest), before, "{can_exchange} {steps}");
                    continue;
                }
                assert!(steps > 5);
                remove_tree(&root, stage).unwrap();
                let after = tree(dest);
                for name in ["file", "both/file", "both/link", "both/new/deep/file", "was-link/file", "link"] {
                    assert_eq!(fs::read_to_string(dest.join(name)).unwrap(), "new", "{can_exchange} {name}");
                }
                assert_eq!(after.len(), 13, "{after:?}");
                break;
            }
        }
    }

    #[test]
    fn hard_links_go_back_though_each_rename_changes_all() {
        let base = tempfile::tempdir().unwrap();
        let dest = base.path();
        fs::create_dir(dest.join("stage")).unwrap();
        fs::write(dest.join("a"), "old").unwrap();
        fs::write(dest.join("stage/a"), "new").unwrap();
        fs::hard_link(dest.join("stage/a"), dest.join("stage/b")).unwrap();
        fs::hard_link(dest.join("stage/a"), dest.join("stage/c")).unwrap();
        let before = tree(dest);
        let checks = AtomicUsize::new(0);
        let budget = Budget::new(Limits::default(), move || {
            // Longer than the steps of a file system's clock.
            std::thread::sleep(std::time::Duration::from_millis(20));
            checks.fetch_add(1, Ordering::Relaxed) == 2
        });
        let root = Root::open(dest).unwrap();
        let stage = Path::new("stage");
        let mut merge = Merge { destination: &root, stage, budget: &budget, can_exchange: true, done: Vec::new() };
        assert!(merge.directory(Path::new("")).is_err());
        assert_eq!(merge.done.len(), 2);
        assert_eq!(merge.undo().failed.len(), 0);
        assert_eq!(tree(dest), before);
    }

    #[test]
    fn what_was_replaced_is_kept_when_it_can_not_go_back() {
        for can_exchange in [true, false] {
            let base = tempfile::tempdir().unwrap();
            let dest = base.path();
            fs::create_dir_all(dest.join("d/sub")).unwrap();
            fs::create_dir_all(dest.join("stage/d")).unwrap();
            for (name, target) in [("d/x", "sub"), ("d/t", "x/.."), ("d/u", "../d/x/.."), ("t", "d/t/..")] {
                symlink(target, dest.join(name)).unwrap();
                symlink("new", dest.join("stage").join(name)).unwrap();
            }
            fs::write(dest.join("d/file"), "old").unwrap();
            fs::write(dest.join("stage/d/file"), "new").unwrap();
            fs::write(dest.join("stage/d/added"), "new").unwrap();
            let before = tree(dest);
            let root = Root::open(dest).unwrap();
            let budget = Budget::uncancelable(Limits::default());
            let stage = Path::new("stage");
            let mut merge = Merge { destination: &root, stage, budget: &budget, can_exchange, done: Vec::new() };
            merge.directory(Path::new("")).unwrap();
            // Another program moves the directory away and makes a new one with other files.
            fs::rename(dest.join("d"), dest.join("moved")).unwrap();
            fs::create_dir(dest.join("d")).unwrap();
            for name in ["x", "t", "u", "file"] {
                fs::create_dir(dest.join("d").join(name)).unwrap();
            }
            let undone = merge.undo();
            assert_eq!(undone.failed.len(), 4);
            for name in ["x", "t", "u", "file"] {
                assert!(dest.join("d").join(name).is_dir(), "{name}");
            }
            assert_eq!(fs::read_link(dest.join("t")).unwrap(), Path::new("d/t/.."));
            assert_eq!(undone.replaced.len(), 4);
            merge.keep(&undone.replaced).unwrap();
            let found = tree(&dest.join(stage));
            assert_eq!(found.len(), 5, "{found:?}");
            let old = Root::open(dest.join(stage)).unwrap();
            for (path, what) in &found {
                assert_eq!(before.get(path), Some(what), "{path:?}");
                let components: Components =
                    path.components().map(|part| part.as_os_str().as_bytes().to_vec()).collect();
                let tree = Published { links: None, roots: vec![&old] };
                assert!(tree.follow(&components).unwrap() != Lead::Outside, "{path:?}");
            }
        }
    }

    #[test]
    fn a_directory_that_came_in_the_meantime_is_not_removed() {
        for can_exchange in [true, false] {
            let base = tempfile::tempdir().unwrap();
            fs::create_dir_all(base.path().join("name/precious")).unwrap();
            fs::create_dir(base.path().join("stage")).unwrap();
            fs::write(base.path().join("stage/name"), "new").unwrap();
            let before = tree(base.path());
            let root = Root::open(base.path()).unwrap();
            let budget = Budget::uncancelable(Limits::default());
            let stage = Path::new("stage");
            let mut merge = Merge { destination: &root, stage, budget: &budget, can_exchange, done: Vec::new() };
            let error = merge.replace(PathBuf::from("name")).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Collision);
            assert_eq!(merge.undo().failed.len(), 0);
            assert_eq!(tree(base.path()), before);
        }
    }
}
