use super::super::{FullCallableContract, FullDecoder, FullFunctionView, FullProgram};
use super::super::schema::{ExprView, StmtView};
use super::build_fixture;
use crate::sema::types::{CallableKind, Type};
use crate::symbol::Name;
use crate::syntax::node::BinaryOp;

const FILTER: &str = "pure visible(selected: List[Str], group: Str, name: Str, key: Str, text: Str) -> Bool {
    (selected.len() == 0 or group in selected) and (text in name.lower() or text in key)
}\n";

fn emit(program: &FullProgram) -> Option<String> {
    let [function] = program.store.functions.as_slice() else { return None };
    for index in 0..program.driver_step_count().ok()? {
        if !program.driver_step_is_skip(index).ok()? { return None; }
    }
    let view = FullFunctionView { program, index: 0 };
    let FullCallableContract::Ground(signature) = function.contract else { return None };
    let types = &program.store.semantic;
    let params = [Type::List(Box::new(Type::Str)), Type::Str, Type::Str, Type::Str, Type::Str];
    if view.callable_kind().ok()? != CallableKind::Pure
        || types.signature_param_count(signature).ok()? != params.len()
        || types.to_type(types.signature_return_type(signature).ok()?).ok()? != Type::Bool
        || types.signature_effects(signature).ok()?.is_some_and(|effects| !effects.is_empty())
    {
        return None;
    }
    for (index, expected) in params.into_iter().enumerate() {
        let (_, ty, flags) = types.signature_param(signature, index).ok()?;
        if flags != 0 || types.to_type(ty).ok()? != expected { return None; }
    }
    let execution = view.execution().ok()?;
    let mut body = execution.statement_block_view(function.body).ok()?;
    if body.len() != 1 { return None; }
    let decoder = execution.decoder();
    let statement = body.next()?.ok()?.raw() as usize;
    let StmtView::Return { value } = decoder.statement_view(statement).ok()? else { return None };
    let expression = translate(&decoder, value.raw())?;
    Some(format!("(p0,p1,p2,p3,p4) => {expression}"))
}

fn translate(decoder: &FullDecoder<'_>, id: u32) -> Option<String> {
    match decoder.expression_view(id as usize).ok()? {
        ExprView::Param(slot @ 0..=4) => Some(format!("p{slot}")),
        ExprView::Int(0) => Some("0".into()),
        ExprView::Method { receiver, name, args, .. } if args.len() == 0 => {
            let input = translate(decoder, receiver.raw())?;
            match name {
                "len" if matches!(decoder.expression_view(receiver.raw() as usize).ok()?, ExprView::Param(0)) => Some(format!("{input}.length")),
                "lower" => Some(format!("{input}.toLowerCase()")),
                _ => None,
            }
        }
        ExprView::Binary { op, left, right, .. } => {
            let lhs = translate(decoder, left.raw())?;
            let rhs = translate(decoder, right.raw())?;
            match op {
                BinaryOp::And => Some(format!("({lhs} && {rhs})")),
                BinaryOp::Or => Some(format!("({lhs} || {rhs})")),
                BinaryOp::Eq if matches!(decoder.expression_view(right.raw() as usize).ok()?, ExprView::Int(0)) => Some(format!("({lhs} === {rhs})")),
                BinaryOp::In => Some(format!("{rhs}.includes({lhs})")),
                _ => None,
            }
        }
        _ => None,
    }
}

#[test]
fn only_emit_supported_predicates() {
    let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
    let (_, _, program) = build_fixture(FILTER).unwrap();
    assert!(emit(&program).is_some());
    for source in [
        format!("{FILTER}print 1\n"),
        FILTER.replace("pure", "proc").replace("-> Bool {", "[io] -> Bool { print $name;"),
        FILTER.replace("List[Str]", "Set[Str]"),
        FILTER.replace("name.lower()", "name.upper()"),
    ] {
        let (_, _, program) = build_fixture(&source).unwrap();
        assert!(emit(&program).is_none(), "{source}");
    }
}

#[test]
#[ignore = "opt-in Fleet browser differential requires Node.js"]
fn fleet_filter() {
    use crate::runtime::eval::{Evaluator, LoweredFunctionKey};
    use crate::runtime::value::Value;
    use crate::source::Span;
    use std::sync::Arc;

    let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
    let (sources, _, program) = build_fixture(FILTER).unwrap();
    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
    let program = Arc::new(program);
    evaluator.indexed_program = Some(Arc::clone(&program));
    let key = LoweredFunctionKey::Name(program.symbol_owner().with_current(|| Name::intern("visible")));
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
    let expected = cases.iter().map(|&(selected, group, name, id, text)| {
        let args = [
            Value::List(selected.iter().map(|s| Value::Str((*s).into())).collect()),
            Value::Str(group.into()), Value::Str(name.into()), Value::Str(id.into()), Value::Str(text.into()),
        ];
        let result = evaluator.call_indexed_direct(key, CallableKind::Pure, &args, Span::new(program.store.source_id, 0, 0)).unwrap().unwrap();
        let Value::Bool(visible) = result else { panic!("predicate returned {result:?}") };
        visible
    }).collect::<Vec<_>>();
    let js = emit(&program).unwrap();
    let inputs = deser_json::to_string(&cases).unwrap();
    let script = format!("const visible = {js}; console.log(JSON.stringify({inputs}.map(row => visible(...row))))");
    let output = std::process::Command::new("node").args(["-e", &script]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let actual: Vec<bool> = deser_json::from_str(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(actual, expected);

    if let Some(path) = std::env::var_os("XSH_FLEET_PREDICATE_JS") {
        use std::io::Write;

        let destination = std::path::Path::new(&path);
        let mut file = tempfile::NamedTempFile::new_in(destination.parent().unwrap()).unwrap();
        file.write_all(js.as_bytes()).unwrap();
        file.persist_noclobber(destination).unwrap();
    }
}
