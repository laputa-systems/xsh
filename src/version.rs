//! The version line a product prints: its name, its crate version, and the
//! source revision the build was given.
//!
//! The revision reaches the binary only through the build's environment, so
//! no build script reads git and a commit alone rebuilds nothing.

const REVISION: Option<&str> = match option_env!("XSH_SOURCE_REVISION") {
    Some(text) if !text.is_empty() => Some(text),
    _ => None,
};
const DIRTY: bool = match option_env!("XSH_SOURCE_DIRTY") {
    None => false,
    Some(text) => match text.as_bytes() {
        b"" => false,
        b"1" => true,
        _ => panic!("XSH_SOURCE_DIRTY must be 1 when set"),
    },
};
const CRABC_COMMIT: Option<&str> = match option_env!("XSH_CRABC_COMMIT") {
    Some(text) if !text.is_empty() => Some(text),
    _ => None,
};
const CRABC_SYSROOT_SHA256: Option<&str> = match option_env!("XSH_CRABC_SYSROOT_SHA256") {
    Some(text) if !text.is_empty() => Some(text),
    _ => None,
};

const fn is_hex(text: &str, length: usize) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != length {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
        index += 1;
    }
    true
}

const fn is_revision(text: &str) -> bool {
    is_hex(text, 40)
}

const _: () = if let Some(revision) = REVISION {
    assert!(
        is_revision(revision),
        "XSH_SOURCE_REVISION must be 40 lowercase hex digits"
    );
};
const _: () = if let Some(commit) = CRABC_COMMIT {
    assert!(
        is_revision(commit),
        "XSH_CRABC_COMMIT must be 40 lowercase hex digits"
    );
};
const _: () = if let Some(sha256) = CRABC_SYSROOT_SHA256 {
    assert!(
        is_hex(sha256, 64),
        "XSH_CRABC_SYSROOT_SHA256 must be 64 lowercase hex digits"
    );
};
const _: () = assert!(
    CRABC_COMMIT.is_some() == CRABC_SYSROOT_SHA256.is_some(),
    "XSH_CRABC_COMMIT and XSH_CRABC_SYSROOT_SHA256 must be set together"
);

/// The commit this build is exactly the source of, if it was given one. A
/// modified tree has none.
#[must_use]
pub const fn source_revision() -> Option<&'static str> {
    if DIRTY { None } else { REVISION }
}

/// The Crabc sysroot a distribution build linked against.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CrabcSysroot {
    /// The pinned Crabc commit.
    pub commit: &'static str,
    /// The SHA-256 of the pinned sysroot archive.
    pub archive_sha256: &'static str,
}

/// The Crabc sysroot this build linked, or `None` when it linked stock musl
/// or the host's C library.
#[must_use]
pub const fn crabc_sysroot() -> Option<CrabcSysroot> {
    match (CRABC_COMMIT, CRABC_SYSROOT_SHA256) {
        (Some(commit), Some(archive_sha256)) => Some(CrabcSysroot {
            commit,
            archive_sha256,
        }),
        _ => None,
    }
}

/// The C library a build without a Crabc sysroot links.
const fn default_c_library() -> &'static str {
    if cfg!(all(target_os = "linux", target_env = "musl")) {
        "stock-musl"
    } else {
        "system"
    }
}

/// `PROGRAM VERSION`, then ` (REVISION)` or ` (REVISION-dirty)` when `revision`
/// is given.
#[must_use]
pub fn format_version(program: &str, version: &str, revision: Option<&str>, dirty: bool) -> String {
    match revision {
        Some(revision) if dirty => format!("{program} {version} ({revision}-dirty)"),
        Some(revision) => format!("{program} {version} ({revision})"),
        None => format!("{program} {version}"),
    }
}

/// The version line of `program` as this build was given its source revision.
#[must_use]
pub fn version_line(program: &str, version: &str) -> String {
    format_version(program, version, REVISION, DIRTY)
}

/// What `PROGRAM --version` prints: its version line alone, which callers
/// parse, or with the maintainer footer when a person reads it on a terminal.
#[must_use]
pub fn version_output(program: &str, version: &str, output: &impl std::io::IsTerminal) -> String {
    let mut text = version_line(program, version);
    text.push('\n');
    if output.is_terminal() {
        text.push_str(include_str!("entrypoints/owned-help.txt"));
    }
    text
}

/// Formats the version line followed by the C library identity.
///
/// A Crabc-linked build adds `crabc COMMIT sysroot SHA256`; any other build
/// adds `libc` and `c_library`.
#[must_use]
pub fn format_build_info(
    program: &str,
    version: &str,
    revision: Option<&str>,
    dirty: bool,
    sysroot: Option<CrabcSysroot>,
    c_library: &str,
) -> String {
    let mut text = format_version(program, version, revision, dirty);
    match sysroot {
        Some(sysroot) => {
            text.push_str(" crabc ");
            text.push_str(sysroot.commit);
            text.push_str(" sysroot ");
            text.push_str(sysroot.archive_sha256);
        }
        None => {
            text.push_str(" libc ");
            text.push_str(c_library);
        }
    }
    text
}

/// The line `PROGRAM --build-info` prints.
#[must_use]
pub fn build_info_line(program: &str, version: &str) -> String {
    format_build_info(
        program,
        version,
        REVISION,
        DIRTY,
        crabc_sysroot(),
        default_c_library(),
    )
}

/// What `PROGRAM --build-info` prints: the build-info line and a newline.
#[must_use]
pub fn build_info_output(program: &str, version: &str) -> String {
    let mut text = build_info_line(program, version);
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::{CrabcSysroot, format_build_info, format_version, is_hex, is_revision};

    const REVISION: &str = "4c98de932de01835eedbd06ab5de3f6b1b55f951";
    const CRABC_COMMIT: &str = "68c0a7d5c889d92267567d6aec0bfbe660ef5e1c";
    const SYSROOT_SHA256: &str =
        "313290822e228acd2decb339f97a7a994ba26d592451bac9305b561eda9db912";

    #[test]
    fn a_build_without_a_revision_prints_the_version_alone() {
        assert_eq!(format_version("xsh", "0.0.1", None, false), "xsh 0.0.1");
        assert_eq!(format_version("xsh", "0.0.1", None, true), "xsh 0.0.1");
    }

    #[test]
    fn a_build_with_a_revision_names_it_and_marks_a_modified_tree() {
        assert_eq!(
            format_version("xsh", "0.0.1", Some(REVISION), false),
            format!("xsh 0.0.1 ({REVISION})")
        );
        assert_eq!(
            format_version("xsht", "0.0.1", Some(REVISION), true),
            format!("xsht 0.0.1 ({REVISION}-dirty)")
        );
    }

    #[test]
    fn only_forty_lowercase_hex_digits_are_a_revision() {
        assert!(is_revision(REVISION));
        assert!(!is_revision(&REVISION[..39]));
        assert!(!is_revision(&format!("{REVISION}0")));
        assert!(!is_revision(&REVISION.to_uppercase()));
        assert!(!is_revision(&REVISION.replace('9', "g")));
        assert!(!is_revision(""));
        assert!(is_hex(SYSROOT_SHA256, 64));
        assert!(!is_hex(&SYSROOT_SHA256[..63], 64));
        assert!(!is_hex(&SYSROOT_SHA256.to_uppercase(), 64));
    }

    #[test]
    fn a_crabc_build_info_names_the_crabc_commit_and_sysroot_digest() {
        let line = format_build_info(
            "xsh",
            "0.0.1",
            Some(REVISION),
            false,
            Some(CrabcSysroot {
                commit: CRABC_COMMIT,
                archive_sha256: SYSROOT_SHA256,
            }),
            "stock-musl",
        );
        assert_eq!(
            line,
            format!(
                "xsh 0.0.1 ({REVISION}) crabc {CRABC_COMMIT} sysroot {SYSROOT_SHA256}"
            )
        );
    }

    #[test]
    fn a_build_without_crabc_names_its_c_library_only() {
        assert_eq!(
            format_build_info("xsh", "0.0.1", Some(REVISION), false, None, "stock-musl"),
            format!("xsh 0.0.1 ({REVISION}) libc stock-musl")
        );
        assert_eq!(
            format_build_info("xsht", "0.0.1", None, false, None, "system"),
            "xsht 0.0.1 libc system"
        );
        assert_eq!(
            format_build_info(
                "xsht",
                "0.0.1",
                Some(REVISION),
                true,
                Some(CrabcSysroot {
                    commit: CRABC_COMMIT,
                    archive_sha256: SYSROOT_SHA256,
                }),
                "system"
            ),
            format!(
                "xsht 0.0.1 ({REVISION}-dirty) crabc {CRABC_COMMIT} sysroot {SYSROOT_SHA256}"
            )
        );
    }
}
