use super::type_view::ValueView;
use crate::modules::codec::Format;
use super::{LoweredValue, Value};
use crate::map_key::{MapKey, MapKeyRef};
use crate::runtime::value::{RecordIter, RuntimeError};
use crate::source::Span;
use crate::symbol::{Name, NameText};
use std::collections::BTreeMap;
use std::borrow::Cow;
use deser::{Atom, Error, ErrorKind, Serialize, State};
use deser::ser::{Emit, SeqEmitter, SerializeHandle, StructEmitter};
use std::sync::Arc;

const NON_FINITE_FLOAT_MESSAGE: &str = "non-finite Float values are not JSON-compatible";
const NON_STRING_KEY_MESSAGE: &str = "JSON objects require Str map keys";

impl crate::modules::codec::DecodeValue for LoweredValue {
    fn atom(value: crate::modules::codec::DecodedAtom) -> Self {
        use crate::modules::codec::DecodedAtom;
        match value {
            DecodedAtom::Null => Self::Null,
            DecodedAtom::Bool(value) => Self::Bool(value),
            DecodedAtom::Int(value) => Self::Int(value),
            DecodedAtom::Float(value) => Self::Float(value),
            DecodedAtom::Str(value) => Self::Str(value),
            DecodedAtom::Bytes(value) => Self::Bytes(value.into()),
        }
    }
    fn list(values: Vec<Self>) -> Self { Self::List(values) }
    fn decode_json_fast(text: &str) -> Option<Self> { crate::modules::codec::json_fast::parse::<Self>(text) }
    fn record(fields: BTreeMap<Arc<str>, Self>, _: Vec<Arc<str>>, _: &mut State) -> Self {
        if fields.len() <= super::lowered_ops::MAX_COMPACT_RECORD_FIELDS {
            let names = fields.keys().map(|key| Name::lookup_owned(key)).collect::<Option<Vec<_>>>();
            if let Some(names) = names {
                let mut fields = names.into_iter().zip(fields.into_values()).collect::<Vec<_>>();
                fields.sort_by_key(|(name, _)| *name);
                return Self::RecordVec(super::record_fields_from_vec(fields));
            }
        }
        Self::Record(Arc::new(fields))
    }
}

struct KeyShape {
    keys: Vec<Box<str>>,
    names: Vec<Name>,
}

#[derive(Default)]
pub(crate) struct KeyShapes {
    recent: Vec<KeyShape>,
    replace: usize,
}

const KEY_SHAPE_CAPACITY: usize = 8;

impl KeyShapes {
    fn position(&self, fields: &[(Cow<'_, str>, LoweredValue)]) -> Option<usize> {
        self.recent.iter().position(|shape| shape.keys.len() == fields.len() && shape.keys.iter().zip(fields).all(|(known, (key, _))| **known == **key))
    }

    fn insert(&mut self, fields: &[(Cow<'_, str>, LoweredValue)], names: Vec<Name>) -> usize {
        let shape = KeyShape { keys: fields.iter().map(|(key, _)| Box::from(key.as_ref())).collect(), names };
        if self.recent.len() < KEY_SHAPE_CAPACITY {
            self.recent.push(shape);
            return self.recent.len() - 1;
        }
        let index = self.replace;
        self.replace = (index + 1) % KEY_SHAPE_CAPACITY;
        self.recent[index] = shape;
        index
    }
}

impl crate::modules::codec::json_fast::FastRecords for LoweredValue {
    type Shapes = KeyShapes;
    fn record_fields(entries: &mut Vec<(Cow<'_, str>, Self)>, start: usize, shapes: &mut KeyShapes) -> Option<Self> {
        let fields = &entries[start..];
        let index = match shapes.position(fields) {
            Some(index) => Some(index),
            None => {
                if !crate::modules::codec::json_fast::distinct(fields) { return None; }
                if fields.len() <= super::lowered_ops::MAX_COMPACT_RECORD_FIELDS
                    && let Some(names) = fields.iter().map(|(key, _)| Name::lookup_owned(key)).collect::<Option<Vec<_>>>()
                {
                    Some(shapes.insert(fields, names))
                } else {
                    None
                }
            }
        };
        let Some(index) = index else {
            return Some(Self::Record(Arc::new(entries.drain(start..).map(|(key, value)| (Arc::from(key.as_ref()), value)).collect())));
        };
        let mut named = shapes.recent[index].names.iter().zip(entries.drain(start..)).map(|(name, (_, value))| (*name, value)).collect::<Vec<_>>();
        named.sort_by_key(|(name, _)| *name);
        Some(Self::RecordVec(super::record_fields_from_vec(named)))
    }
}

#[derive(Clone, Copy)]
enum CodecInput<'a> {
    Runtime(&'a Value),
    Lowered(&'a LoweredValue),
    Key(MapKeyRef<'a>),
    Path(&'a crate::runtime::value::PathValue),
    Integer(i64),
    BoolLiteral(bool),
    NullLiteral,
    EmptyObject,
    LoweredMap(&'a BTreeMap<MapKey, LoweredValue>),
}

enum CodecNode<'a> {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'a str),
    Bytes(&'a [u8]),
    Wire(&'a str),
    MissingWireVariant,
    Sequence(CodecSequence<'a>),
    Map(CodecMap<'a>),
    Object(CodecFields<'a>),
    Stats(CodecStats<'a>),
    Key(MapKeyRef<'a>),
    Unsupported(CodecInput<'a>),
}

enum CodecSequence<'a> {
    Paths(std::slice::Iter<'a, crate::runtime::value::PathValue>),
    Runtime(std::slice::Iter<'a, Value>),
    Lowered(std::slice::Iter<'a, LoweredValue>),
    Dense { items: &'a super::DenseList, next: usize },
    Set(std::collections::btree_set::Iter<'a, MapKey>),
}

enum CodecMap<'a> {
    Runtime(&'a BTreeMap<MapKey, Value>),
    Lowered(&'a BTreeMap<MapKey, LoweredValue>),
}

impl<'a> CodecMap<'a> {
    fn all_string_keys(&self) -> bool {
        match self {
            Self::Runtime(fields) => fields.keys().all(|key| key.as_str().is_some()),
            Self::Lowered(fields) => fields.keys().all(|key| key.as_str().is_some()),
        }
    }

    fn fields(self) -> CodecFields<'a> {
        match self {
            Self::Runtime(fields) => CodecFields::RuntimeMap(fields.iter()),
            Self::Lowered(fields) => CodecFields::LoweredMap(fields.iter()),
        }
    }
}

enum CodecFieldKey<'a> {
    Map(MapKeyRef<'a>),
    Name(Name),
    Str(&'a str),
}

enum CodecFields<'a> {
    Ordered(std::vec::IntoIter<(CodecFieldKey<'a>, CodecInput<'a>)>),
    Empty,
    RuntimeMap(std::collections::btree_map::Iter<'a, MapKey, Value>),
    LoweredMap(std::collections::btree_map::Iter<'a, MapKey, LoweredValue>),
    RuntimeRecord(RecordIter<'a>),
    LoweredRecord(std::collections::btree_map::Iter<'a, Arc<str>, LoweredValue>),
    RecordVec(std::vec::IntoIter<(&'a Name, &'a LoweredValue)>),
}

impl<'a> Iterator for CodecFields<'a> {
    type Item = (CodecFieldKey<'a>, CodecInput<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Ordered(fields) => fields.next(),
            Self::Empty => None,
            Self::RuntimeMap(fields) => fields.next().map(|(key, value)| (CodecFieldKey::Map(key.as_ref()), CodecInput::Runtime(value))),
            Self::LoweredMap(fields) => fields.next().map(|(key, value)| (CodecFieldKey::Map(key.as_ref()), CodecInput::Lowered(value))),
            Self::RuntimeRecord(fields) => fields.next().map(|(key, value)| (CodecFieldKey::Str(key), CodecInput::Runtime(value))),
            Self::LoweredRecord(fields) => fields.next().map(|(key, value)| (CodecFieldKey::Str(key), CodecInput::Lowered(value))),
            Self::RecordVec(fields) => fields.next().map(|(key, value)| (CodecFieldKey::Name(*key), CodecInput::Lowered(value))),
        }
    }
}

struct CodecStats<'a> {
    blanks: i64,
    blobs: Option<&'a BTreeMap<MapKey, LoweredValue>>,
    code: i64,
    comments: i64,
}

fn project<'a>(value: CodecInput<'a>) -> CodecNode<'a> {
    match value {
        CodecInput::LoweredMap(value) => CodecNode::Map(CodecMap::Lowered(value)),
        CodecInput::Integer(value) => CodecNode::Int(value),
        CodecInput::BoolLiteral(value) => CodecNode::Bool(value),
        CodecInput::NullLiteral => CodecNode::Null,
        CodecInput::EmptyObject => CodecNode::Object(CodecFields::Empty),
        CodecInput::Key(key) => CodecNode::Key(key),
        CodecInput::Path(path) => CodecNode::Unsupported(CodecInput::Path(path)),
        CodecInput::Runtime(value) => match value {
            Value::Null => CodecNode::Null,
            Value::Bool(value) => CodecNode::Bool(*value),
            Value::Int(value) => CodecNode::Int(*value),
            Value::Float(value) => CodecNode::Float(value.0),
            Value::Str(value) => CodecNode::Str(value),
            Value::Bytes(value) => CodecNode::Bytes(value),
            Value::EnvPathList(paths) => CodecNode::Sequence(CodecSequence::Paths(paths.entries().iter())),
            Value::List(items) => CodecNode::Sequence(CodecSequence::Runtime(items.iter())),
            Value::Set(items) => CodecNode::Sequence(CodecSequence::Set(items.iter())),
            Value::Map(fields) => CodecNode::Map(CodecMap::Runtime(fields)),
            Value::Record(fields) => CodecNode::Object(CodecFields::RuntimeRecord(fields.iter())),
            Value::Tag { type_name, name, fields, wire: Some(mapping) }
                if fields.is_empty() && *type_name == mapping.type_name =>
            {
                mapping.variants.get(&Name::intern(name.as_ref())).map_or(CodecNode::MissingWireVariant, |wire| CodecNode::Wire(wire))
            }
            _ => CodecNode::Unsupported(CodecInput::Runtime(value)),
        },
        CodecInput::Lowered(value) => match value {
            LoweredValue::Null => CodecNode::Null,
            LoweredValue::Bool(value) => CodecNode::Bool(*value),
            LoweredValue::Int(value) => CodecNode::Int(*value),
            LoweredValue::Float(value) => CodecNode::Float(value.0),
            LoweredValue::Str(value) => CodecNode::Str(value),
            LoweredValue::Bytes(value) => CodecNode::Bytes(value),
            LoweredValue::BytesView(value) => CodecNode::Bytes(value.as_slice()),
            LoweredValue::StrView(value) => CodecNode::Str(value.as_str()),
            LoweredValue::Tag(tag) if tag.wire.is_some() && tag.fields.is_empty() && tag.type_name == tag.wire.as_ref().expect("checked mapping").type_name => {
                tag.wire.as_ref().and_then(|mapping| mapping.variants.get(&Name::intern(tag.name.as_ref()))).map_or(CodecNode::MissingWireVariant, |wire| CodecNode::Wire(wire))
            }
            LoweredValue::EnvPathList(paths) => CodecNode::Sequence(CodecSequence::Paths(paths.entries().iter())),
            LoweredValue::List(items) => CodecNode::Sequence(CodecSequence::Lowered(items.iter())),
            LoweredValue::SharedList(items) => CodecNode::Sequence(CodecSequence::Lowered(items.iter())),
            LoweredValue::DenseList(items) => CodecNode::Sequence(CodecSequence::Dense { items, next: 0 }),
            LoweredValue::Set(items) => CodecNode::Sequence(CodecSequence::Set(items.iter())),
            LoweredValue::Map(fields) => CodecNode::Map(CodecMap::Lowered(fields)),
            LoweredValue::Record(fields) => CodecNode::Object(CodecFields::LoweredRecord(fields.iter())),
            LoweredValue::RecordVec(fields) => {
                let mut ordered: Vec<_> = fields.iter().map(|(key, value)| (key, value)).collect();
                ordered.sort_unstable_by_key(|(name, _)| *name);
                CodecNode::Object(CodecFields::RecordVec(ordered.into_iter()))
            }
            LoweredValue::Stats { blanks, code, comments } => CodecNode::Stats(CodecStats { blanks: *blanks, blobs: None, code: *code, comments: *comments }),
            LoweredValue::StatsBlob(stats) => CodecNode::Stats(CodecStats { blanks: stats.blanks, blobs: Some(&stats.blobs), code: stats.code, comments: stats.comments }),
            _ => CodecNode::Unsupported(CodecInput::Lowered(value)),
        },
    }
}

#[derive(Default)]
pub(super) struct Encoding {
    pub(super) pretty: bool,
    pub(super) spaced: bool,
    pub(super) ensure_ascii: bool,
    pub(super) field_order: BTreeMap<String, usize>,
}

impl Encoding {
    // JSON syntax is ASCII. All other scalars in valid output are string data,
    // including in object keys; existing backslash escapes are already correct.
    fn finish(&self, text: String, span: Span) -> Result<String, RuntimeError> {
        use std::fmt::Write;
        if !self.ensure_ascii || text.bytes().all(|byte| byte < 0x7f) { return Ok(text); }
        let mut ascii = String::with_capacity(text.len());
        for ch in text.chars() {
            if ch < '\u{7f}' {
                ascii.push(ch);
            } else {
                for unit in ch.encode_utf16(&mut [0; 2]) {
                    write!(ascii, "\\u{unit:04x}").expect("writing to a String");
                }
            }
            if ascii.len() > crate::modules::codec::OUTPUT_LIMIT {
                return Err(crate::modules::codec::failure("Limit", "json", "codec output exceeds 128 MiB", span));
            }
        }
        Ok(ascii)
    }
}

impl<'a> CodecFields<'a> {
    fn ordered(self, order: Option<&BTreeMap<String, usize>>) -> Self {
        let Some(order) = order.filter(|order| !order.is_empty()) else { return self; };
        // Records do not always retain source order. Rank explicitly named
        // outer fields and keep the existing canonical order for equal ranks.
        let mut fields: Vec<_> = self.collect();
        fields.sort_by_cached_key(|(key, _)| {
            let rank = match key {
                CodecFieldKey::Str(key) | CodecFieldKey::Map(MapKeyRef::Str(key)) => order.get(*key),
                CodecFieldKey::Name(name) => order.get(name.as_str().as_str()),
                CodecFieldKey::Map(_) => None,
            };
            rank.copied().unwrap_or(usize::MAX)
        });
        Self::Ordered(fields.into_iter())
    }
}

pub(super) fn encode_runtime(value: &Value, pretty: bool, span: Span) -> Result<String, RuntimeError> {
    if pretty {
        encode_tree(CodecInput::Runtime(value), &Encoding { pretty, ..Encoding::default() }, span)
    } else {
        crate::modules::codec::encode_text(Format::Json, &super::borrowed_codec_value(Format::Json, value), span)
    }
}

pub(super) fn encode_lowered(value: &LoweredValue, options: &Encoding, span: Span) -> Result<String, RuntimeError> {
    encode_tree(CodecInput::Lowered(value), options, span)
}

pub(super) fn encode_lowered_lines_for_write(values: &LoweredValue, options: &Encoding, span: Span) -> Result<String, RuntimeError> {
    let dense;
    let items = match values {
        LoweredValue::List(items) => items.as_slice(),
        LoweredValue::SharedList(items) => items.as_slice(),
        LoweredValue::DenseList(items) => { dense = items.to_values(); dense.as_slice() }
        other => return Err(RuntimeError::new("type-error", format!("expected List, found {}", ValueView::Lowered(other).type_name())).with_span(span)),
    };
    let output = crate::modules::codec::sequence::encode_all(
        Format::Json, items.iter().map(|value| BorrowedValue {
            value: CodecInput::Lowered(value), pretty: false, format: Format::Json, order: Some(&options.field_order),
        }), span,
    )?;
    options.finish(String::from_utf8(output).expect("JSON sequence serializer UTF-8"), span)
}

fn encode_tree(value: CodecInput<'_>, options: &Encoding, span: Span) -> Result<String, RuntimeError> {
    let mut config = deser_json::SerializerConfig::new();
    if options.pretty { config.set_pretty(deser_json::Indent::Spaces(2)); }
    else if options.spaced { config.set_compact(false); }
    let mut output = crate::modules::codec::Output::new();
    let root = BorrowedValue { value, pretty: options.pretty, format: Format::Json, order: Some(&options.field_order) };
    let result = config.writer(&mut output).write_with(&root, |driver| {
        driver.push_guard(crate::modules::codec::EncodeLimits::default());
    });
    let output = output.finish(result)
        .map_err(|error| crate::modules::codec::runtime_error(error, "json", span))?;
    options.finish(output, span)
}

struct BorrowedValue<'a> {
    value: CodecInput<'a>,
    format: Format,
    pretty: bool,
    order: Option<&'a BTreeMap<String, usize>>,
}

fn rejected(message: impl Into<Cow<'static, str>>) -> Error {
    Error::new(ErrorKind::UnsupportedType, message)
}

impl Serialize for BorrowedValue<'_> {
    fn serialize<'a>(value: &'a Self, state: &mut State) -> Result<Emit<'a>, Error> {
        if state.depth() > 128 { return Err(Error::new(ErrorKind::LimitExceeded, "codec nesting exceeds 128")); }
        Ok(match project(value.value) {
            CodecNode::Null => Emit::Atom(Atom::Null),
            CodecNode::Bool(v) => Emit::Atom(Atom::Bool(v)),
            CodecNode::Int(v) => Emit::Atom(Atom::I64(v)),
            CodecNode::Float(v) if v.is_finite() => Emit::Atom(Atom::F64(v)),
            CodecNode::Float(_) => return Err(rejected(if value.format == Format::Json { NON_FINITE_FLOAT_MESSAGE } else { "codec Float values must be finite" })),
            CodecNode::Bytes(bytes) if value.format.supports_bytes() => Emit::Atom(Atom::Bytes(deser::Bytes::borrowed(bytes))),
            CodecNode::Bytes(_) => return Err(rejected(unsupported_type("Bytes", value.format))),
            CodecNode::Str(v) | CodecNode::Wire(v) => {
                if v.len() > 16 * 1024 * 1024 { return Err(Error::new(ErrorKind::LimitExceeded, "codec string exceeds 16 MiB")); }
                Emit::Atom(Atom::Str(v.into()))
            }
            CodecNode::MissingWireVariant => return Err(rejected("wire enum variant is absent from its declared mapping")),
            CodecNode::Sequence(items) => Emit::seq(Items { items, current: None, pretty: value.pretty, format: value.format }, state),
            CodecNode::Map(fields) => {
                if !value.pretty && !fields.all_string_keys() { return Err(rejected(NON_STRING_KEY_MESSAGE)); }
                Emit::structure(Fields { fields: fields.fields().ordered(value.order), current: None, key: None, pretty: value.pretty, format: value.format }, state)
            }
            CodecNode::Object(fields) => Emit::structure(Fields { fields: fields.ordered(value.order), current: None, key: None, pretty: value.pretty, format: value.format }, state),
            CodecNode::Stats(stats) => Emit::structure(StatsFields { stats, current: None, index: 0, pretty: value.pretty, format: value.format }, state),
            CodecNode::Key(MapKeyRef::Str(v)) => Emit::Atom(Atom::Str(v.into())),
            CodecNode::Key(MapKeyRef::Int(v)) => Emit::Atom(Atom::I64(v)),
            CodecNode::Key(MapKeyRef::Bool(v)) => Emit::Atom(Atom::Bool(v)),
            CodecNode::Key(MapKeyRef::Bytes(v)) if value.format.supports_bytes() => Emit::Atom(Atom::Bytes(deser::Bytes::borrowed(v))),
            CodecNode::Key(key) => return Err(rejected(incompatible(CodecInput::Key(key), value.format))),
            CodecNode::Unsupported(v) => return Err(rejected(incompatible(v, value.format))),
        })
    }
}

struct Items<'a> { items: CodecSequence<'a>, current: Option<BorrowedValue<'a>>, pretty: bool, format: Format }
impl SeqEmitter for Items<'_> {
    fn next(&mut self, _state: &mut State) -> Result<Option<SerializeHandle<'_>>, Error> {
        let value = match &mut self.items {
            CodecSequence::Paths(items) => items.next().map(CodecInput::Path),
            CodecSequence::Runtime(items) => items.next().map(CodecInput::Runtime),
            CodecSequence::Lowered(items) => items.next().map(CodecInput::Lowered),
            CodecSequence::Dense { items, next } => items.get(*next).map(|value| {
                *next += 1;
                match value {
                    LoweredValue::Int(number) => CodecInput::Integer(number),
                    LoweredValue::Bool(flag) => CodecInput::BoolLiteral(flag),
                    LoweredValue::Null => CodecInput::NullLiteral,
                    _ => unreachable!("dense list holds Int, Bool or null"),
                }
            }),
            CodecSequence::Set(items) => items.next().map(|v| CodecInput::Key(v.as_ref())),
        };
        self.current = value.map(|value| BorrowedValue { value, order: None, pretty: self.pretty, format: self.format });
        Ok(self.current.as_ref().map(SerializeHandle::to))
    }
}

struct Fields<'a> { fields: CodecFields<'a>, current: Option<BorrowedValue<'a>>, key: Option<NameText>, pretty: bool, format: Format }
impl StructEmitter for Fields<'_> {
    fn next(&mut self, _state: &mut State) -> Result<Option<(Cow<'_, str>, SerializeHandle<'_>)>, Error> {
        let Some((key, value)) = self.fields.next() else { return Ok(None); };
        let key = match key {
            CodecFieldKey::Str(key) | CodecFieldKey::Map(MapKeyRef::Str(key)) => Cow::Borrowed(key),
            CodecFieldKey::Name(name) => {
                Cow::Borrowed(self.key.insert(name.as_str()).as_str())
            }
            CodecFieldKey::Map(_) => return Err(rejected(NON_STRING_KEY_MESSAGE)),
        };
        let current = self.current.insert(BorrowedValue { value, order: None, pretty: self.pretty, format: self.format });
        Ok(Some((key, SerializeHandle::to(current))))
    }
}

struct StatsFields<'a> { stats: CodecStats<'a>, current: Option<BorrowedValue<'a>>, index: usize, pretty: bool, format: Format }
impl StructEmitter for StatsFields<'_> {
    fn next(&mut self, _state: &mut State) -> Result<Option<(Cow<'_, str>, SerializeHandle<'_>)>, Error> {
        let (key, value) = match self.index {
            0 => ("blanks", CodecInput::Integer(self.stats.blanks)),
            1 => ("blobs", self.stats.blobs.map_or(CodecInput::EmptyObject, CodecInput::LoweredMap)),
            2 => ("code", CodecInput::Integer(self.stats.code)),
            3 => ("comments", CodecInput::Integer(self.stats.comments)),
            _ => return Ok(None),
        };
        self.index += 1;
        let current = self.current.insert(BorrowedValue { value, order: None, pretty: self.pretty, format: self.format });
        Ok(Some((Cow::Borrowed(key), SerializeHandle::to(current))))
    }
}

fn unsupported_type(name: &str, format: Format) -> String {
    if format == Format::Json {
        format!("{name} is not JSON-compatible; convert Path, Bytes, Status, Result, and errors explicitly")
    } else { format!("{name} is not representable in {}", format.identifier()) }
}

fn incompatible(value: CodecInput<'_>, format: Format) -> String {
    let view = match value {
        CodecInput::Runtime(value) => ValueView::Runtime(value),
        CodecInput::Lowered(value) => ValueView::Lowered(value),
        CodecInput::Key(key) => ValueView::Key(key),
        CodecInput::Path(path) => ValueView::Path(&path.bytes),
        CodecInput::Integer(_) | CodecInput::BoolLiteral(_) | CodecInput::NullLiteral | CodecInput::EmptyObject | CodecInput::LoweredMap(_) => unreachable!("synthetic codec nodes are representable"),
    };
    unsupported_type(view.type_name(), format)
}

pub(super) fn borrowed_runtime<'a>(format: Format, value: &'a Value) -> impl Serialize + 'a {
    BorrowedValue { value: CodecInput::Runtime(value), format, pretty: false, order: None }
}

pub(super) fn borrowed_lowered<'a>(format: Format, value: &'a LoweredValue) -> impl Serialize + 'a {
    BorrowedValue { value: CodecInput::Lowered(value), format, pretty: false, order: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::eval::LoweredTagValue;
    use crate::symbol::SymbolOwner;
    use crate::source::SourceId;
    use std::any::Any;
    use std::process::{Command, Stdio};
    use std::sync::Barrier;
    use std::time::{Duration, Instant};

    const RECORD_SORT_WORKER: &str = "XSH_JSON_RECORD_SORT_LOCK_WORKER";
    const RECORD_SORT_DEADLINE: Duration = Duration::from_secs(10);

    fn span() -> Span {
        Span::new(SourceId::new(0), 0, 1)
    }

    #[test]
    fn direct_decoding_preserves_formats_without_enrolling_data_names() {
        let program = SymbolOwner::new();
        let values = program.with_current(|| {
            let before = program.dynamic_stats();
            let mut values = Vec::new();
            for (format, text) in [
                (Format::Json, r#"{"direct_foreign_key_7q":[null,true,-9223372036854775808,0.125,{"direct_child_7q":"value"}]}"#),
                (Format::Yaml, "direct_foreign_key_7q: [null, true, 0.125]\n"),
                (Format::Toml, "direct_foreign_key_7q = [1, 2]\n"),
                (Format::Ini, "direct_foreign_key_7q=raw\n"),
                (Format::Csv, "direct_foreign_key_7q\n\"a,b\"\n"),
                (Format::Tsv, "direct_foreign_key_7q\nraw\n"),
            ] {
                let runtime = crate::modules::codec::decode_text_into::<Value>(format, text, span()).unwrap();
                let direct = crate::modules::codec::decode_text_into::<LoweredValue>(format, text, span()).unwrap();
                let expected = encode_runtime(&runtime, false, span()).unwrap();
                assert_eq!(encode_lowered(&direct, &Encoding::default(), span()).unwrap(), expected, "{format:?}");
                assert_eq!(program.dynamic_stats(), before, "{format:?}");
                values.push((direct, expected));
            }
            values
        });
        drop(program);
        for (value, expected) in values {
            assert_eq!(encode_lowered(&value, &Encoding::default(), span()).unwrap(), expected);
        }
    }

    #[test]
    fn direct_decoding_preserves_rejections_and_program_owned_fields() {
        let program = SymbolOwner::new();
        let _scope = program.enter();
        let name = Name::intern("direct_program_key_7q");
        let before = program.dynamic_stats();
        let direct = crate::modules::codec::decode_json_into::<LoweredValue>(r#"{"direct_program_key_7q":7}"#, span()).unwrap();
        let LoweredValue::RecordVec(fields) = direct else { panic!("program-owned field remains compact") };
        assert!(matches!(&fields[..], [(field, LoweredValue::Int(7))] if *field == name));
        for (format, text) in [
            (Format::Json, r#"{"direct_bad_key_7q":1,"direct_bad_key_7q":2}"#),
            (Format::Json, "9223372036854775808"),
            (Format::Json, "1e400"),
            (Format::Json, "{\"direct_bad_key_7q\":1,"),
            (Format::Yaml, "direct_bad_key_7q: 1\n42: 2\n"),
            (Format::Yaml, "--- 1\n--- 2\n"),
            (Format::Toml, "direct_bad_key_7q = 2026-02-30\n"),
            (Format::Ini, "direct_bad_key_7q=1\ndirect_bad_key_7q=2\n"),
        ] {
            let expected = crate::modules::codec::decode_text_into::<Value>(format, text, span()).unwrap_err();
            let actual = crate::modules::codec::decode_text_into::<LoweredValue>(format, text, span()).unwrap_err();
            assert_eq!((actual.family.clone(), actual.variant.clone(), actual.message.clone(), actual.payload.clone()),
                (expected.family.clone(), expected.variant.clone(), expected.message.clone(), expected.payload.clone()), "{format:?}");
            assert_eq!(program.dynamic_stats(), before, "{format:?}");
        }
        let deep = format!("{}0{}", "[".repeat(129), "]".repeat(129));
        assert_eq!(crate::modules::codec::decode_json_into::<LoweredValue>(&deep, span()).unwrap_err().variant, "Limit");
    }

    #[test]
    fn single_pass_json_decoding_matches_the_driver_or_declines() {
        use crate::modules::codec::DecodeValue;
        let program = SymbolOwner::new();
        let _scope = program.enter();
        let _known = [Name::intern("fast_known_a_7q"), Name::intern("fast_known_b_7q")];
        let accepted = [
            "null", " true ", "false", "0", "-0", "-0.0", "1", "-12", "1.5", "-1.5e2", "1E2", "1e-2", "0.1", "0.10000000000000000001",
            "9223372036854775807", "-9223372036854775808", "9007199254740993", "9223372036854775808.0", "1e18", "1e19", "5e-324",
            r#""""#, r#""plain""#, r#""\u00e9\u00E9\ud83d\ude42""#, r#""\"\\\/\b\f\n\r\t\u0000""#, "\"caf\u{e9} \u{1f642}\"",
            "[]", "[ ]", "[[],[[]]]", "[1,2.5,\"x\",null,[true]]", "{}", "{ }", r#"{"a":1}"#, r#"{"b":2,"a":1}"#, r#"{"":1}"#,
            r#"{"fast_known_a_7q":1,"fast_known_b_7q":[2]}"#, r#"{"fast_known_b_7q":1,"fast_known_a_7q":2}"#,
            r#"[{"fast_known_a_7q":1,"fast_known_b_7q":2},{"fast_known_b_7q":3,"fast_known_a_7q":4},{"fast_known_a_7q":5}]"#,
            r#"[{"fast_known_a_7q":1,"unknown_7q":2},{"fast_known_a_7q":1,"fast_known_b_7q":2}]"#,
            r#"{"k\u0065y":1,"a\nb":2}"#, "\t[\r\n1 ,\t2\n]\r\n",
            r#"{"a":{"b":{"c":[{"d":null}]}}}"#,
        ];
        for text in accepted {
            let fast = <LoweredValue as DecodeValue>::decode_json_fast(text).unwrap_or_else(|| panic!("single pass declined {text:?}"));
            let driver = crate::modules::codec::decode_json_driver::<LoweredValue>(text, span()).unwrap();
            assert_eq!(format!("{fast:?}"), format!("{driver:?}"), "{text:?}");
        }
        let wide = format!("[{}]", (0..3).map(|row| format!("{{{}}}", (0..20).map(|key| format!("\"wide_{key:02}\":{}", row + key)).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(","));
        let nested = format!("{}1{}", "[".repeat(99), "]".repeat(99));
        for text in [wide, nested] {
            let fast = <LoweredValue as DecodeValue>::decode_json_fast(&text).expect("single pass accepts the document");
            let driver = crate::modules::codec::decode_json_driver::<LoweredValue>(&text, span()).unwrap();
            assert_eq!(format!("{fast:?}"), format!("{driver:?}"));
        }
        let declined = [
            "", " ", "nul", "nullx", "tru", "True", "NaN", "Infinity", "-", "+1", ".5", "5.", "1e", "1e+", "01", "-01", "0x1", "1 2", "[1,]", "[,1]", "[1 2]", "[", "[1", "[1,", "]",
            "{", r#"{"a"}"#, r#"{"a":}"#, r#"{"a":1,}"#, r#"{"a":1 "b":2}"#, "{1:2}", r#"{"a":1,"a":2}"#, r#"{"a":1,"b":2,"a":3}"#, r#"{"x":{"a":1,"a":2}}"#, r#"{"k\u0065y":1,"key":2}"#,
            "9223372036854775808", "-9223372036854775809", "18446744073709551616", "1e999", "-1e999", r#""\ud800""#, r#""\udc00""#, r#""\ud800\u0041""#, r#""\x41""#, r#""\u12""#, r#""\u12G4""#,
            "\"unterminated", "\"raw\ttab\"", "\"raw\nline\"", "\u{feff}1", "\u{a0}1", "// c\n1", "/* c */1", "1 // c", "[1] x", "{} {}", "'single'",
        ];
        for text in declined {
            assert!(<LoweredValue as DecodeValue>::decode_json_fast(text).is_none(), "single pass accepted {text:?}");
        }
        let too_deep = format!("{}1{}", "[".repeat(101), "]".repeat(101));
        assert!(<LoweredValue as DecodeValue>::decode_json_fast(&too_deep).is_none());
    }

    #[test]
    fn json_lines_embedded_and_write_encoders_preserve_result_semantics() {
        use crate::runtime::value::{PathValue, ResultValue};
        let symbols = crate::symbol::SymbolOwner::new();
        let _scope = symbols.enter();
        for (items, expected) in [
            (vec![], ""),
            (vec![Value::Int(1), Value::Str("two\n\"".into()), Value::Null, Value::Bool(true)], "1\n\"two\\n\\\"\"\nnull\ntrue\n"),
        ] {
            let values = Value::List(items);
            let encoded = super::super::Evaluator::probe_embedded_pure_call("json", "encode_lines", std::slice::from_ref(&values)).unwrap();
            assert_eq!(encoded, Value::ok(Value::Str(expected.into())));
            let lowered = super::super::lowered_ops::lowered_value_from_runtime_any(&values).unwrap();
            assert_eq!(encode_lowered_lines_for_write(&lowered, &Encoding::default(), span()).unwrap(), expected);
        }
        let path = Value::Path(PathValue::from_text("src").unwrap());
        for items in [vec![path.clone(), Value::Int(1)], vec![Value::Int(1), path]] {
            let values = Value::List(items);
            let result = super::super::Evaluator::probe_embedded_pure_call("json", "encode_lines", std::slice::from_ref(&values)).unwrap();
            let Value::Result(ResultValue::Err(error)) = result else { panic!("whole JSON Lines encoding must fail") };
            let Value::Error(error) = *error else { panic!("JSON Lines codec error") };
            assert_eq!(error.variant, "UnsupportedValue");
            let lowered = super::super::lowered_ops::lowered_value_from_runtime_any(&values).unwrap();
            assert_eq!(encode_lowered_lines_for_write(&lowered, &Encoding::default(), span()).unwrap_err().variant, "UnsupportedValue");
        }
        let result = super::super::Evaluator::probe_embedded_pure_call("json", "encode_lines", &[Value::Int(1)]).unwrap();
        let Value::Result(ResultValue::Err(error)) = result else { panic!("JSON Lines list type error") };
        let Value::Error(error) = *error else { panic!("JSON Lines list error") };
        assert_eq!(error.family, "JsonError");
        assert_eq!(error.variant, "Lines");
        assert_eq!(error.payload.get("message"), Some(&Value::Str("expected List, found Int".into())));
        assert_eq!(encode_lowered_lines_for_write(&LoweredValue::Int(1), &Encoding::default(), span()).unwrap_err().kind, "type-error");
    }

    #[test]
    fn json_lines_write_encoding_enforces_the_whole_output_limit() {
        let item = LoweredValue::Str("x".repeat(crate::modules::codec::OUTPUT_LIMIT / 8 - 3).into());
        let values = LoweredValue::List(vec![item; 9]);
        let result = encode_lowered_lines_for_write(&values, &Encoding::default(), span());
        assert!(matches!(result, Err(error) if error.family == "CodecError" && error.variant == "Limit"));
    }

    #[test]
    fn nested_runtime_and_lowered_values_share_the_borrowed_encoder() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _scope = symbols.enter();
        let input = r#"{"z":[null,true,-9223372036854775808,0.125,"\u0000"],"a":{"empty":[]}}"#;
        let runtime = crate::modules::codec::decode_json_into::<Value>(input, span()).unwrap();
        let lowered = super::super::lowered_ops::lowered_value_from_runtime_any(&runtime).unwrap();
        for pretty in [false, true] {
            let encoded = encode_runtime(&runtime, pretty, span()).unwrap();
            assert_eq!(encoded, encode_lowered(&lowered, &Encoding { pretty, ..Encoding::default() }, span()).unwrap());
            assert_eq!(crate::modules::codec::decode_json_into::<Value>(&encoded, span()).unwrap(), runtime);
        }
        assert_eq!(encode_runtime(&runtime, false, span()).unwrap(), r#"{"a":{"empty":[]},"z":[null,true,-9223372036854775808,0.125,"\u0000"]}"#);
    }

    #[test]
    fn nested_encoding_errors_retain_the_call_site_span() {
        let call_site = Span::new(SourceId::new(7), 13, 29);
        let runtime = Value::List(vec![Value::List(vec![Value::Unit])]);
        let lowered = LoweredValue::List(vec![LoweredValue::List(vec![LoweredValue::Unit])]);
        for pretty in [false, true] {
            for error in [
                encode_runtime(&runtime, pretty, call_site).unwrap_err(),
                encode_lowered(&lowered, &Encoding { pretty, ..Encoding::default() }, call_site).unwrap_err(),
            ] {
                assert_eq!(error.span, Some(call_site));
                assert_eq!(error.variant, "UnsupportedValue");
            }
        }
    }

    #[test]
    fn paused_encoder_keeps_nested_values_and_dynamic_keys() {
        let symbols = SymbolOwner::new();
        let _scope = symbols.enter();
        let runtime = crate::modules::codec::decode_json_into::<Value>(r#"{"dynamic_outer":[{"dynamic_inner":"value"},7]}"#, span()).unwrap();
        let lowered = super::super::lowered_ops::lowered_value_from_runtime_any(&runtime).unwrap();
        let value = borrowed_lowered(Format::Json, &lowered);
        let mut driver = deser::ser::SerializeDriver::new(&value);
        let mut events = Vec::new();
        while let Some((event, _, _)) = driver.next().unwrap() {
            events.push(match event {
                deser::Event::MapStart(_) => "{".to_owned(),
                deser::Event::MapEnd => "}".to_owned(),
                deser::Event::SeqStart(_) => "[".to_owned(),
                deser::Event::SeqEnd => "]".to_owned(),
                deser::Event::Atom(Atom::Str(text)) => text.as_ref().to_owned(),
                deser::Event::Atom(Atom::I64(value)) => value.to_string(),
                other => panic!("unexpected event: {other:?}"),
            });
        }
        assert_eq!(events, ["{", "dynamic_outer", "[", "{", "dynamic_inner", "value", "}", "7", "]", "}"]);
    }

    #[test]
    fn dynamic_record_vec_json_completes_while_symbols_are_interned() {
        if std::env::var_os(RECORD_SORT_WORKER).is_some() {
            run_concurrent_record_sort_worker();
            return;
        }

        let test_name = std::thread::current()
            .name()
            .expect("named test thread")
            .to_string();
        let mut child = Command::new(std::env::current_exe().expect("test executable"))
            .arg("--exact")
            .arg(&test_name)
            .arg("--nocapture")
            .env(RECORD_SORT_WORKER, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start concurrent record sort worker");
        let deadline = Instant::now() + RECORD_SORT_DEADLINE;
        let mut timed_out = false;
        let mut poll_error = None;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => std::thread::yield_now(),
                Ok(None) => {
                    timed_out = true;
                    break;
                }
                Err(error) => {
                    poll_error = Some(error);
                    break;
                }
            }
        }
        let kill_error = (timed_out || poll_error.is_some())
            .then(|| child.kill().err())
            .flatten();
        let output = child.wait_with_output();
        if let Some(error) = poll_error {
            panic!(
                "poll concurrent record sort worker failed: {error}; kill error: {kill_error:?}; output: {output:?}"
            );
        }
        let output = output.unwrap_or_else(|error| {
            panic!("collect concurrent record sort worker output: {error}; kill error: {kill_error:?}")
        });
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !timed_out,
            "concurrent record sort worker exceeded {:?}; kill error: {:?}; status={:?}\nstdout:\n{}\nstderr:\n{}",
            RECORD_SORT_DEADLINE,
            kill_error,
            output.status,
            stdout,
            stderr,
        );
        assert!(
            stdout.contains(&format!("test {test_name} ... ok")),
            "child did not run exactly the requested test successfully\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(
            output.status.success(),
            "concurrent record sort worker failed ({:?})\nstdout:\n{}\nstderr:\n{}",
            output.status,
            stdout,
            stderr,
        );
    }

    fn run_concurrent_record_sort_worker() {
        const ENCODERS: usize = 8;
        const INTERNERS: usize = 4;
        const FIELD_COUNT: usize = 16;
        const ENCODE_ITERATIONS: usize = 512;
        const INTERN_ITERATIONS: usize = 1024;

        let ready = Arc::new(Barrier::new(ENCODERS + INTERNERS));
        std::thread::scope(|scope| {
            let encoder_handles = (0..ENCODERS)
                .map(|encoder| {
                    let ready = Arc::clone(&ready);
                    scope.spawn(move || {
                        let owner = SymbolOwner::new();
                        let fields = owner.with_current(|| {
                            (0..FIELD_COUNT)
                                .rev()
                                .map(|field| {
                                    (
                                        Name::intern(format!("record_{encoder}_{field:02}")),
                                        LoweredValue::Int(field as i64),
                                    )
                                })
                                .collect::<Vec<_>>()
                        });
                        let value = LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(fields));
                        let expected = format!(
                            "{{{}}}",
                            (0..FIELD_COUNT)
                                .map(|field| format!("\"record_{encoder}_{field:02}\":{field}"))
                                .collect::<Vec<_>>()
                                .join(",")
                        );
                        ready.wait();
                        for _ in 0..ENCODE_ITERATIONS {
                            assert_eq!(encode_lowered(&value, &Encoding::default(), span()).expect("encode record"), expected);
                        }
                    })
                })
                .collect::<Vec<_>>();
            let interner_handles = (0..INTERNERS)
                .map(|interner| {
                    let ready = Arc::clone(&ready);
                    scope.spawn(move || {
                        ready.wait();
                        for symbol in 0..INTERN_ITERATIONS {
                            let owner = SymbolOwner::new();
                            owner.with_current(|| {
                                Name::intern(format!("writer_{interner}_{symbol}"));
                            });
                            drop(owner);
                        }
                    })
                })
                .collect::<Vec<_>>();

            let failures = encoder_handles
                .into_iter()
                .enumerate()
                .filter_map(|(index, handle)| {
                    handle
                        .join()
                        .err()
                        .map(|panic| format!("encoder {index}: {}", panic_message(panic)))
                })
                .chain(interner_handles.into_iter().enumerate().filter_map(|(index, handle)| {
                    handle
                        .join()
                        .err()
                        .map(|panic| format!("interner {index}: {}", panic_message(panic)))
                }))
                .collect::<Vec<_>>();
            assert!(failures.is_empty(), "worker failures: {}", failures.join("; "));
        });
    }

    fn panic_message(panic: Box<dyn Any + Send>) -> String {
        match panic.downcast::<String>() {
            Ok(message) => *message,
            Err(panic) => match panic.downcast::<&'static str>() {
                Ok(message) => (*message).to_string(),
                Err(_) => "non-string panic".to_string(),
            },
        }
    }

    #[test]
    fn compact_map_checks_all_keys_before_values_and_pretty_walks_in_order() {
        let fields = BTreeMap::from([
            (MapKey::Str(Arc::from("a")), Value::Unit),
            (MapKey::Int(1), Value::Null),
        ]);
        let runtime = Value::Map(fields.clone());
        let lowered = LoweredValue::Map(Arc::new(fields.into_iter().map(|(key, value)| {
            (key, match value { Value::Unit => LoweredValue::Unit, _ => LoweredValue::Null })
        }).collect()));

        for result in [encode_runtime(&runtime, false, span()), encode_lowered(&lowered, &Encoding::default(), span())] {
            let error = result.expect_err("compact maps check every key before any value");
            assert_eq!(error.message, NON_STRING_KEY_MESSAGE);
        }
        for result in [encode_runtime(&runtime, true, span()), encode_lowered(&lowered, &Encoding { pretty: true, ..Encoding::default() }, span())] {
            let error = result.expect_err("pretty maps visit keys and values in order");
            assert!(error.message.starts_with("Unit is not JSON-compatible"), "{}", error.message);
        }
    }

    #[test]
    fn filesystem_entries_use_the_public_record_compatibility_diagnostic() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime/value.rs");
        let entry = crate::runtime::value::FsEntryValue::new(
            source.clone(),
            std::fs::metadata(source).expect("fixture metadata").file_type(),
        );
        let runtime = Value::FsEntry(entry.clone());
        let lowered = LoweredValue::FsEntry(entry);
        let expected = "Record is not JSON-compatible; convert Path, Bytes, Status, Result, and errors explicitly";

        for result in [
            encode_runtime(&runtime, false, span()),
            encode_runtime(&runtime, true, span()),
            encode_lowered(&lowered, &Encoding::default(), span()),
            encode_lowered(&lowered, &Encoding { pretty: true, ..Encoding::default() }, span()),
        ] {
            assert_eq!(result.expect_err("filesystem entries are not JSON-compatible").message, expected);
        }
    }

    #[test]
    fn missing_wire_variant_has_one_diagnostic_for_both_value_views() {
        SymbolOwner::new().with_current(|| {
            let type_name = Name::intern("JsonWireState");
            let mapping = Arc::new(crate::sema::wire_enums::WireEnumMapping {
                type_name,
                variants: BTreeMap::new(),
            });
            let runtime = Value::Tag {
                type_name,
                name: Arc::from("Missing"),
                fields: Vec::new(),
                wire: Some(Arc::clone(&mapping)),
            };
            let lowered = LoweredValue::Tag(Arc::new(LoweredTagValue {
                type_name,
                name: Arc::from("Missing"),
                fields: crate::runtime::eval::LoweredTagFields::new(),
                wire: Some(mapping),
            }));
            for result in [encode_runtime(&runtime, false, span()), encode_lowered(&lowered, &Encoding::default(), span())] {
                let error = result.expect_err("missing wire mapping entry");
                assert_eq!(error.message, "wire enum variant is absent from its declared mapping");
            }
            let malformed_runtime = Value::Tag {
                type_name,
                name: Arc::from("Missing"),
                fields: Vec::new(),
                wire: None,
            };
            let malformed_lowered = LoweredValue::Tag(Arc::new(LoweredTagValue {
                type_name,
                name: Arc::from("Missing"),
                fields: smallvec::smallvec![LoweredValue::Int(1)],
                wire: Some(Arc::new(crate::sema::wire_enums::WireEnumMapping {
                    type_name,
                    variants: BTreeMap::new(),
                })),
            }));
            for result in [
                encode_runtime(&malformed_runtime, false, span()),
                encode_lowered(&malformed_lowered, &Encoding::default(), span()),
            ] {
                let error = result.expect_err("malformed tags use the generic compatibility diagnostic");
                assert!(error.message.starts_with("Tag is not JSON-compatible"), "{}", error.message);
            }
        });
    }
}
