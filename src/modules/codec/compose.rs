use super::config::YAML_ALIAS_LIMIT;
use super::{INPUT_LIMIT, OUTPUT_LIMIT, codec_error, decode_limits, failure, sequence};
use crate::runtime::value::{RecordMap, RuntimeError, Value};
use crate::source::Span;
use deser_yaml::events::{CollectionStyle, ErrorKind, EventKind, Mark, Parser};
use deser_yaml::style::ScalarStyle;
use rustc_hash::FxHashMap;
use std::sync::Arc;

#[derive(Default)]
struct Properties {
    anchor: Option<Arc<str>>,
    tag: Option<Arc<str>>,
    target: Option<usize>,
}

struct Collection {
    properties: Properties,
    index: usize,
    start: Mark,
    children: Vec<usize>,
    events_before: usize,
    bytes_before: usize,
}

fn integer(value: usize) -> Value {
    Value::Int(value as i64)
}

fn node(start: Mark, end: Mark, kind: &str, style: &str, text: &str, items: Vec<Value>, entries: Vec<Value>) -> Value {
    Value::Record(RecordMap::from([
        ("kind".into(), Value::Str(kind.into())),
        ("style".into(), Value::Str(style.into())),
        ("text".into(), Value::Str(text.into())),
        ("line".into(), integer(start.line)),
        ("column".into(), integer(start.column)),
        ("end_line".into(), integer(end.line)),
        ("end_column".into(), integer(end.column)),
        ("items".into(), Value::List(items)),
        ("entries".into(), Value::List(entries)),
    ]))
}

impl Collection {
    fn finish(self, end: Mark, style: CollectionStyle, mapping: bool) -> Value {
        let style = match style { CollectionStyle::Block => "block", CollectionStyle::Flow => "flow" };
        if mapping {
            let entries = self.children.as_chunks::<2>().0.iter().map(|&[key, value]| Value::Record(RecordMap::from([
                ("key".into(), integer(key)),
                ("value".into(), integer(value)),
            ]))).collect();
            node(self.start, end, "mapping", style, "", Vec::new(), entries)
        } else {
            let items = self.children.into_iter().map(integer).collect();
            node(self.start, end, "sequence", style, "", items, Vec::new())
        }
    }
}

pub(crate) fn yaml_compose(text: &str, source: bool, span: Span) -> Result<Value, RuntimeError> {
    if text.len() > INPUT_LIMIT {
        return Err(failure("Limit", "yaml", "codec input exceeds 64 MiB", span));
    }
    let problem = |variant, mark: Mark, message| {
        codec_error(variant, "yaml", message, Some(mark.line), Some(mark.column), Some(mark.offset), span)
    };
    let mut documents = Vec::new();
    let mut nodes = Vec::new();
    let mut stack: Vec<Collection> = Vec::new();
    let mut anchors: FxHashMap<_, usize> = FxHashMap::default();
    let mut costs: Vec<(usize, usize)> = Vec::new();
    let mut replayed = 0;
    let mut events = 0;
    let mut bytes = 0;
    let mut output = sequence::emitted_cost(&Value::List(Vec::new()));
    for event in Parser::new(text, decode_limits()) {
        let event = event.map_err(|error| {
            let variant = if error.kind == ErrorKind::LimitExceeded { "Limit" } else { "Syntax" };
            problem(variant, error.mark, error.message)
        })?;
        let start = event.start;
        let mut properties = Properties::default();
        let (index, mut value) = match event.kind {
            EventKind::StreamStart | EventKind::StreamEnd => continue,
            EventKind::DocumentStart { version, .. } => {
                if version.is_some_and(|v| v != (1, 2)) {
                    return Err(problem("Syntax", start, "expected YAML version 1.2".into()));
                }
                if documents.len() >= sequence::ITEM_LIMIT {
                    return Err(problem("Limit", start, "too many YAML documents".into()));
                }
                output += sequence::emitted_cost(&Value::List(Vec::new()));
                continue;
            }
            EventKind::DocumentEnd { .. } => {
                documents.push(Value::List(std::mem::take(&mut nodes)));
                anchors.clear();
                costs.clear();
                continue;
            }
            EventKind::Alias { anchor } => {
                let Some(&index) = anchors.get(&anchor) else {
                    return Err(problem("Syntax", start, format!("found undefined alias '{anchor}'")));
                };
                let (count, size) = costs[index];
                if count == 0 {
                    return Err(problem("Syntax", start, format!("recursive alias '{anchor}'")));
                }
                replayed += count;
                events += count;
                bytes += size;
                if replayed > YAML_ALIAS_LIMIT || bytes > OUTPUT_LIMIT {
                    return Err(problem("Limit", start, "YAML alias replay limit exceeded".into()));
                }
                let parent = stack.last_mut().expect("aliases reference a preceding node");
                if !source {
                    parent.children.push(index);
                    continue;
                }
                properties.target = Some(index);
                let occurrence = nodes.len();
                parent.children.push(occurrence);
                costs.push((count, size));
                nodes.push(Value::Null);
                (occurrence, node(start, event.end, "alias", "", &anchor, Vec::new(), Vec::new()))
            }
            EventKind::MappingEnd(style) | EventKind::SequenceEnd(style) => {
                let mut frame = stack.pop().expect("balanced YAML events");
                properties = std::mem::take(&mut frame.properties);
                let index = frame.index;
                events += 1;
                costs[index] = (events - frame.events_before, bytes - frame.bytes_before);
                (index, frame.finish(event.end, style, matches!(event.kind, EventKind::MappingEnd(_))))
            }
            EventKind::Scalar { ref props, .. } | EventKind::MappingStart { ref props, .. } | EventKind::SequenceStart { ref props, .. } => {
                let index = nodes.len();
                if source {
                    properties.anchor = props.anchor.as_deref().map(Arc::from);
                    properties.tag = props.tag.as_deref().map(Arc::from);
                }
                if let Some(name) = &props.anchor {
                    anchors.insert(name.clone(), index);
                }
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(index);
                }
                nodes.push(Value::Null);
                events += 1;
                let EventKind::Scalar { value, style, .. } = event.kind else {
                    costs.push((0, 0));
                    stack.push(Collection { properties, index, start, children: Vec::new(), events_before: events - 1, bytes_before: bytes });
                    continue;
                };
                bytes += value.len();
                if bytes > OUTPUT_LIMIT {
                    return Err(problem("Limit", start, "YAML scalar byte limit exceeded".into()));
                }
                costs.push((1, value.len()));
                let style = match style {
                    ScalarStyle::Plain => "plain",
                    ScalarStyle::SingleQuoted => "single",
                    ScalarStyle::DoubleQuoted => "double",
                    ScalarStyle::Literal => "literal",
                    ScalarStyle::Folded => "folded",
                    _ => return Err(problem("UnsupportedValue", start, "unknown YAML scalar style".into())),
                };
                (index, node(start, event.end, "scalar", style, &value, Vec::new(), Vec::new()))
            }
            _ => return Err(problem("UnsupportedValue", start, "unknown YAML event".into())),
        };
        if source && let Value::Record(fields) = &mut value {
            fields.insert("anchor".into(), properties.anchor.map_or(Value::Null, Value::Str));
            fields.insert("tag".into(), properties.tag.map_or(Value::Null, Value::Str));
            fields.insert("target".into(), properties.target.map_or(Value::Null, integer));
        }
        output += sequence::emitted_cost(&value);
        if output > OUTPUT_LIMIT as u64 {
            return Err(problem("Limit", start, "YAML composition exceeds output limit".into()));
        }
        nodes[index] = value;
    }
    Ok(Value::List(documents))
}
