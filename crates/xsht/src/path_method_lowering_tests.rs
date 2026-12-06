//! Every `Path` method in the registry must be executable, not only
//! checkable. A method that the checker accepts but lowering has no route
//! for fails with "cannot be compiled yet" in the first program that calls
//! it, so this test calls each overload once and lowers the call.

use xsh::execution::evaluator::Evaluator;
use xsh::frontend::check::Checker;
use xsh::frontend::source::SourceMap;
use xsh::frontend::syntax::parser::Parser;
use xsh_registry::signature::{LabelRule, MethodReceiver, api_spec};
use xsh_registry::types::Type;

/// A literal of a parameter type. A new parameter type needs a line here.
fn argument(ty: &Type) -> &'static str {
    match ty {
        Type::Path => "p\"x\"",
        Type::Str => "\"x\"",
        Type::Bytes => "b\"x\"",
        Type::Int => "1",
        Type::Bool => "true",
        Type::List(item) if **item == Type::Str => "[\"x\"]",
        Type::Enum("fs.Durability") => ".Barrier",
        other => panic!("no literal for a `Path` method parameter of type {other:?}"),
    }
}

/// The diagnostics of checking and lowering one program.
fn check_and_lower(source: &str) -> Vec<String> {
    let mut sources = SourceMap::new();
    let source_id = sources.add_file("path-method.xsh", source);
    let parsed = Parser::parse_source_arena_only(source_id, source);
    let mut diagnostics = parsed.diagnostics.clone();
    if diagnostics.is_empty() {
        diagnostics = Checker::check_arena(&parsed.arena, source).diagnostics;
    }
    if diagnostics.is_empty() {
        diagnostics = Evaluator::compact_lowerability_diagnostics(
            &parsed.arena,
            source_id,
            sources,
            Vec::new(),
            "path-method".to_owned(),
        );
    }
    diagnostics
        .into_iter()
        .map(|diagnostic| format!("{:?}: {}", diagnostic.code, diagnostic.message))
        .collect()
}

#[test]
fn every_registry_path_method_lowers() {
    let receiver = api_spec()
        .methods
        .iter()
        .find(|entry| entry.receiver == MethodReceiver::Path)
        .expect("the registry has Path methods");
    let mut calls = 0;
    for method in &receiver.methods {
        for overload in &method.overloads {
            // Required parameters alone, then every parameter with the
            // defaulted ones positional where their label rule allows it, then
            // every parameter with each defaulted one passed by name: a
            // defaulted parameter is lowered absent and present, and present
            // both ways a caller can write it.
            let required = overload
                .sig
                .params
                .iter()
                .filter(|param| !param.defaulted)
                .count();
            let written = |arity: usize, name_defaults: bool| {
                overload.sig.params[..arity]
                    .iter()
                    .map(|param| {
                        if param.label == LabelRule::Required || (name_defaults && param.defaulted)
                        {
                            format!("{}: {}", param.name, argument(&param.ty))
                        } else {
                            argument(&param.ty).to_owned()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let every = overload.sig.params.len();
            let mut forms = vec![written(required, false), written(every, false)];
            let named = written(every, true);
            if !forms.contains(&named) {
                forms.push(named);
            }
            for arguments in forms {
                // A plain call and a null-safe one are lowered separately.
                for (parameter, access) in [("Path", "."), ("Path?", "?.")] {
                    let source = format!(
                        "proc probe(target: {parameter}) {{\n  let _ = target{access}{}({arguments})\n}}\n",
                        method.name
                    );
                    let diagnostics = check_and_lower(&source);
                    assert!(
                        diagnostics.is_empty(),
                        "`Path.{}` does not lower:\n{source}{diagnostics:#?}",
                        method.name
                    );
                    calls += 1;
                }
            }
        }
    }
    assert!(calls > 160, "only {calls} calls were lowered");
}

/// `is_empty` is declared once per receiver in the registry and routed by
/// name in lowering, so each receiver needs its own route.
#[test]
fn is_empty_lowers_for_every_receiver_that_declares_it() {
    let mut receivers = 0;
    for entry in &api_spec().methods {
        if !entry.methods.iter().any(|method| method.name == "is_empty") {
            continue;
        }
        let ty = match entry.receiver {
            MethodReceiver::Str => "Str",
            MethodReceiver::Bytes => "Bytes",
            MethodReceiver::List => "List[Int]",
            MethodReceiver::Map => "Map[Str, Int]",
            MethodReceiver::Set => "Set[Int]",
            other => panic!("no parameter type for an `is_empty` receiver {other:?}"),
        };
        for (parameter, access) in [(ty.to_owned(), "."), (format!("{ty}?"), "?.")] {
            let source = format!(
                "proc probe(target: {parameter}) {{\n  let _ = target{access}is_empty()\n}}\n"
            );
            let diagnostics = check_and_lower(&source);
            assert!(
                diagnostics.is_empty(),
                "`is_empty` does not lower:\n{source}{diagnostics:#?}"
            );
        }
        receivers += 1;
    }
    assert_eq!(receivers, 5);
}

/// A set's methods are routed by name in lowering, as is the list method
/// that builds one, so each needs its own route, plain and null-safe.
#[test]
fn set_methods_lower_for_every_method_the_registry_declares() {
    let receiver = api_spec()
        .methods
        .iter()
        .find(|entry| entry.receiver == MethodReceiver::Set)
        .expect("the registry has Set methods");
    let mut calls = 0;
    for method in &receiver.methods {
        for overload in &method.overloads {
            let arguments = overload
                .sig
                .params
                .iter()
                .map(|_| "1")
                .collect::<Vec<_>>()
                .join(", ");
            for (parameter, access) in [("Set[Int]", "."), ("Set[Int]?", "?.")] {
                let source = format!(
                    "proc probe(target: {parameter}) {{\n  let _ = target{access}{}({arguments})\n}}\n",
                    method.name
                );
                let diagnostics = check_and_lower(&source);
                assert!(
                    diagnostics.is_empty(),
                    "`Set.{}` does not lower:\n{source}{diagnostics:#?}",
                    method.name
                );
                calls += 1;
            }
        }
    }
    assert_eq!(calls, 10);
    for access in [".", "?."] {
        let parameter = if access == "." {
            "List[Int]"
        } else {
            "List[Int]?"
        };
        let source =
            format!("proc probe(target: {parameter}) {{\n  let _ = target{access}to_set()\n}}\n");
        let diagnostics = check_and_lower(&source);
        assert!(
            diagnostics.is_empty(),
            "`List.to_set` does not lower:\n{source}{diagnostics:#?}"
        );
    }
}

// The check above is only as good as its probe: a method the registry does
// not have must fail it.
#[test]
fn the_probe_rejects_a_call_that_is_not_a_method() {
    let diagnostics =
        check_and_lower("proc probe(target: Path) {\n  let _ = target.is_socket()\n}\n");
    assert!(!diagnostics.is_empty());
}
