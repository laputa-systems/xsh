use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

/// The longest file name the staged names of the atomic writers may have: the
/// `NAME_MAX` of common Unix filesystems. The directory's own limit is not
/// asked for.
const STAGED_NAME_LIMIT: usize = 255;
/// The bytes of `.NAME.RANDOM.tmp` that are not `NAME`: two dots, six random
/// characters and `.tmp`.
const STAGED_NAME_OVERHEAD: usize = 12;

/// The one form of the hidden temporary file an atomic writer stages beside
/// its destination: `.NAME.RANDOM.tmp`, where `NAME` is the final component of
/// the destination and `RANDOM` is six letters and digits. When the whole name
/// would exceed 255 bytes, `NAME` is cut from its end to fit. A UTF-8
/// character that the cut would split goes as a whole, because APFS refuses a
/// name that is not UTF-8; other bytes are cut anywhere. Every writer that
/// stages a file beside its destination takes its name from this one builder.
pub fn atomic_temp_prefix(leaf: &OsStr) -> OsString {
    let kept = cut_name(leaf.as_bytes(), STAGED_NAME_LIMIT - STAGED_NAME_OVERHEAD);
    let mut prefix = OsString::from(".");
    prefix.push(OsStr::from_bytes(kept));
    prefix.push(".");
    prefix
}

fn cut_name(name: &[u8], limit: usize) -> &[u8] {
    if name.len() <= limit {
        return name;
    }
    let is_character = |bytes| std::str::from_utf8(bytes).is_ok_and(|text| text.chars().count() == 1);
    let split = (limit - 3..limit)
        .find(|&start| (limit + 1..=name.len().min(start + 4)).any(|end| is_character(&name[start..end])));
    &name[..split.unwrap_or(limit)]
}

pub fn atomic_temp_builder(prefix: &OsStr) -> tempfile::Builder<'_, 'static> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix).suffix(".tmp");
    builder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_staged_name_is_cut_to_fit_255_bytes() {
        let staged_len = |leaf_len: usize| {
            let leaf = "a".repeat(leaf_len);
            let prefix = atomic_temp_prefix(OsStr::new(&leaf));
            let directory = tempfile::tempdir().unwrap();
            let name = atomic_temp_builder(&prefix)
                .disable_cleanup(true)
                .make_in(directory.path(), |_| Ok(()))
                .unwrap()
                .path()
                .file_name()
                .unwrap()
                .len();
            (name, prefix)
        };
        let (fits, prefix) = staged_len(243);
        assert_eq!(fits, 255);
        assert_eq!(prefix.len(), 245);
        let (over, prefix) = staged_len(244);
        assert_eq!(over, 255);
        assert_eq!(prefix.as_bytes(), format!(".{}.", "a".repeat(243)).as_bytes());
        let (longest, _) = staged_len(255);
        assert_eq!(longest, 255);
        let (short, prefix) = staged_len(3);
        assert_eq!(short, 15);
        assert_eq!(prefix.as_bytes(), b".aaa.");
    }

    #[test]
    fn the_cut_drops_a_character_it_would_split_and_no_other_byte() {
        let cut = |leaf: &[u8]| atomic_temp_prefix(OsStr::from_bytes(leaf)).as_bytes()[1..].strip_suffix(b".").unwrap().len();
        for character in ["é", "€", "😀"] {
            for before in 239..=243 {
                let leaf = format!("{}{character}{}", "a".repeat(before), "b".repeat(20));
                let end = before + character.len();
                let kept = if before < 243 && end > 243 { before } else { 243 };
                assert_eq!(cut(leaf.as_bytes()), kept, "{character} after {before} bytes");
            }
            let repeated = character.repeat(200);
            assert_eq!(cut(repeated.as_bytes()), 243 / character.len() * character.len());
            let ends_there = format!("{}{character}", "a".repeat(243 - character.len()));
            assert_eq!(cut(ends_there.as_bytes()), 243);
        }
        for bytes in [&b"\xff\xff\xff\xff"[..], b"\xc3\xc3", b"\x80\x80\x80\x80", b"\xe2\x82a", b"\xed\xa0\x80", b"\xf0\x9f\x98"] {
            for before in 240..=242 {
                let leaf = [&vec![b'a'; before][..], bytes, &[b'b'; 20]].concat();
                assert_eq!(cut(&leaf), 243, "{bytes:?} after {before} bytes");
            }
        }
    }
}
