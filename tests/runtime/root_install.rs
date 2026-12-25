use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FIXTURE: &str = "tests/fixtures/runtime/os/root-install-feed.xsh";
const WRITTEN: u64 = 1024 * 1024;

fn staged_names(site: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(site)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().as_bytes();
            name.starts_with(b".out.") && name.ends_with(b".tmp")
        })
        .collect()
}

fn kill_install_mid_copy(site: &Path, collision: &str) {
    std::fs::File::create(site.join("feed")).unwrap().set_len(WRITTEN * 4).unwrap();
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    command
        .arg(FIXTURE)
        .arg("--")
        .arg(site)
        .arg(collision)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    let limits = [(libc::RLIMIT_CORE, 0), (libc::RLIMIT_FSIZE, WRITTEN)];
    // SAFETY: between fork and exec the closure only makes system calls and allocates nothing.
    unsafe {
        command.pre_exec(move || {
            if libc::signal(libc::SIGXFSZ, libc::SIG_DFL) == libc::SIG_ERR {
                return Err(std::io::Error::last_os_error());
            }
            for (resource, bytes) in limits {
                let limit = libc::rlimit { rlim_cur: bytes, rlim_max: bytes };
                if libc::setrlimit(resource, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let status = command.status().expect("run root_install_file script");
    assert_eq!(status.signal(), Some(libc::SIGXFSZ), "the kernel did not kill the install during its copy: {status}");
}

fn assert_one_partial_staging_file(site: &Path) {
    let staged = staged_names(site);
    assert_eq!(staged.len(), 1);
    assert_eq!(std::fs::metadata(&staged[0]).unwrap().len(), WRITTEN);
}

#[test]
fn a_killed_root_install_leaves_staging_and_no_destination() {
    let site = tempfile::tempdir().unwrap();
    kill_install_mid_copy(site.path(), "refuse");

    assert!(!site.path().join("out").exists(), "a partial destination became visible");
    assert_one_partial_staging_file(site.path());
}

#[test]
fn a_killed_root_install_keeps_the_file_it_would_replace() {
    let site = tempfile::tempdir().unwrap();
    std::fs::write(site.path().join("out"), b"prior").unwrap();
    kill_install_mid_copy(site.path(), "replace");

    assert!(std::fs::read(site.path().join("out")).unwrap() == b"prior", "the prior file was replaced by a partial one");
    assert_one_partial_staging_file(site.path());
}
