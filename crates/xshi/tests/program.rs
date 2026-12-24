//! The `xsh` program under the name that makes it the shell.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A link named `xshi` to this build's `xsh`, as an installation has it.
pub(crate) fn xshi() -> &'static Path {
    static LINK: OnceLock<PathBuf> = OnceLock::new();
    LINK.get_or_init(|| {
        let program = Path::new(crate::test_binary::checked(env!("CARGO_BIN_EXE_xsh")));
        let profile = program.parent().expect("profile directory above xsh");
        let mut directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("xshi");
        for part in profile.components().rev().take(2) {
            directory.push(part);
        }
        std::fs::create_dir_all(&directory).expect("create the directory of the xshi link");
        let link = directory.join("xshi");
        if std::fs::read_link(&link).is_ok_and(|target| target == program) {
            return link;
        }
        let staged = directory.join(format!("xshi.{}", std::process::id()));
        let _ = std::fs::remove_file(&staged);
        std::os::unix::fs::symlink(program, &staged).expect("link xshi to xsh");
        std::fs::rename(&staged, &link).expect("publish the xshi link");
        link
    })
}
