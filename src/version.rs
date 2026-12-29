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

const fn is_revision(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 40 {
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

const _: () = if let Some(revision) = REVISION {
    assert!(
        is_revision(revision),
        "XSH_SOURCE_REVISION must be 40 lowercase hex digits"
    );
};

/// The commit this build is exactly the source of, if it was given one. A
/// modified tree has none.
#[must_use]
pub const fn source_revision() -> Option<&'static str> {
    if DIRTY { None } else { REVISION }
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

#[cfg(test)]
mod tests {
    use super::{format_version, is_revision};

    const REVISION: &str = "4c98de932de01835eedbd06ab5de3f6b1b55f951";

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
    }
}
