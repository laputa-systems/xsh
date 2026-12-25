//! File-worker state for one atomic download into a retained directory.
//! The operation owns this state before it admits any file work. Every file
//! command uses the same state, including commands delivered after completion.
use super::{NetError, NetResponse, NetResult};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use xsh_root::{OpenOptions, RenameMode, Root};

enum State {
    Pending,
    Writing { staging: PathBuf, file: File },
    Finished(NetResult<NetResponse>),
}

pub(super) struct RootedDownload {
    parent: Root,
    leaf: PathBuf,
    mode: RenameMode,
    state: Mutex<State>,
}

impl RootedDownload {
    pub(super) fn new(parent: Root, leaf: &Path, overwrite: bool) -> NetResult<Self> {
        if leaf.file_name() != Some(leaf.as_os_str()) {
            return Err(NetError::new("net-dest", "expected a single destination filename"));
        }
        Ok(Self {
            parent,
            leaf: leaf.to_owned(),
            mode: if overwrite { RenameMode::Replace } else { RenameMode::NoReplace },
            state: Mutex::new(State::Pending),
        })
    }

    pub(super) fn prepare(&self) -> NetResult<()> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match &*state {
            State::Finished(_) => return Err(NetError::new("net-canceled", "download already finished")),
            State::Writing { .. } => return Ok(()),
            State::Pending => {}
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).no_symlinks(true).mode(0o600);
        let prefix = xsh_root::staging::atomic_temp_prefix(
            self.leaf.file_name().expect("validated download leaf"),
        );
        let mut builder = xsh_root::staging::atomic_temp_builder(&prefix);
        // RootedDownload owns cleanup through the already-open directory.
        builder.disable_cleanup(true);
        // tempfile anchors relative bases to the ambient CWD. This
        // absolute placeholder is never opened: only the generated name
        // is used, and all filesystem work uses the retained parent.
        let staged = xsh_root::staging::create_temp(&builder, Path::new("/"), |candidate| {
            let name = candidate.file_name().expect("generated staging leaf");
            self.parent.open_with(Path::new(name), &options)
        })
        .map_err(|error| NetError::from_io("net-write", error))?;
        let staging = PathBuf::from(staged.path().file_name().expect("generated staging leaf"));
        *state = State::Writing { staging, file: staged.into_parts().0 };
        Ok(())
    }

    pub(super) fn append(&self, bytes: &[u8]) -> NetResult<()> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *state {
            State::Writing { file, .. } => file.write_all(bytes).map_err(|e| NetError::from_io("net-write", e)),
            _ => Err(NetError::new("net-write", "download is not accepting data")),
        }
    }

    /// Run on a file worker. A returned result always includes the outcome of
    /// publication or cleanup. Later finish requests observe the same result.
    pub(super) fn finish(&self, result: NetResult<NetResponse>) -> NetResult<NetResponse> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let result = match &*state {
            State::Finished(previous) => return previous.clone(),
            State::Pending => result.and_then(|_| Err(NetError::new("net-write", "download was not prepared"))),
            State::Writing { staging, .. } => {
                let result = result.and_then(|response| {
                    self.parent.rename(staging, &self.leaf, self.mode).map_err(|error| {
                        if error.kind() == io::ErrorKind::AlreadyExists {
                            NetError::new("net-dest", "destination exists")
                        } else {
                            NetError::from_io("net-rename", error)
                        }
                    })?;
                    Ok(response)
                });
                match result {
                    Err(primary) => self.parent.remove_file(staging)
                        .map_err(|error| NetError::new("net-write", format!("download cleanup failed after {}: {error}", primary.kind)))
                        .and(Err(primary)),
                    ok => ok,
                }
            }
        };
        *state = State::Finished(result.clone());
        result
    }
}

impl Drop for RootedDownload {
    fn drop(&mut self) {
        // Explicit finish reports errors. Drop is a last resort if the owner unwinds.
        if let State::Writing { staging, .. } = self.state.get_mut().unwrap_or_else(|e| e.into_inner()) {
            let _ = self.parent.remove_file(staging);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn response() -> NetResult<NetResponse> {
        Ok(NetResponse {
            status: 200, reason: "OK".into(), bytes: 6, headers: Vec::new(),
            url: "http://localhost/".into(), effective_url: "http://localhost/".into(),
            redirect_count: 0, body: None, truncated: false,
        })
    }

    fn cancel() -> NetResult<NetResponse> {
        Err(NetError::new("net-canceled", "canceled"))
    }

    #[test]
    fn completed_publication_keeps_its_result_on_late_cancellation() {
        let dir = tempdir().unwrap();
        let dest = dir.path().join("out");
        fs::write(&dest, b"before").unwrap();
        let op = RootedDownload::new(Root::open(dir.path()).unwrap(), Path::new("out"), true).unwrap();
        op.prepare().unwrap();
        op.append(b"one").unwrap();
        op.append(b"two").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"before");
        assert_eq!(op.finish(response()).unwrap().bytes, 6);
        assert_eq!(op.finish(cancel()).unwrap().status, 200);
        assert_eq!(fs::read(dest).unwrap(), b"onetwo");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn cancellation_or_body_error_cleans_before_returning() {
        for kind in ["net-canceled", "net-body-limit", "net-timeout"] {
            let dir = tempdir().unwrap();
            let dest = dir.path().join("out");
            fs::write(&dest, b"before").unwrap();
            let op = RootedDownload::new(Root::open(dir.path()).unwrap(), Path::new("out"), true).unwrap();
            op.prepare().unwrap();
            op.append(b"partial").unwrap();
            let error = NetError::new(kind, "transfer ended");
            assert_eq!(op.finish(Err(error.clone())).unwrap_err(), error);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            assert!(op.prepare().is_err());
            assert!(op.append(b"later").is_err());
            assert_eq!(op.finish(response()).unwrap_err(), error);
            assert_eq!(fs::read(dest).unwrap(), b"before");
        }
    }

    #[test]
    fn cancellation_before_prepare_leaves_directory_empty() {
        let dir = tempdir().unwrap();
        let op = RootedDownload::new(Root::open(dir.path()).unwrap(), Path::new("out"), false).unwrap();
        assert_eq!(op.finish(cancel()).unwrap_err().kind, "net-canceled");
        assert!(op.prepare().is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn preparation_does_not_require_the_ambient_cwd() {
        const CHILD_ROOT: &str = "XSH_TEST_DOWNLOAD_WITHOUT_CWD_ROOT";
        if let Some(root) = std::env::var_os(CHILD_ROOT) {
            let root = PathBuf::from(root);
            let op = RootedDownload::new(Root::open(&root).unwrap(), Path::new("out"), false).unwrap();
            fs::remove_dir(root.join("detached-cwd")).unwrap();
            assert!(std::env::current_dir().is_err(), "the child still has a named working directory");
            op.prepare().unwrap();
            op.append(b"retained").unwrap();
            op.finish(response()).unwrap();
            assert_eq!(fs::read(root.join("out")).unwrap(), b"retained");
            return;
        }

        let dir = tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let cwd = root.join("detached-cwd");
        fs::create_dir(&cwd).unwrap();
        let receipt = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(&cwd)
            .env(CHILD_ROOT, &root)
            .args(["--exact", "rooted_download::tests::preparation_does_not_require_the_ambient_cwd"])
            .output()
            .unwrap();
        assert!(receipt.status.success(), "{}", String::from_utf8_lossy(&receipt.stdout));
        // Independently require publication in the child, not merely its exit.
        assert_eq!(fs::read(root.join("out")).unwrap(), b"retained");
    }

    #[test]
    fn existing_destination_is_preserved_on_publication_error() {
        let dir = tempdir().unwrap();
        let dest = dir.path().join("out");
        fs::write(&dest, b"before").unwrap();
        let op = RootedDownload::new(Root::open(dir.path()).unwrap(), Path::new("out"), false).unwrap();
        op.prepare().unwrap();
        let staged = fs::read_dir(dir.path()).unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "out").collect::<Vec<_>>();
        assert_eq!(staged.len(), 1);
        assert!(staged[0].starts_with(".out.") && staged[0].ends_with(".tmp"));
        assert_eq!(staged[0].len(), ".out.XXXXXX.tmp".len());
        op.append(b"incoming").unwrap();
        let error = op.finish(response()).unwrap_err();
        assert_eq!(error.kind, "net-dest");
        assert_eq!(op.finish(cancel()).unwrap_err(), error);
        assert_eq!(fs::read(dest).unwrap(), b"before");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
