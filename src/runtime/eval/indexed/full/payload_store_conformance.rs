use super::noncompletion_tests::checked_program;
use super::*;
use std::collections::BTreeSet;

const HEADER: &str = "payload-store-v1";
const OPENS: usize = 40;
const READS: usize = 128;

const LONG: &str = "for item in [1, 2, 3, 4] {\n\
  match item {\n\
    1 => { print \"first of the long program\" }\n\
    2 => { print \"second of the long program\" }\n\
    3 => { print \"third of the long program\" }\n\
    else => { print \"rest of the long program\" }\n\
  }\n\
}\n";
const SHORT: &str = "for entry in [1] {\n\
  match entry { 1 => { print \"one\" } else => { print \"rest\" } }\n\
}\n";

fn bit(text: &str) -> bool {
    match text { "0" => false, "1" => true, _ => panic!("invalid flag: {text:?}") }
}

fn execution(program: &FullProgram, proved: bool) -> FullExecution<'_> {
    let proven = program.driver_step_view(0).unwrap().execution().unwrap();
    FullExecution::new(ProgramOwner::Borrowed(program), proven.owner, proven.instruction_range.clone(), proven.slot_count, proved)
}

struct Opened<'a> { store: &'a FullStore, proved: bool, words: &'a [u32] }

fn open<'a>(execution: &'a FullExecution<'_>, column: &str, raw: u32, block_flags: u8) -> Result<Opened<'a>, IrVerifyError> {
    let payload = match column {
        "instruction" => execution.instruction_id(raw)?.1,
        "pattern" => execution.pattern(raw)?.1,
        "block" => execution.block_id(raw, block_flags)?.1,
        _ => panic!("invalid column: {column:?}"),
    };
    Ok(Opened { store: payload.store, proved: payload.cursor.verified, words: payload.cursor.words })
}

fn row_words<'a>(store: &'a FullStore, column: &str, raw: u32) -> Option<&'a [u32]> {
    let range = match column {
        "instruction" => store.data.get(raw as usize)?.range(),
        "pattern" => store.pattern_data.get(raw as usize)?.range(),
        "block" => store.blocks.get((raw as usize).checked_sub(1)?)?.instructions,
        _ => panic!("invalid column: {column:?}"),
    };
    Some(store.payload(range).unwrap())
}

#[derive(Debug, PartialEq)]
enum Pooled<'a> { Text(&'a str), Location(Span) }

fn pooled<'a>(store: &'a FullStore, pool: &str, raw: u32) -> Option<Pooled<'a>> {
    match pool {
        "string" => store.string(raw).ok().map(Pooled::Text),
        "location" => store.span(raw).ok().map(Pooled::Location),
        _ => panic!("invalid pool: {pool:?}"),
    }
}

fn payload<'a>(store: &'a FullStore, words: &'a [u32], proved: bool) -> FullPayload<'a> {
    FullPayload { store, cursor: if proved { FullCursor::verified(words) } else { FullCursor::new(words) } }
}

fn read<'a>(reader: &'a FullExecution<'_>, pool: &str, store: &'a FullStore, proved: bool, words: &'a [u32; 2]) -> Result<Pooled<'a>, IrVerifyError> {
    if pool == "string" {
        let schema::ExprView::Str(text) = schema::ExprView::decode(reader, FullTag::ExprStr, payload(store, &words[..1], proved))? else {
            panic!("string literal")
        };
        return Ok(Pooled::Text(text));
    }
    let schema::IntView::StrByteLenSlot { span, .. } = schema::IntView::decode(reader, FullTag::IntStrByteLenSlot, payload(store, words, proved))? else {
        panic!("byte length read")
    };
    Ok(Pooled::Location(span))
}

/// The id of each class: held by both stores, by the long one only, by
/// neither, and the zero that a column counted from one never holds.
fn id_of(class: &str, base: u32, long: usize, short: usize, mut both: impl FnMut(u32) -> bool, mut only_long: impl FnMut(u32) -> bool) -> u32 {
    let (long, short) = (long as u32 + base, short as u32 + base);
    match class {
        "both" => (base..short).find(|&raw| both(raw)).expect("both programs hold an id with different contents"),
        "long" => (short..long).find(|&raw| only_long(raw)).expect("the long program holds more ids"),
        "neither" => long.max(short),
        "zero" if base == 1 => 0,
        _ => panic!("invalid id class: {class:?}"),
    }
}

#[test]
fn production_matches_lean_payload_store() {
    let (long, short) = (checked_program("payload-store.xsh", LONG), checked_program("payload-store.xsh", SHORT));
    FullVerifier::verify(&long).unwrap();
    FullVerifier::verify(&short).unwrap();
    let program = |name: &str| match name { "long" => &long, "short" => &short, _ => panic!("invalid store: {name:?}") };
    let checked = (execution(&long, false), execution(&short, false));
    let flags = |raw: u32| long.store.blocks[raw as usize - 1].flags & BLOCK_SEQUENCE_KIND_MASK;

    let mut lines = crate::lean_corpus::lines("PayloadStoreCases", "XSH_PAYLOAD_STORE_CASES");
    assert_eq!(lines.next().expect("missing header").expect("invalid header"), HEADER);
    let (mut opens, mut reads, mut seen) = (0, 0, BTreeSet::new());
    for line in lines {
        let line = line.expect("invalid corpus input");
        let (input, expected) = line.rsplit_once(' ').expect("malformed row");
        assert!(seen.insert(input.to_owned()), "duplicate input: {line}");
        match input.split(' ').collect::<Vec<_>>().as_slice() {
            ["O", column, name, proved, class] => {
                opens += 1;
                let (long_len, short_len, base) = match *column {
                    "instruction" => (long.store.tags.len(), short.store.tags.len(), 0),
                    "pattern" => (long.store.patterns.len(), short.store.patterns.len(), 0),
                    "block" => (long.store.blocks.len(), short.store.blocks.len(), 1),
                    _ => panic!("invalid column: {column:?}"),
                };
                let block_flags = |raw: u32| if base == 1 && raw >= 1 && raw as usize <= long_len { flags(raw) } else { 0 };
                let raw = id_of(class, base, long_len, short_len,
                    |raw| open(&checked.0, column, raw, block_flags(raw)).is_ok() && open(&checked.1, column, raw, block_flags(raw)).is_ok(),
                    |raw| open(&checked.0, column, raw, block_flags(raw)).is_ok());
                let (owner, proved) = (program(name), bit(proved));
                let words = row_words(&owner.store, column, raw);
                if expected == "undefined" {
                    assert!(proved && words.is_none(), "an unchecked open the model calls undefined is in bounds: {line}");
                    continue;
                }
                let execution = execution(owner, proved);
                let actual = open(&execution, column, raw, block_flags(raw));
                if expected == "refused" {
                    assert!(actual.is_err(), "model/source disagreement: {line}");
                    continue;
                }
                let (from, flag) = expected.split_once(':').expect("malformed outcome");
                let actual = actual.unwrap_or_else(|error| panic!("model/source disagreement: {line}: {}", error.message));
                assert!(std::ptr::eq(actual.store, &program(from).store), "model/source disagreement: {line}");
                assert_eq!(actual.proved, bit(flag), "model/source disagreement: {line}");
                assert!(std::ptr::eq(actual.words, words.expect("an opened row is in bounds")), "another row's words: {line}");
            }
            ["R", pool, name, proved, reader, reader_proved, class] => {
                reads += 1;
                let (long_len, short_len) = match *pool {
                    "string" => (long.store.strings.len(), short.store.strings.len()),
                    "location" => (long.store.locations.len(), short.store.locations.len()),
                    _ => panic!("invalid pool: {pool:?}"),
                };
                let raw = id_of(class, 1, long_len, short_len, |raw| pooled(&long.store, pool, raw) != pooled(&short.store, pool, raw), |_| true);
                let (store, proved) = (&program(name).store, bit(proved));
                if expected == "undefined" {
                    assert!(proved && pooled(store, pool, raw).is_none(), "an unchecked read the model calls undefined is in bounds: {line}");
                    continue;
                }
                let reader = execution(program(reader), bit(reader_proved));
                let words = if *pool == "string" { [raw, 0] } else { [0, raw] };
                let actual = read(&reader, pool, store, proved, &words);
                if expected == "refused" {
                    assert!(actual.is_err(), "model/source disagreement: {line}");
                    continue;
                }
                let actual = actual.unwrap_or_else(|error| panic!("model/source disagreement: {line}: {}", error.message));
                assert_eq!(Some(actual), pooled(&program(expected).store, pool, raw), "model/source disagreement: {line}");
            }
            _ => panic!("malformed row: {line}"),
        }
    }
    assert_eq!((opens, reads), (OPENS, READS), "incomplete corpus");

}

#[test]
fn a_pattern_payload_brings_its_own_store_and_proof() {
    let (held, other) = (checked_program("payload-store.xsh", LONG), checked_program("payload-store.xsh", SHORT));
    let foreign = execution(&other, true);
    let words = [0, 0];
    let schema::PatternView::Alias { pattern, .. } = schema::PatternView::decode(&foreign, FullPatternTag::Alias, payload(&held.store, &words, true)).unwrap() else {
        panic!("alias pattern")
    };
    assert_eq!(pattern.raw_for_store(&held.store).unwrap(), 0);

    let outside = [held.store.patterns.len() as u32, 0];
    let proven = execution(&held, true);
    assert!(schema::PatternView::decode(&proven, FullPatternTag::Alias, payload(&held.store, &outside, false)).is_err(), "a payload no proof covers stays checked");
}
