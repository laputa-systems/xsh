use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// Releases that take no lock name their scopes xsh-run, xsh-spawn and
// xsh-pipeline. Those names must not be reclaimed.
pub(crate) const RUN_PREFIX: &str = "xsh-run-locked";
pub(crate) const SPAWN_PREFIX: &str = "xsh-spawn-locked";
pub(crate) const PIPELINE_PREFIX: &str = "xsh-pipeline-locked";
#[cfg(target_os = "linux")]
const SCOPE_PREFIXES: [&str; 3] = [RUN_PREFIX, SPAWN_PREFIX, PIPELINE_PREFIX];

#[cfg(target_os = "linux")]
const CPU_PERIOD_US: i64 = 100_000;
#[cfg(target_os = "linux")]
static NEXT_SCOPE_ID: AtomicU64 = AtomicU64::new(1);
#[cfg(target_os = "linux")]
use std::sync::atomic::AtomicU64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CgroupError {
    pub(crate) kind: String,
    pub(crate) message: String,
}

impl CgroupError {
    fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for CgroupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for CgroupError {}

/// Marks the OS error number a failed join reports to the parent, above the
/// bits an errno, a namespace step and a credential change use.
const JOIN_FAILED: i32 = 1 << 25;

/// The host error behind a failed join, or `None` when `error` is any other
/// spawn failure.
pub(crate) fn join_failure(error: &io::Error) -> Option<io::Error> {
    let raw = error.raw_os_error()?;
    (raw > 0 && raw & JOIN_FAILED != 0).then(|| io::Error::from_raw_os_error(raw & !JOIN_FAILED))
}

/// The hook that moves the child into the cgroup at `path`. It belongs before
/// every other step, so that the child joins with the caller's identity and
/// sees the caller's mounts.
#[cfg(target_os = "linux")]
pub(crate) fn join_hook(path: &Path) -> io::Result<impl FnMut() -> io::Result<()> + Send + Sync + 'static> {
    use rustix::fs::{Mode, OFlags};
    use std::os::unix::ffi::OsStringExt as _;
    let procs = std::ffi::CString::new(path.join("cgroup.procs").into_os_string().into_vec())?;
    Ok(move || {
        // System calls only, as a forked child requires: rustix makes them without allocating.
        let joined = rustix::fs::open(procs.as_c_str(), OFlags::WRONLY | OFlags::CLOEXEC, Mode::empty())
            .and_then(|file| rustix::io::write(&file, b"0"));
        match joined {
            Ok(_) => Ok(()),
            Err(errno) => Err(io::Error::from_raw_os_error(JOIN_FAILED | errno.raw_os_error())),
        }
    })
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn join_hook(_path: &Path) -> io::Result<fn() -> io::Result<()>> {
    Err(io::Error::from_raw_os_error(JOIN_FAILED | libc::ENOTSUP))
}

/// How long an ended scope may take to empty after its processes were killed.
const KILL_LIMIT: Duration = Duration::from_secs(5);
/// How long it may take when only its process group could be signaled.
const SIGNALED_LIMIT: Duration = Duration::from_millis(150);

/// A transient cgroup and the processes in it. Dropping the scope kills what
/// still runs there, unless `keep_survivors` gave those processes leave to
/// outlive it; a later scope then removes the directory they leave behind.
#[derive(Debug)]
pub(crate) struct CgroupScope {
    owned: Option<OwnedCgroup>,
    keep_survivors: bool,
}

#[derive(Debug)]
struct OwnedCgroup {
    path: PathBuf,
    fake_root: bool,
    /// Holds the `flock` that tells a live scope from an abandoned one.
    _lock: File,
}

impl CgroupScope {
    pub(crate) fn none() -> Self {
        Self {
            owned: None,
            keep_survivors: false,
        }
    }

    pub(crate) fn cpu_max(cpu_max: Option<i64>, prefix: &str) -> Result<Self, CgroupError> {
        let Some(cpu_max) = cpu_max else {
            return Ok(Self::none());
        };
        if cpu_max <= 0 {
            return Err(CgroupError::new("cgroup", "cpu_max must be positive"));
        }
        create_cpu_scope(cpu_max, prefix)
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.owned.as_ref().map(|owned| owned.path.as_path())
    }

    /// Lets processes that outlive the command run on after the scope ends.
    pub(crate) fn keep_survivors(&mut self) {
        self.keep_survivors = true;
    }

    /// Ends the scope as its last command left it: removed once empty, and
    /// aborted unless survivors may stay.
    pub(crate) fn close(&mut self) -> Result<(), CgroupError> {
        if !self.keep_survivors {
            return self.abort();
        }
        if self.owned.as_ref().is_some_and(|owned| owned.remove().is_ok()) {
            self.owned = None;
        }
        Ok(())
    }

    /// Kills every process in the scope and removes it.
    pub(crate) fn abort(&mut self) -> Result<(), CgroupError> {
        let Some(owned) = self.owned.take() else {
            return Ok(());
        };
        if owned.remove().is_ok() {
            return Ok(());
        }
        let killed = write_control_file(&owned.path.join("cgroup.kill"), "1", false);
        let deadline = Instant::now() + if killed.is_ok() { KILL_LIMIT } else { SIGNALED_LIMIT };
        loop {
            let Err(error) = owned.remove() else {
                return Ok(());
            };
            if Instant::now() >= deadline {
                let path = owned.path.display();
                return Err(CgroupError::new("cgroup", match killed {
                    Ok(()) => format!("failed to remove cgroup '{path}': {error}"),
                    Err(kill) => format!("failed to remove cgroup '{path}': {error}; failed to kill its processes: {kill}"),
                }));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl OwnedCgroup {
    fn remove(&self) -> io::Result<()> {
        if self.fake_root {
            let _ = std::fs::remove_file(self.path.join("cgroup.procs"));
            let _ = std::fs::remove_file(self.path.join("cpu.max"));
        }
        remove_unpopulated(&self.path)
    }
}

impl Drop for CgroupScope {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Removes a cgroup and the empty ones its processes made below it. The kernel
/// refuses while a process is left in any of them.
fn remove_unpopulated(path: &Path) -> io::Result<()> {
    let refused = match std::fs::remove_dir(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => error,
        _ => return Ok(()),
    };
    let events = std::fs::read_to_string(path.join("cgroup.events")).unwrap_or_default();
    if !events.lines().any(|line| line == "populated 0") {
        return Err(refused);
    }
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            remove_unpopulated(&entry.path())?;
        }
    }
    std::fs::remove_dir(path)
}

#[cfg(target_os = "linux")]
fn create_cpu_scope(cpu_max: i64, prefix: &str) -> Result<CgroupScope, CgroupError> {
    let root_from_env = std::env::var_os("XSH_CGROUP_ROOT").is_some();
    let root = cgroup_root()?;
    create_cpu_scope_in_root(cpu_max, prefix, root, root_from_env)
}

#[cfg(target_os = "linux")]
fn create_cpu_scope_in_root(
    cpu_max: i64,
    prefix: &str,
    root: PathBuf,
    root_from_env: bool,
) -> Result<CgroupScope, CgroupError> {
    use std::fs;

    let fake_root = root_from_env && !root.join("cgroup.controllers").exists();
    if !fake_root && !root.join("cgroup.controllers").exists() {
        return Err(CgroupError::new(
            "cgroup",
            format!("cgroups v2 is not available at '{}'", root.display()),
        ));
    }
    fs::create_dir_all(&root).map_err(|error| {
        CgroupError::new(
            "cgroup",
            format!("failed to access cgroup root '{}': {error}", root.display()),
        )
    })?;
    let quota = cpu_max
        .checked_mul(1000)
        .ok_or_else(|| CgroupError::new("cgroup", "cpu_max is too large for cgroup cpu.max"))?;
    reclaim_abandoned(&root);
    let (path, lock) = create_locked_dir(&root, prefix).map_err(|error| {
        CgroupError::new(
            "cgroup",
            format!("failed to create a cgroup in '{}': {error}", root.display()),
        )
    })?;
    let mut scope = CgroupScope {
        owned: Some(OwnedCgroup { path: path.clone(), fake_root, _lock: lock }),
        keep_survivors: false,
    };
    let procs = if fake_root {
        write_control_file(&path.join("cgroup.procs"), "", true)
    } else {
        Ok(())
    };
    let written = procs.map_err(|error| ("cgroup.procs", error)).and_then(|()| {
        write_control_file(&path.join("cpu.max"), &format!("{quota} {CPU_PERIOD_US}\n"), fake_root)
            .map_err(|error| ("cpu.max", error))
    });
    if let Err((name, error)) = written {
        let cleanup = scope.abort().err().map_or(String::new(), |cleanup| format!("; {}", cleanup.message));
        return Err(CgroupError::new("cgroup", format!("failed to write {name}: {error}{cleanup}")));
    }
    Ok(scope)
}

/// Creates a cgroup that no other scope reclaims while the returned lock is
/// open. A name left over from an earlier process with this id is passed over.
#[cfg(target_os = "linux")]
fn create_locked_dir(root: &Path, prefix: &str) -> io::Result<(PathBuf, File)> {
    loop {
        let id = NEXT_SCOPE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = root.join(format!("{prefix}-{}-{id}", std::process::id()));
        match std::fs::create_dir(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            created => created?,
        }
        match lock_dir(&path) {
            Ok(Some(lock)) if path.exists() => return Ok((path, lock)),
            // Another process reclaimed the directory before it was locked.
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                let _ = std::fs::remove_dir(&path);
                return Err(error);
            }
        }
    }
}

/// The exclusive lock on `path`, or `None` while another holder has it.
#[cfg(target_os = "linux")]
fn lock_dir(path: &Path) -> io::Result<Option<File>> {
    use rustix::fs::{FlockOperation, Mode, OFlags};
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let dir = File::from(rustix::fs::open(path, flags, Mode::empty())?);
    match rustix::fs::flock(&dir, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(dir)),
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Removes the scopes in `root` that no process holds or runs in. Whatever
/// cannot be removed now stays for a later scope to try.
#[cfg(target_os = "linux")]
fn reclaim_abandoned(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(is_scope_name)
            && let Ok(Some(_lock)) = lock_dir(&entry.path())
        {
            let _ = remove_unpopulated(&entry.path());
        }
    }
}

/// Whether `name` is one `create_locked_dir` gives a scope: PREFIX-PID-ID.
#[cfg(target_os = "linux")]
fn is_scope_name(name: &str) -> bool {
    let number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let mut parts = name.rsplitn(3, '-');
    parts.next().is_some_and(number)
        && parts.next().is_some_and(number)
        && parts.next().is_some_and(|prefix| SCOPE_PREFIXES.contains(&prefix))
}

#[cfg(target_os = "linux")]
fn cgroup_root() -> Result<PathBuf, CgroupError> {
    if let Some(root) = std::env::var_os("XSH_CGROUP_ROOT") {
        // A child opens its cgroup after it has changed its directory.
        return std::path::absolute(root)
            .map_err(|error| CgroupError::new("cgroup", format!("invalid XSH_CGROUP_ROOT: {error}")));
    }
    let text = std::fs::read_to_string("/proc/self/cgroup").map_err(|error| {
        CgroupError::new(
            "cgroup",
            format!("failed to read /proc/self/cgroup: {error}"),
        )
    })?;
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("0::") {
            let relative = path.trim_start_matches('/');
            return Ok(Path::new("/sys/fs/cgroup").join(relative));
        }
    }
    Err(CgroupError::new(
        "cgroup",
        "current process is not in a cgroups v2 hierarchy",
    ))
}

#[cfg(target_os = "macos")]
fn create_cpu_scope(_cpu_max: i64, _prefix: &str) -> Result<CgroupScope, CgroupError> {
    Ok(CgroupScope::none())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn create_cpu_scope(_cpu_max: i64, _prefix: &str) -> Result<CgroupScope, CgroupError> {
    Err(CgroupError::new(
        "unsupported-platform",
        "--cpumax requires Linux cgroups v2",
    ))
}

fn write_control_file(
    path: &Path,
    content: &str,
    fake_root: bool,
) -> std::io::Result<()> {
    use std::io::Write as _;

    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if fake_root {
        options.create(true).truncate(true);
    }
    let mut file = options.open(path)?;
    file.write_all(content.as_bytes())
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn fake_root_writes_cpu_max_and_joins_then_cleans_up() {
        use super::*;

        let root = tempfile::tempdir().expect("tempdir");
        let scope =
            create_cpu_scope_in_root(80, "test", root.path().to_path_buf(), true).expect("scope");
        let path = scope.path().expect("path").to_path_buf();
        assert_eq!(
            std::fs::read_to_string(path.join("cpu.max")).expect("cpu.max"),
            "80000 100000\n"
        );

        let mut join = join_hook(&path).expect("prepare join");
        join().expect("join");
        assert_eq!(
            std::fs::read_to_string(path.join("cgroup.procs")).expect("cgroup.procs"),
            "0"
        );

        drop(scope);
        assert!(!path.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn oversized_cpu_limit_leaves_no_scope() {
        let root = tempfile::tempdir().expect("tempdir");
        assert!(super::create_cpu_scope_in_root(i64::MAX, "test", root.path().to_path_buf(), true).is_err());
        assert_eq!(std::fs::read_dir(root.path()).expect("root").count(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reclaiming_takes_only_abandoned_scopes() {
        use super::*;
        let root = tempfile::tempdir().expect("tempdir");
        let dir = |name: &str| {
            let path = root.path().join(name);
            std::fs::create_dir(&path).expect("directory");
            path
        };
        let abandoned = ["xsh-run-locked-1-1", "xsh-spawn-locked-22-3", "xsh-pipeline-locked-4-55"].map(dir);
        let foreign = ["xsh-run-1-1", "xsh-run-locked-1", "xsh-run-locked--1", "xsh-run-locked-1-1x", "xsh-tree-1-1", "my-xsh-run-locked-1-1", "workload-1-1"].map(dir);
        let held = dir("xsh-run-locked-7-7");
        let lock = lock_dir(&held).expect("lock").expect("the lock is free");

        reclaim_abandoned(root.path());

        assert!(abandoned.iter().all(|path| !path.exists()));
        assert!(foreign.iter().all(|path| path.exists()));
        assert!(held.exists());
        drop(lock);
        // A child that another test starts shares the lock from its fork to its exec.
        let deadline = Instant::now() + KILL_LIMIT;
        while held.exists() && Instant::now() < deadline {
            reclaim_abandoned(root.path());
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!held.exists());
    }
}
