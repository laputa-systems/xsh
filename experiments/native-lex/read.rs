//! Reads the verified instructions of a function into a tree that a translator can walk.
//!
//! Whatever the reader does not cover becomes a `Refused` node that names the construct.

use super::super::indexed::IrVerifyError;
use super::super::indexed::full::FullExecution;
use super::super::indexed::full::decode::{
    AssignStepView, CallArgView, ErrorExprView, RecordEntryView, TypeRef, ValueCheckView,
};
use super::super::indexed::full::schema::{BoolView, ExprView, IntView, PatternView, StmtView};
use super::super::{FullProgram, IndexOperand, LoweredFunctionKey, LoweredParamKind, LoweredReturnKind, LoweredStrPredicate, LoweredType, LoweredValue};
use super::At;
use crate::sema::types::{CallableKind, Type};
use crate::source::Span;
use crate::symbol::Name;
pub use crate::syntax::node::{AssignOp, BinaryOp};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ty {
    Unknown,
    Unit,
    Int,
    Bool,
    Str,
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Record(Vec<(String, Ty)>),
    Result(Box<Ty>),
    Other(String),
}

#[derive(Clone, Debug)]
pub enum Expr {
    Null,
    Int(i64),
    Bool(bool),
    Str(String),
    List(Vec<Expr>),
    EmptyMap,
    Slot(usize),
    Binary { op: BinaryOp, left: Box<Expr>, right: Box<Expr>, at: At },
    If { branches: Vec<(Expr, Expr)>, otherwise: Box<Expr> },
    /// `left ?? right`
    Fallback { left: Box<Expr>, right: Box<Expr> },
    Record(Vec<(String, Expr)>),
    Index { base: Box<Expr>, index: Box<Expr>, at: At },
    Field { base: Box<Expr>, name: String, at: At },
    Method { receiver: Box<Expr>, name: String, args: Vec<Expr>, at: At },
    Call { function: String, args: Vec<Expr>, at: At },
    Err(Box<Expr>),
    Error { family: String, identity: String, variant: String, fields: Vec<(String, Expr)> },
    Match { value: Box<Expr>, arms: Vec<(Pattern, Expr)> },
    Checked { value: Box<Expr>, ty: Ty, at: At },
    Block(Vec<Stmt>),
    Refused(String),
}

#[derive(Clone, Debug)]
pub enum Pattern { Any, Bind(usize), Is(Expr), Refused(String) }

/// What a call hands back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Returns {
    Plain(Ty),
    Result(Ty),
    Other(String),
}

#[derive(Clone, Debug)]
pub enum Step { Index(Expr), Refused(String) }

#[derive(Clone, Debug)]
pub enum Stmt {
    Let { slot: usize, value: Expr, ty: Ty },
    Assign { slot: usize, op: AssignOp, value: Expr, check: Option<Ty>, at: At },
    Store { slot: usize, path: Vec<Step>, op: AssignOp, value: Expr, check: Option<Ty>, at: At },
    Expr { value: Expr, at: At },
    Value(Expr),
    If { branches: Vec<(Expr, Vec<Stmt>)>, otherwise: Vec<Stmt> },
    While { condition: Expr, body: Vec<Stmt>, at: At },
    For { slot: usize, iter: Expr, body: Vec<Stmt>, at: At },
    Return(Expr),
    Break,
    Continue,
    Refused(String),
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<Ty>,
    pub returns: Returns,
    pub slots: usize,
    pub body: Vec<Stmt>,
}

type Read<T> = Result<T, IrVerifyError>;

fn at(span: Span) -> At { At(span.start() as u32, span.end() as u32) }

fn ty(ty: &Type) -> Ty {
    match ty {
        Type::Unknown | Type::Any => Ty::Unknown,
        Type::Int | Type::UInt => Ty::Int,
        Type::Bool => Ty::Bool,
        Type::Str => Ty::Str,
        Type::List(item) => Ty::List(Box::new(self::ty(item))),
        Type::Map(key, value) => Ty::Map(Box::new(self::ty(key)), Box::new(self::ty(value))),
        Type::Result(ok, _) => Ty::Result(Box::new(self::ty(ok))),
        Type::Record(fields) => {
            Ty::Record(fields.iter().map(|(name, field)| (name.to_string(), self::ty(field))).collect())
        }
        other => Ty::Other(format!("{other:?}")),
    }
}

fn lowered_ty(ty: LoweredType) -> Ty {
    match ty {
        LoweredType::Any => Ty::Unknown,
        LoweredType::Unit => Ty::Unit,
        LoweredType::Int => Ty::Int,
        LoweredType::Bool => Ty::Bool,
        LoweredType::Str => Ty::Str,
        other => Ty::Other(format!("{other:?}")),
    }
}

fn type_ref(reference: TypeRef<'_>) -> Read<Ty> { Ok(ty(&reference.materialize()?)) }

fn constant(value: &LoweredValue) -> Expr {
    match value {
        LoweredValue::Null => Expr::Null,
        LoweredValue::Int(value) => Expr::Int(*value),
        LoweredValue::Bool(value) => Expr::Bool(*value),
        LoweredValue::Str(value) => Expr::Str(value.to_string()),
        LoweredValue::List(items) => Expr::List(items.iter().map(constant).collect()),
        LoweredValue::SharedList(items) => Expr::List(items.iter().map(constant).collect()),
        LoweredValue::Map(entries) if entries.is_empty() => Expr::EmptyMap,
        other => Expr::Refused(format!("constant {}", other.type_name())),
    }
}

struct Reader<'e, 'p> {
    execution: &'e FullExecution<'p>,
    calls: Vec<(LoweredFunctionKey, CallableKind)>,
}

impl Reader<'_, '_> {
    fn arguments<'a>(&mut self, args: impl Iterator<Item = Read<CallArgView<'a>>>) -> Read<Vec<Expr>> {
        args.map(|arg| match arg? {
            CallArgView::Single(value) => self.expr(value.raw()),
            CallArgView::Splice(_) => Ok(Expr::Refused("spliced argument".into())),
            CallArgView::Default(_) => Ok(Expr::Refused("defaulted argument".into())),
        }).collect()
    }

    fn binary(&mut self, op: BinaryOp, left: u32, right: u32, at: At) -> Read<Expr> {
        Ok(Expr::Binary { op, left: Box::new(self.expr(left)?), right: Box::new(self.expr(right)?), at })
    }

    fn method(&mut self, receiver: Expr, name: &str, args: Vec<Expr>, span: Span) -> Expr {
        Expr::Method { receiver: Box::new(receiver), name: name.into(), args, at: at(span) }
    }

    /// Reads an instruction of any of the three value categories.
    fn expr(&mut self, raw: u32) -> Read<Expr> {
        let (tag, payload) = self.execution.instruction_id(raw)?;
        let name = format!("{tag:?}");
        if name.starts_with("Int") {
            return self.int(IntView::decode(self.execution, tag, payload)?, &name);
        }
        if name.starts_with("Bool") {
            return self.bool(BoolView::decode(self.execution, tag, payload)?, &name);
        }
        Ok(match ExprView::decode(self.execution, tag, payload)? {
            ExprView::Null => Expr::Null,
            ExprView::Int(value) => Expr::Int(value),
            ExprView::Bool(value) => Expr::Bool(value),
            ExprView::Str(value) => Expr::Str(value.to_string()),
            ExprView::PreparedConstant(value) => constant(&value.0),
            ExprView::Param(slot) => Expr::Slot(slot),
            ExprView::Binary { op, left, right, span } => self.binary(op, left.raw(), right.raw(), at(span))?,
            ExprView::IfExpr { branches, else_value, .. } => {
                let branches = branches.map(|branch| {
                    let (condition, value) = branch?;
                    Ok((self.expr(condition.raw())?, self.expr(value.raw())?))
                }).collect::<Read<_>>()?;
                Expr::If { branches, otherwise: Box::new(self.expr(else_value.raw())?) }
            }
            ExprView::ResultFallback { left, right } => Expr::Fallback {
                left: Box::new(self.expr(left.raw())?),
                right: Box::new(self.expr(right.raw())?),
            },
            ExprView::Record(entries) => {
                let mut fields = Vec::new();
                for entry in entries {
                    match entry? {
                        RecordEntryView::Field(name, value) => fields.push((name.to_string(), self.expr(value.raw())?)),
                        RecordEntryView::Spread(_) => return Ok(Expr::Refused("record spread".into())),
                    }
                }
                Expr::Record(fields)
            }
            ExprView::MapLiteral(entries) if entries.len() == 0 => Expr::EmptyMap,
            ExprView::EmptyMap => Expr::EmptyMap,
            ExprView::List(values) => {
                let mut items = Vec::new();
                for value in values { items.push(self.expr(value?.raw())?); }
                Expr::List(items)
            }
            ExprView::Field { base, name, span } => {
                Expr::Field { base: Box::new(self.expr(base.raw())?), name: name.to_string(), at: at(span) }
            }
            ExprView::Index { base, index: IndexOperand::Ordinary(index), span, .. } => Expr::Index {
                base: Box::new(self.expr(base.raw())?),
                index: Box::new(self.expr(index.raw())?),
                at: at(span),
            },
            ExprView::Method { receiver, name, args, span } => {
                let receiver = self.expr(receiver.raw())?;
                let mut values = Vec::new();
                for arg in args { values.push(self.expr(arg?.raw())?); }
                self.method(receiver, name, values, span)
            }
            ExprView::StrByteLen { receiver, span } => {
                let receiver = self.expr(receiver.raw())?;
                self.method(receiver, "byte_len", Vec::new(), span)
            }
            ExprView::StrPredicate { receiver, predicate, needle, span } => {
                let receiver = self.expr(receiver.raw())?;
                let needle = self.expr(needle.raw())?;
                self.method(receiver, predicate_name(predicate), vec![needle], span)
            }
            ExprView::Call { function, args, span } | ExprView::DirectPureCall { function, args, span } => {
                let (key, kind) = function.identity(self.execution)?;
                self.calls.push((key, kind));
                Expr::Call { function: key_name(key), args: self.arguments(args)?, at: at(span) }
            }
            ExprView::Err { value, cause: None } => Expr::Err(Box::new(self.expr(value.raw())?)),
            ExprView::Error(ErrorExprView::Structured { family, family_identity, variant, fields, facets }) => {
                if facets.len() != 0 { return Ok(Expr::Refused("error facets".into())); }
                let fields = fields.map(|field| {
                    let (name, value) = field?;
                    Ok((name.to_string(), self.expr(value.raw())?))
                }).collect::<Read<_>>()?;
                Expr::Error { family: family.to_string(), identity: family_identity.to_string(), variant: variant.to_string(), fields }
            }
            ExprView::MatchExpr { value, arms, .. } => {
                let value = Box::new(self.expr(value.raw())?);
                let mut read = Vec::new();
                for arm in arms {
                    let (pattern, guard, result) = arm?;
                    if guard.is_some() { return Ok(Expr::Refused("match guard".into())); }
                    read.push((self.pattern(pattern.raw())?, self.expr(result.raw())?));
                }
                Expr::Match { value, arms: read }
            }
            ExprView::CheckedValue { value, check: ValueCheckView::Ground(check), span } => Expr::Checked {
                value: Box::new(self.expr(value.raw())?),
                ty: type_ref(check.ty)?,
                at: at(span),
            },
            ExprView::ValueBlock { body, .. } => Expr::Block(self.block(body)?),
            _ => Expr::Refused(name),
        })
    }

    fn pattern(&mut self, raw: u32) -> Read<Pattern> {
        let (tag, payload) = self.execution.pattern(raw)?;
        Ok(match PatternView::decode(self.execution, tag, payload)? {
            PatternView::Wildcard => Pattern::Any,
            PatternView::Bind { slot } => Pattern::Bind(slot),
            PatternView::Literal(value) => Pattern::Is(constant(&value.materialize()?)),
            _ => Pattern::Refused(format!("pattern {tag:?}")),
        })
    }

    fn int(&mut self, view: IntView<'_>, name: &str) -> Read<Expr> {
        Ok(match view {
            IntView::Int(value) => Expr::Int(value),
            IntView::Slot(slot) => Expr::Slot(slot),
            IntView::Binary { op, left, right, span } => self.binary(op, left.raw(), right.raw(), at(span))?,
            IntView::StrByteLenSlot { slot, span } => self.method(Expr::Slot(slot), "byte_len", Vec::new(), span),
            IntView::FieldSlot { slot, field, span } => {
                Expr::Field { base: Box::new(Expr::Slot(slot)), name: field.to_string(), at: at(span) }
            }
            IntView::ListIndexSlot { slot, index, span } => Expr::Index {
                base: Box::new(Expr::Slot(slot)),
                index: Box::new(self.expr(index.raw())?),
                at: at(span),
            },
            _ => Expr::Refused(name.into()),
        })
    }

    fn bool(&mut self, view: BoolView<'_>, name: &str) -> Read<Expr> {
        Ok(match view {
            BoolView::Bool(value) => Expr::Bool(value),
            BoolView::Slot(slot) => Expr::Slot(slot),
            BoolView::And(left, right) => self.binary(BinaryOp::And, left.raw(), right.raw(), At(0, 0))?,
            BoolView::Or(left, right) => self.binary(BinaryOp::Or, left.raw(), right.raw(), At(0, 0))?,
            BoolView::IntCompare { op, left, right } => self.binary(op, left.raw(), right.raw(), At(0, 0))?,
            BoolView::LiteralCompareSlot { op, slot, value } => Expr::Binary {
                op,
                left: Box::new(Expr::Slot(slot)),
                right: Box::new(constant(&value.materialize()?)),
                at: At(0, 0),
            },
            BoolView::StrPredicateSlot { slot, predicate, needle, span } => match std::str::from_utf8(needle) {
                Ok(needle) => self.method(Expr::Slot(slot), predicate_name(predicate), vec![Expr::Str(needle.into())], span),
                Err(_) => Expr::Refused("a predicate on bytes that are not UTF-8".into()),
            },
            _ => Expr::Refused(name.into()),
        })
    }

    fn block<'a>(&mut self, body: impl Iterator<Item = Read<super::super::indexed::full::decode::StmtInstructionId<'a>>>) -> Read<Vec<Stmt>> {
        body.map(|statement| self.stmt(statement?.raw())).collect()
    }

    fn stmt(&mut self, raw: u32) -> Read<Stmt> {
        let (tag, payload) = self.execution.instruction_id(raw)?;
        let here = self.execution.statement_span(raw).map_or(At(0, 0), at);
        Ok(match StmtView::decode(self.execution, tag, payload)? {
            StmtView::Let { slot, value, annotation } => Stmt::Let {
                slot,
                value: self.expr(value.raw())?,
                ty: annotation.map(type_ref).transpose()?.unwrap_or(Ty::Unknown),
            },
            StmtView::LetInt { slot, value } => Stmt::Let { slot, value: self.expr(value.raw())?, ty: Ty::Int },
            StmtView::LetBool { slot, value } => Stmt::Let { slot, value: self.expr(value.raw())?, ty: Ty::Bool },
            StmtView::Assign { slot, op, value, check, span } => Stmt::Assign {
                slot,
                op,
                value: self.expr(value.raw())?,
                check: check.map(|check| type_ref(check.ty)).transpose()?,
                at: at(span),
            },
            StmtView::AssignInt { slot, op, value, span } => {
                Stmt::Assign { slot, op, value: self.expr(value.raw())?, check: None, at: at(span) }
            }
            StmtView::AssignBool { slot, value } => {
                Stmt::Assign { slot, op: AssignOp::Set, value: self.expr(value.raw())?, check: None, at: here }
            }
            StmtView::AssignPath { slot, path, op, value, check, span } => {
                let mut steps = Vec::new();
                for step in path {
                    match step? {
                        AssignStepView::Field(name) => steps.push(Step::Refused(format!("a store to field {name}"))),
                        AssignStepView::Index(index) | AssignStepView::IndexStore(index, _) => {
                            steps.push(Step::Index(self.expr(index.raw())?));
                        }
                        AssignStepView::CompoundOperation(_) | AssignStepView::StoreValue(_) => {}
                    }
                }
                Stmt::Store {
                    slot,
                    path: steps,
                    op,
                    value: self.expr(value.raw())?,
                    check: check.map(|check| type_ref(check.ty)).transpose()?,
                    at: at(span),
                }
            }
            StmtView::Value { value } => Stmt::Value(self.expr(value.raw())?),
            StmtView::Expr { value, span } => Stmt::Expr { value: self.expr(value.raw())?, at: at(span) },
            StmtView::If { branches, else_body } => {
                let branches = branches.map(|branch| {
                    let (condition, body) = branch?;
                    Ok((self.expr(condition.raw())?, self.block(body)?))
                }).collect::<Read<_>>()?;
                Stmt::If { branches, otherwise: else_body.map_or(Ok(Vec::new()), |body| self.block(body))? }
            }
            StmtView::IfBool { branches, else_body } => {
                let branches = branches.map(|branch| {
                    let (condition, body) = branch?;
                    Ok((self.expr(condition.raw())?, self.block(body)?))
                }).collect::<Read<_>>()?;
                Stmt::If { branches, otherwise: else_body.map_or(Ok(Vec::new()), |body| self.block(body))? }
            }
            StmtView::While { condition, body } => {
                Stmt::While { condition: self.expr(condition.raw())?, body: self.block(body)?, at: here }
            }
            StmtView::WhileBool { condition, body } => {
                Stmt::While { condition: self.expr(condition.raw())?, body: self.block(body)?, at: here }
            }
            StmtView::For { slot, iter, body, span } => {
                Stmt::For { slot, iter: self.expr(iter.raw())?, body: self.block(body)?, at: at(span) }
            }
            StmtView::Return { value } => Stmt::Return(self.expr(value.raw())?),
            StmtView::Break => Stmt::Break,
            StmtView::Continue => Stmt::Continue,
            _ => Stmt::Refused(format!("{tag:?}")),
        })
    }
}

fn predicate_name(predicate: LoweredStrPredicate) -> &'static str {
    match predicate {
        LoweredStrPredicate::StartsWith => "starts_with",
        LoweredStrPredicate::EndsWith => "ends_with",
    }
}

fn key_name(key: LoweredFunctionKey) -> String {
    match key {
        LoweredFunctionKey::Name(name) => name.to_string(),
        LoweredFunctionKey::Qualified(name) => format!("{name:?}"),
    }
}

/// Reads `root` and every function it calls, callers first.
pub(super) fn functions(program: &FullProgram, root: &str) -> Result<Vec<Function>, String> {
    let _symbols = program.symbol_owner().enter();
    let key = LoweredFunctionKey::Name(Name::intern(root));
    let is_proc = program.function_view(key, CallableKind::Proc).is_ok_and(|view| view.is_some());
    let mut pending = vec![(key, if is_proc { CallableKind::Proc } else { CallableKind::Pure })];
    let mut seen = Vec::new();
    let mut functions = Vec::new();
    while let Some((key, kind)) = pending.pop() {
        if seen.contains(&(key, kind)) { continue; }
        seen.push((key, kind));
        let name = key_name(key);
        let mut read = || {
            let Some(view) = program.function_view(key, kind)? else { return Ok(None); };
            let header = view.header()?;
            let execution = view.execution()?;
            let mut reader = Reader { execution: &execution, calls: Vec::new() };
            let (block, _) = view.body(&execution)?;
            let body = reader.block(execution.statement_block_view_id(block)?)?;
            pending.append(&mut reader.calls);
            Ok(Some(Function {
                name: name.clone(),
                params: header.param_kinds.iter().map(|kind| match kind {
                    LoweredParamKind::Typed(kind) => lowered_ty(*kind),
                    LoweredParamKind::Erased => Ty::Unknown,
                }).collect(),
                returns: match header.return_kind {
                    LoweredReturnKind::Plain(kind) => Returns::Plain(lowered_ty(kind)),
                    LoweredReturnKind::Result(kind) => Returns::Result(lowered_ty(kind)),
                    other => Returns::Other(format!("{other:?}")),
                },
                slots: header.slot_count,
                body,
            }))
        };
        functions.push(read().map_err(|error: IrVerifyError| format!("{name}: {}", error.message))?.ok_or_else(|| format!("{name}: no such function"))?);
    }
    Ok(functions)
}
