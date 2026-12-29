mod support;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use support::budget;
use support::specs::*;
use xsh_archive::{Archive, Compression, Error, ErrorKind, Format, Policy, Report, Source, extract};

fn run(bytes: Vec<u8>, dest: &Path) -> Result<Report, Error> {
    let budget = budget();
    let mut archive =
        Archive::open(Source::from_bytes(bytes), Format::Tar, Compression::Plain, Arc::clone(&budget))?;
    extract(&mut archive, dest, &Policy::default(), &budget)
}

// The only test of this file: names that count extractions start again in each process.
#[test]
fn a_link_cannot_go_through_the_staging_directory() {
    let base = tempfile::tempdir().unwrap();
    for number in 0..8 {
        let name = format!(".xsh-archive-{}-{number}", std::process::id());
        let climb = format!("{name}/../data");
        let inside = format!("{name}/below");
        let dest = base.path().join(number.to_string());
        fs::create_dir(&dest).unwrap();
        let error = run(tar_of(&[symlink(b"t", climb.as_bytes())]), &dest).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Unsafe, "{number}: {error}");
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0, "{number}");

        // A member of that name is an ordinary directory, and it stays.
        run(tar_of(&[file(inside.as_bytes(), b"1"), symlink(b"t", climb.as_bytes())]), &dest).unwrap();
        run(tar_of(&[file(b"data", b"2"), symlink(b"u", climb.as_bytes())]), &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join(&inside)).unwrap(), "1", "{number}");
        assert_eq!(fs::read_to_string(dest.join("t")).unwrap(), "2", "{number}");
        assert_eq!(fs::read_to_string(dest.join("u")).unwrap(), "2", "{number}");
        let error = run(tar_of(&[symlink(name.as_bytes(), b".")]), &dest).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Collision, "{number}: {error}");
    }
}
