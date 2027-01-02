//! The part of a project's `xsht-config.ini` that decides how a program
//! loads: where the config is and which module roots it names.
//!
//! The runner, the interactive shell, and the tools all find project module
//! roots here, so a `use` that checks is a `use` that loads. Everything else
//! in the file configures tools and is read by them alone.

use crate::runtime::value::{RecordMap, Value};
use crate::source::{SourceId, Span};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const PROJECT_CONFIG_FILE_NAME: &str = "xsht-config.ini";

const MODULE_PATH_KEY: &str = "module_path";

/// The directory of the nearest project config governing `file`: the file's
/// own directory, or else the closest directory above it, all the way to the
/// filesystem root. A relative path is joined onto the current directory
/// first, without resolving symbolic links, so the answer does not depend on
/// where the command was started from.
///
/// A directory at or below the current directory comes back relative to it,
/// so paths built from it read like the paths the user wrote.
pub fn nearest_project_config_dir(file: &Path) -> Option<PathBuf> {
    let cwd = if file.is_absolute() {
        None
    } else {
        Some(std::env::current_dir().ok()?)
    };
    nearest_project_config_dir_with(file, cwd.as_deref(), |path| path.is_file())
}

fn nearest_project_config_dir_with(
    file: &Path,
    cwd: Option<&Path>,
    mut config_exists: impl FnMut(&Path) -> bool,
) -> Option<PathBuf> {
    let cwd = if file.is_absolute() { None } else { Some(cwd?) };
    let absolute = match &cwd {
        Some(cwd) => lexically_normalized(&cwd.join(file)),
        None => lexically_normalized(file),
    };
    let dir = absolute
        .parent()?
        .ancestors()
        .find(|dir| config_exists(&dir.join(PROJECT_CONFIG_FILE_NAME)))?;
    let Some(cwd) = cwd else {
        return Some(dir.to_path_buf());
    };
    Some(match dir.strip_prefix(lexically_normalized(cwd)) {
        Ok(below) if below.as_os_str().is_empty() => PathBuf::from("."),
        Ok(below) => below.to_path_buf(),
        Err(_) => dir.to_path_buf(),
    })
}

/// A research-only observation of the exact project-config discovery walk.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProjectConfigDiscovery {
    /// For a relative entry, the cwd used by discovery, not a later sample.
    pub cwd: Option<PathBuf>,
    pub cwd_error: Option<io::ErrorKind>,
    pub probes: Vec<ProjectConfigProbe>,
    /// The directory returned by ordinary discovery (possibly relative).
    /// Any selection is outside the first static-reuse eligibility scope,
    /// regardless of whether the config later returns roots or disappears.
    pub selected: Option<PathBuf>,
    pub reached_filesystem_root: bool,
    pub resolution: Option<ProjectConfigResolution>,
    /// Research-only bytes from the read that supplied the selected roots.
    /// Non-atomic evidence, not a stable snapshot or reuse authority.
    pub selected_read: Option<SelectedProjectConfigRead>,
    selected_probe_stamp: Option<ProjectConfigFileStamp>,
}

/// Sampled regular-file identity; equality is not an immutability proof.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectConfigFileStamp {
    pub device: u64,
    pub inode: u64,
    pub mode: u32,
    pub bytes: u64,
    pub mtime: i64,
    pub mtime_nsec: i64,
    pub ctime: i64,
    pub ctime_nsec: i64,
}

impl ProjectConfigFileStamp {
    fn from_metadata(metadata: &fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        metadata.is_file().then(|| Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            mode: metadata.mode(),
            bytes: metadata.len(),
            mtime: metadata.mtime(),
            mtime_nsec: metadata.mtime_nsec(),
            ctime: metadata.ctime(),
            ctime_nsec: metadata.ctime_nsec(),
        })
    }
}

/// Selected config contents and ordered roots used in the same load.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelectedProjectConfigRead {
    pub path: PathBuf,
    pub stamp: ProjectConfigFileStamp,
    pub blake3: [u8; 32],
    pub module_roots: Vec<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectConfigProbe {
    pub path: PathBuf,
    pub followed: ProjectConfigProbeKind,
    /// When followed metadata returned NotFound, inspect this same candidate
    /// without following its final link. This is evidence only; it never
    /// changes the ordinary discovery decision or asserts atomic absence.
    /// Followed regular-file results may be links to files; no independent
    /// no-follow observation is collected for those selected candidates.
    pub no_follow_after_not_found: Option<ProjectConfigProbeKind>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectConfigProbeKind {
    RegularFile,
    Symlink,
    OtherEntry,
    NotFound,
    MetadataError(io::ErrorKind),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectConfigResolution {
    NoSelectedConfig,
    /// The ordinary selected-config read returned roots, possibly empty if
    /// the selected file vanished before the read. This is not a read proof.
    SelectedReturnedRoots,
    SelectedUnreadable,
    SelectedError,
}

fn config_probe_kind(result: io::Result<fs::Metadata>) -> ProjectConfigProbeKind {
    match result {
        Ok(metadata) if metadata.is_file() => ProjectConfigProbeKind::RegularFile,
        Ok(metadata) if metadata.file_type().is_symlink() => ProjectConfigProbeKind::Symlink,
        Ok(_) => ProjectConfigProbeKind::OtherEntry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => ProjectConfigProbeKind::NotFound,
        Err(error) => ProjectConfigProbeKind::MetadataError(error.kind()),
    }
}

fn observe_config_candidate_with_stamp(path: &Path) -> (ProjectConfigProbe, Option<ProjectConfigFileStamp>) {
    // One followed result supplies ordinary selection and research stamp.
    let metadata = fs::metadata(path);
    let stamp = metadata.as_ref().ok().and_then(ProjectConfigFileStamp::from_metadata);
    let followed = config_probe_kind(metadata);
    let no_follow_after_not_found = (followed == ProjectConfigProbeKind::NotFound)
        .then(|| config_probe_kind(fs::symlink_metadata(path)));
    (ProjectConfigProbe { path: path.to_owned(), followed, no_follow_after_not_found }, stamp)
}

#[cfg(test)]
fn observe_config_candidate(path: &Path) -> ProjectConfigProbe {
    observe_config_candidate_with_stamp(path).0
}

fn nearest_project_config_dir_observed(file: &Path, discovery: &mut ProjectConfigDiscovery) -> Option<PathBuf> {
    let cwd = if file.is_absolute() {
        None
    } else {
        match std::env::current_dir() {
            Ok(cwd) => Some(cwd),
            Err(error) => {
                discovery.cwd_error = Some(error.kind());
                return None;
            }
        }
    };
    let mut selected_stamp = None;
    let selected = nearest_project_config_dir_observed_with(file, cwd, discovery, |path| {
        let (probe, stamp) = observe_config_candidate_with_stamp(path);
        selected_stamp = stamp;
        probe
    });
    discovery.selected_probe_stamp = selected.as_ref().and(selected_stamp);
    selected
}

fn nearest_project_config_dir_observed_with(
    file: &Path,
    cwd: Option<PathBuf>,
    discovery: &mut ProjectConfigDiscovery,
    mut observe: impl FnMut(&Path) -> ProjectConfigProbe,
) -> Option<PathBuf> {
    discovery.cwd = cwd.clone();
    let selected = nearest_project_config_dir_with(file, cwd.as_deref(), |path| {
        let probe = observe(path);
        let found = probe.followed == ProjectConfigProbeKind::RegularFile;
        discovery.probes.push(probe);
        found
    });
    discovery.reached_filesystem_root = discovery.probes.last().is_some_and(|probe| {
        probe.path.parent().is_some_and(|dir| dir.is_absolute() && dir.parent().is_none())
    });
    discovery.selected = selected.clone();
    selected
}

impl ProjectConfigDiscovery {
    /// Relative entry discovery must have used the same cwd as the later
    /// import-load capture. A failed/changed sample only refuses the opt-in
    /// witness; it does not alter ordinary project discovery or execution.
    pub(crate) fn matches_capture_cwd(&self, entry: &Path, cwd: &Path) -> bool {
        entry.is_absolute() || (self.cwd_error.is_none() && self.cwd.as_deref() == Some(cwd))
    }

    /// Research evidence for the exact absolute nearest-config prefix,
    /// dual absence before selection, and ordered roots. Never launch authority.
    pub fn selected_config_observation(&self, entry: &Path, roots: &[PathBuf]) -> Option<&SelectedProjectConfigRead> {
        let read = self.selected_read.as_ref()?;
        let selected = self.selected.as_ref()?;
        if !entry.is_absolute() || lexically_normalized(entry).as_os_str() != entry.as_os_str()
            || self.cwd.is_some() || self.cwd_error.is_some()
            || self.resolution != Some(ProjectConfigResolution::SelectedReturnedRoots)
            || self.selected_probe_stamp.as_ref() != Some(&read.stamp)
            || read.path != selected.join(PROJECT_CONFIG_FILE_NAME)
            || roots != read.module_roots.as_slice()
            || self.probes.is_empty() || self.probes.len() > 256
        {
            return None;
        }
        let mut ancestors = entry.parent()?.ancestors();
        let (last, prefix) = self.probes.split_last()?;
        for probe in prefix {
            if probe.path != ancestors.next()?.join(PROJECT_CONFIG_FILE_NAME)
                || probe.followed != ProjectConfigProbeKind::NotFound
                || probe.no_follow_after_not_found != Some(ProjectConfigProbeKind::NotFound)
            {
                return None;
            }
        }
        if ancestors.next()? != selected || last.path != read.path
            || last.followed != ProjectConfigProbeKind::RegularFile
            || last.no_follow_after_not_found.is_some()
            || self.reached_filesystem_root != selected.parent().is_none()
        {
            return None;
        }
        Some(read)
    }
}

/// `path` with `.` components dropped and each `..` cancelling the component
/// before it. Symbolic links are not consulted: a script reached through a
/// link belongs to the project the link is in.
fn lexically_normalized(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component);
                }
            }
            other => normalized.push(other),
        }
    }
    normalized
}

/// Reads and decodes the project config at `path`. `None` means the file does
/// not exist; a file that cannot be read or decoded is an error.
pub fn read_project_config(path: &Path) -> Result<Option<RecordMap>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "failed to read {PROJECT_CONFIG_FILE_NAME} '{}': {error}",
                path.display()
            ));
        }
    };
    decode_project_config(path, &text)
}

fn decode_project_config(path: &Path, text: &str) -> Result<Option<RecordMap>, String> {
    let span = Span::new(SourceId::new(0), 0, 0);
    match crate::modules::ini::decode(text, span) {
        Ok(Value::Record(fields)) => Ok(Some(fields)),
        Ok(_) => Err(format!(
            "invalid {PROJECT_CONFIG_FILE_NAME} '{}': the file must decode to a record",
            path.display()
        )),
        Err(error) => Err(format!(
            "invalid {PROJECT_CONFIG_FILE_NAME} '{}': {}",
            path.display(),
            error.message
        )),
    }
}

const CONFIG_OBSERVATION_MAX_BYTES: u64 = 1 << 20;

fn nofollow_stamp(path: &Path) -> Option<ProjectConfigFileStamp> {
    ProjectConfigFileStamp::from_metadata(&fs::symlink_metadata(path).ok()?)
}

fn read_project_config_observed(
    path: &Path, selected: &ProjectConfigFileStamp,
) -> Result<(Option<RecordMap>, Option<SelectedProjectConfigRead>), String> {
    use std::io::Read;
    let read = || -> io::Result<(String, Option<SelectedProjectConfigRead>)> {
        let before_path = nofollow_stamp(path);
        let mut file = fs::File::open(path)?;
        let before_handle = file.metadata().ok().as_ref().and_then(ProjectConfigFileStamp::from_metadata);
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        let after_handle = file.metadata().ok().as_ref().and_then(ProjectConfigFileStamp::from_metadata);
        let after_path = nofollow_stamp(path);
        let evidence = selected_read_evidence(path, selected, [&before_path, &before_handle, &after_handle, &after_path], &text);
        Ok((text, evidence))
    };
    let (text, evidence) = match read() {
        Ok(result) => result,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((None, None)),
        Err(error) => return Err(format!("failed to read {PROJECT_CONFIG_FILE_NAME} '{}': {error}", path.display())),
    };
    // Decode exactly the captured bytes, never a second file read.
    Ok((decode_project_config(path, &text)?, evidence))
}

fn selected_read_evidence(
    path: &Path, selected: &ProjectConfigFileStamp,
    samples: [&Option<ProjectConfigFileStamp>; 4], text: &str,
) -> Option<SelectedProjectConfigRead> {
    if !path.is_absolute() || lexically_normalized(path).as_os_str() != path.as_os_str()
        || selected.bytes > CONFIG_OBSERVATION_MAX_BYTES
        || text.len() as u64 != selected.bytes
        || samples.iter().any(|sample| sample.as_ref() != Some(selected))
        || fs::canonicalize(path).ok()?.as_os_str() != path.as_os_str()
    {
        return None;
    }
    Some(SelectedProjectConfigRead {
        path: path.to_owned(), stamp: selected.clone(),
        blake3: *blake3::hash(text.as_bytes()).as_bytes(), module_roots: Vec::new(),
    })
}

/// The `module_path` entries of a decoded project config, as written. A
/// config without the key names its own directory.
pub fn configured_module_path(fields: &RecordMap) -> Result<Vec<String>, String> {
    match fields.get(MODULE_PATH_KEY) {
        None => Ok(default_module_path()),
        Some(Value::Str(entries)) => Ok(entries.split('\n').map(str::to_string).collect()),
        Some(_) => Err(format!(
            "invalid {PROJECT_CONFIG_FILE_NAME} {MODULE_PATH_KEY}: expected a list of directories, not a section"
        )),
    }
}

/// The module path of a project config that does not set one: the config's
/// own directory.
pub fn default_module_path() -> Vec<String> {
    vec![".".to_string()]
}

/// A path written in a project config, resolved from the config's directory.
pub fn resolve_project_path(config_dir: &Path, raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        config_dir.join(path)
    }
}

/// Module roots for `module_path` entries written in the config in
/// `config_dir`, in order.
pub fn module_roots(config_dir: &Path, module_path: &[String]) -> Vec<PathBuf> {
    module_path
        .iter()
        .map(|entry| resolve_project_path(config_dir, entry))
        .collect()
}

/// The project module roots of the program whose entry script is `entry`:
/// the `module_path` of the nearest project config, searched after
/// file-relative lookup and `XSH_MODULE_PATH`. An entry script with no config
/// above it has no project roots; a config that cannot be read or decoded is
/// an error.
pub fn project_module_roots(entry: &Path) -> Result<Vec<PathBuf>, String> {
    project_module_roots_from_config_dir(nearest_project_config_dir(entry))
}

/// The project module roots a program starts with. A config this process has no
/// permission to read names no roots, because a program that imports nothing
/// from them must run without it; its error comes back for the caller to report
/// when the program does not load.
pub(crate) fn runnable_project_module_roots(entry: &Path) -> Result<(Vec<PathBuf>, Option<String>), String> {
    runnable_project_module_roots_from_config_dir(nearest_project_config_dir(entry))
}

pub(crate) fn runnable_project_module_roots_observed(entry: &Path, discovery: &mut ProjectConfigDiscovery) -> Result<(Vec<PathBuf>, Option<String>), String> {
    *discovery = ProjectConfigDiscovery::default();
    let config_dir = nearest_project_config_dir_observed(entry, discovery);
    let selected = config_dir.is_some();
    let result = runnable_project_module_roots_from_config_dir_with_observation(config_dir, Some(&mut *discovery));
    discovery.resolution = Some(match (&result, selected) {
        (_, false) => ProjectConfigResolution::NoSelectedConfig,
        (Ok((_, Some(_))), true) => ProjectConfigResolution::SelectedUnreadable,
        (Ok((_, None)), true) => ProjectConfigResolution::SelectedReturnedRoots,
        (Err(_), true) => ProjectConfigResolution::SelectedError,
    });
    result
}

fn runnable_project_module_roots_from_config_dir(config_dir: Option<PathBuf>) -> Result<(Vec<PathBuf>, Option<String>), String> {
    runnable_project_module_roots_from_config_dir_with_observation(config_dir, None)
}

fn runnable_project_module_roots_from_config_dir_with_observation(
    config_dir: Option<PathBuf>, discovery: Option<&mut ProjectConfigDiscovery>,
) -> Result<(Vec<PathBuf>, Option<String>), String> {
    let Some(config_dir) = config_dir else {
        return Ok((Vec::new(), None));
    };
    let config_file = config_dir.join(PROJECT_CONFIG_FILE_NAME);
    match project_module_roots_from_config_dir_with_observation(Some(config_dir), discovery) {
        Ok(roots) => Ok((roots, None)),
        Err(message) if fs::File::open(config_file).is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied) => {
            Ok((Vec::new(), Some(message)))
        }
        Err(message) => Err(message),
    }
}

fn project_module_roots_from_config_dir(
    config_dir: Option<PathBuf>,
) -> Result<Vec<PathBuf>, String> {
    project_module_roots_from_config_dir_with_observation(config_dir, None)
}

fn project_module_roots_from_config_dir_with_observation(
    config_dir: Option<PathBuf>, discovery: Option<&mut ProjectConfigDiscovery>,
) -> Result<Vec<PathBuf>, String> {
    let Some(config_dir) = config_dir else {
        return Ok(Vec::new());
    };
    let config_file = config_dir.join(PROJECT_CONFIG_FILE_NAME);
    let stamp = discovery.as_ref().and_then(|discovery| discovery.selected_probe_stamp.as_ref());
    let (fields, evidence) = match stamp {
        Some(stamp) => read_project_config_observed(&config_file, stamp)?,
        None => (read_project_config(&config_file)?, None),
    };
    let Some(fields) = fields else { return Ok(Vec::new()); };
    let module_path = configured_module_path(&fields)
        .map_err(|message| format!("{message} in '{}'", config_file.display()))?;
    let roots = module_roots(&config_dir, &module_path);
    if let Some(discovery) = discovery {
        discovery.selected_read = evidence.map(|mut evidence| {
            evidence.module_roots = roots.clone();
            evidence
        });
    }
    Ok(roots)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xsh-project-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin/tools")).expect("create project tree");
        dir
    }

    #[test]
    fn project_module_roots_come_from_the_nearest_config_above_the_entry() {
        let project = temp_project("nearest");
        fs::write(
            project.join(PROJECT_CONFIG_FILE_NAME),
            "module_path = lib\n  /opt/shared\n",
        )
        .expect("write config");
        let entry = project.join("bin/tools/run.xsh");
        assert_eq!(
            project_module_roots(&entry),
            Ok(vec![project.join("lib"), PathBuf::from("/opt/shared")])
        );

        // A nearer config replaces the outer one; without `module_path` it
        // names its own directory.
        fs::write(project.join("bin").join(PROJECT_CONFIG_FILE_NAME), "").expect("write config");
        assert_eq!(
            project_module_roots(&entry),
            Ok(vec![project.join("bin").join(".")])
        );
        fs::remove_dir_all(&project).expect("remove project tree");
    }

    #[test]
    fn observed_relative_config_walk_records_cwd_and_exhaustion_without_selection() {
        // Inject the observed-candidate outcome for this pure walk control;
        // avoid process-global cwd changes and assumptions about root config.
        let cwd = PathBuf::from("/project/work");
        let entry = Path::new("bin/run.xsh");
        let mut discovery = ProjectConfigDiscovery::default();
        let selected = nearest_project_config_dir_observed_with(entry, Some(cwd.clone()), &mut discovery, |path| {
            ProjectConfigProbe {
                path: path.to_owned(),
                followed: ProjectConfigProbeKind::NotFound,
                no_follow_after_not_found: Some(ProjectConfigProbeKind::NotFound),
            }
        });
        assert!(selected.is_none());
        assert_eq!(discovery.selected, None);
        assert!(discovery.reached_filesystem_root);
        assert_eq!(discovery.cwd, Some(cwd.clone()));
        assert_eq!(discovery.probes.iter().map(|probe| probe.path.clone()).collect::<Vec<_>>(), vec![
            PathBuf::from("/project/work/bin/xsht-config.ini"),
            PathBuf::from("/project/work/xsht-config.ini"),
            PathBuf::from("/project/xsht-config.ini"),
            PathBuf::from("/xsht-config.ini"),
        ]);
        assert!(discovery.matches_capture_cwd(entry, &cwd));
        assert!(!discovery.matches_capture_cwd(entry, Path::new("/different")));
        assert!(discovery.matches_capture_cwd(Path::new("/absolute/run.xsh"), Path::new("/different")));
        discovery.cwd_error = Some(io::ErrorKind::NotFound);
        assert!(!discovery.matches_capture_cwd(entry, &cwd));
        discovery.cwd_error = None;
        discovery.cwd = None;
        assert!(!discovery.matches_capture_cwd(entry, &cwd));
    }

    #[test]
    fn observed_config_walk_uses_the_same_selection_and_stops_at_the_nearest_file() {
        let project = temp_project("observed");
        let nearest = project.join("bin").join(PROJECT_CONFIG_FILE_NAME);
        let missing = project.join("bin/tools").join(PROJECT_CONFIG_FILE_NAME);
        fs::write(&nearest, "module_path = lib\n").expect("nearest config");
        fs::write(project.join(PROJECT_CONFIG_FILE_NAME), "module_path = outer\n").expect("outer config");
        let entry = project.join("bin/tools/run.xsh");
        let mut discovery = ProjectConfigDiscovery::default();
        let ordinary = runnable_project_module_roots(&entry);
        assert_eq!(runnable_project_module_roots_observed(&entry, &mut discovery), ordinary);
        assert_eq!(ordinary, Ok((vec![project.join("bin/lib")], None)));
        assert_eq!(discovery.selected, Some(project.join("bin")));
        assert_eq!(discovery.resolution, Some(ProjectConfigResolution::SelectedReturnedRoots));
        assert!(!discovery.reached_filesystem_root);
        assert_eq!(discovery.probes, vec![
            ProjectConfigProbe { path: missing, followed: ProjectConfigProbeKind::NotFound, no_follow_after_not_found: Some(ProjectConfigProbeKind::NotFound) },
            ProjectConfigProbe { path: nearest, followed: ProjectConfigProbeKind::RegularFile, no_follow_after_not_found: None },
        ]);
        fs::remove_dir_all(&project).expect("remove project tree");
    }

    #[test]
    fn observed_config_walk_distinguishes_nonregular_dangling_and_metadata_error() {
        let project = temp_project("observed-nonregular");
        let nearest = project.join("bin/tools").join(PROJECT_CONFIG_FILE_NAME);
        let middle = project.join("bin").join(PROJECT_CONFIG_FILE_NAME);
        let outer = project.join(PROJECT_CONFIG_FILE_NAME);
        std::os::unix::fs::symlink(project.join("missing-target"), &nearest).expect("dangling config");
        fs::create_dir(&middle).expect("directory config");
        fs::write(&outer, "").expect("empty regular config");
        let entry = project.join("bin/tools/run.xsh");
        let mut discovery = ProjectConfigDiscovery::default();
        let ordinary = runnable_project_module_roots(&entry);
        assert_eq!(runnable_project_module_roots_observed(&entry, &mut discovery), ordinary);
        assert_eq!(ordinary, Ok((vec![project.join(".")], None)));
        assert_eq!(discovery.selected, Some(project.clone()));
        assert_eq!(discovery.probes, vec![
            ProjectConfigProbe { path: nearest, followed: ProjectConfigProbeKind::NotFound, no_follow_after_not_found: Some(ProjectConfigProbeKind::Symlink) },
            ProjectConfigProbe { path: middle, followed: ProjectConfigProbeKind::OtherEntry, no_follow_after_not_found: None },
            ProjectConfigProbe { path: outer.clone(), followed: ProjectConfigProbeKind::RegularFile, no_follow_after_not_found: None },
        ]);
        assert!(matches!(observe_config_candidate(&outer.join("child")).followed,
            ProjectConfigProbeKind::MetadataError(io::ErrorKind::NotADirectory)));
        assert_eq!(config_probe_kind(Err(io::Error::from(io::ErrorKind::PermissionDenied))),
            ProjectConfigProbeKind::MetadataError(io::ErrorKind::PermissionDenied));
        fs::write(&outer, [0xff, 0xfe]).expect("unreadable config encoding");
        let ordinary = runnable_project_module_roots(&entry);
        assert!(ordinary.is_err());
        assert_eq!(runnable_project_module_roots_observed(&entry, &mut discovery), ordinary);
        assert_eq!(discovery.resolution, Some(ProjectConfigResolution::SelectedError));
        assert_eq!(discovery.probes.len(), 3);
        fs::remove_dir_all(&project).expect("remove project tree");
    }

    #[test]
    fn selected_config_read_observation_preserves_nearest_prefix_and_root_order() {
        let project = temp_project("selected-read").canonicalize().expect("canonical project");
        let entry = project.join("bin/tools/run.xsh");
        let outer = project.join(PROJECT_CONFIG_FILE_NAME);
        let text = "module_path = lib\n  another\n";
        fs::write(&outer, text).expect("write config");
        let mut observed = ProjectConfigDiscovery::default();
        let (roots, unread) = runnable_project_module_roots_observed(&entry, &mut observed).expect("observed roots");
        assert!(unread.is_none());
        assert_eq!(roots, vec![project.join("lib"), project.join("another")]);
        assert_eq!(runnable_project_module_roots(&entry), Ok((roots.clone(), None)));
        let read = observed.selected_config_observation(&entry, &roots).expect("selected read");
        assert_eq!(read.path, outer);
        assert_eq!(read.blake3, *blake3::hash(text.as_bytes()).as_bytes());
        assert_eq!(read.stamp.bytes, text.len() as u64);
        let mut reversed = roots.clone();
        reversed.reverse();
        assert!(observed.selected_config_observation(&entry, &reversed).is_none());
        let mut wrong_order = observed.clone();
        wrong_order.probes.swap(0, 1);
        assert!(wrong_order.selected_config_observation(&entry, &roots).is_none());
        let mut fake_absence = observed.clone();
        fake_absence.probes[0].no_follow_after_not_found = Some(ProjectConfigProbeKind::Symlink);
        assert!(fake_absence.selected_config_observation(&entry, &roots).is_none());
        let mut changed_stamp = observed.clone();
        changed_stamp.selected_read.as_mut().unwrap().stamp.inode ^= 1;
        assert!(changed_stamp.selected_config_observation(&entry, &roots).is_none());

        // A fresh read really sees changed bytes, not the earlier text.
        let replacement = "module_path = lib\n  another\ntest_roots = changed.xsh\n";
        fs::write(&outer, replacement).expect("change config");
        let (again, _) = runnable_project_module_roots_observed(&entry, &mut observed).expect("reload");
        assert_eq!(again, roots);
        assert_eq!(observed.selected_config_observation(&entry, &again).unwrap().blake3,
            *blake3::hash(replacement.as_bytes()).as_bytes());

        // A fresh discovery stops at a new nearer config.
        let nearer = project.join("bin").join(PROJECT_CONFIG_FILE_NAME);
        fs::write(&nearer, "module_path = nearer\n").unwrap();
        let (shadowed, _) = runnable_project_module_roots_observed(&entry, &mut observed).expect("shadowed");
        assert_eq!(shadowed, vec![project.join("bin/nearer")]);
        assert_eq!(observed.probes.len(), 2);
        assert_eq!(observed.selected_config_observation(&entry, &shadowed).unwrap().path, nearer);
        fs::write(&nearer, "module_path lib\n").expect("malformed");
        assert_eq!(runnable_project_module_roots_observed(&entry, &mut observed),
            runnable_project_module_roots(&entry));
        assert_eq!(observed.resolution, Some(ProjectConfigResolution::SelectedError));
        assert!(observed.selected_read.is_none());
        fs::remove_dir_all(project).expect("remove project");
    }

    #[test]
    fn selected_config_read_refuses_aliases_and_mixed_read_samples() {
        let project = temp_project("read-refusal").canonicalize().expect("canonical project");
        let entry = project.join("bin/tools/run.xsh");
        let outer = project.join(PROJECT_CONFIG_FILE_NAME);
        let text = "module_path = lib\n";
        fs::write(&outer, text).unwrap();
        let stamp = nofollow_stamp(&outer).unwrap();
        let good = Some(stamp.clone());
        let mut changed = stamp.clone();
        changed.inode ^= 1;
        let changed = Some(changed);
        assert!(selected_read_evidence(&outer, &stamp, [&good, &good, &changed, &good], text).is_none());
        assert!(selected_read_evidence(&outer, &stamp, [&good, &good, &good, &good], "short").is_none());
        let mut observed = ProjectConfigDiscovery::default();
        let nearest = project.join("bin/tools").join(PROJECT_CONFIG_FILE_NAME);
        std::os::unix::fs::symlink(&outer, &nearest).unwrap();
        let result = runnable_project_module_roots_observed(&entry, &mut observed);
        assert_eq!(result, runnable_project_module_roots(&entry));
        assert!(observed.selected_read.is_none());
        // A dangling closer link must not be promoted to a dual absence.
        fs::remove_file(&nearest).unwrap();
        std::os::unix::fs::symlink(project.join("missing"), &nearest).unwrap();
        let (roots, _) = runnable_project_module_roots_observed(&entry, &mut observed).unwrap();
        assert_eq!(roots, vec![project.join("lib")]);
        assert!(observed.selected_read.is_some()); // selected regular file read did succeed
        assert!(observed.selected_config_observation(&entry, &roots).is_none()); // but prefix is not qualified evidence
        fs::remove_dir_all(project).unwrap();
    }

    #[test]
    fn selected_config_observation_refuses_oversize_and_preserves_read_failures() {
        let project = temp_project("read-bounds").canonicalize().expect("canonical project");
        let entry = project.join("bin/tools/run.xsh");
        let path = project.join(PROJECT_CONFIG_FILE_NAME);
        // A valid module path plus a large tool-only setting: the ordinary
        // decoder reads it, but the observation must not admit oversized text.
        let text = format!("module_path = lib\ntest_roots = {}\n", "x".repeat(CONFIG_OBSERVATION_MAX_BYTES as usize));
        fs::write(&path, &text).expect("large config");
        let stamp = nofollow_stamp(&path).expect("stamp");
        assert!(stamp.bytes > CONFIG_OBSERVATION_MAX_BYTES);
        let sample = Some(stamp.clone());
        assert!(selected_read_evidence(&path, &stamp, [&sample, &sample, &sample, &sample], &text).is_none());
        let mut observed = ProjectConfigDiscovery::default();
        let ordinary = runnable_project_module_roots(&entry);
        assert_eq!(runnable_project_module_roots_observed(&entry, &mut observed), ordinary);
        assert_eq!(ordinary, Ok((vec![project.join("lib")], None)));
        assert!(observed.selected_read.is_none());

        // Model the deterministic lookup/open gap: discovery found a file,
        // but the selected file vanished before either reader opened it.
        fs::remove_file(&path).expect("remove selected config");
        assert!(read_project_config(&path).expect("ordinary missing read").is_none());
        let (fields, evidence) = read_project_config_observed(&path, &stamp).expect("observed missing read");
        assert!(fields.is_none() && evidence.is_none());

        // The same gap can leave a directory in place of the selected file.
        // Unlike permission-mode fixtures, this remains an error under root.
        fs::create_dir(&path).expect("replace selected file with directory");
        let ordinary = read_project_config(&path).expect_err("ordinary directory read must fail");
        let observed = read_project_config_observed(&path, &stamp).expect_err("observed directory read must fail");
        assert_eq!(observed, ordinary);
        fs::remove_dir_all(project).expect("remove project");
    }

    #[test]
    fn parent_components_cancel_before_the_walk() {
        assert_eq!(
            lexically_normalized(Path::new("/a/b/../c/./d.xsh")),
            PathBuf::from("/a/c/d.xsh")
        );
        let config_file = PathBuf::from("/project/bin").join(PROJECT_CONFIG_FILE_NAME);
        assert_eq!(
            nearest_project_config_dir_with(
                Path::new("/project/bin/../run.xsh"),
                None,
                |path| path == config_file.as_path(),
            ),
            None
        );
        assert_eq!(
            nearest_project_config_dir_with(
                Path::new("/project/bin/tools/../run.xsh"),
                None,
                |path| path == config_file.as_path(),
            ),
            Some(PathBuf::from("/project/bin"))
        );
    }

    #[test]
    fn a_relative_entry_keeps_a_project_config_relative_to_the_working_directory() {
        let config_file = PathBuf::from("/project").join(PROJECT_CONFIG_FILE_NAME);
        assert_eq!(
            nearest_project_config_dir_with(
                Path::new("bin/run.xsh"),
                Some(Path::new("/project")),
                |path| path == config_file.as_path(),
            ),
            Some(PathBuf::from("."))
        );
    }

    #[test]
    fn an_entry_without_a_config_has_no_project_roots() {
        let config_dir = nearest_project_config_dir_with(
            Path::new("/project/bin/run.xsh"),
            None,
            |_| false,
        );
        assert_eq!(
            project_module_roots_from_config_dir(config_dir),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_malformed_config_is_an_error_not_an_empty_module_path() {
        let project = temp_project("malformed");
        let config = project.join(PROJECT_CONFIG_FILE_NAME);
        let entry = project.join("bin/run.xsh");

        fs::write(&config, "module_path lib\n").expect("write config");
        let message = project_module_roots(&entry).expect_err("undecodable config");
        assert!(
            message.starts_with("invalid xsht-config.ini '"),
            "{message}"
        );

        fs::write(&config, "[module_path]\nroot = lib\n").expect("write config");
        let message = project_module_roots(&entry).expect_err("module_path section");
        assert!(
            message.contains("module_path: expected a list of directories"),
            "{message}"
        );

        fs::write(&config, [0xff, 0xfe]).expect("write config");
        let message = project_module_roots(&entry).expect_err("non-UTF-8 config");
        assert!(
            message.starts_with("failed to read xsht-config.ini '"),
            "{message}"
        );
        fs::remove_dir_all(&project).expect("remove project tree");
    }
}
