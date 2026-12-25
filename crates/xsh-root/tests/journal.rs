use std::fs;
use std::io;
use std::os::fd::AsFd;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::Path;

use rustix::fs::{RenameFlags, renameat_with};
use xsh_root::transfer::{
    Boundary, Publication, Retirement, Session, observe_entry, observe_fd,
};

struct Interrupted;

const BEFORE_EXCHANGE: [Boundary; 1] = [Boundary::IntentPublished];
const AFTER_EXCHANGE: [Boundary; 5] = [
    Boundary::Published,
    Boundary::BeforeCapture,
    Boundary::Captured,
    Boundary::CaptureDirectorySynced,
    Boundary::BeforeUnlink,
];
const AFTER_UNLINK: [Boundary; 5] = [
    Boundary::Unlinked,
    Boundary::RemovalDirectorySynced,
    Boundary::ParentSynced,
    Boundary::IntentRemoved,
    Boundary::IntentRemovalSynced,
];

/// The calls `mv --replace` makes, abandoned at `boundary` as a killed process
/// would leave them.
fn interrupted_replace(source: &Path, destination: &Path, boundary: Boundary) {
    let source_parent = fs::File::open(source.parent().unwrap()).unwrap();
    let destination_parent = fs::File::open(destination.parent().unwrap()).unwrap();
    let source_name = source.file_name().unwrap();
    let destination_name = destination.file_name().unwrap();
    let displaced = observe_entry(destination_parent.as_fd(), destination_name).unwrap().identity;
    let publication = Publication::new(
        observe_entry(source_parent.as_fd(), source_name).unwrap().identity,
        observe_fd(destination_parent.as_fd()).unwrap().identity,
        destination_name.to_os_string(),
    )
    .unwrap();
    let request = Retirement::new(Vec::new(), source_name.to_os_string(), displaced).unwrap();
    let session = Session::start(source_parent.as_fd()).unwrap();
    let stopped = catch_unwind(AssertUnwindSafe(|| {
        session.remove_after_publication(
            source_parent.as_fd(),
            request,
            publication,
            || {
                renameat_with(
                    &source_parent,
                    source_name,
                    &destination_parent,
                    destination_name,
                    RenameFlags::EXCHANGE,
                )
                .map_err(Into::into)
            },
            |reached, _, _| {
                if reached == boundary {
                    resume_unwind(Box::new(Interrupted));
                }
                Ok(())
            },
        )
    }));
    assert!(stopped.is_err_and(|payload| payload.is::<Interrupted>()), "{boundary:?}");
}

fn recover(directory: &Path) -> io::Result<()> {
    Session::check_recovery(fs::File::open(directory)?.as_fd())
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn an_interrupted_replacement_in_one_directory_is_undone_or_finished() {
    for boundary in BEFORE_EXCHANGE.into_iter().chain(AFTER_EXCHANGE).chain(AFTER_UNLINK) {
        let base = tempfile::tempdir().unwrap();
        let (source, destination) = (base.path().join("source"), base.path().join("destination"));
        fs::write(&source, "new").unwrap();
        fs::write(&destination, "old").unwrap();
        interrupted_replace(&source, &destination, boundary);
        let error = recover(base.path()).unwrap_err().to_string();
        assert!(error.contains("rescan before continuing"), "{boundary:?}: {error}");
        recover(base.path()).unwrap();
        if BEFORE_EXCHANGE.contains(&boundary) {
            assert_eq!(names(base.path()), ["destination", "source"], "{boundary:?}");
            assert_eq!(fs::read(&source).unwrap(), b"new", "{boundary:?}");
            assert_eq!(fs::read(&destination).unwrap(), b"old", "{boundary:?}");
        } else {
            assert_eq!(names(base.path()), ["destination"], "{boundary:?}");
            assert_eq!(fs::read(&destination).unwrap(), b"new", "{boundary:?}");
        }
    }
}

#[test]
fn an_interrupted_replacement_keeps_a_displaced_file_it_cannot_account_for() {
    for boundary in AFTER_EXCHANGE {
        let base = tempfile::tempdir().unwrap();
        let (source, destination) = (base.path().join("source"), base.path().join("destination"));
        fs::write(&source, "new").unwrap();
        fs::write(&destination, "old").unwrap();
        interrupted_replace(&source, &destination, boundary);
        fs::remove_file(&destination).unwrap();
        let error = recover(base.path()).unwrap_err().to_string();
        assert!(error.contains("\"source\" now holds"), "{boundary:?}: {error}");
        recover(base.path()).unwrap();
        assert_eq!(names(base.path()), ["source"], "{boundary:?}");
        assert_eq!(fs::read(&source).unwrap(), b"old", "{boundary:?}");
    }
}

#[test]
fn an_interrupted_replacement_across_directories_keeps_both_files_and_does_not_block() {
    for boundary in AFTER_EXCHANGE.into_iter().chain(AFTER_UNLINK) {
        let base = tempfile::tempdir().unwrap();
        let (from, to) = (base.path().join("from"), base.path().join("to"));
        fs::create_dir(&from).unwrap();
        fs::create_dir(&to).unwrap();
        fs::write(from.join("source"), "new").unwrap();
        fs::write(to.join("destination"), "old").unwrap();
        interrupted_replace(&from.join("source"), &to.join("destination"), boundary);
        let error = recover(&from).unwrap_err().to_string();
        recover(&from).unwrap();
        assert_eq!(fs::read(to.join("destination")).unwrap(), b"new", "{boundary:?}");
        if AFTER_UNLINK.contains(&boundary) {
            assert!(names(&from).is_empty(), "{boundary:?}");
        } else {
            assert!(error.contains("\"source\" now holds"), "{boundary:?}: {error}");
            assert_eq!(names(&from), ["source"], "{boundary:?}");
            assert_eq!(fs::read(from.join("source")).unwrap(), b"old", "{boundary:?}");
        }
    }
}
