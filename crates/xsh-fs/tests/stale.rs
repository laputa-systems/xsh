use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use xsh_fs::stale::{Requirements, is_stale};

fn nanoseconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).unwrap().as_nanos().try_into().unwrap()
}

fn later() -> i64 {
    nanoseconds(SystemTime::now() + Duration::from_secs(60))
}

fn check(root: &Path, before: i64, rejected: &[u8]) -> io::Result<bool> {
    let owner = fs::symlink_metadata(root)?.uid();
    let answers = [1, 4].map(|workers| {
        let requirements = Requirements { owner, before };
        is_stale(root, requirements, NonZeroUsize::new(workers).unwrap(), || false, |name| name == rejected)
    });
    let [alone, together] = answers;
    if let (Ok(alone), Ok(together)) = (&alone, &together) {
        assert_eq!(alone, together);
    }
    alone.and(together)
}

fn tree() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    for directory in 0..60 {
        let path = temp.path().join(format!("{directory}/nested/deep"));
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("file"), b"").unwrap();
        symlink("missing", path.join("link")).unwrap();
    }
    temp
}

#[test]
fn a_tree_is_stale_only_when_every_entry_is_older_than_the_limit() {
    let temp = tree();
    assert!(check(temp.path(), later(), b".git").unwrap());
    let newest = temp.path().join("31/nested/deep/file");
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&newest, b"changed").unwrap();
    let modified = nanoseconds(fs::metadata(&newest).unwrap().modified().unwrap());
    assert!(!check(temp.path(), modified, b".git").unwrap());
    assert!(check(temp.path(), modified + 1_000_000_000, b".git").unwrap());
}

#[test]
fn a_change_time_after_the_limit_counts_when_the_modification_time_is_old() {
    let temp = tree();
    std::thread::sleep(Duration::from_millis(20));
    let limit = nanoseconds(SystemTime::now());
    std::thread::sleep(Duration::from_millis(20));
    let file = fs::File::options().write(true).open(temp.path().join("7/nested/deep/file")).unwrap();
    assert!(check(temp.path(), limit, b".git").unwrap());
    file.set_modified(UNIX_EPOCH + Duration::from_secs(1)).unwrap();
    assert!(!check(temp.path(), limit, b".git").unwrap());
}

#[test]
fn a_rejected_name_counts_below_the_root_only() {
    let temp = tree();
    assert!(!check(temp.path(), later(), b"deep").unwrap());
    assert!(check(&temp.path().join("3/nested/deep"), later(), b"deep").unwrap());
}

#[test]
fn another_owner_and_a_special_file_are_refused() {
    let temp = tree();
    let owner = fs::metadata(temp.path()).unwrap().uid();
    let stranger = Requirements { owner: owner + 1, before: later() };
    assert!(!is_stale(temp.path(), stranger, NonZeroUsize::MIN, || false, |_| false).unwrap());
    let _socket = UnixListener::bind(temp.path().join("s")).unwrap();
    assert!(!check(temp.path(), later(), b".git").unwrap());
}

#[test]
fn an_unreadable_directory_is_an_error() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let temp = tree();
    let locked = temp.path().join("5/nested");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let answer = check(temp.path(), later(), b".git");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(answer.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn a_root_that_is_missing_or_not_a_directory_is_an_error() {
    let temp = tree();
    let link = temp.path().join("root-link");
    symlink(temp.path().join("1"), &link).unwrap();
    assert_eq!(check(&link, later(), b"").unwrap_err().kind(), io::ErrorKind::NotADirectory);
    assert_eq!(check(&temp.path().join("gone"), later(), b"").unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn cancelling_is_an_error() {
    let temp = tree();
    let owner = fs::metadata(temp.path()).unwrap().uid();
    let requirements = Requirements { owner, before: later() };
    let answer = is_stale(temp.path(), requirements, NonZeroUsize::MIN, || true, |_| false);
    assert_eq!(answer.unwrap_err().kind(), io::ErrorKind::Interrupted);
}
