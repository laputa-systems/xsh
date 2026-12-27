use super::{FullCallableContract, FullDecoder, FullFunctionView, FullProgram, IrVerifyError};
use super::schema::{ExprView, StmtView};
use crate::runtime::eval::Evaluator;
use crate::sema::types::{CallableKind, Type};
use crate::source::SourceMap;
use crate::syntax::arena::ArenaStmtKind;
use crate::syntax::node::BinaryOp;
use crate::syntax::parser::Parser;

/// Compile a self-contained module with one exported pure predicate to JavaScript.
///
/// The emitted expression expects strings and arrays of strings in declaration order.
///
/// # Errors
///
/// Returns a diagnostic if the module fails checking or uses unsupported operations.
pub fn compile_browser_predicate(source: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let mut sources = SourceMap::new();
    let id = sources.add_file("predicate.xsh", source);
    let parsed = Parser::parse_source_arena_only(id, source);
    if let Some(error) = parsed.diagnostics.first() {
        return Err(error.message.clone().into());
    }
    let arena = &parsed.arena;
    let mut roots = arena.statement_ids();
    let Some(root) = roots.next() else { return Err("empty predicate module".into()) };
    let ArenaStmtKind::Export(inner) = arena.arena.stmt(root).kind else {
        return Err("expected an exported pure predicate".into());
    };
    if roots.next().is_some() || !matches!(arena.arena.stmt(inner).kind, ArenaStmtKind::PureDef(_)) {
        return Err("expected only one export pure declaration".into());
    }
    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
    arena.symbol_owner().with_current(|| {
        evaluator.prepare_compact_indexed_only_or_diagnostic(arena, id, false)
    }).map_err(|error| error.message)?;
    let program = evaluator.indexed_program.as_ref().ok_or("no verified program")?;
    emit(program).map_err(|error| error.message.clone().into())
}

fn emit(program: &FullProgram) -> Result<String, IrVerifyError> {
    let [function] = program.store.functions.as_slice() else {
        return Err(IrVerifyError::new("expected one predicate"));
    };
    for index in 0..program.driver_step_count()? {
        if !program.driver_step_is_skip(index)? {
            return Err(IrVerifyError::new("unsupported module initialization"));
        }
    }
    let view = FullFunctionView { program, index: 0 };
    let FullCallableContract::Ground(signature) = function.contract else {
        return Err(IrVerifyError::new("generic predicates are unsupported"));
    };
    let types = &program.store.semantic;
    if view.callable_kind()? != CallableKind::Pure
        || types.to_type(types.signature_return_type(signature)?)? != Type::Bool
        || types.signature_effects(signature)?.is_some_and(|effects| !effects.is_empty())
    {
        return Err(IrVerifyError::new("expected a pure predicate returning Bool"));
    }
    let mut parameters = Vec::new();
    for index in 0..types.signature_param_count(signature)? {
        let (_, ty, flags) = types.signature_param(signature, index)?;
        let ty = types.to_type(ty)?;
        if flags != 0 || !(ty == Type::Str || matches!(&ty, Type::List(item) if **item == Type::Str)) {
            return Err(IrVerifyError::new("expected required Str or List[Str] parameters"));
        }
        parameters.push(ty);
    }
    let execution = view.execution()?;
    let mut body = execution.statement_block_view(function.body)?;
    let decoder = execution.decoder();
    let Some(statement) = body.next().transpose()? else {
        return Err(IrVerifyError::new("empty predicate body"));
    };
    let StmtView::Return { value } = decoder.statement_view(statement.raw() as usize)? else {
        return Err(IrVerifyError::new("expected a single return expression"));
    };
    if body.next().is_some() {
        return Err(IrVerifyError::new("expected a single return expression"));
    }
    let expression = translate(&decoder, value.raw(), &parameters)?;
    let arguments = (0..parameters.len()).map(|index| format!("p{index}")).collect::<Vec<_>>();
    Ok(format!("({}) => {expression}", arguments.join(",")))
}

fn translate(decoder: &FullDecoder<'_>, id: u32, parameters: &[Type]) -> Result<String, IrVerifyError> {
    match decoder.expression_view(id as usize)? {
        ExprView::Param(slot) if slot < parameters.len() => Ok(format!("p{slot}")),
        ExprView::Int(0) => Ok("0".into()),
        ExprView::Method { receiver, name, args, .. } if args.len() == 0 => {
            let input = translate(decoder, receiver.raw(), parameters)?;
            match name {
                "len" if matches!(decoder.expression_view(receiver.raw() as usize)?, ExprView::Param(slot) if matches!(parameters.get(slot), Some(Type::List(_)))) => Ok(format!("{input}.length")),
                "lower" => Ok(format!("{input}.toLowerCase()")),
                _ => Err(IrVerifyError::new(format!("unsupported predicate method: {name}"))),
            }
        }
        ExprView::Binary { op, left, right, .. } => {
            let lhs = translate(decoder, left.raw(), parameters)?;
            let rhs = translate(decoder, right.raw(), parameters)?;
            match op {
                BinaryOp::And => Ok(format!("({lhs} && {rhs})")),
                BinaryOp::Or => Ok(format!("({lhs} || {rhs})")),
                BinaryOp::Eq if matches!(decoder.expression_view(right.raw() as usize)?, ExprView::Int(0)) => Ok(format!("({lhs} === {rhs})")),
                BinaryOp::In => Ok(format!("{rhs}.includes({lhs})")),
                _ => Err(IrVerifyError::new(format!("unsupported predicate operator: {op:?}"))),
            }
        }
        _ => Err(IrVerifyError::new("unsupported predicate expression")),
    }
}
