//! POSIX regular expressions for grep, sed and awk, compiled by musl's engine
//! with C-locale character classes on every host: bytes above 0x7F belong to no
//! class and have no case mapping, so a pattern matches the same bytes on Linux
//! and macOS. Every target links the sources in third_party/musl-regex (see
//! build.rs), because the engine in musl's libc can miss the leftmost match.
mod engine {
    use libc::{c_char, c_int, c_void, size_t};
    #[repr(C)]
    pub struct Regex { nsub: size_t, opaque: *mut c_void, padding: [*mut c_void; 4], nsub2: size_t, padding2: c_char }
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Match { pub rm_so: isize, pub rm_eo: isize }
    pub const EXTENDED: c_int = 1;
    pub const ICASE: c_int = 2;
    pub const NOTBOL: c_int = 1;
    pub const AFTER: c_int = 4;
    pub const NOMATCH: c_int = 1;
    unsafe extern "C" {
        #[link_name = "xsh_musl_regcomp"] pub fn regcomp(regex: *mut Regex, pattern: *const c_char, flags: c_int) -> c_int;
        #[link_name = "xsh_musl_regexec"] pub fn regexec(regex: *const Regex, text: *const c_char, n: size_t, matches: *mut Match, flags: c_int) -> c_int;
        #[link_name = "xsh_musl_regfree"] pub fn regfree(regex: *mut Regex);
        #[link_name = "xsh_musl_regerror"] pub fn regerror(code: c_int, regex: *const Regex, buffer: *mut c_char, size: size_t) -> size_t;
    }
}
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::rc::Rc;

fn byte_subject(text: &[u8]) -> Result<CString, String> {
    CString::new(text).map_err(|_| "POSIX regular expressions do not support NUL input on this platform".to_owned())
}

pub(crate) struct PosixRegex { inner: engine::Regex }

#[derive(Eq, PartialEq)]
struct Key { pattern: String, extended: bool, ignore_case: bool }

// grep, sed and awk match each line with the same few patterns.
const KEPT: usize = 8;
thread_local! {
    // The most recently used pattern comes first.
    static COMPILED: RefCell<Vec<(Key, Rc<PosixRegex>)>> = const { RefCell::new(Vec::new()) };
}

impl PosixRegex {
    pub(crate) fn cached(pattern: &str, extended: bool, ignore_case: bool) -> Result<Rc<Self>, String> {
        COMPILED.with_borrow_mut(|compiled| {
            let wanted = |(key, _): &(Key, Rc<Self>)| key.pattern == pattern
                && (key.extended, key.ignore_case) == (extended, ignore_case);
            if let Some(index) = compiled.iter().position(wanted) {
                compiled[..=index].rotate_right(1);
            } else {
                let regex = Self::compile(pattern, extended, ignore_case)?;
                compiled.truncate(KEPT - 1);
                compiled.insert(0, (Key { pattern: pattern.to_owned(), extended, ignore_case }, Rc::new(regex)));
            }
            Ok(Rc::clone(&compiled[0].1))
        })
    }

    fn compile(pattern: &str, extended: bool, ignore_case: bool) -> Result<Self, String> {
        let pattern = CString::new(pattern).map_err(|_| "NUL in regular expression".to_owned())?;
        let mut inner = unsafe { std::mem::zeroed::<engine::Regex>() };
        let flags = if extended { engine::EXTENDED } else { 0 } | if ignore_case { engine::ICASE } else { 0 };
        let code = unsafe { engine::regcomp(&mut inner, pattern.as_ptr(), flags) };
        if code != 0 { return Err(regex_error(code, &inner)); }
        Ok(Self { inner })
    }
    pub(crate) fn captures(&self, text: &[u8], start: usize) -> Result<Option<Vec<Option<(usize, usize)>>>, String> {
        // The byte before the start decides a word boundary there.
        let kept = usize::from(start > 0);
        let tail = text.get(start - kept..).filter(|_| start <= text.len()).ok_or_else(|| "match offset outside input".to_owned())?;
        let input = byte_subject(tail)?;
        let mut matches = [engine::Match { rm_so: -1, rm_eo: -1 }; 10];
        if !self.execute(&input, kept, &mut matches)? { return Ok(None); }
        Ok(Some(matches.iter().map(|m| if m.rm_so < 0 { None } else { Some((start + m.rm_so as usize, start + m.rm_eo as usize)) }).collect()))
    }

    pub(super) fn for_each_match(&self, text: &[u8], mut visit: impl FnMut(usize, usize)) -> Result<(), String> {
        let input = byte_subject(text)?;
        let mut offset = 0;
        let mut whole = [engine::Match { rm_so: -1, rm_eo: -1 }];
        while self.execute(&input, offset, &mut whole)? {
            let start = offset + whole[0].rm_so as usize;
            let end = offset + whole[0].rm_eo as usize;
            visit(start, end);
            if end == text.len() { break; }
            offset = if start == end { end + 1 } else { end };
        }
        Ok(())
    }

    // Matches in INPUT from byte START, with offsets counted from there.
    fn execute(&self, input: &CStr, start: usize, matches: &mut [engine::Match]) -> Result<bool, String> {
        let flags = if start == 0 { 0 } else { engine::NOTBOL | engine::AFTER };
        let text = input[start..].as_ptr();
        // SAFETY: TEXT ends in a NUL, and after START there is a byte of INPUT before it.
        let code = unsafe { engine::regexec(&self.inner, text, matches.len(), matches.as_mut_ptr(), flags) };
        match code {
            0 => Ok(true),
            engine::NOMATCH => Ok(false),
            _ => Err(regex_error(code, &self.inner)),
        }
    }
}
impl Drop for PosixRegex { fn drop(&mut self) { unsafe { engine::regfree(&mut self.inner) }; } }
fn regex_error(code: i32, regex: &engine::Regex) -> String {
    let size = unsafe { engine::regerror(code, regex, std::ptr::null_mut(), 0) };
    let mut bytes = vec![0; size];
    unsafe { engine::regerror(code, regex, bytes.as_mut_ptr().cast(), bytes.len()) };
    String::from_utf8_lossy(&bytes[..size.saturating_sub(1)]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{COMPILED, KEPT, PosixRegex};
    use std::rc::Rc;

    #[test]
    fn musl_bre_extensions_and_byte_classes() {
        for (pattern, text, expected) in [
            (r"a\|b", &b"b"[..], (0, 1)),
            (r"a\+", &b"aaa"[..], (0, 3)),
            (r"a\?b", &b"b"[..], (0, 1)),
            (r"a**", &b"aaa"[..], (0, 3)),
        ] {
            let re = PosixRegex::cached(pattern, false, false).unwrap();
            assert_eq!(re.captures(text, 0).unwrap().unwrap()[0], Some(expected), "{pattern}");
        }
        let re = PosixRegex::cached("[[:alpha:]]", false, false).unwrap();
        assert!(re.captures(&[0xe9], 0).unwrap().is_none());
    }

    #[test]
    fn a_word_boundary_looks_at_the_bytes_on_both_sides() {
        let text = b" one a_b..c";
        let starts = |pattern| {
            let mut found = Vec::new();
            PosixRegex::cached(pattern, false, false).unwrap().for_each_match(text, |start, _| found.push(start)).unwrap();
            found
        };
        assert_eq!(starts(r"\b"), [1, 4, 5, 8, 10, 11]);
        assert_eq!(starts(r"\B"), [0, 2, 3, 6, 7, 9]);
        assert_eq!(starts(r"\<"), [1, 5, 10]);
        assert_eq!(starts(r"\>"), [4, 8, 11]);
        // The engine that finds a back-reference is another one.
        for (pattern, start, expected) in [(r"\bn", 3, None), (r"\bn", 0, None), (r"e\b", 3, Some(3)), (r"\b\(b*\)\1", 7, Some(8)), (r"\b\(b*\)\1", 10, Some(10))] {
            let found = PosixRegex::cached(pattern, false, false).unwrap().captures(text, start).unwrap();
            assert_eq!(found.map(|groups| groups[0].unwrap().0), expected, "{pattern} from {start}");
        }
    }

    #[test]
    fn a_pattern_is_compiled_once_while_it_is_among_the_last_used() {
        let get = |pattern: &str, extended, ignore_case| PosixRegex::cached(pattern, extended, ignore_case).unwrap();
        let first = get("a+", true, false);
        for (extended, ignore_case) in [(false, false), (true, true)] {
            assert!(!Rc::ptr_eq(&first, &get("a+", extended, ignore_case)));
        }
        assert!(Rc::ptr_eq(&first, &get("a+", true, false)));
        assert!(PosixRegex::cached("(", true, false).is_err());
        for round in 0..3 {
            for other in 1..KEPT { get(&format!("b{round}{other}"), true, false); }
            assert!(Rc::ptr_eq(&first, &get("a+", true, false)));
        }
        for other in 0..KEPT { get(&format!("c{other}"), true, false); }
        assert!(!Rc::ptr_eq(&first, &get("a+", true, false)));
        assert_eq!(COMPILED.with_borrow(Vec::len), KEPT);
        assert_eq!(first.captures(b"baa", 0).unwrap().unwrap()[0], Some((1, 3)));
    }
}
