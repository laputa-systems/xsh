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

fn observe_config_candidate(path: &Path) -> ProjectConfigProbe {
    // Path::is_file also uses followed metadata: this one result is the
    // actual selection input, including errors ordinarily treated as false.
    let followed = config_probe_kind(fs::metadata(path));
    let no_follow_after_not_found = (followed == ProjectConfigProbeKind::NotFound)
        .then(|| config_probe_kind(fs::symlink_metadata(path)));
    ProjectConfigProbe { path: path.to_owned(), followed, no_follow_after_not_found }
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
    nearest_project_config_dir_observed_with(file, cwd, discovery, observe_config_candidate)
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
    let span = Span::new(SourceId::new(0), 0, 0);
    match crate::modules::ini::decode(&text, span) {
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
    let result = runnable_project_module_roots_from_config_dir(config_dir);
    discovery.resolution = Some(match (&result, selected) {
        (_, false) => ProjectConfigResolution::NoSelectedConfig,
        (Ok((_, Some(_))), true) => ProjectConfigResolution::SelectedUnreadable,
        (Ok((_, None)), true) => ProjectConfigResolution::SelectedReturnedRoots,
        (Err(_), true) => ProjectConfigResolution::SelectedError,
    });
    result
}

fn runnable_project_module_roots_from_config_dir(config_dir: Option<PathBuf>) -> Result<(Vec<PathBuf>, Option<String>), String> {
    let Some(config_dir) = config_dir else {
        return Ok((Vec::new(), None));
    };
    let config_file = config_dir.join(PROJECT_CONFIG_FILE_NAME);
    match project_module_roots_from_config_dir(Some(config_dir)) {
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
    let Some(config_dir) = config_dir else {
        return Ok(Vec::new());
    };
    let config_file = config_dir.join(PROJECT_CONFIG_FILE_NAME);
    let Some(fields) = read_project_config(&config_file)? else {
        return Ok(Vec::new());
    };
    let module_path = configured_module_path(&fields)
        .map_err(|message| format!("{message} in '{}'", config_file.display()))?;
    Ok(module_roots(&config_dir, &module_path))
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
