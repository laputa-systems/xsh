use super::{Format, failure};
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use toml_edit::{DocumentMut, Item, TableLike, Value as TomlValue};

fn update_table(original: &mut dyn TableLike, desired: &dyn TableLike) {
    let removed: Vec<_> = original.iter().filter(|(key, _)| !desired.contains_key(key)).map(|(key, _)| key.to_owned()).collect();
    for key in removed {
        original.remove(&key);
    }
    for (key, desired) in desired.iter() {
        match original.get_mut(key) {
            Some(current) => update_item(current, desired),
            None => { original.insert(key, desired.clone()); }
        }
    }
}

fn update_item(original: &mut Item, desired: &Item) {
    if let (Some(original), Some(desired)) = (original.as_table_like_mut(), desired.as_table_like()) {
        update_table(original, desired);
    } else if let (Some(original), Some(desired)) = (original.as_array_of_tables_mut(), desired.as_array_of_tables()) {
        while original.len() > desired.len() {
            original.remove(original.len() - 1);
        }
        for (index, table) in desired.iter().enumerate() {
            if let Some(current) = original.get_mut(index) {
                update_table(current, table);
            } else {
                original.push(table.clone());
            }
        }
    } else if let Some(current) = original.as_value_mut() {
        if let Some(value) = desired.as_value() {
            update_value(current, value);
        } else if let Ok(value) = desired.clone().into_value() {
            update_value(current, &value);
        }
    } else {
        *original = desired.clone();
    }
}

fn update_value(original: &mut TomlValue, desired: &TomlValue) {
    if let (Some(original), Some(desired)) = (original.as_inline_table_mut(), desired.as_inline_table()) {
        update_table(original, desired);
    } else if let (Some(original), Some(desired)) = (original.as_array_mut(), desired.as_array()) {
        while original.len() > desired.len() {
            original.remove(original.len() - 1);
        }
        for (index, value) in desired.iter().enumerate() {
            if let Some(current) = original.get_mut(index) {
                update_value(current, value);
            } else {
                original.push(value.clone());
            }
        }
    } else if !same_scalar(original, desired) {
        let decor = original.decor().clone();
        *original = desired.clone();
        *original.decor_mut() = decor;
    }
}

fn same_scalar(original: &TomlValue, desired: &TomlValue) -> bool {
    match (original, desired) {
        (TomlValue::String(a), TomlValue::String(b)) => a.value() == b.value(),
        (TomlValue::Integer(a), TomlValue::Integer(b)) => a.value() == b.value(),
        (TomlValue::Float(a), TomlValue::Float(b)) => a.value().to_bits() == b.value().to_bits(),
        (TomlValue::Boolean(a), TomlValue::Boolean(b)) => a.value() == b.value(),
        (TomlValue::Datetime(a), TomlValue::String(b)) => {
            a.value().to_string().parse::<deser::ext::Datetime>().is_ok_and(|a| a.to_string() == *b.value())
        }
        _ => false,
    }
}

pub(crate) fn encode_with_source<T: deser::Serialize + ?Sized>(value: &T, source: &str, span: Span) -> Result<String, RuntimeError> {
    let format = Format::Toml;
    let source_value = super::decode_text_into::<Value>(format, source, span)?;
    let encoded = super::encode_text(format, value, span)?;
    let desired_value = super::decode_text_into::<Value>(format, &encoded, span)?;
    if source_value == desired_value {
        return Ok(source.to_owned());
    }
    let parse = |text: &str| text.parse::<DocumentMut>()
        .map_err(|error| failure("Syntax", "toml", error.to_string(), span));
    let (body, bom) = source.strip_prefix('\u{feff}').map_or((source, ""), |body| (body, "\u{feff}"));
    let mut original = parse(body)?;
    let desired = parse(&encoded)?;
    update_table(original.as_table_mut(), desired.as_table());
    let rendered = format!("{bom}{original}");
    if super::decode_text_into::<Value>(format, &rendered, span)? != desired_value {
        return Err(failure("Schema", "toml", "source-preserving encoding could not represent the requested edits", span));
    }
    Ok(rendered)
}
