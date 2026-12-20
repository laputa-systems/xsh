use std::ffi::OsStr;
use std::fs::{self, File};
use std::os::fd::AsFd;
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};

use xsh_root::transfer::{Action, Cancellation, Progress, Session, copy_data};

use super::support::{
    Fixture, get_xattr, observe_path, publish, set_times, set_xattr, transfer_named, unique_fixture_directory,
};

const FORK: &[u8] = b"com.apple.ResourceFork";

fn run(program: &str, arguments: &[&str], path: &Path) -> String {
    let output = Command::new(program)
        .args(arguments)
        .arg(path)
        .output()
        .expect("run a system tool");
    assert!(output.status.success(), "{program} {arguments:?}: {output:?}");
    String::from_utf8(output.stdout).expect("system tool output")
}

/// The ACL entries `ls -le` prints below an object's own line.
fn acl_entries(path: &Path) -> Vec<String> {
    run("/bin/ls", &["-lde"], path)
        .lines()
        .skip(1)
        .map(|line| line.trim().to_owned())
        .collect()
}

fn fork_bytes() -> Vec<u8> {
    (0..700_000_u32).map(|index| (index % 251) as u8).collect()
}

/// Gives a file every kind of metadata macOS keeps for it.
fn decorate(path: &Path) {
    set_xattr(path, b"com.example.note", b"note\0bytes");
    set_xattr(path, FORK, &fork_bytes());
    fs::set_permissions(path, fs::Permissions::from_mode(0o640)).expect("set mode");
    // A modification time before the creation time moves the creation time back with it.
    set_times(path, 1_600_000_000, 456_000_000);
    set_times(path, 1_700_000_100, 123_000_000);
    assert_eq!(fs::metadata(path).expect("stat source").st_birthtime(), 1_600_000_000);
    run("/usr/bin/chflags", &["hidden,nodump"], path);
}

fn assert_same_object(source: &Path, copied: &Path) {
    let (from, to) = (
        fs::symlink_metadata(source).expect("stat source"),
        fs::symlink_metadata(copied).expect("stat copy"),
    );
    assert_ne!(from.ino(), to.ino());
    assert_eq!(fs::read(source).expect("read source"), fs::read(copied).expect("read copy"));
    assert_eq!(to.permissions().mode(), from.permissions().mode());
    assert_eq!((to.mtime(), to.mtime_nsec()), (from.mtime(), from.mtime_nsec()));
    assert_eq!(
        (to.st_birthtime(), to.st_birthtime_nsec()),
        (from.st_birthtime(), from.st_birthtime_nsec())
    );
    assert_eq!(to.st_flags(), from.st_flags());
    assert_eq!(get_xattr(copied, b"com.example.note"), b"note\0bytes");
    let fork = fs::read(copied.join("..namedfork/rsrc")).expect("read copied fork");
    assert!(fork == fork_bytes(), "the resource fork differs");
    assert_eq!(acl_entries(copied), acl_entries(source));
}

#[test]
fn a_clone_keeps_every_kind_of_metadata() {
    let fixture = Fixture::new();
    let work = fixture.path("work");
    let source = work.join("source");
    fs::write(&source, vec![7; 300_000]).expect("write source");
    decorate(&source);
    let progress = transfer_named(&work, "source", &work, "copy").expect("copy source");
    assert_eq!((progress.cloned_files, progress.streamed_bytes), (1, 0));
    assert_same_object(&source, &work.join("copy"));
}

#[test]
fn a_file_with_an_acl_is_copied_with_it_and_its_resource_fork() {
    let fixture = Fixture::new();
    let work = fixture.path("work");
    let source = work.join("source");
    fs::write(&source, vec![7; 300_000]).expect("write source");
    decorate(&source);
    run("/bin/chmod", &["+a", "everyone deny delete"], &source);
    let progress = transfer_named(&work, "source", &work, "copy").expect("copy source");
    assert_eq!((progress.cloned_files, progress.streamed_bytes), (0, 300_000));
    assert_eq!(acl_entries(&source).len(), 1);
    assert_same_object(&source, &work.join("copy"));
    for path in [source, work.join("copy")] {
        run("/bin/chmod", &["-N"], &path);
    }
}

#[test]
fn an_inherited_acl_neither_blocks_staging_nor_reaches_the_copy() {
    let fixture = Fixture::new();
    let work = fixture.path("work");
    fs::create_dir_all(work.join("tree/nested")).expect("create source tree");
    fs::write(work.join("tree/nested/file"), b"payload").expect("write source");
    let target = work.join("target");
    fs::create_dir(&target).expect("create target");
    run(
        "/bin/chmod",
        &["+a", "everyone deny search,add_file,add_subdirectory,file_inherit,directory_inherit,only_inherit"],
        &target,
    );
    let mut progress = Progress::default();
    publish(
        &work,
        OsStr::new("tree"),
        &target,
        OsStr::new("copy"),
        Action::Transfer,
        observe_path(&work.join("tree")),
        None,
        &mut progress,
    )
    .expect("publish under an inherited deny ACL");
    assert_eq!(fs::read(target.join("copy/nested/file")).expect("read copy"), b"payload");
    for copied in ["copy", "copy/nested", "copy/nested/file"] {
        assert_eq!(acl_entries(&target.join(copied)), Vec::<String>::new(), "{copied}");
    }
    assert_eq!(fs::read_dir(&target).expect("list target").count(), 1);
}

#[test]
fn immutable_objects_are_published_before_they_are_locked() {
    let fixture = Fixture::new();
    let work = fixture.path("work");
    let tree = work.join("tree");
    fs::create_dir(&tree).expect("create source tree");
    fs::write(tree.join("file"), b"payload").expect("write source");
    symlink("file", tree.join("link")).expect("create source link");
    run("/usr/bin/chflags", &["-h", "uchg"], &tree.join("link"));
    run("/usr/bin/chflags", &["uchg"], &tree.join("file"));
    run("/usr/bin/chflags", &["uchg"], &tree);
    let mut progress = Progress::default();
    let published = publish(
        &work,
        OsStr::new("tree"),
        &work,
        OsStr::new("copy"),
        Action::Transfer,
        observe_path(&tree),
        None,
        &mut progress,
    );
    let copy = work.join("copy");
    let flags = [copy.clone(), copy.join("file"), copy.join("link")]
        .map(|path| fs::symlink_metadata(path).map(|metadata| metadata.st_flags()).ok());
    for root in [&tree, &copy] {
        for path in [root.clone(), root.join("file"), root.join("link")] {
            let _ = Command::new("/usr/bin/chflags").args(["-h", "nouchg"]).arg(path).status();
        }
    }
    published.expect("publish an immutable tree");
    assert_eq!(flags, [Some(libc::UF_IMMUTABLE); 3]);
    assert_eq!(fs::read_dir(&work).expect("list work").count(), 2);
}

#[test]
fn cancelling_stops_a_kernel_copy_in_progress() {
    let fixture = Fixture::new();
    let source = fixture.path("source");
    let length = 1_u64 << 29;
    fs::write(&source, vec![7; 1 << 29]).expect("write source");
    let source = File::open(&source).expect("open source");
    let destination = File::create(fixture.path("destination")).expect("create destination");
    let cancellation = Cancellation::default();
    let error = std::thread::scope(|scope| {
        scope.spawn(|| {
            while destination.metadata().expect("stat destination").len() == 0 {
                std::thread::yield_now();
            }
            cancellation.cancel();
        });
        copy_data(
            source.as_fd(),
            destination.as_fd(),
            length,
            &mut vec![0; 1 << 18],
            &cancellation,
        )
        .expect_err("a cancelled copy fails")
    });
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    assert!(destination.metadata().expect("stat destination").len() < length);
}

#[test]
fn a_umask_that_hides_staging_is_refused_before_anything_is_created() {
    const ROOT: &str = "XSH_TRANSFER_UMASK_ROOT";
    if let Some(root) = std::env::var_os(ROOT) {
        rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o777));
        let error = Session::start(File::open(root).expect("open root").as_fd())
            .expect_err("the umask must be refused");
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(error.to_string().contains("restrictive umask"), "{error}");
        return;
    }
    let root = unique_fixture_directory("fs-transfer-umask");
    let status = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", "macos::a_umask_that_hides_staging_is_refused_before_anything_is_created"])
        .env(ROOT, &root)
        .stdout(Stdio::null())
        .status()
        .expect("run the umask child");
    assert!(status.success());
    let left = fs::read_dir(&root).expect("list root").count();
    for entry in fs::read_dir(&root).expect("list root") {
        let path = entry.expect("read entry").path();
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o700));
    }
    fs::remove_dir_all(&root).expect("remove fixture");
    assert_eq!(left, 0);
}
