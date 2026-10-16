use super::{BindingId, FxHashSet, ResolvedBindings};
use crate::source::Span;
use crate::syntax::arena::{ArenaCallArgKind, ArenaExprKind, ArenaProgram, ArenaStmtKind, BlockId};

pub(super) fn supports_generalized_body(
    program: &ArenaProgram,
    body: BlockId,
    bindings: &ResolvedBindings,
    parameters: &FxHashSet<BindingId>,
    generic_pure_calls: &FxHashSet<Span>,
) -> bool {
    let block = program.arena.block(body);
    if !program.arena.block_params(block.params).is_empty() {
        return false;
    }
    let mut statements = program.arena.stmt_ids(block.statements);
    let Some(statement) = statements.next() else {
        return false;
    };
    if statements.next().is_some() {
        return false;
    }
    match program.arena.stmt(statement).kind {
        ArenaStmtKind::TailBareIdent(_) => bindings
            .tails
            .get(&statement)
            .is_some_and(|identity| parameters.contains(identity)),
        ArenaStmtKind::Expr(expression) => {
            is_parameter_composition(
                program,
                bindings,
                parameters,
                generic_pure_calls,
                expression,
            )
        }
        _ => false,
    }
}

fn is_parameter_composition(
    program: &ArenaProgram,
    bindings: &ResolvedBindings,
    parameters: &FxHashSet<BindingId>,
    generic_pure_calls: &FxHashSet<Span>,
    mut expression: crate::syntax::arena::ExprId,
) -> bool {
    loop {
        match program.arena.expr(expression).kind {
            ArenaExprKind::Ident(_) => {
                return bindings
                    .expressions
                    .get(&expression)
                    .is_some_and(|identity| parameters.contains(identity));
            }
            ArenaExprKind::Field { base, .. } => expression = base,
            ArenaExprKind::Call { callee, args } => {
                let call = program.arena.expr(expression);
                let ArenaExprKind::Ident(_) = program.arena.expr(callee).kind else {
                    return false;
                };
                if bindings.expressions.contains_key(&callee)
                    || !generic_pure_calls.contains(&call.span)
                {
                    return false;
                }
                let [argument] = program.arena.call_args(args) else {
                    return false;
                };
                let ArenaCallArgKind::Positional(argument) = &argument.kind else {
                    return false;
                };
                return is_parameter_composition(
                    program,
                    bindings,
                    parameters,
                    generic_pure_calls,
                    *argument,
                );
            }
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::supports_generalized_body;
    use crate::sema::check::{BindingId, FxHashSet, ResolvedBindings};
    use crate::source::SourceId;
    use crate::syntax::arena::{ArenaCallArgKind, ArenaExprKind, ArenaStmtKind};
    use crate::syntax::parser::Parser;

    fn accepts(source: &str, target_function: &str) -> bool {
        accepts_with_generic_calls(source, target_function, &FxHashSet::default())
    }

    fn accepts_with_generic_calls(
        source: &str,
        target_function: &str,
        generic_pure_calls: &FxHashSet<crate::source::Span>,
    ) -> bool {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.arena.symbol_owner().with_current(|| {
            let program = &parsed.arena;
            let function = program
                .arena
                .stmt_ids(program.statements)
                .find_map(|statement| match program.arena.stmt(statement).kind {
                    ArenaStmtKind::PureDef(function)
                        if program.arena.function_def(function).name.as_str() == target_function =>
                    {
                        Some(function)
                    }
                    _ => None,
                })
                .expect("target pure function declaration");
            let definition = program.arena.function_def(function);
            let bindings = ResolvedBindings::collect(program);
            let parameters = program
                .arena
                .params(definition.params)
                .iter()
                .filter_map(|parameter| {
                    bindings
                        .declaration_sites
                        .get(&(program.arena.span(parameter.span), parameter.name))
                        .copied()
                })
                .collect::<FxHashSet<BindingId>>();
            supports_generalized_body(
                program,
                definition.body,
                &bindings,
                &parameters,
                generic_pure_calls,
            )
        })
    }

    #[test]
    fn accepts_parameter_reads_and_required_projection_chains() {
        assert!(accepts("pure identity(value: Int) { value }\n", "identity"));
        assert!(accepts(
            "type Inner = { name: Str }\ntype Node = { inner: Inner }\npure project(value: Node) { value.inner.name }\n",
            "project"
        ));
    }

    #[test]
    fn rejects_constructed_branching_and_called_values() {
        assert!(!accepts(
            "pure duplicate(value: Int) { [value, value] }\n",
            "duplicate"
        ));
        assert!(!accepts(
            "pure construct(value: Int) { { first: value, second: value } }\n",
            "construct"
        ));
        assert!(!accepts(
            "pure choose(value: Int) { if true { value } else { value } }\n",
            "choose"
        ));
        assert!(!accepts("pure index(value: Int) { value[0] }\n", "index"));
        assert!(!accepts(
            "pure calculate(value: Int) { value + 1 }\n",
            "calculate"
        ));
        assert!(!accepts(
            "pure inner(value: Int) { value }\npure nested(value: Int) { inner(value) }\n",
            "nested"
        ));
    }

    #[test]
    fn accepts_direct_generic_pure_composition_with_static_call_evidence() {
        let source = "pure identity(value) { value }\npure name_of(value) { value.name }\npure project_identity(value) { identity(name_of(value)) }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.arena.symbol_owner().with_current(|| {
            let program = &parsed.arena;
            let definition = program
                .arena
                .stmt_ids(program.statements)
                .find_map(|statement| match program.arena.stmt(statement).kind {
                    ArenaStmtKind::PureDef(function)
                        if program.arena.function_def(function).name.as_str()
                            == "project_identity" =>
                    {
                        Some(program.arena.function_def(function))
                    }
                    _ => None,
                })
                .expect("target pure function declaration");
            let statement = program
                .arena
                .stmt_ids(program.arena.block(definition.body).statements)
                .next()
                .expect("tail expression");
            let ArenaStmtKind::Expr(outer) = program.arena.stmt(statement).kind else {
                panic!("tail call expression")
            };
            let ArenaExprKind::Call { args, .. } = program.arena.expr(outer).kind else {
                panic!("outer generic call")
            };
            let [argument] = program.arena.call_args(args) else {
                panic!("single composition argument")
            };
            let ArenaCallArgKind::Positional(inner) = argument.kind else {
                panic!("inner generic call argument")
            };
            let mut generic_pure_calls = FxHashSet::default();
            generic_pure_calls.insert(program.arena.expr(outer).span);
            generic_pure_calls.insert(program.arena.expr(inner).span);
            assert!(accepts_with_generic_calls(
                source,
                "project_identity",
                &generic_pure_calls,
            ));
            assert!(!accepts(source, "project_identity"));
        });
    }

    #[test]
    fn rejects_captures_prefix_statements_and_explicit_returns() {
        assert!(!accepts(
            "var captured = 1\npure read(value: Int) { captured }\n",
            "read"
        ));
        assert!(!accepts(
            "pure prefixed(value: Int) { let copy = value\nvalue }\n",
            "prefixed"
        ));
        assert!(!accepts(
            "pure returned(value: Int) { return value }\n",
            "returned"
        ));
    }
}
