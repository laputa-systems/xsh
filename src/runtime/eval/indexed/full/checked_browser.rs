use super::{FullCallableContract, FullDecoder, FullFunctionView, FullProgram, IrVerifyError};
use super::schema::{ExprView, StmtView};
use crate::runtime::eval::{Evaluator, LoweredStrPredicate};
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
    compile(source, Output::Predicate)
}

/// Compile self-contained pure exports to a JavaScript module with the same export names.
///
/// Parameters are strings and arrays of strings in declaration order. Results are strings or booleans.
///
/// # Errors
///
/// Returns a diagnostic if any declaration fails checking or uses unsupported operations.
pub fn compile_browser_module(source: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    compile(source, Output::Module)
}

#[derive(Clone, Copy)]
enum Output {
    Predicate,
    Module,
}

fn compile(source: &str, output: Output) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let mut sources = SourceMap::new();
    let id = sources.add_file("browser.xsh", source);
    let parsed = Parser::parse_source_arena_only(id, source);
    if let Some(error) = parsed.diagnostics.first() {
        return Err(error.message.clone().into());
    }
    let arena = &parsed.arena;
    let mut count = 0;
    for root in arena.statement_ids() {
        if !matches!(arena.arena.stmt(root).kind, ArenaStmtKind::Export(inner)
            if matches!(arena.arena.stmt(inner).kind, ArenaStmtKind::PureDef(_)))
        {
            return Err("expected only export pure declarations".into());
        }
        count += 1;
    }
    if count == 0 || (matches!(output, Output::Predicate) && count != 1) {
        return Err("expected one predicate or a nonempty module with --module".into());
    }
    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
    arena.symbol_owner().with_current(|| {
        evaluator.prepare_compact_indexed_only_or_diagnostic(arena, id, false)
    }).map_err(|error| error.message)?;
    let program = evaluator.indexed_program.as_ref().ok_or("no verified program")?;
    if program.store.functions.len() != count {
        return Err("expected one function per export".into());
    }
    emit(program, output).map_err(|error| error.message.clone().into())
}

fn quote(value: &str) -> Result<String, IrVerifyError> {
    deser_json::to_string(&value).map_err(|error| IrVerifyError::new(error.to_string()))
}

fn emit(program: &FullProgram, output: Output) -> Result<String, IrVerifyError> {
    for index in 0..program.driver_step_count()? {
        if !program.driver_step_is_skip(index)? {
            return Err(IrVerifyError::new("unsupported module initialization"));
        }
    }
    let mut module = String::new();
    for (index, function) in program.store.functions.iter().enumerate() {
        let arrow = emit_function(program, index, output)?;
        if matches!(output, Output::Predicate) {
            return Ok(arrow);
        }
        let name = quote(program.store.string(function.name)?)?;
        module.push_str(&format!("const f{index} = {arrow};\nexport {{ f{index} as {name} }};\n"));
    }
    Ok(module)
}

fn emit_function(program: &FullProgram, index: usize, output: Output) -> Result<String, IrVerifyError> {
    let view = FullFunctionView { program, index };
    let function = &program.store.functions[index];
    let FullCallableContract::Ground(signature) = function.contract else {
        return Err(IrVerifyError::new("generic functions are unsupported"));
    };
    let types = &program.store.semantic;
    let result = types.to_type(types.signature_return_type(signature)?)?;
    if view.callable_kind()? != CallableKind::Pure
        || !(result == Type::Bool || (matches!(output, Output::Module) && result == Type::Str))
        || types.signature_effects(signature)?.is_some_and(|effects| !effects.is_empty())
    {
        return Err(IrVerifyError::new("unsupported browser function result or effects"));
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
        return Err(IrVerifyError::new("empty function body"));
    };
    let StmtView::Return { value } = decoder.statement_view(statement.raw() as usize)? else {
        return Err(IrVerifyError::new("expected a single return expression"));
    };
    if body.next().is_some() {
        return Err(IrVerifyError::new("expected a single return expression"));
    }
    let expression = translate(&decoder, value.raw() as usize, &parameters)?;
    let arguments = (0..parameters.len()).map(|index| format!("p{index}")).collect::<Vec<_>>();
    Ok(format!("({}) => {expression}", arguments.join(",")))
}

fn translate(decoder: &FullDecoder<'_>, id: usize, parameters: &[Type]) -> Result<String, IrVerifyError> {
    match decoder.expression_view(id)? {
        ExprView::Param(slot) if slot < parameters.len() => Ok(format!("p{slot}")),
        ExprView::Int(0) => Ok("0".into()),
        ExprView::Str(value) => quote(value),
        ExprView::IfExpr { branches, else_value, .. } => {
            let mut js = String::from("(");
            for branch in branches {
                let (condition, value) = branch?;
                js.push_str(&translate(decoder, condition.raw() as usize, parameters)?);
                js.push_str(" ? ");
                js.push_str(&translate(decoder, value.raw() as usize, parameters)?);
                js.push_str(" : ");
            }
            js.push_str(&translate(decoder, else_value.raw() as usize, parameters)?);
            js.push(')');
            Ok(js)
        }
        ExprView::ValueBlock { mut body, .. } if body.len() == 1 => {
            let Some(value) = decoder.derive_checked_block_tail_expression(&mut body)? else {
                return Err(IrVerifyError::new("expected a branch value"));
            };
            translate(decoder, value, parameters)
        }
        ExprView::StrPredicate { receiver, predicate: LoweredStrPredicate::StartsWith, needle, .. } => {
            let input = translate(decoder, receiver.raw() as usize, parameters)?;
            let prefix = translate(decoder, needle.raw() as usize, parameters)?;
            Ok(format!("{input}.startsWith({prefix})"))
        }
        ExprView::Method { receiver, name, args, .. } if args.len() == 0 => {
            let input = translate(decoder, receiver.raw() as usize, parameters)?;
            match name {
                "len" if matches!(decoder.expression_view(receiver.raw() as usize)?, ExprView::Param(slot) if matches!(parameters.get(slot), Some(Type::List(_)))) => Ok(format!("{input}.length")),
                "lower" => Ok(format!("{input}.toLowerCase()")),
                _ => Err(IrVerifyError::new(format!("unsupported browser method: {name}"))),
            }
        }
        ExprView::Binary { op, left, right, .. } => {
            let lhs = translate(decoder, left.raw() as usize, parameters)?;
            let rhs = translate(decoder, right.raw() as usize, parameters)?;
            match op {
                BinaryOp::And => Ok(format!("({lhs} && {rhs})")),
                BinaryOp::Or => Ok(format!("({lhs} || {rhs})")),
                BinaryOp::Eq if matches!(decoder.derive_checked_expression_type(right.raw() as usize)?, Some(Type::Int | Type::Str)) => Ok(format!("({lhs} === {rhs})")),
                BinaryOp::In => Ok(format!("{rhs}.includes({lhs})")),
                _ => Err(IrVerifyError::new(format!("unsupported browser operator: {op:?}"))),
            }
        }
        _ => Err(IrVerifyError::new(format!("unsupported browser expression: {:?}", decoder.store.tags[id]))),
    }
}
