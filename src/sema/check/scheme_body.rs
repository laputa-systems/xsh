use super::{BindingId, FxHashSet, ResolvedBindings};
use crate::syntax::arena::{ArenaExprKind, ArenaProgram, ArenaStmtKind, BlockId};

pub(super) fn supports_generalized_body(
    program: &ArenaProgram,
    body: BlockId,
    bindings: &ResolvedBindings,
    parameters: &FxHashSet<BindingId>,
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
            is_parameter_projection(program, bindings, parameters, expression)
        }
        _ => false,
    }
}

fn is_parameter_projection(
    program: &ArenaProgram,
    bindings: &ResolvedBindings,
    parameters: &FxHashSet<BindingId>,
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
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::supports_generalized_body;
    use crate::sema::check::{BindingId, FxHashSet, ResolvedBindings};
    use crate::source::SourceId;
    use crate::syntax::arena::ArenaStmtKind;
    use crate::syntax::parser::Parser;

    fn accepts(source: &str) -> bool {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.arena.symbol_owner().with_current(|| {
            let program = &parsed.arena;
            let function = program
                .arena
                .stmt_ids(program.statements)
                .find_map(|statement| match program.arena.stmt(statement).kind {
                    ArenaStmtKind::PureDef(function) => Some(function),
                    _ => None,
                })
                .expect("pure function declaration");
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
            supports_generalized_body(program, definition.body, &bindings, &parameters)
        })
    }

    #[test]
    fn accepts_parameter_reads_and_required_projection_chains() {
        assert!(accepts("pure identity(value: Int) { value }\n"));
        assert!(accepts(
            "type Node = { inner: { name: Str } }\npure project(value: Node) { value.inner.name }\n"
        ));
    }

    #[test]
    fn rejects_constructed_branching_and_called_values() {
        assert!(!accepts("pure duplicate(value: Int) { [value, value] }\n"));
        assert!(!accepts(
            "pure construct(value: Int) { { first: value, second: value } }\n"
        ));
        assert!(!accepts(
            "pure choose(value: Int) { if true { value } else { value } }\n"
        ));
        assert!(!accepts("pure index(value: Int) { value[0] }\n"));
        assert!(!accepts("pure calculate(value: Int) { value + 1 }\n"));
        assert!(!accepts(
            "pure inner(value: Int) { value }\npure nested(value: Int) { inner(value) }\n"
        ));
    }

    #[test]
    fn rejects_captures_prefix_statements_and_explicit_returns() {
        assert!(!accepts(
            "var captured = 1\npure read(value: Int) { captured }\n"
        ));
        assert!(!accepts(
            "pure prefixed(value: Int) { let copy = value\nvalue }\n"
        ));
        assert!(!accepts("pure returned(value: Int) { return value }\n"));
    }
}
