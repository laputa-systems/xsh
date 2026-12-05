use super::{DecodeValue, DecodedAtom, Format, decoded_float};
use std::borrow::Cow;
use std::sync::Arc;

const MAX_NESTING: usize = 100;
const MAX_EVENTS: usize = 3_999_000;
const MAX_ITEMS: usize = 1_000_000;
const MAX_STRING: usize = 16 * 1024 * 1024;
const LINEAR_KEYS: usize = 16;

static STRING_BREAK: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < 0x20 {
        table[byte] = true;
        byte += 1;
    }
    table[b'"' as usize] = true;
    table[b'\\' as usize] = true;
    table
};

pub(crate) trait FastRecords: DecodeValue {
    type Shapes: Default;
    fn record_fields(entries: &mut Vec<(Cow<'_, str>, Self)>, start: usize, shapes: &mut Self::Shapes) -> Option<Self>;
}

pub(crate) fn parse<T: FastRecords>(text: &str) -> Option<T> {
    let mut parser = Parser { bytes: text.as_bytes(), text, pos: 0, events: 0, items: Vec::new(), entries: Vec::new(), shapes: T::Shapes::default() };
    parser.skip_whitespace();
    let value = parser.value(0)?;
    parser.skip_whitespace();
    (parser.pos == parser.bytes.len()).then_some(value)
}

struct Parser<'a, T: FastRecords> {
    bytes: &'a [u8],
    text: &'a str,
    pos: usize,
    events: usize,
    items: Vec<T>,
    entries: Vec<(Cow<'a, str>, T)>,
    shapes: T::Shapes,
}

fn delimiter(byte: Option<&u8>) -> bool {
    matches!(byte, None | Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}'))
}

fn hex4(bytes: &[u8]) -> Option<u32> {
    let digits = bytes.get(..4)?;
    digits.iter().try_fold(0u32, |value, &byte| Some(value * 16 + char::from(byte).to_digit(16)?))
}

impl<'a, T: FastRecords> Parser<'a, T> {
    #[inline]
    fn skip_whitespace(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) { self.pos += 1; }
    }

    #[inline]
    fn count_events(&mut self, count: usize) -> Option<()> {
        self.events += count;
        (self.events <= MAX_EVENTS).then_some(())
    }

    fn value(&mut self, depth: usize) -> Option<T> {
        self.count_events(1)?;
        match *self.bytes.get(self.pos)? {
            b'"' => Some(T::atom(DecodedAtom::Str(Arc::from(&*self.string()?)))),
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'-' | b'0'..=b'9' => self.number(),
            b't' => self.literal(b"true", DecodedAtom::Bool(true)),
            b'f' => self.literal(b"false", DecodedAtom::Bool(false)),
            b'n' => self.literal(b"null", DecodedAtom::Null),
            _ => None,
        }
    }

    fn literal(&mut self, word: &[u8], atom: DecodedAtom) -> Option<T> {
        let end = self.pos + word.len();
        if self.bytes.get(self.pos..end)? != word || !delimiter(self.bytes.get(end)) { return None; }
        self.pos = end;
        Some(T::atom(atom))
    }

    fn number(&mut self) -> Option<T> {
        let start = self.pos;
        let mut end = start;
        if self.bytes[end] == b'-' { end += 1; }
        let digits = end;
        match *self.bytes.get(end)? {
            b'0' => end += 1,
            b'1'..=b'9' => while self.bytes.get(end).is_some_and(u8::is_ascii_digit) { end += 1; },
            _ => return None,
        }
        let integer_end = end;
        let mut float = false;
        if self.bytes.get(end) == Some(&b'.') {
            end += 1;
            let fraction = end;
            while self.bytes.get(end).is_some_and(u8::is_ascii_digit) { end += 1; }
            if end == fraction { return None; }
            float = true;
        }
        if matches!(self.bytes.get(end), Some(b'e' | b'E')) {
            end += 1;
            if matches!(self.bytes.get(end), Some(b'+' | b'-')) { end += 1; }
            let exponent = end;
            while self.bytes.get(end).is_some_and(u8::is_ascii_digit) { end += 1; }
            if end == exponent { return None; }
            float = true;
        }
        if !delimiter(self.bytes.get(end)) { return None; }
        self.pos = end;
        let atom = if float {
            let value = self.text.get(start..end)?.parse::<f64>().ok()?;
            decoded_float(value, Format::Json).ok()?
        } else if integer_end - digits <= 18 {
            let magnitude = self.bytes[digits..integer_end].iter().fold(0i64, |value, &byte| value * 10 + i64::from(byte - b'0'));
            DecodedAtom::Int(if digits > start { -magnitude } else { magnitude })
        } else {
            DecodedAtom::Int(self.text.get(start..end)?.parse::<i64>().ok()?)
        };
        Some(T::atom(atom))
    }

    fn string(&mut self) -> Option<Cow<'a, str>> {
        let start = self.pos + 1;
        let length = self.bytes.get(start..)?.iter().position(|&byte| STRING_BREAK[usize::from(byte)])?;
        let end = start + length;
        if length > MAX_STRING { return None; }
        match self.bytes[end] {
            b'"' => {
                self.pos = end + 1;
                Some(Cow::Borrowed(self.text.get(start..end)?))
            }
            b'\\' => self.escaped_string(start, end).map(Cow::Owned),
            _ => None,
        }
    }

    #[cold]
    fn escaped_string(&mut self, start: usize, mut cursor: usize) -> Option<String> {
        let mut output = String::from(self.text.get(start..cursor)?);
        loop {
            match *self.bytes.get(cursor)? {
                b'"' => {
                    self.pos = cursor + 1;
                    return (output.len() <= MAX_STRING).then_some(output);
                }
                b'\\' => {
                    let escape = *self.bytes.get(cursor + 1)?;
                    cursor += 2;
                    output.push(match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let high = hex4(self.bytes.get(cursor..)?)?;
                            cursor += 4;
                            let code = match high {
                                0xD800..=0xDBFF => {
                                    if self.bytes.get(cursor..cursor + 2)? != b"\\u" { return None; }
                                    let low = hex4(self.bytes.get(cursor + 2..)?)?;
                                    if !(0xDC00..=0xDFFF).contains(&low) { return None; }
                                    cursor += 6;
                                    0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
                                }
                                0xDC00..=0xDFFF => return None,
                                other => other,
                            };
                            char::from_u32(code)?
                        }
                        _ => return None,
                    });
                }
                byte if byte < 0x20 => return None,
                _ => {
                    let run = self.bytes[cursor..].iter().position(|&byte| STRING_BREAK[usize::from(byte)])?;
                    output.push_str(self.text.get(cursor..cursor + run)?);
                    cursor += run;
                }
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<T> {
        if depth >= MAX_NESTING { return None; }
        self.pos += 1;
        self.count_events(1)?;
        let start = self.items.len();
        self.skip_whitespace();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Some(T::list(Vec::new()));
        }
        loop {
            let item = self.value(depth + 1)?;
            self.items.push(item);
            if self.items.len() - start > MAX_ITEMS { return None; }
            self.skip_whitespace();
            let byte = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match byte {
                b',' => self.skip_whitespace(),
                b']' => break,
                _ => return None,
            }
        }
        Some(T::list(self.items.drain(start..).collect()))
    }

    fn object(&mut self, depth: usize) -> Option<T> {
        if depth >= MAX_NESTING { return None; }
        self.pos += 1;
        self.count_events(1)?;
        let start = self.entries.len();
        self.skip_whitespace();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return T::record_fields(&mut self.entries, start, &mut self.shapes);
        }
        loop {
            if self.bytes.get(self.pos) != Some(&b'"') { return None; }
            self.count_events(1)?;
            let key = self.string()?;
            self.skip_whitespace();
            if self.bytes.get(self.pos) != Some(&b':') { return None; }
            self.pos += 1;
            self.skip_whitespace();
            let value = self.value(depth + 1)?;
            self.entries.push((key, value));
            if self.entries.len() - start > MAX_ITEMS { return None; }
            self.skip_whitespace();
            let byte = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match byte {
                b',' => self.skip_whitespace(),
                b'}' => break,
                _ => return None,
            }
        }
        T::record_fields(&mut self.entries, start, &mut self.shapes)
    }
}

pub(crate) fn distinct<T>(fields: &[(Cow<'_, str>, T)]) -> bool {
    if fields.len() <= LINEAR_KEYS {
        return fields.iter().enumerate().all(|(index, (key, _))| fields[..index].iter().all(|(earlier, _)| earlier != key));
    }
    let mut keys = fields.iter().map(|(key, _)| key.as_ref()).collect::<Vec<_>>();
    keys.sort_unstable();
    keys.windows(2).all(|pair| pair[0] != pair[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use deser::State;
    use std::cell::Cell;
    use std::collections::BTreeMap;

    thread_local! { static BUILT: Cell<usize> = const { Cell::new(0) }; }

    struct Counted;

    impl DecodeValue for Counted {
        fn atom(_: DecodedAtom) -> Self { BUILT.with(|built| built.set(built.get() + 1)); Counted }
        fn list(_: Vec<Self>) -> Self { Counted }
        fn record(_: BTreeMap<Arc<str>, Self>, _: Vec<Arc<str>>, _: &mut State) -> Self { Counted }
    }

    impl FastRecords for Counted {
        type Shapes = ();
        fn record_fields(entries: &mut Vec<(Cow<'_, str>, Self)>, start: usize, _: &mut ()) -> Option<Self> {
            BUILT.with(|built| built.set(built.get() + 1));
            entries.truncate(start);
            Some(Counted)
        }
    }

    fn built_before_decline(text: &str) -> (bool, usize) {
        BUILT.with(|built| built.set(0));
        let accepted = parse::<Counted>(text).is_some();
        (accepted, BUILT.with(Cell::get))
    }

    #[test]
    fn oversize_documents_decline_before_building_past_the_limits() {
        let items = format!("[{}0]", "0,".repeat(3 * MAX_ITEMS));
        let (accepted, built) = built_before_decline(&items);
        assert!(!accepted);
        assert!(built <= MAX_ITEMS + 1, "built {built} values for a list over the item limit");

        let records = format!("[{}{{}}]", "{},".repeat(3 * MAX_ITEMS));
        let (accepted, built) = built_before_decline(&records);
        assert!(!accepted);
        assert!(built <= MAX_ITEMS + 1, "built {built} records for a list over the item limit");

        let row = format!("[{}0]", "0,".repeat(MAX_ITEMS - 2));
        let rows = format!("[{}]", vec![row.as_str(); 6].join(","));
        let (accepted, built) = built_before_decline(&rows);
        assert!(!accepted);
        assert!(built <= MAX_EVENTS, "built {built} values past the event limit");

        let within = format!("[{}0]", "0,".repeat(MAX_ITEMS - 1));
        assert!(built_before_decline(&within).0, "exactly the item limit is accepted");
    }
}
