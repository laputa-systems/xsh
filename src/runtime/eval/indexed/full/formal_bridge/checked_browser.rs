use super::super::checked_browser::compile_browser_predicate;
use super::build_fixture;
use crate::runtime::eval::{Evaluator, LoweredFunctionKey};
use crate::runtime::value::Value;
use crate::sema::types::CallableKind;
use crate::source::Span;
use crate::symbol::Name;
use std::sync::Arc;

const FILTER: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/experiments/checked-browser/visible.xsh"));
const ALLOW: &str = "##! Access list.\n## Look up a folded name.\nexport pure allowed(name: Str, entries: List[Str]) -> Bool { name.lower() in entries }\n";

#[test]
fn only_emit_supported_predicates() {
    assert_eq!(compile_browser_predicate(ALLOW).unwrap(), "(p0,p1) => p1.includes(p0.toLowerCase())");
    assert!(compile_browser_predicate(FILTER).is_ok());
    for source in [
        format!("{FILTER}print 1\n"),
        FILTER.replace("export pure", "export proc").replace("-> Bool {", "[io] -> Bool { print $name;"),
        FILTER.replace("List[Str]", "Set[Str]"),
        FILTER.replace("name.lower()", "name.upper()"),
        FILTER.replace("selected.len()", "name.len()"),
        FILTER.replace("text: Str", "text: Str = \"\""),
        ALLOW.replace("name.lower()", "unknown"),
        ALLOW.replace("name: Str", "name: Str = \"guest\""),
        ALLOW.replace("name.lower() in entries", "name.lower()"),
        ALLOW.replace("export pure", "pure"),
        ALLOW.replace("name.lower() in entries", "let key = name.lower(); key in entries"),
        format!("{ALLOW}pure extra() -> Bool {{ true }}\n"),
        String::new(),
    ] {
        assert!(compile_browser_predicate(&source).is_err(), "{source}");
    }
}

fn compare(source: &str, name: &str, inputs: String, arguments: impl Iterator<Item = Vec<Value>>) -> String {
    let js = compile_browser_predicate(source).unwrap();
    let (sources, _, program) = build_fixture(source).unwrap();
    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
    let program = Arc::new(program);
    evaluator.indexed_program = Some(Arc::clone(&program));
    let key = LoweredFunctionKey::Name(program.symbol_owner().with_current(|| Name::intern(name)));
    let expected = arguments.map(|args| {
        let result = evaluator.call_indexed_direct(key, CallableKind::Pure, &args, Span::new(program.store.source_id, 0, 0)).unwrap().unwrap();
        let Value::Bool(visible) = result else { panic!("predicate returned {result:?}") };
        visible
    }).collect::<Vec<_>>();
    let script = format!("const predicate = {js}; console.log(JSON.stringify({inputs}.map(row => predicate(...row))))");
    let output = std::process::Command::new("node").args(["-e", &script]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let actual: Vec<bool> = deser_json::from_str(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(actual, expected);
    js
}

#[test]
#[ignore = "opt-in browser differential requires Node.js"]
fn access_list() {
    let cases: &[(&str, &[&str])] = &[("ONE", &["one"]), ("two", &["one"]), ("", &[]), ("🌏", &["🌏"])];
    compare(ALLOW, "allowed", deser_json::to_string(&cases).unwrap(), cases.iter().map(|&(name, entries)| vec![
        Value::Str(name.into()), Value::List(entries.iter().map(|s| Value::Str((*s).into())).collect()),
    ]));
}

#[test]
#[ignore = "opt-in Fleet browser differential requires Node.js"]
fn fleet_filter() {
    let cases: &[(&[&str], &str, &str, &str, &str)] = &[
        (&[], "unknown", "alpha", "01", ""),
        (&[], "unknown", "alpha", "01", "beta"),
        (&["online"], "offline", "alpha", "01", "alpha"),
        (&["offline", "online"], "online", "ΑΘΗΝΟΣ", "03", "ος"),
        (&["no samples"], "no samples", "İstanbul", "04", "i\u{307}"),
        (&["retired"], "retired", "🌏", "XYZ", "XYZ"),
        (&["stale"], "stale", "🌏", "XYZ", "xyz"),
        (&["revoked"], "revoked", "🌏", "05", "🌏"),
    ];
    let js = compare(FILTER, "visible", deser_json::to_string(&cases).unwrap(), cases.iter().map(|&(selected, group, name, id, text)| vec![
        Value::List(selected.iter().map(|s| Value::Str((*s).into())).collect()),
        Value::Str(group.into()), Value::Str(name.into()), Value::Str(id.into()), Value::Str(text.into()),
    ]));

    if let Some(path) = std::env::var_os("XSH_FLEET_PREDICATE_JS") {
        use std::io::Write;

        let destination = std::path::Path::new(&path);
        let mut file = tempfile::NamedTempFile::new_in(destination.parent().unwrap()).unwrap();
        file.write_all(js.as_bytes()).unwrap();
        file.persist_noclobber(destination).unwrap();
    }
}
