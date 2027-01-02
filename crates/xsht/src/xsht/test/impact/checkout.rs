use std::collections::BTreeSet;
use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use xsh::process::{
    AcceptedExitCodes, FileRedirectionMode, ProcessInvocation, ProcessRedirection, RedirectionStream,
    cancellation_requested_signal, run_capture_with_stderr,
};

pub(super) struct Checkout {
    pub(super) root: PathBuf,
    pub(super) revision: String,
}

#[derive(Eq, PartialEq)]
pub(super) struct Changes {
    pub(super) paths: BTreeSet<PathBuf>,
    pub(super) tracked: BTreeSet<PathBuf>,
}

fn call(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    if cancellation_requested_signal().is_some() { return Err("git cancelled".into()); }
    // Repository settings that ignore ctime or subsecond stat fields can hide
    // same-size edits whose mtime was restored. Never reuse that evidence.
    let argv = ["-c", "core.fsmonitor=false", "-c", "core.untrackedCache=false",
        "-c", "core.trustctime=true", "-c", "core.checkstat=default"]
        .into_iter().chain(args.iter().copied()).map(|arg| arg.as_bytes().to_owned()).collect();
    let env = std::env::vars_os()
        .filter(|(key, _)| !key.as_encoded_bytes().starts_with(b"GIT_"))
        .map(|(key, value)| (key.into_vec(), value.into_vec()))
        .collect();
    let git = ProcessInvocation {
        target: b"git".to_vec(), argv0: b"git".to_vec(), argv, cwd: root.to_owned(), env,
        env_overlay: [(b"GIT_OPTIONAL_LOCKS".to_vec(), b"0".to_vec())].into(),
        redirections: vec![ProcessRedirection::File {
            stream: RedirectionStream::Stdin, mode: FileRedirectionMode::Read, path: "/dev/null".into(),
        }],
        timeout: Some(Duration::from_secs(30)), accepted_exit_codes: Some(AcceptedExitCodes::new(&[0]).expect("zero exit")),
        cpu_max: None, child_umask: None, address_space: None, cgroup: None,
        credentials: None, namespaces: None, confinement: None, rooted_executable: None,
    };
    run_capture_with_stderr(&git).map(|output| output.stdout).map_err(|_| "git command failed".into())
}

fn line(bytes: &[u8]) -> Result<&str, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "invalid git output")?;
    let value = text.strip_suffix('\n').ok_or("unterminated git output")?;
    if value.is_empty() || value.contains('\n') || value.contains('\r') { return Err("ambiguous git output".into()); }
    Ok(value)
}

fn hash(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn commit(root: &Path, revision: &str) -> Result<String, String> {
    if revision.is_empty() || revision.starts_with('-') || revision.contains(['\0', '\n', '\r']) {
        return Err("unsafe revision".into());
    }
    let query = format!("{revision}^{{commit}}");
    let output = call(root, &["rev-parse", "--verify", "--end-of-options", &query])?;
    let value = line(&output)?;
    if !hash(value) { return Err("invalid commit hash".into()); }
    Ok(value.to_owned())
}

pub(super) fn current() -> Result<Checkout, String> {
    let cwd = std::env::current_dir().map_err(|error| format!("cannot read working directory: {error}"))?;
    checkout(&cwd)
}

fn checkout(cwd: &Path) -> Result<Checkout, String> {
    let output = call(cwd, &["rev-parse", "--show-toplevel"])?;
    let raw = output.strip_suffix(b"\n").ok_or("unterminated checkout path")?;
    if raw.is_empty() || raw.contains(&b'\n') || raw.contains(&b'\r') { return Err("ambiguous checkout path".into()); }
    let root = native_path(raw)?.canonicalize().map_err(|error| format!("cannot resolve checkout: {error}"))?;
    let revision = commit(&root, "HEAD")?;
    Ok(Checkout { root, revision })
}

#[cfg(unix)]
fn native_path(bytes: &[u8]) -> Result<PathBuf, String> {
    Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec())))
}

#[cfg(not(unix))]
fn native_path(bytes: &[u8]) -> Result<PathBuf, String> {
    let value = String::from_utf8(bytes.to_vec()).map_err(|_| "invalid path")?;
    Ok(PathBuf::from(value))
}

fn path(bytes: &[u8]) -> Result<PathBuf, String> {
    safe_path(native_path(bytes)?)
}

fn safe_path(path: PathBuf) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() || path.components().any(|part| !matches!(part, Component::Normal(_))) {
        return Err("unsafe git path".into());
    }
    Ok(path)
}

fn records(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>, String> {
    if !bytes.is_empty() && !bytes.ends_with(b"\0") { return Err("unterminated git records".into()); }
    if bytes.windows(2).any(|pair| pair == b"\0\0") { return Err("empty git record".into()); }
    Ok(bytes.split(|b| *b == 0).filter(|entry| !entry.is_empty()))
}

impl Checkout {
    pub(super) fn changes(&self, base: &str, since: Option<&str>) -> Result<Changes, String> {
        if commit(&self.root, "HEAD")? != self.revision { return Err("checkout revision changed".into()); }
        if !hash(base) || commit(&self.root, base)? != base { return Err("invalid baseline".into()); }
        if let Some(since) = since {
            if commit(&self.root, since)? != base { return Err("baseline mismatch".into()); }
        }
        let index = call(&self.root, &["ls-files", "-v", "-z"])?;
        let mut tracked = BTreeSet::new();
        for entry in records(&index)? {
            if !entry.starts_with(b"H ") { return Err("unsupported index entry".into()); }
            tracked.insert(path(&entry[2..])?);
        }
        let stages = call(&self.root, &["ls-files", "--stage", "-z"])?;
        for entry in records(&stages)? {
            if entry.starts_with(b"160000 ") { return Err("submodule requires full execution".into()); }
        }
        let diff = call(&self.root, &["diff", "--name-only", "-z", "--no-ext-diff", "--no-renames", "--ignore-submodules=none", base, "HEAD", "--"])?;
        let mut paths = BTreeSet::new();
        for entry in records(&diff)? { paths.insert(path(entry)?); }
        let status = call(&self.root, &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--no-renames", "--ignore-submodules=none"])?;
        for entry in records(&status)? {
            if entry.len() < 4 || entry[2] != b' ' { return Err("invalid git status".into()); }
            let code = &entry[..2];
            if code != b"??" && !matches!(code, b"DD" | b"AU" | b"UD" | b"UA" | b"DU" | b"AA" | b"UU")
                && !(b" MADT".contains(&code[0]) && b" MDT".contains(&code[1]) && code != b"  ") {
                return Err("unsupported git status".into());
            }
            paths.insert(path(&entry[3..])?);
        }
        if commit(&self.root, "HEAD")? != self.revision { return Err("checkout revision changed".into()); }
        Ok(Changes { paths, tracked })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Repo(PathBuf);
    impl Repo {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("checkout-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            let repo = Self(path);
            repo.run(&["init", "-q"]);
            repo.run(&["config", "user.email", "test@example.com"]);
            repo.run(&["config", "user.name", "Test"]);
            fs::write(repo.0.join(".gitignore"), "ignored\n.work/\n").unwrap();
            fs::write(repo.0.join("old"), "old").unwrap();
            fs::write(repo.0.join("tracked"), "original").unwrap();
            repo.run(&["add", "."]);
            repo.run(&["commit", "-qm", "initial"]);
            repo
        }
        fn run(&self, args: &[&str]) { call(&self.0, args).unwrap(); }
    }
    impl Drop for Repo { fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); } }

    #[test]
    fn observes_commits_index_worktree_untracked_and_renames() {
        let repo = Repo::new();
        fs::create_dir(repo.0.join("nested")).unwrap();
        let checkout = checkout(&repo.0.join("nested")).unwrap();
        let base = checkout.revision.clone();
        let clean = checkout.changes(&base, Some("HEAD")).unwrap();
        assert!(clean.paths.is_empty());
        assert!(clean.tracked.contains(Path::new("tracked")));
        assert!(!clean.tracked.contains(Path::new("ignored")));
        fs::rename(repo.0.join("old"), repo.0.join("renamed")).unwrap();
        repo.run(&["add", "-A"]);
        repo.run(&["commit", "-qm", "rename"]);
        let checkout = super::checkout(&repo.0).unwrap();
        fs::rename(repo.0.join("tracked"), repo.0.join("tracked-new")).unwrap();
        repo.run(&["add", "-A"]);
        fs::write(repo.0.join("tracked-new"), "unstaged").unwrap();
        fs::write(repo.0.join("new\nfile"), "new").unwrap();
        fs::write(repo.0.join("ignored"), "ignored").unwrap();
        assert_eq!(checkout.changes(&base, None).unwrap().paths, ["old", "renamed", "tracked", "tracked-new", "new\nfile"].into_iter().map(PathBuf::from).collect());
        assert!(checkout.changes(&base, Some("HEAD")).is_err());
        assert!(checkout.changes(&base, Some("--all")).is_err());
        assert!(checkout.changes("HEAD", None).is_err());
    }

    #[test]
    fn rejects_hidden_index_flags() {
        let repo = Repo::new();
        let checkout = checkout(&repo.0).unwrap();
        repo.run(&["update-index", "--assume-unchanged", "tracked"]);
        assert!(checkout.changes(&checkout.revision, None).is_err());
        repo.run(&["update-index", "--no-assume-unchanged", "tracked"]);
        repo.run(&["update-index", "--skip-worktree", "tracked"]);
        assert!(checkout.changes(&checkout.revision, None).is_err());
    }

    // macOS filesystems refuse non-UTF-8 names (EILSEQ), so only other Unixes exercise this.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn preserves_non_utf8_paths() {
        use std::os::unix::ffi::OsStringExt;
        let repo = Repo::new();
        let checkout = checkout(&repo.0).unwrap();
        let name = PathBuf::from(std::ffi::OsString::from_vec(vec![b'x', 0xff]));
        fs::write(repo.0.join(&name), "new").unwrap();
        assert_eq!(checkout.changes(&checkout.revision, None).unwrap().paths, [name].into_iter().collect());
    }
}
