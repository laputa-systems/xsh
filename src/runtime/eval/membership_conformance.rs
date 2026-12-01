use super::lowered_ops::lowered_value_from_runtime_any;
use super::type_view::{
    CallableContractView, RetainedValueContract, ValueView, value_matches_static_type,
    value_matches_type_with_contracts,
};
use super::{Evaluator, FullBuilder, LoweredFunctionKey, LoweredValue, MapKey, ResultValue, Type, Value};
use crate::map_key::MapKeyRef;
use crate::runtime::process::ProcessStatus;
use crate::runtime::value::{
    CallableValue, DigestValue, DurationValue, EnvPathListSnapshot, FloatValue, FsEntryValue,
    PathValue, RecordMap, RegexValue, RunError, RuntimeError, StreamValue,
};
use crate::sema::types::{
    CallableEffects, CallableKind, CallableType, Composite, ModuleExportType, ModuleType,
    TypedCallable,
};
use crate::symbol::{Name, SymbolOwner};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::sync::Arc;

/// Types a map key or set element may have (SPEC 4.5), plus `Any`; a key view
/// is only checked against these.
const KEY_TYPES: [&str; 8] = ["any", "bool", "int", "uint", "str", "bytes", "duration", "path"];
const KEY_ROWS: usize = 80;
const STATIC_TYPES: usize = 58;
const STATIC_VALUES: usize = 66;
const PREPARED_TYPES: usize = 18;
const PREPARED_VALUES: usize = 12;

fn int_signature() -> CallableType {
    CallableType {
        params: Vec::new(),
        return_ty: Box::new(Type::Int),
        effects: CallableEffects::finite([]),
    }
}

fn str_signature() -> CallableType {
    CallableType {
        params: Vec::new(),
        return_ty: Box::new(Type::Str),
        effects: CallableEffects::finite([]),
    }
}

fn callable_type(kind: CallableKind, sig: CallableType) -> Type {
    Type::Callable(Composite::new(TypedCallable { kind, sig }))
}

fn module_type(exact: bool, exports: Vec<(Name, ModuleExportType)>) -> Type {
    let exports = exports.into_iter().collect();
    Type::Module(Composite::new(if exact {
        ModuleType::exact(exports)
    } else {
        ModuleType::open(exports)
    }))
}

fn module_value(fields: Vec<(Name, Value)>) -> Value {
    Value::Module(RecordMap::from_name_values(fields))
}

fn callable_value(kind: CallableKind, name: &str) -> Value {
    Value::Callable(CallableValue::named(kind, Name::intern(name).into()))
}

fn environment_paths() -> Value {
    Value::EnvPathList(EnvPathListSnapshot::from_environment(vec![
        PathValue::new(b"a".to_vec()).expect("fixture path is representable"),
    ]))
}

fn filesystem_entry() -> Value {
    let metadata = std::fs::metadata("/").expect("fixture root is readable");
    Value::FsEntry(FsEntryValue::new(std::path::PathBuf::from("/"), metadata.file_type()))
}

fn static_types(x: Name) -> Vec<(&'static str, Type)> {
    let bounded = |low, high, base| {
        Type::bounded(
            crate::sema::validated::IntRange::new(low, high).expect("fixture bounds are ordered"),
            base,
        )
        .expect("fixture bounds fit their base")
    };
    vec![
        ("any", Type::Any), ("null", Type::Null), ("bool", Type::Bool),
        ("int", Type::Int), ("uint", Type::UInt), ("float", Type::Float),
        ("str", Type::Str), ("bytes", Type::Bytes), ("duration", Type::Duration),
        ("digest", Type::Digest), ("regex", Type::Regex), ("path", Type::Path),
        ("unit", Type::Unit), ("list-int", Type::List(Box::new(Type::Int))),
        ("nonempty-int", Type::non_empty(Type::Int)),
        ("map-str-int", Type::Map(Box::new(Type::Str), Box::new(Type::Int))),
        ("map-int-int", Type::Map(Box::new(Type::Int), Box::new(Type::Int))),
        ("set-int", Type::Set(Box::new(Type::Int))),
        ("optional-int", Type::Optional(Box::new(Type::Int))),
        ("record-x-int", Type::Record(BTreeMap::from([(x, Type::Int)]).into())),
        ("union-int-str", Type::Union(vec![Type::Int, Type::Str])),
        ("result-int-str", Type::Result(Box::new(Type::Int), Box::new(Type::Str))),
        ("list-optional-int", Type::List(Box::new(Type::Optional(Box::new(Type::Int))))),
        ("map-str-record", Type::Map(Box::new(Type::Str), Box::new(Type::Record(BTreeMap::from([(x, Type::Int)]).into())))),
        ("union-record-bool", Type::Union(vec![Type::Record(BTreeMap::from([(x, Type::Int)]).into()), Type::Bool])),
        ("erased-record", Type::ErasedRecord),
        ("tag-a", Type::Tag(Name::intern("A"))), ("tag-b", Type::Tag(Name::intern("B"))),
        ("error", Type::Error), ("process-error", Type::ProcessError),
        ("family-a", Type::ErrorFamily(Name::intern("FamilyA"))),
        ("variant-a", Type::ErrorVariant { family: Name::intern("FamilyA"), variant: Name::intern("Bad") }),
        ("facet-io", Type::ErrorFacet(Name::intern("io"))),
        ("map-bool-int", Type::Map(Box::new(Type::Bool), Box::new(Type::Int))),
        ("map-bytes-int", Type::Map(Box::new(Type::Bytes), Box::new(Type::Int))),
        ("map-path-int", Type::Map(Box::new(Type::Path), Box::new(Type::Int))),
        ("map-duration-int", Type::Map(Box::new(Type::Duration), Box::new(Type::Int))),
        ("set-str", Type::Set(Box::new(Type::Str))), ("set-bool", Type::Set(Box::new(Type::Bool))),
        ("result-list-int-str", Type::Result(Box::new(Type::List(Box::new(Type::Int))), Box::new(Type::Str))),
        ("union-list-map", Type::Union(vec![Type::List(Box::new(Type::Int)), Type::Map(Box::new(Type::Str), Box::new(Type::Int))])),
        ("bounded-int-0-10", bounded(0, 10, Type::Int)), ("bounded-uint-1-5", bounded(1, 5, Type::UInt)),
        ("list-bounded-0-10", Type::List(Box::new(bounded(0, 10, Type::Int)))),
        ("status", Type::Status), ("dynamic-module", Type::DynamicModule),
        ("environment-paths", Type::EnvPathList),
        ("list-path", Type::List(Box::new(Type::Path))), ("nonempty-path", Type::non_empty(Type::Path)),
        ("module-x", module_type(false, vec![(x, ModuleExportType::Value { ty: Type::Int, optional: false })])),
        ("module-exact-x", module_type(true, vec![(x, ModuleExportType::Value { ty: Type::Int, optional: false })])),
        ("module-optional-y", module_type(true, vec![(
            Name::intern("y"),
            ModuleExportType::Value { ty: Type::Int, optional: true },
        )])),
        ("module-generic-pure", module_type(false, vec![(
            Name::intern("f"),
            ModuleExportType::GenericCallable { kind: CallableKind::Pure, optional: false },
        )])),
        ("record-name-str", Type::Record(BTreeMap::from([(Name::intern("name"), Type::Str)]).into())),
        ("callable-int", callable_type(CallableKind::Pure, int_signature())),
        ("scheme-decl", Type::SchemeCallable(crate::sema::scheme_callable::SchemeCallableOwner::default().id(0))),
        ("stream-int", Type::Stream(Box::new(Type::Int))), ("function-pure", Type::Function(CallableKind::Pure)),
    ]
}

fn static_values(x: Name, y: Name) -> Vec<(&'static str, Value)> {
    let key = || MapKey::Str(Arc::from("a"));
    let string = || Value::Str(Arc::from("a"));
    vec![
        ("null", Value::Null), ("bool", Value::Bool(true)), ("negative", Value::Int(-1)),
        ("zero", Value::Int(0)), ("float", Value::Float(FloatValue::new(0.0))),
        ("str", string()), ("bytes", Value::Bytes(vec![1])),
        ("duration", Value::Duration(DurationValue { millis: 1 })),
        ("digest", Value::digest(DigestValue { algorithm: "sha256".into(), bytes: vec![1] })),
        ("regex", Value::Regex(RegexValue { pattern: "a".into(), regex: Arc::new(regex_lite::Regex::new("a").unwrap()) })),
        ("path", Value::Path(PathValue::new(b"a".to_vec()).unwrap())), ("unit", Value::Unit),
        ("list-empty", Value::List(vec![])), ("list-int", Value::List(vec![Value::Int(1)])),
        ("list-wrong", Value::List(vec![string()])), ("map-empty", Value::Map(BTreeMap::new())),
        ("map-str-int", Value::Map(BTreeMap::from([(key(), Value::Int(1))]))),
        ("map-int-int", Value::Map(BTreeMap::from([(MapKey::Int(1), Value::Int(1))]))),
        ("map-str-wrong", Value::Map(BTreeMap::from([(key(), string())]))),
        ("set-empty", Value::Set(BTreeSet::new())),
        ("set-int", Value::Set(BTreeSet::from([MapKey::Int(1)]))),
        ("set-str", Value::Set(BTreeSet::from([key()]))),
        ("record-empty", Value::Record(RecordMap::from_name_values(vec![]))),
        ("record-x", Value::Record(RecordMap::from_name_values(vec![(x, Value::Int(1))]))),
        ("record-wrong", Value::Record(RecordMap::from_name_values(vec![(x, string())]))),
        ("record-extra", Value::Record(RecordMap::from_name_values(vec![(x, Value::Int(1)), (y, Value::Int(1))]))),
        ("ok-int", Value::Result(ResultValue::Ok(Box::new(Value::Int(1))))),
        ("ok-str", Value::Result(ResultValue::Ok(Box::new(string())))),
        ("err-str", Value::Result(ResultValue::Err(Box::new(string())))),
        ("err-int", Value::Result(ResultValue::Err(Box::new(Value::Int(1))))),
        ("list-optional", Value::List(vec![Value::Null, Value::Int(1)])),
        ("list-optional-wrong", Value::List(vec![Value::Null, string()])),
        ("map-record", Value::Map(BTreeMap::from([(key(), Value::Record(RecordMap::from_name_values(vec![(x, Value::Int(1))])))]))),
        ("map-record-wrong", Value::Map(BTreeMap::from([(key(), Value::Record(RecordMap::from_name_values(vec![(x, string())])))]))),
        ("tag-a-empty", Value::Tag { type_name: Name::intern("A"), name: Arc::from("One"), fields: vec![], wire: None }),
        ("tag-a-fields", Value::Tag { type_name: Name::intern("A"), name: Arc::from("Two"), fields: vec![Value::Int(1)], wire: None }),
        ("tag-b-empty", Value::Tag { type_name: Name::intern("B"), name: Arc::from("One"), fields: vec![], wire: None }),
        ("error-a", Value::Error(Box::new(RuntimeError::structured("FamilyA", "Bad", RecordMap::new(), vec!["io".into()], "bad")))),
        ("error-a-other", Value::Error(Box::new(RuntimeError::structured("FamilyA", "Other", RecordMap::new(), vec![], "other")))),
        ("error-b", Value::Error(Box::new(RuntimeError::structured("FamilyB", "Bad", RecordMap::new(), vec![], "bad")))),
        ("run-error", Value::RunError(Box::new(RunError::new("failed", "failed")))),
        ("map-bool-int", Value::Map(BTreeMap::from([(MapKey::Bool(true), Value::Int(1))]))),
        ("map-bytes-int", Value::Map(BTreeMap::from([(MapKey::Bytes(Arc::from(&[1u8][..])), Value::Int(1))]))),
        ("map-path-int", Value::Map(BTreeMap::from([(MapKey::Path(Arc::from(&b"a"[..])), Value::Int(1))]))),
        ("map-duration-int", Value::Map(BTreeMap::from([(MapKey::Duration(1), Value::Int(1))]))),
        ("set-bool", Value::Set(BTreeSet::from([MapKey::Bool(true)]))),
        ("set-path", Value::Set(BTreeSet::from([MapKey::Path(Arc::from(&b"a"[..]))]))),
        ("ok-list", Value::Result(ResultValue::Ok(Box::new(Value::List(vec![Value::Int(1)]))))),
        ("ok-list-wrong", Value::Result(ResultValue::Ok(Box::new(Value::List(vec![string()]))))),
        ("five", Value::Int(5)), ("ten", Value::Int(10)), ("eleven", Value::Int(11)),
        ("list-five", Value::List(vec![Value::Int(5)])), ("list-eleven", Value::List(vec![Value::Int(11)])),
        ("status-ok", Value::Status(ProcessStatus::exited(0))),
        ("status-failed", Value::Status(ProcessStatus::signaled(15))),
        ("module-x", module_value(vec![(x, Value::Int(1))])),
        ("module-y", module_value(vec![(y, Value::Int(1))])),
        ("module-empty", module_value(vec![])),
        ("module-x-y", module_value(vec![(x, Value::Int(1)), (y, Value::Int(1))])),
        ("env-paths", environment_paths()),
        ("env-paths-empty", Value::EnvPathList(EnvPathListSnapshot::from_environment(vec![]))),
        ("fs-entry", filesystem_entry()),
        ("callable-pure", callable_value(CallableKind::Pure, "fixture")),
        ("callable-procedure", callable_value(CallableKind::Proc, "fixture")),
        ("stream", Value::Stream(Box::new(StreamValue::from_values(vec![])))),
    ]
}

fn prepared_types(x: Name) -> Vec<(&'static str, Type)> {
    vec![
        ("environment-paths", Type::EnvPathList),
        ("list-path", Type::List(Box::new(Type::Path))),
        ("nonempty-path", Type::non_empty(Type::Path)),
        ("module-x", module_type(false, vec![(x, ModuleExportType::Value { ty: Type::Int, optional: false })])),
        ("module-exact-x", module_type(true, vec![(x, ModuleExportType::Value { ty: Type::Int, optional: false })])),
        ("module-generic-pure", module_type(false, vec![(
            Name::intern("f"),
            ModuleExportType::GenericCallable { kind: CallableKind::Pure, optional: false },
        )])),
        ("module-fn-int", module_type(false, vec![(
            Name::intern("f"),
            ModuleExportType::Callable { kind: CallableKind::Pure, sig: int_signature(), optional: false },
        )])),
        ("module-fn-str", module_type(false, vec![(
            Name::intern("f"),
            ModuleExportType::Callable { kind: CallableKind::Pure, sig: str_signature(), optional: false },
        )])),
        ("callable-int", callable_type(CallableKind::Pure, int_signature())),
        ("callable-str", callable_type(CallableKind::Pure, str_signature())),
        ("scheme-decl", Type::SchemeCallable(crate::sema::scheme_callable::SchemeCallableOwner::default().id(0))),
        ("stream-int", Type::Stream(Box::new(Type::Int))),
        ("stream-str", Type::Stream(Box::new(Type::Str))),
        ("function-pure", Type::Function(CallableKind::Pure)),
        ("function-procedure", Type::Function(CallableKind::Proc)),
        ("status", Type::Status), ("erased-record", Type::ErasedRecord),
        ("record-name-str", Type::Record(BTreeMap::from([(Name::intern("name"), Type::Str)]).into())),
    ]
}

fn prepared_values(x: Name, stream: Value) -> Vec<(&'static str, Value)> {
    vec![
        ("env-paths", environment_paths()),
        ("env-paths-empty", Value::EnvPathList(EnvPathListSnapshot::from_environment(vec![]))),
        ("module-x", module_value(vec![(x, Value::Int(1))])),
        ("module-y", module_value(vec![(Name::intern("y"), Value::Int(1))])),
        ("module-empty", module_value(vec![])),
        ("module-f-generic", module_value(vec![(Name::intern("f"), callable_value(CallableKind::Pure, "fixture"))])),
        ("module-f-callable", module_value(vec![(Name::intern("f"), callable_value(CallableKind::Pure, "fixture"))])),
        ("callable-pure", callable_value(CallableKind::Pure, "fixture")),
        ("callable-procedure", callable_value(CallableKind::Proc, "procedure")),
        ("stream", stream),
        ("status-ok", Value::Status(ProcessStatus::exited(0))),
        ("fs-entry", filesystem_entry()),
    ]
}

fn prepared_fixture() -> (Evaluator, crate::source::Span, Value) {
    let source = "pure fixture() -> Int { 1 }\nproc procedure() -> Int { 1 }\nstream numbers() -> Stream[Int] { yield 1 }\n";
    let mut sources = crate::source::SourceMap::new();
    let id = sources.add_file("membership.xsh", source);
    let parsed = crate::syntax::parser::Parser::parse_source_arena_only(id, source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let declarations = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, id);
    assert!(declarations.diagnostics.is_empty(), "{:?}", declarations.diagnostics);
    let program = FullBuilder::build_compact(&parsed.arena, &declarations, source, Arc::new(sources.clone()), id)
        .expect("membership fixture passes IR verification");
    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
    evaluator.install_compact_runtime_declarations(&declarations);
    let program = Arc::new(program);
    evaluator.indexed_program = Some(Arc::clone(&program));
    let span = crate::source::Span::at(id, 0);
    let stream = program.symbol_owner().with_current(|| {
        let producer = LoweredFunctionKey::Name(Name::intern("numbers"));
        evaluator.call_indexed_direct(producer, CallableKind::Stream, &[], span)
            .expect("numbers is available").expect("producer creates a stream")
    });
    (evaluator, span, stream)
}

fn prepared_contract(value: ValueView<'_>, contract: RetainedValueContract<'_>) -> bool {
    match contract {
        RetainedValueContract::Stream(item) => value.stream().is_some() && *item == Type::Int,
        RetainedValueContract::Callable(callable) => {
            let expected = match callable {
                CallableContractView::Value(typed) => &typed.sig,
                CallableContractView::Export { sig, .. } => sig,
            };
            value.scalar_type() == Some(Type::Function(callable.kind()))
                && *expected == int_signature()
        }
        RetainedValueContract::SchemeCallable(_) => {
            matches!(value.scalar_type(), Some(Type::Function(_)))
        }
        RetainedValueContract::GenericCallable(kind) => {
            value.scalar_type() == Some(Type::Function(kind))
        }
        RetainedValueContract::EnvironmentPathList => {
            value.environment_path_snapshot().is_some()
        }
    }
}

fn lowered_values(values: &[(&'static str, Value)]) -> Vec<LoweredValue> {
    values
        .iter()
        .map(|(_, value)| {
            lowered_value_from_runtime_any(value).expect("fixture cannot be lowered")
        })
        .collect()
}

fn corpus_rows(variable: &str, header: &str, expected: usize) -> Vec<(String, String, bool)> {
    let path = std::env::var_os(variable)
        .unwrap_or_else(|| panic!("{variable} is required"));
    let mut lines = BufReader::new(
        std::fs::File::open(path).expect("cannot open membership corpus"),
    )
    .lines();
    assert_eq!(
        lines.next().expect("missing header").expect("invalid header"),
        header
    );
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for line in lines {
        let line = line.expect("invalid corpus input");
        let fields: Vec<_> = line.split(' ').collect();
        assert_eq!(fields.len(), 3, "malformed row {}: {line}", rows.len() + 2);
        let expected = match fields[2] {
            "0" => false,
            "1" => true,
            _ => panic!("invalid decision"),
        };
        assert!(
            seen.insert((fields[0].to_owned(), fields[1].to_owned())),
            "duplicate input at row {}: {line}",
            rows.len() + 2
        );
        rows.push((fields[0].to_owned(), fields[1].to_owned(), expected));
    }
    assert_eq!(rows.len(), expected, "incomplete corpus");
    rows
}

#[test]
#[ignore = "manual Lean-generated production/model differential check"]
fn production_matches_lean_membership() {
    SymbolOwner::new().with_current(|| {
        let x = Name::intern("x");
        let y = Name::intern("y");
        let types = static_types(x);
        let values = static_values(x, y);
        let lowered = lowered_values(&values);
        assert_eq!((types.len(), values.len()), (STATIC_TYPES, STATIC_VALUES));
        let mut key_rows = 0;
        for (row, (type_name, value_name, expected)) in
            corpus_rows("XSH_MEMBERSHIP_CASES", "membership-v1", STATIC_TYPES * STATIC_VALUES)
                .into_iter()
                .enumerate()
        {
            let ty = types.iter().find(|(name, _)| *name == type_name).expect("out-of-domain type");
            let index = values.iter().position(|(name, _)| *name == value_name).expect("out-of-domain value");
            assert_eq!(
                value_matches_static_type(ValueView::Runtime(&values[index].1), &ty.1),
                expected,
                "model/source disagreement at row {}: {type_name} {value_name}",
                row + 2
            );
            assert_eq!(
                value_matches_static_type(ValueView::Lowered(&lowered[index]), &ty.1),
                expected,
                "model/source disagreement in lowered view at row {}: {type_name} {value_name}",
                row + 2
            );
            if KEY_TYPES.contains(&type_name.as_str())
                && let Some(key) = MapKeyRef::from_value(&values[index].1)
            {
                assert_eq!(
                    value_matches_static_type(ValueView::Key(key), &ty.1),
                    expected,
                    "model/source disagreement in key view at row {}: {type_name} {value_name}",
                    row + 2
                );
                key_rows += 1;
            }
        }
        assert_eq!(key_rows, KEY_ROWS, "key view rows changed");
        println!("membership rows: {}", STATIC_TYPES * STATIC_VALUES);
    });
}

#[test]
#[ignore = "manual Lean-generated prepared-route differential check"]
fn production_matches_lean_prepared_membership() {
    let (evaluator, span, stream) = prepared_fixture();
    let program = evaluator.indexed_program.as_ref().unwrap();
    program.symbol_owner().with_current(|| {
        let x = Name::intern("x");
        let types = prepared_types(x);
        let values = prepared_values(x, stream);
        let lowered = lowered_values(&values);
        assert_eq!((types.len(), values.len()), (PREPARED_TYPES, PREPARED_VALUES));
        let mut callback = prepared_contract;
        let mut real_rows = 0;
        for (row, (type_name, value_name, expected)) in corpus_rows(
            "XSH_MEMBERSHIP_PREPARED_CASES",
            "membership-prepared-v1",
            PREPARED_TYPES * PREPARED_VALUES,
        )
        .into_iter()
        .enumerate()
        {
            let ty = types.iter().find(|(name, _)| *name == type_name).expect("out-of-domain type");
            let index = values.iter().position(|(name, _)| *name == value_name).expect("out-of-domain value");
            assert_eq!(
                value_matches_type_with_contracts(
                    ValueView::Runtime(&values[index].1),
                    &ty.1,
                    &mut callback
                ),
                expected,
                "prepared model/source disagreement at row {}: {type_name} {value_name}",
                row + 2
            );
            assert_eq!(
                value_matches_type_with_contracts(
                    ValueView::Lowered(&lowered[index]),
                    &ty.1,
                    &mut callback
                ),
                expected,
                "prepared model/source disagreement in lowered view at row {}: {type_name} {value_name}",
                row + 2
            );
            if !matches!(type_name.as_str(), "scheme-decl" | "module-generic-pure")
                && value_name != "module-f-generic"
            {
                for view in [ValueView::Runtime(&values[index].1), ValueView::Lowered(&lowered[index])] {
                    assert_eq!(
                        evaluator.prepared_value_matches(program, view, &ty.1, span).unwrap(),
                        expected, "prepared program disagrees at row {}: {type_name} {value_name}", row + 2,
                    );
                }
                real_rows += 1;
            }
        }
        assert_eq!(real_rows, 176);
        println!("source-backed prepared membership rows: {real_rows}");
        println!("prepared membership rows: {}", PREPARED_TYPES * PREPARED_VALUES);
    });
}
