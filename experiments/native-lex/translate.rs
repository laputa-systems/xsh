//! Translates the tree of a function and its callees to Rust that calls the runtime.
//!
//! Integers and booleans are unboxed. Exact concrete records use native structs;
//! their other fields keep the evaluator's value representation.
//! A construct outside the coverage stops the translation with its name.

use std::fmt::Write;
use xsh::native_lex::At;
use xsh::native_lex::read::{AssignOp, BinaryOp, Check, Clause, Expr, Function, Part, Pattern, Returns, Step, Stmt, Ty};

type Emit<T = String> = Result<T, String>;

fn refuse<T>(construct: impl Into<String>) -> Emit<T> { Err(construct.into()) }

fn scalar(ty: &Ty) -> bool { matches!(ty, Ty::Int | Ty::Bool) }

fn list(item: Ty) -> Ty { Ty::List(Box::new(item)) }

fn optional(value: Ty) -> Ty {
    if matches!(value, Ty::Any | Ty::Null | Ty::Optional(_)) { value } else { Ty::Optional(Box::new(value)) }
}

/// Whether the type constrains an integer anywhere in it.
fn unsigned(ty: &Ty) -> bool {
    match ty {
        Ty::UInt => true,
        Ty::List(value) | Ty::Optional(value) | Ty::Result(value) => unsigned(value),
        Ty::Map(key, value) => unsigned(key) || unsigned(value),
        Ty::Record(fields) => fields.iter().any(|(_, field)| unsigned(field)),
        _ => false,
    }
}

fn join(left: &Ty, right: &Ty) -> Emit<Ty> {
    Ok(match (left, right) {
        (Ty::Unknown, other) | (other, Ty::Unknown) => other.clone(),
        (Ty::Any, _) | (_, Ty::Any) => Ty::Any,
        (left, right) if left == right => left.clone(),
        (Ty::Null, other) | (other, Ty::Null) => optional(other.clone()),
        (Ty::Optional(value), Ty::Optional(other)) => optional(join(value, other)?),
        (Ty::Optional(value), other) | (other, Ty::Optional(value)) => optional(join(value, other)?),
        (Ty::List(left), Ty::List(right)) => list(join(left, right)?),
        (Ty::Result(left), Ty::Result(right)) => Ty::Result(Box::new(join(left, right)?)),
        (Ty::Map(key, value), Ty::Map(other_key, other_value)) => {
            Ty::Map(Box::new(join(key, other_key)?), Box::new(join(value, other_value)?))
        }
        (Ty::Record(left), Ty::Record(right)) if left.len() == right.len() => {
            Ty::Record(left.iter().zip(right).map(|((name, left), (other, right))| {
                if name != other { return refuse("records with different fields"); }
                Ok((name.clone(), join(left, right)?))
            }).collect::<Emit<_>>()?)
        }
        (left, right) => return refuse(format!("a value that is {left:?} here and {right:?} there")),
    })
}

/// Whether a value of type `from` needs no check to be used as `want`. The checker has narrowed an optional.
fn fits(from: &Ty, want: &Ty) -> bool {
    match (from, want) {
        (Ty::Unknown, _) | (_, Ty::Any | Ty::Unknown) => true,
        (Ty::Null, Ty::Optional(_)) => true,
        (Ty::Optional(from), Ty::Optional(want)) => fits(from, want),
        (Ty::Optional(from), want) => fits(from, want),
        (from, Ty::Optional(want)) => fits(from, want),
        (Ty::List(from), Ty::List(want)) | (Ty::Result(from), Ty::Result(want)) => fits(from, want),
        (Ty::Map(key, value), Ty::Map(want_key, want_value)) => fits(key, want_key) && fits(value, want_value),
        (Ty::Record(from), Ty::Record(want)) => {
            want.iter().all(|(name, want)| from.iter().any(|(own, from)| own == name && fits(from, want)))
        }
        (from, want) => from == want,
    }
}

fn at(at: At) -> String { format!("At({}, {}, {})", at.0, at.1, at.2) }

fn children(expr: &Expr) -> Vec<&Expr> {
    match expr {
        Expr::List(items) => items.iter().collect(),
        Expr::Ok(value) | Expr::Err(value) | Expr::Try { value, .. } | Expr::Failure(value)
        | Expr::Checked { value, .. } | Expr::Require { value, .. } => vec![value],
        Expr::Field { base, .. } => vec![base],
        Expr::Binary { left, right, .. } | Expr::Fallback { left, right } => vec![left, right],
        Expr::Index { base, index, .. } => vec![base, index],
        Expr::If { branches, otherwise } => {
            branches.iter().flat_map(|(condition, value)| [condition, value]).chain([&**otherwise]).collect()
        }
        Expr::Record(fields) | Expr::Error { fields, .. } => fields.iter().map(|(_, value)| value).collect(),
        Expr::Method { receiver, args, .. } => std::iter::once(&**receiver).chain(args).collect(),
        Expr::Call { args, .. } => args.iter().collect(),
        Expr::Match { value, arms } => std::iter::once(&**value).chain(arms.iter().map(|(_, value)| value)).collect(),
        Expr::Format(parts) => parts.iter().filter_map(|part| match part {
            Part::Value(value, _) => Some(value),
            Part::Text(_) => None,
        }).collect(),
        Expr::Comprehension { value, clauses } => clauses.iter().map(|clause| match clause {
            Clause::For { iter, .. } => iter,
            Clause::If(condition) => condition,
        }).chain([&**value]).collect(),
        Expr::Null | Expr::Unit | Expr::Int(_) | Expr::Bool(_) | Expr::Str(_) | Expr::EmptyMap | Expr::Slot(_)
        | Expr::Block(_) | Expr::Refused(_) => Vec::new(),
    }
}

enum Node<'f> { Expr(&'f Expr), Stmt(&'f Stmt) }

fn walk_expr<'f>(expr: &'f Expr, visit: &mut dyn FnMut(Node<'f>)) {
    visit(Node::Expr(expr));
    if let Expr::Block(body) = expr { walk(body, visit); }
    for child in children(expr) { walk_expr(child, visit); }
}

/// Visits every statement and expression of a body, nested blocks included.
fn walk<'f>(body: &'f [Stmt], visit: &mut dyn FnMut(Node<'f>)) {
    for statement in body {
        visit(Node::Stmt(statement));
        match statement {
            Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Expr { value, .. }
            | Stmt::Value(value) | Stmt::Return(value) => walk_expr(value, visit),
            Stmt::Guard { value, otherwise, .. } => {
                walk_expr(value, visit);
                walk(otherwise, visit);
            }
            Stmt::Store { path, value, .. } => {
                for step in path { if let Step::Index(index) = step { walk_expr(index, visit); } }
                walk_expr(value, visit);
            }
            Stmt::If { branches, otherwise } => {
                for (condition, body) in branches {
                    walk_expr(condition, visit);
                    walk(body, visit);
                }
                walk(otherwise, visit);
            }
            Stmt::While { condition: value, body, .. } | Stmt::For { iter: value, body, .. } => {
                walk_expr(value, visit);
                walk(body, visit);
            }
            Stmt::Break | Stmt::Continue | Stmt::Refused(_) => {}
        }
    }
}

/// Whether evaluating the expression needs the runtime for itself: a call, a loop or a statement.
fn calls(expr: &Expr) -> bool {
    match expr {
        Expr::Call { .. } | Expr::Comprehension { .. } => true,
        Expr::Block(body) => !matches!(&body[..], [Stmt::Value(value)] if !calls(value)),
        _ => children(expr).into_iter().any(calls),
    }
}

fn writes(expr: &Expr) -> bool {
    let mut found = false;
    walk_expr(expr, &mut |node| found |= matches!(node, Node::Stmt(Stmt::Assign { .. } | Stmt::Store { .. })));
    found
}

/// Whether a statement of the body, nested ones included, writes the slot.
fn written(body: &[Stmt], slot: usize) -> bool {
    let mut found = false;
    walk(body, &mut |node| {
        found |= matches!(node, Node::Stmt(Stmt::Assign { slot: target, .. } | Stmt::Store { slot: target, .. }) if *target == slot);
    });
    found
}

/// The slots an expression reads, once for each time.
fn uses(expr: &Expr) -> Vec<usize> {
    let mut slots = Vec::new();
    walk_expr(expr, &mut |node| if let Node::Expr(Expr::Slot(slot)) = node { slots.push(*slot); });
    slots
}

/// The slots that an expression reads in one place, which no loop repeats.
fn used_once(expr: &Expr) -> Vec<usize> {
    let all = uses(expr);
    let mut repeated = Vec::new();
    walk_expr(expr, &mut |node| match node {
        Node::Expr(loops @ Expr::Comprehension { .. }) => repeated.extend(uses(loops)),
        Node::Stmt(Stmt::For { body, .. } | Stmt::While { body, .. }) => {
            walk(body, &mut |node| if let Node::Expr(Expr::Slot(slot)) = node { repeated.push(*slot); });
        }
        _ => {}
    });
    let once = |slot: &usize| all.iter().filter(|other| *other == slot).count() == 1 && !repeated.contains(slot);
    all.iter().copied().filter(once).collect()
}

/// The loop items that the body never writes.
fn items(body: &[Stmt]) -> Vec<usize> {
    let mut items = Vec::new();
    walk(body, &mut |node| match node {
        Node::Stmt(Stmt::For { slot, .. }) => items.push(*slot),
        Node::Expr(Expr::Comprehension { clauses, .. }) => items.extend(clauses.iter().filter_map(|clause| match clause {
            Clause::For { slot, .. } => Some(*slot),
            Clause::If(_) => None,
        })),
        _ => {}
    });
    items.retain(|slot| !written(body, *slot));
    items
}

/// `!value`, which the IR writes as `if value { false } else { true }`.
fn negated(expr: &Expr) -> Option<&Expr> {
    match expr {
        Expr::If { branches, otherwise } if matches!(**otherwise, Expr::Bool(true)) => match &branches[..] {
            [(condition, Expr::Bool(false))] => Some(condition),
            _ => None,
        },
        _ => None,
    }
}

/// The Rust for a value that never changes, if the expression is one.
fn literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Int(value) => Some(format!("V::int({value}_i64)")),
        Expr::Bool(value) => Some(format!("V::bool({value})")),
        Expr::Str(value) => Some(format!("V::str({value:?})")),
        Expr::List(items) if !items.is_empty() => {
            Some(format!("V::list(vec![{}])", items.iter().map(literal).collect::<Option<Vec<_>>>()?.join(", ")))
        }
        _ => None,
    }
}

/// The part of a borrowed value that Rust code of the type uses.
fn part(ty: &Ty) -> &'static str {
    match ty {
        Ty::Int => ".int()",
        Ty::Bool => ".bool()",
        Ty::Str => ".text()",
        _ => "",
    }
}

fn boxed(ty: &Ty) -> &'static str { if *ty == Ty::Int { "V::int" } else { "V::bool" } }

/// What a lookup finds: an integer, a borrowed value or an owned one.
#[derive(Clone, Copy)]
enum Found { Int, Borrowed, Owned }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldKind { Int, Bool, Value }

impl FieldKind {
    fn of(ty: &Ty) -> Option<Self> {
        match ty {
            Ty::Int => Some(Self::Int),
            Ty::Bool => Some(Self::Bool),
            Ty::Unknown | Ty::Other(_) | Ty::Unit | Ty::UInt | Ty::Result(_) => None,
            _ => Some(Self::Value),
        }
    }

    fn rust_type(self) -> &'static str {
        match self {
            Self::Int => "i64",
            Self::Bool => "bool",
            Self::Value => "V",
        }
    }

    fn want_ty(self) -> Ty {
        match self {
            Self::Int => Ty::Int,
            Self::Bool => Ty::Bool,
            Self::Value => Ty::Any,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StructLayout {
    shape: usize,
    fields: Vec<(String, FieldKind)>,
}

impl StructLayout {
    fn is_copy(&self) -> bool {
        self.fields.iter().all(|(_, k)| !matches!(k, FieldKind::Value))
    }
}

fn struct_fields(ty: &Ty) -> Option<Vec<(String, FieldKind)>> {
    let Ty::Record(fields) = ty else { return None };
    if fields.is_empty() { return None; }
    let mut layout = fields.iter()
        .map(|(name, fty)| Some((name.clone(), FieldKind::of(fty)?)))
        .collect::<Option<Vec<_>>>()?;
    layout.sort_by(|(left, _), (right, _)| left.cmp(right));
    Some(layout)
}

// Layout IDs describe only the Rust representation. The types must also
// agree, including the types hidden behind V, independently of field order.
fn exact_type(left: &Ty, right: &Ty) -> bool {
    match (left, right) {
        (Ty::Record(left), Ty::Record(right)) => left.len() == right.len()
            && left.iter().all(|(name, ty)| right.iter().any(|(other, rhs)| name == other && exact_type(ty, rhs))),
        (Ty::List(left), Ty::List(right))
        | (Ty::Optional(left), Ty::Optional(right))
        | (Ty::Result(left), Ty::Result(right)) => exact_type(left, right),
        (Ty::Map(lk, lv), Ty::Map(rk, rv)) => exact_type(lk, rk) && exact_type(lv, rv),
        _ => left == right,
    }
}

fn is_struct(ty: &Ty) -> bool { struct_fields(ty).is_some() }

#[derive(Default)]
struct Tables {
    shapes: Vec<Vec<String>>,
    structs: Vec<StructLayout>,
    constants: Vec<String>,
    checks: Vec<(usize, u32)>,
}

impl Tables {
    fn record_struct(&mut self, ty: &Ty) -> Option<usize> {
        let fields = struct_fields(ty)?;
        let names: Vec<String> = fields.iter().map(|(n, _)| n.clone()).collect();
        let shape = entry(&mut self.shapes, names);
        Some(entry(&mut self.structs, StructLayout { shape, fields }))
    }
}

fn entry<T: PartialEq>(table: &mut Vec<T>, value: T) -> usize {
    table.iter().position(|known| *known == value).unwrap_or_else(|| {
        table.push(value);
        table.len() - 1
    })
}

struct Translator<'f> {
    functions: &'f [Function],
    function: &'f Function,
    boxed_results: &'f [usize],
    whole_program: bool,
    slots: Vec<Ty>,
    /// The loop items that stay borrowed, because nothing writes them.
    items: Vec<usize>,
    /// The slots whose only remaining use is in the expression at hand.
    last: Vec<usize>,
    tables: &'f mut Tables,
}

impl Translator<'_> {
    fn callee(&self, index: &usize) -> Emit<&Function> {
        self.functions.get(*index).ok_or_else(|| format!("a call to function {index}"))
    }

    fn ty(&self, expr: &Expr) -> Emit<Ty> {
        Ok(match expr {
            Expr::Null => Ty::Null,
            Expr::Unit => Ty::Unit,
            Expr::Int(_) => Ty::Int,
            Expr::Bool(_) => Ty::Bool,
            Expr::Str(_) | Expr::Format(_) => Ty::Str,
            Expr::List(items) => {
                let mut item = Ty::Unknown;
                for value in items { item = join(&item, &self.ty(value)?)?; }
                list(item)
            }
            Expr::EmptyMap => Ty::Map(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
            Expr::Slot(slot) => self.slots[*slot].clone(),
            Expr::Binary { op, left, .. } => match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => self.ty(left)?,
                BinaryOp::And | BinaryOp::Or | BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le
                | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::In | BinaryOp::NotIn => Ty::Bool,
                other => return refuse(format!("operator {other:?}")),
            },
            Expr::If { branches, otherwise } => {
                let mut ty = self.ty(otherwise)?;
                for (_, value) in branches { ty = join(&ty, &self.ty(value)?)?; }
                ty
            }
            Expr::Fallback { left, right } => match self.ty(left)? {
                Ty::Result(value) | Ty::Optional(value) => join(&value, &self.ty(right)?)?,
                Ty::Any => Ty::Any,
                other => return refuse(format!("a fallback for {other:?}")),
            },
            Expr::Record(fields) => {
                let mut fields = fields.iter()
                    .map(|(name, value)| Ok((name.clone(), self.ty(value)?)))
                    .collect::<Emit<Vec<_>>>()?;
                fields.sort_by(|left, right| left.0.cmp(&right.0));
                Ty::Record(fields)
            }
            Expr::Index { base, .. } => match self.ty(base)? {
                Ty::List(item) => *item,
                Ty::Unknown => Ty::Unknown,
                other => return refuse(format!("an index into {other:?}")),
            },
            Expr::Field { base, name, .. } => match self.ty(base)? {
                Ty::Record(fields) => match fields.into_iter().find(|field| field.0 == *name) {
                    Some((_, ty)) => ty,
                    None => return refuse(format!("the undeclared field {name}")),
                },
                Ty::Unknown => Ty::Unknown,
                other => return refuse(format!("a field of {other:?}")),
            },
            Expr::Method { receiver, name, args, .. } => match (self.ty(receiver)?, name.as_str(), args.len()) {
                (Ty::Unknown, ..) => Ty::Unknown,
                (Ty::Str, "split", 1) => list(Ty::Str),
                (Ty::Str, "byte_len", 0) | (Ty::List(_), "len", 0) => Ty::Int,
                (Ty::Str, "starts_with" | "ends_with", 1) => Ty::Bool,
                (Ty::Str, "byte_slice", 2) | (Ty::Str, "lower", 0) => Ty::Str,
                (Ty::Str, "find", 1) => optional(Ty::Int),
                (Ty::List(value) | Ty::Map(_, value), "get", 1) => Ty::Result(value),
                (receiver, name, count) => return refuse(format!("method {name} with {count} arguments on {receiver:?}")),
            },
            Expr::Call { function, .. } => match &self.callee(function)?.returns {
                Returns::Plain(ty) => ty.clone(),
                Returns::Result(ty) => Ty::Result(Box::new(ty.clone())),
                Returns::Other(kind) => return refuse(format!("a call that returns {kind}")),
            },
            Expr::Match { arms, .. } => {
                let mut ty = Ty::Unknown;
                for (_, value) in arms { ty = join(&ty, &self.ty(value)?)?; }
                ty
            }
            Expr::Checked { check, .. } => match &check.ty {
                Ty::UInt => Ty::Int,
                ty if unsigned(ty) => return refuse("a check of a UInt inside another value"),
                ty => ty.clone(),
            },
            Expr::Ok(value) => Ty::Result(Box::new(self.ty(value)?)),
            Expr::Err(_) => Ty::Result(Box::new(Ty::Unknown)),
            Expr::Try { value, .. } => match self.ty(value)? {
                Ty::Result(value) => *value,
                other => return refuse(format!("`?` on {other:?}")),
            },
            Expr::Require { ty, .. } if unsigned(ty) => return refuse("a requirement of UInt"),
            Expr::Require { ty, .. } => Ty::Result(Box::new(ty.clone())),
            Expr::Comprehension { value, .. } => list(self.ty(value)?),
            Expr::Block(body) => match body.last() {
                Some(Stmt::Value(value)) => self.ty(value)?,
                Some(Stmt::Return(_) | Stmt::Break | Stmt::Continue) => Ty::Unknown,
                _ => Ty::Unit,
            },
            Expr::Error { .. } | Expr::Failure(_) => return refuse("an error outside Err"),
            Expr::Refused(construct) => return refuse(construct),
        })
    }

    fn learn(&mut self, slot: usize, ty: &Ty) -> Emit<bool> {
        let ty = if *ty == Ty::UInt { &Ty::Int } else { ty };
        if unsigned(ty) { return refuse("a UInt inside another value"); }
        let joined = join(&self.slots[slot], ty)?;
        let changed = joined != self.slots[slot];
        self.slots[slot] = joined;
        Ok(changed)
    }

    /// Learns what a binding of a value that may be missing holds.
    fn learn_present(&mut self, slot: usize, value: &Expr) -> Emit<bool> {
        match self.ty(value)? {
            Ty::Result(ty) | Ty::Optional(ty) => self.learn(slot, &ty),
            ty => self.learn(slot, &ty),
        }
    }

    fn infer_expr(&mut self, expr: &Expr) -> Emit<bool> {
        let mut changed = false;
        match expr {
            Expr::Block(body) => return self.infer(body),
            Expr::If { .. } | Expr::Match { .. } | Expr::Fallback { .. } | Expr::Checked { .. }
            | Expr::Ok(_) | Expr::Err(_) | Expr::Try { .. } => {}
            expr if children(expr).into_iter().any(writes) => return refuse("a write inside an operand"),
            _ => {}
        }
        if let Expr::Match { value, arms } = expr {
            changed |= self.infer_expr(value)?;
            for (pattern, _) in arms {
                match pattern {
                    Pattern::Bind(slot) if arms.len() > 1 => changed |= self.learn_present(*slot, value)?,
                    Pattern::Bind(slot) => {
                        let ty = self.ty(value)?;
                        changed |= self.learn(*slot, &ty)?;
                    }
                    Pattern::Refused(construct) => return refuse(construct),
                    Pattern::Any | Pattern::Is(_) => {}
                }
            }
        }
        if let Expr::Comprehension { clauses, .. } = expr {
            for clause in clauses {
                if let Clause::For { slot, iter, .. } = clause {
                    changed |= self.infer_expr(iter)?;
                    changed |= self.learn_item(*slot, iter)?;
                }
            }
        }
        for child in children(expr) { changed |= self.infer_expr(child)?; }
        Ok(changed)
    }

    fn learn_item(&mut self, slot: usize, iter: &Expr) -> Emit<bool> {
        match self.ty(iter)? {
            Ty::List(item) => self.learn(slot, &item),
            other => refuse(format!("a loop over {other:?}")),
        }
    }

    fn infer(&mut self, body: &[Stmt]) -> Emit<bool> {
        let mut changed = false;
        for statement in body {
            match statement {
                Stmt::Let { slot, value, ty } => {
                    changed |= self.infer_expr(value)?;
                    changed |= self.learn(*slot, ty)?;
                    let value = self.ty(value)?;
                    changed |= self.learn(*slot, &value)?;
                }
                Stmt::Guard { slot, value, otherwise } => {
                    changed |= self.infer_expr(value)?;
                    changed |= self.learn_present(*slot, value)?;
                    changed |= self.infer(otherwise)?;
                }
                Stmt::Assign { slot, value, .. } => {
                    changed |= self.infer_expr(value)?;
                    let value = self.ty(value)?;
                    changed |= self.learn(*slot, &value)?;
                }
                Stmt::Store { slot, path, value, .. } => {
                    changed |= self.infer_expr(value)?;
                    let value = Box::new(self.ty(value)?);
                    if let ([Step::Index(index)], ty) = (&path[..], self.slots[*slot].clone()) {
                        changed |= self.infer_expr(index)?;
                        changed |= match ty {
                            Ty::List(_) => self.learn(*slot, &Ty::List(value))?,
                            Ty::Map(..) => {
                                let key = Box::new(self.ty(index)?);
                                self.learn(*slot, &Ty::Map(key, value))?
                            }
                            _ => false,
                        };
                    }
                }
                Stmt::Expr { value, .. } | Stmt::Value(value) | Stmt::Return(value) => {
                    changed |= self.infer_expr(value)?;
                }
                Stmt::If { branches, otherwise } => {
                    for (condition, body) in branches {
                        changed |= self.infer_expr(condition)?;
                        changed |= self.infer(body)?;
                    }
                    changed |= self.infer(otherwise)?;
                }
                Stmt::While { condition, body, .. } => {
                    changed |= self.infer_expr(condition)?;
                    changed |= self.infer(body)?;
                }
                Stmt::For { slot, iter, body, .. } => {
                    changed |= self.infer_expr(iter)?;
                    changed |= self.learn_item(*slot, iter)?;
                    changed |= self.infer(body)?;
                }
                Stmt::Break | Stmt::Continue => {}
                Stmt::Refused(construct) => return refuse(construct),
            }
        }
        Ok(changed)
    }

    fn param(&self, slot: usize) -> bool { slot < self.function.params.len() }

    /// Whether the slot holds an R instead of a V (or native struct).
    fn reference(&self, slot: usize) -> bool {
        self.items.contains(&slot) || (self.param(slot) && !is_struct(&self.slots[slot]) && !scalar(&self.slots[slot]))
    }

    /// Whether the slot is a borrowed native struct parameter (`&Rec{id}`).
    fn struct_param(&self, slot: usize) -> bool {
        self.param(slot) && is_struct(&self.slots[slot])
    }

    /// Whether `expr` evaluates directly to a native struct value (not a loop-item `R<'_>`).
    fn expr_is_native_struct(&self, expr: &Expr) -> Emit<bool> {
        let ty = self.ty(expr)?;
        if !is_struct(&ty) {
            return Ok(false);
        }
        // A checked record type is width-compatible, not an exact physical shape.
        // Reads from boxed storage retain the original value (including unlisted fields).
        Ok(!matches!(expr, Expr::Slot(slot) if self.items.contains(slot))
            && !matches!(expr, Expr::Index { .. } | Expr::Field { .. }))
    }

    /// Direct field access `(expr.f{k}, kind)` when `base` has a native struct representation.
    fn struct_field_access(&mut self, base: &Expr, name: &str) -> Emit<Option<(String, FieldKind)>> {
        if !self.expr_is_native_struct(base)? {
            return Ok(None);
        }
        let record_ty = self.ty(base)?;
        let Some(id) = self.tables.record_struct(&record_ty) else { return Ok(None); };
        let layout = self.tables.structs[id].clone();
        let Some((idx, (_, kind))) = layout.fields.iter().enumerate().find(|(_, (n, _))| n == name) else {
            return refuse("an undeclared field");
        };
        let base_code = match base {
            Expr::Slot(slot) => format!("s{slot}"),
            _ => format!("({})", self.value(base, &record_ty)?),
        };
        Ok(Some((format!("{base_code}.f{idx}"), *kind)))
    }

    fn shape(&mut self, ty: &Ty) -> Emit<(usize, Vec<String>)> {
        let Ty::Record(fields) = ty else { return refuse(format!("a record shape of {ty:?}")) };
        let names: Vec<String> = fields.iter().map(|field| field.0.clone()).collect();
        Ok((entry(&mut self.tables.shapes, names.clone()), names))
    }

    fn constant(&mut self, expr: &Expr) -> Option<String> {
        literal(expr).map(|code| format!("image.constant{}", entry(&mut self.tables.constants, code)))
    }

    /// An operand of an operation that already borrows the runtime.
    fn operand(&mut self, expr: &Expr) -> Emit {
        if calls(expr) { return refuse("a call inside an operand"); }
        self.read(expr)
    }

    /// Whether borrowing the expression borrows something that outlives the statement.
    fn place(&self, expr: &Expr) -> Emit<bool> {
        Ok(match expr {
            Expr::Slot(_) | Expr::Str(_) => true,
            Expr::List(_) => literal(expr).is_some(),
            Expr::Index { base, .. } | Expr::Field { base, .. } => self.place(base)?,
            Expr::Checked { value, .. } => self.place(value)?,
            Expr::Fallback { left, right } => match &**left {
                Expr::Method { receiver, name, .. } if name == "get" => {
                    let ty = self.ty(right)?;
                    self.ty(left)? == Ty::Result(Box::new(ty)) && self.place(receiver)? && self.place(right)?
                }
                _ => false,
            },
            Expr::If { branches, otherwise } => {
                let ty = self.ty(expr)?;
                let mut places = self.place(otherwise)? && self.ty(otherwise)? == ty;
                for (_, value) in branches { places &= self.place(value)? && self.ty(value)? == ty; }
                places
            }
            Expr::Block(body) => match &body[..] {
                [Stmt::Value(value)] => self.place(value)?,
                _ => false,
            },
            _ => false,
        })
    }

    /// A place as an R, or as the Rust value that `part` takes from it.
    fn borrow_place(&mut self, expr: &Expr, part: &str) -> Emit {
        Ok(match expr {
            Expr::Str(value) if part == ".text()" => format!("{value:?}"),
            Expr::Str(_) | Expr::List(_) => {
                format!("{}.borrow(){part}", self.constant(expr).ok_or("a list that changes")?)
            }
            Expr::Slot(slot) if self.param(*slot) && self.slots[*slot] == Ty::Str => match part {
                ".text()" => format!("s{slot}"),
                _ => return refuse("a borrowed Str parameter"),
            },
            Expr::Slot(slot) if self.reference(*slot) => format!("s{slot}{part}"),
            Expr::Slot(slot) if part == ".text()" => format!("s{slot}.text()"),
            Expr::Slot(slot) => format!("s{slot}.borrow(){part}"),
            Expr::Index { base, index, at: span } => {
                format!("rt.list_at({}, {}, {})?{part}", self.operand(base)?, self.operand(index)?, at(*span))
            }
            Expr::Field { base, name, at: span } => {
                if let Some((access, kind)) = self.struct_field_access(base, name)? {
                    return Ok(match kind {
                        FieldKind::Int if part == ".int()" => access,
                        FieldKind::Bool if part == ".bool()" => access,
                        FieldKind::Int | FieldKind::Bool => return refuse("a borrowed unboxed record field"),
                        FieldKind::Value if part == ".text()" => format!("{access}.text()"),
                        FieldKind::Value => format!("{access}.borrow(){part}"),
                    });
                }
                let record = self.ty(base)?;
                let (shape, names) = self.shape(&record)?;
                let field = names.iter().position(|field| field == name).ok_or("an undeclared field")?;
                format!("image.shape{shape}.field({}, {field}, {}, rt)?{part}", self.operand(base)?, at(*span))
            }
            Expr::Checked { value, .. } => self.borrow_place(value, part)?,
            Expr::Fallback { left, right } => {
                let (lookup, _) = self.option(left)?;
                format!("match {lookup} {{ Some(value) => value{part}, None => {} }}", self.borrow_place(right, part)?)
            }
            Expr::If { branches, otherwise } => {
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.read(condition)?, self.borrow_place(value, part)?);
                }
                format!("({code}{{ {} }})", self.borrow_place(otherwise, part)?)
            }
            Expr::Block(body) => match &body[..] {
                [Stmt::Value(value)] => self.borrow_place(value, part)?,
                _ => return refuse("a borrowed block"),
            },
            _ => return refuse("a borrowed value"),
        })
    }

    /// An expression of type i64, bool, &str or R, whichever the value's type calls for.
    fn read(&mut self, expr: &Expr) -> Emit {
        let ty = self.ty(expr)?;
        if scalar(&ty) { return self.value(expr, &ty); }
        if !self.expr_is_native_struct(expr)? && self.place(expr)? { return self.borrow_place(expr, part(&ty)); }
        Ok(format!("({}).borrow(){}", self.value(expr, &Ty::Any)?, part(&ty)))
    }

    /// An expression of type R.
    fn whole(&mut self, expr: &Expr) -> Emit {
        let str_param = matches!(expr, Expr::Slot(slot) if self.param(*slot) && self.slots[*slot] == Ty::Str);
        if !scalar(&self.ty(expr)?) && !self.expr_is_native_struct(expr)? && self.place(expr)? && !str_param {
            return self.borrow_place(expr, "");
        }
        Ok(format!("({}).borrow()", self.value(expr, &Ty::Any)?))
    }

    /// An Option of what the expression finds, for a caller that replaces a failure.
    fn option(&mut self, expr: &Expr) -> Emit<(String, Found)> {
        if let Expr::Method { receiver, name, args, .. } = expr {
            match (self.ty(receiver)?, name.as_str(), &args[..]) {
                (Ty::List(_), "get", [index]) => {
                    return Ok((format!("{}.get({})", self.operand(receiver)?, self.operand(index)?), Found::Borrowed));
                }
                (Ty::Map(..), "get", [key]) => {
                    let lookup = match self.ty(key)? {
                        Ty::Str => "text_entry",
                        Ty::Int => "int_entry",
                        other => return refuse(format!("a map key of {other:?}")),
                    };
                    return Ok((format!("{}.{lookup}({})", self.operand(receiver)?, self.operand(key)?), Found::Borrowed));
                }
                (Ty::Str, "find", [needle]) => {
                    return Ok((format!("find({}, {})", self.operand(receiver)?, self.operand(needle)?), Found::Int));
                }
                _ => {}
            }
        }
        match self.ty(expr)? {
            Ty::Optional(_) | Ty::Any => Ok((format!("present({})", self.value(expr, &Ty::Any)?), Found::Owned)),
            other => refuse(format!("a fallback for {other:?}")),
        }
    }

    /// Rust that turns the `value` of a lookup into `want`.
    fn found(found: Found, ty: &Ty, want: &Ty) -> Emit {
        if !fits(ty, want) || scalar(want) && ty != want { return refuse(format!("a lookup of {ty:?} for {want:?}")); }
        if is_struct(want) {
            return refuse("a boxed lookup without exact native record provenance");
        }
        Ok(match (found, scalar(want)) {
            (Found::Int, true) => "value".into(),
            (Found::Int, false) => "V::int(value)".into(),
            (Found::Borrowed, true) => format!("value{}", part(want)),
            (Found::Borrowed, false) => "value.to_owned()".into(),
            (Found::Owned, true) => format!("value.borrow(){}", part(want)),
            (Found::Owned, false) => "value".into(),
        })
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, span: At) -> Emit {
        let (left_ty, right_ty) = (self.ty(left)?, self.ty(right)?);
        if matches!(op, BinaryOp::In | BinaryOp::NotIn) {
            let found = match (right, &right_ty) {
                (Expr::List(items), _) if left_ty == Ty::Str && literal(right).is_some() => {
                    let items: Vec<String> = items.iter().filter_map(|item| match item {
                        Expr::Str(value) => Some(format!("{value:?}")),
                        _ => None,
                    }).collect();
                    format!("matches!({}, {})", self.read(left)?, items.join(" | "))
                }
                (_, Ty::Str) if left_ty == Ty::Str => format!("text_in({}, {})", self.read(left)?, self.read(right)?),
                (_, Ty::List(item)) if left_ty == **item && (scalar(item) || **item == Ty::Str) => {
                    if calls(left) || calls(right) { return refuse("a call inside an operand"); }
                    format!("rt.member({}, {}, {})?", self.whole(left)?, self.read(right)?, at(span))
                }
                _ => return refuse(format!("membership of {left_ty:?} in {right_ty:?}")),
            };
            return Ok(if op == BinaryOp::In { found } else { format!("!{found}") });
        }
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne) && (left_ty == Ty::Null || right_ty == Ty::Null) {
            let (value, ty) = if left_ty == Ty::Null { (right, right_ty) } else { (left, left_ty) };
            if !matches!(ty, Ty::Any | Ty::Optional(_)) { return refuse(format!("a null test of {ty:?}")); }
            return Ok(format!("{}{}.is_null()", if op == BinaryOp::Eq { "" } else { "!" }, self.whole(value)?));
        }
        let symbol = match op {
            BinaryOp::And => "&&",
            BinaryOp::Or => "||",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::Add => "add",
            BinaryOp::Sub => "sub",
            BinaryOp::Mul => "mul",
            other => return refuse(format!("operator {other:?}")),
        };
        let covered = left_ty == right_ty && match op {
            BinaryOp::And | BinaryOp::Or => left_ty == Ty::Bool,
            BinaryOp::Eq | BinaryOp::Ne => scalar(&left_ty) || left_ty == Ty::Str,
            _ => left_ty == Ty::Int,
        };
        if !covered { return refuse(format!("operator {op:?} on {left_ty:?} and {right_ty:?}")); }
        let (left_code, right_code) = (self.read(left)?, self.read(right)?);
        Ok(match op {
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul if calls(left) || calls(right) => {
                format!("{{ let left = {left_code}; let right = {right_code}; rt.{symbol}(left, right, {})? }}", at(span))
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => format!("rt.{symbol}({left_code}, {right_code}, {})?", at(span)),
            _ => format!("({left_code} {symbol} {right_code})"),
        })
    }

    fn unsigned(&mut self, check: &Check, place: &str, value: String, span: At) -> String {
        format!("{{ let value = {value}; rt.unsigned(value, {place:?}, {:?}, {})? }}", check.name, at(span))
    }

    /// The statements of a block and then what `last` makes of its value.
    fn value_block(&mut self, body: &[Stmt], last: impl FnOnce(&mut Self, &Expr) -> Emit) -> Emit {
        Ok(match body.split_last() {
            Some((Stmt::Value(value), rest)) => {
                let code = self.block(rest)?;
                let mut own = used_once(value);
                own.retain(|own| rest.iter().any(|statement| matches!(statement, Stmt::Let { slot, .. } if slot == own)));
                let outer = self.last.len();
                self.last.extend(own);
                let value = last(self, value);
                self.last.truncate(outer);
                format!("{{ {code}{} }}", value?)
            }
            Some((Stmt::Return(_) | Stmt::Break | Stmt::Continue, _)) => format!("{{ {} }}", self.block(body)?),
            _ => return refuse("a block without a value"),
        })
    }

    /// An expression that a slot of type `want` can own: i64, bool, () or V.
    fn value(&mut self, expr: &Expr, want: &Ty) -> Emit {
        Ok(match expr {
            Expr::If { branches, otherwise } => {
                if let Some(value) = negated(expr) && *want == Ty::Bool { return Ok(format!("!({})", self.read(value)?)); }
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.read(condition)?, self.value(value, want)?);
                }
                format!("({code}{{ {} }})", self.value(otherwise, want)?)
            }
            Expr::Block(body) => self.value_block(body, |own, value| own.value(value, want))?,
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Bind(slot), arm)] => self.bound(*slot, value, arm, want)?,
                [(Pattern::Is(Expr::Null), missing), (Pattern::Bind(slot), arm)] => {
                    let ty = match self.ty(value)? {
                        Ty::Optional(ty) => ty,
                        Ty::Int | Ty::Bool | Ty::Str => return self.bound(*slot, value, arm, want),
                        _ => return refuse("a match for null on anything but an optional"),
                    };
                    let (lookup, found) = self.option(value)?;
                    let slot_ty = self.slots[*slot].clone();
                    let bound = Self::found(found, &ty, &slot_ty)?;
                    let (missing, arm) = (self.value(missing, want)?, self.value(arm, want)?);
                    format!("match {lookup} {{ None => {missing}, Some(value) => {{ let s{slot} = {bound}; {arm} }} }}")
                }
                _ => return refuse("a match on anything but a binding or null"),
            },
            Expr::Fallback { left, right } => {
                let right = self.value(right, want)?;
                match self.ty(left)? {
                    Ty::Result(_) if !matches!(**left, Expr::Method { .. }) => format!(
                        "match {} {{ Ok(value) => value, Err(Exit::Raised(_)) => {right}, Err(fault) => return Err(fault) }}",
                        self.attempt(left, want)?,
                    ),
                    Ty::Result(ty) | Ty::Optional(ty) => {
                        let (lookup, found) = self.option(left)?;
                        format!("match {lookup} {{ Some(value) => {}, None => {right} }}", Self::found(found, &ty, want)?)
                    }
                    ty => {
                        let (lookup, found) = self.option(left)?;
                        format!("match {lookup} {{ Some(value) => {}, None => {right} }}", Self::found(found, &ty, want)?)
                    }
                }
            }
            Expr::Checked { value, check, at: span } if check.ty == Ty::UInt => {
                if self.ty(value)? != Ty::Int { return refuse("a UInt that is not an Int"); }
                let value = self.value(value, &Ty::Int)?;
                let code = self.unsigned(check, "value", value, *span);
                self.converted(code, &Ty::Int, want)?
            }
            Expr::Checked { value, check, .. } => {
                let found = self.ty(value)?;
                if !fits(&found, &check.ty) { return refuse(format!("a check that {found:?} is {:?}", check.ty)); }
                self.value(value, want)?
            }
            Expr::Try { value, at: span } => self.propagated(value, want, *span)?,
            _ => {
                let ty = self.ty(expr)?;
                if is_struct(&ty) && !self.expr_is_native_struct(expr)? {
                    if is_struct(want) || !fits(&ty, want) {
                        return refuse("a boxed value without exact native record provenance");
                    }
                    return Ok(format!("{}.to_owned()", self.borrow_place(expr, "")?));
                }
                let code = if scalar(&ty) { self.scalar(expr)? } else { self.owned(expr)? };
                self.converted(code, &ty, want)?
            }
        })
    }

    /// An arm that always runs, with its binding.
    fn bound(&mut self, slot: usize, value: &Expr, arm: &Expr, want: &Ty) -> Emit {
        let ty = self.slots[slot].clone();
        Ok(format!("{{ let s{slot} = {}; {} }}", self.value(value, &ty)?, self.value(arm, want)?))
    }

    fn converted(&mut self, code: String, ty: &Ty, want: &Ty) -> Emit {
        if !fits(ty, want) || (*ty == Ty::Unit) != (*want == Ty::Unit) { return refuse(format!("{ty:?} as {want:?}")); }
        let from_s = self.tables.record_struct(ty);
        let want_s = self.tables.record_struct(want);
        match (from_s, want_s) {
            (Some(a), Some(b)) if a == b && exact_type(ty, want) => return Ok(code),
            // A width-compatible annotation may preserve additional fields. Do not
            // project them away or fabricate an exact layout at a dynamic boundary.
            (Some(_), Some(_)) => return refuse("a non-identical native record type conversion"),
            (Some(_), None) => return Ok(format!("({code}).into_v(image)")),
            (None, Some(_)) => return refuse("a boxed value without exact native record provenance"),
            (None, None) => {}
        }
        Ok(match (scalar(ty), scalar(want)) {
            (true, false) => format!("{}({code})", boxed(ty)),
            (false, true) => format!("({code}).borrow(){}", part(want)),
            _ => code,
        })
    }

    fn scalar(&mut self, expr: &Expr) -> Emit {
        let ty = self.ty(expr)?;
        Ok(match expr {
            Expr::Int(value) => format!("({value}_i64)"),
            Expr::Bool(value) => value.to_string(),
            Expr::Slot(slot) => format!("s{slot}"),
            Expr::Field { base, name, .. } => {
                if let Some((access, FieldKind::Int | FieldKind::Bool)) = self.struct_field_access(base, name)? {
                    return Ok(access);
                }
                self.borrow_place(expr, part(&ty))?
            }
            Expr::Index { .. } => self.borrow_place(expr, part(&ty))?,
            Expr::Binary { op, left, right, at: span } => self.binary(*op, left, right, *span)?,
            Expr::Method { receiver, name, args, .. } => match (name.as_str(), &args[..]) {
                ("len", []) => format!("{}.count()", self.read(receiver)?),
                ("byte_len", []) => format!("({}.len() as i64)", self.read(receiver)?),
                ("starts_with" | "ends_with", [needle]) => format!("{}.{name}({})", self.read(receiver)?, self.read(needle)?),
                _ => return refuse(format!("method {name}")),
            },
            Expr::Call { function, args, at: span } => format!("{}?", self.call(function, args, *span)?),
            _ => return refuse(format!("a computed {ty:?}")),
        })
    }

    fn items(&mut self, items: &[Expr]) -> Emit<Vec<String>> {
        items.iter().map(|item| self.value(item, &Ty::Any)).collect()
    }

    /// Construct the boxed shape directly, retaining source field evaluation order.
    fn boxed_record(&mut self, fields: &[(String, Expr)], ty: &Ty) -> Emit {
        let (shape, names) = self.shape(ty)?;
        let mut code = String::from("{ ");
        for (field, (_, value)) in fields.iter().enumerate() {
            let _ = write!(code, "let f{field} = {}; ", self.value(value, &Ty::Any)?);
        }
        let sorted: Vec<String> = names.iter()
            .filter_map(|name| fields.iter().position(|field| field.0 == *name))
            .map(|field| format!("f{field}"))
            .collect();
        Ok(format!("{code}image.shape{shape}.record([{}]) }}", sorted.join(", ")))
    }

    /// An expression of type V, Rec{id}, or () for Unit.
    fn owned(&mut self, expr: &Expr) -> Emit {
        let ty = self.ty(expr)?;
        Ok(match expr {
            Expr::Null => "V::null()".into(),
            Expr::Unit => "()".into(),
            Expr::Slot(slot) if self.param(*slot) && ty == Ty::Str => format!("V::str(s{slot})"),
            Expr::Slot(slot) if self.struct_param(*slot) => format!("(*s{slot}).clone()"),
            Expr::Slot(slot) if self.reference(*slot) => format!("s{slot}.to_owned()"),
            Expr::Slot(slot) if self.last.contains(slot) => format!("s{slot}"),
            Expr::Slot(slot) => format!("s{slot}.clone()"),
            Expr::List(items) if items.is_empty() => "V::empty_list()".into(),
            Expr::Str(_) | Expr::List(_) => match (self.constant(expr), expr) {
                (Some(constant), _) => format!("{constant}.clone()"),
                (None, Expr::List(items)) => format!("V::list(vec![{}])", self.items(items)?.join(", ")),
                _ => return refuse("a text that changes"),
            },
            Expr::EmptyMap => "V::empty_map()".into(),
            Expr::Field { .. } | Expr::Index { .. } => format!("{}.to_owned()", self.borrow_place(expr, "")?),
            Expr::Record(fields) => {
                if let Some(id) = self.tables.record_struct(&ty) {
                    let layout = self.tables.structs[id].clone();
                    let mut code = String::from("{ ");
                    for (field, (fname, value)) in fields.iter().enumerate() {
                        let kind = layout.fields.iter()
                            .find_map(|(n, k)| (n == fname).then_some(*k))
                            .ok_or("an undeclared field")?;
                        let want_ty = kind.want_ty();
                        let _ = write!(code, "let f{field} = {}; ", self.value(value, &want_ty)?);
                    }
                    let inits: Vec<String> = layout.fields.iter().enumerate()
                        .filter_map(|(di, (name, _))| {
                            fields.iter().position(|f| f.0 == *name).map(|si| format!("f{di}: f{si}"))
                        })
                        .collect();
                    format!("{code}Rec{id} {{ {} }} }}", inits.join(", "))
                } else {
                    self.boxed_record(fields, &ty)?
                }
            }
            Expr::Format(parts) => {
                let mut code = String::from("{ let mut text = String::new(); ");
                for part in parts {
                    let _ = match part {
                        Part::Text(text) => write!(code, "text.push_str({text:?}); "),
                        Part::Value(value, _) if self.ty(value)? == Ty::Str => {
                            write!(code, "text.push_str({}); ", self.read(value)?)
                        }
                        Part::Value(value, span) => {
                            write!(code, "let part = {}; rt.show(&mut text, &part, {})?; ", self.value(value, &Ty::Any)?, at(*span))
                        }
                    };
                }
                format!("{code}V::string(text) }}")
            }
            Expr::Comprehension { value, clauses } => {
                let mut code = String::from("{ let mut items = Vec::new(); ");
                for clause in clauses {
                    match clause {
                        Clause::For { slot, iter, at: span } => code.push_str(&self.loop_head(*slot, iter, &[], *span)?),
                        Clause::If(condition) => { let _ = write!(code, "if {} {{ ", self.read(condition)?); }
                    }
                }
                let _ = write!(code, "let item = {}; items.push(item); ", self.value(value, &Ty::Any)?);
                for clause in clauses { code.push_str(if matches!(clause, Clause::For { .. }) { "} } " } else { "} " }); }
                format!("{code}V::list(items) }}")
            }
            Expr::Method { receiver, name, args, at: span } => match (name.as_str(), &args[..]) {
                ("split", [separator]) => format!("rt.split({}, {})", self.operand(receiver)?, self.operand(separator)?),
                ("byte_slice", [offset, length]) => {
                    let (receiver, offset) = (self.operand(receiver)?, self.operand(offset)?);
                    format!("rt.byte_slice({receiver}, {offset}, {}, {})?", self.operand(length)?, at(*span))
                }
                ("lower", []) => format!("rt.lower({}, {})?", self.operand(receiver)?, at(*span)),
                _ => return refuse(format!("method {name}")),
            },
            Expr::Call { .. } if self.whole_program && matches!(ty, Ty::Result(_)) => {
                return refuse("a returned Result stored as a value needs the ordinary traceback state");
            }
            Expr::Call { .. } if matches!(ty, Ty::Result(_)) => format!("settle({})?", self.attempt(expr, &Ty::Any)?),
            Expr::Ok(_) | Expr::Err(_) | Expr::Require { .. } => format!("settle({})?", self.attempt(expr, &Ty::Any)?),
            Expr::Call { function, args, at: span } => format!("{}?", self.call(function, args, *span)?),
            _ => return refuse(format!("an owned {ty:?}")),
        })
    }

    /// An expression of type Result<want, Exit>: what a Result holds, before anything decides about its error.
    fn attempt(&mut self, expr: &Expr, want: &Ty) -> Emit {
        let rust = rust_type(want, false, self.tables);
        Ok(match expr {
            Expr::Ok(value) => format!("Ok::<{rust}, Exit>({})", self.value(value, want)?),
            Expr::Err(error) => format!("Err::<{rust}, Exit>({})", self.raised(error)?),
            Expr::If { branches, otherwise } => {
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.read(condition)?, self.attempt(value, want)?);
                }
                format!("({code}{{ {} }})", self.attempt(otherwise, want)?)
            }
            Expr::Block(body) => self.value_block(body, |own, value| own.attempt(value, want))?,
            Expr::Checked { value, check, .. } if !unsigned(&check.ty) => self.attempt(value, want)?,
            _ => {
                let Ty::Result(ty) = self.ty(expr)? else { return refuse("an error of a value that has none") };
                let code = match expr {
                    Expr::Call { function, args, at: span } => {
                        let code = self.call(function, args, *span)?;
                        if !fits(&ty, want) { return refuse(format!("{ty:?} as {want:?}")); }
                        if self.boxed_results.contains(function) {
                            // Selection proves that this call is immediately used as a
                            // boxed comprehension item, not as a concrete record.
                            if *want != Ty::Any { return refuse("a boxed-only call used as a concrete result"); }
                            return Ok(code);
                        }
                        let from_s = self.tables.record_struct(&ty);
                        let want_s = self.tables.record_struct(want);
                        return Ok(match (from_s, want_s) {
                            (Some(a), Some(b)) if a == b && exact_type(&ty, want) => code,
                            (Some(_), None) => format!("{code}.map(|v| v.into_v(image))"),
                            (Some(_), Some(_)) => return refuse("a non-identical native record result conversion"),
                            (None, Some(_)) => return refuse("a boxed result without exact native record provenance"),
                            (None, None) if scalar(&ty) == scalar(want) => code,
                            (None, None) if scalar(&ty) => format!("{code}.map({})", boxed(&ty)),
                            (None, None) => format!("{code}.map(|value| value.borrow(){})", part(want)),
                        });
                    }
                    Expr::Require { value, id, at: span, .. } => {
                        let check = entry(&mut self.tables.checks, (self.function.index, *id));
                        format!("{{ let value = {}; rt.require(value, &image.check{check}, {}) }}", self.value(value, &Ty::Any)?, at(*span))
                    }
                    Expr::Method { name, .. } => return refuse(format!("the error of {name}")),
                    _ => format!("unwrap({})", self.owned(expr)?),
                };
                if !fits(&ty, want) || *want == Ty::Unit { return refuse(format!("{ty:?} as {want:?}")); }
                if is_struct(want) {
                    return refuse("a boxed result without exact native record provenance");
                } else if scalar(want) {
                    format!("{code}.map(|value| value.borrow(){})", part(want))
                } else {
                    code
                }
            }
        })
    }

    /// The value of a Result, whose error leaves the function at `span`.
    fn propagated(&mut self, value: &Expr, want: &Ty, span: At) -> Emit {
        if !matches!(self.function.returns, Returns::Result(_)) { return refuse("an error that leaves a function without a Result"); }
        let value = self.attempt(value, want)?;
        Ok(format!("match {value} {{ Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, {})) }}", at(span)))
    }

    fn call(&mut self, function: &usize, args: &[Expr], span: At) -> Emit {
        let callee = self.callee(function)?;
        let left = match callee.returns {
            Returns::Result(_) => format!(".map_err(|exit| rt.left(exit, {function:?}, {}))", at(span)),
            _ => String::new(),
        };
        let params = callee.params.clone();
        if params.len() != args.len() { return refuse(format!("a call to {function} with defaults")); }
        let mut code = String::from("{ ");
        let mut names = String::new();
        for (index, (arg, param)) in args.iter().zip(&params).enumerate() {
            let ty = self.ty(arg)?;
            if !fits(&ty, param) { return refuse(format!("an argument {ty:?} for a parameter {param:?}")); }
            let whole = !matches!(param, Ty::Str) && ty == Ty::Str;
            if is_struct(param) {
                if let Expr::Slot(slot) = arg && exact_type(&self.slots[*slot], param) && !self.items.contains(slot) {
                    // Evaluate the record argument before later arguments that can
                    // write a local. A borrowed local here would delay the snapshot
                    // (or create an invalid Rust borrow across that write).
                    if args[index + 1..].iter().any(writes) {
                        let snapshot = if self.struct_param(*slot) { format!("(*s{slot}).clone()") } else { format!("s{slot}.clone()") };
                        let _ = write!(code, "let a{index} = {snapshot}; ");
                        let _ = write!(names, ", &a{index}");
                    } else {
                        let arg_ref = if self.struct_param(*slot) { format!("s{slot}") } else { format!("&s{slot}") };
                        let _ = write!(code, "let a{index} = {arg_ref}; ");
                        let _ = write!(names, ", a{index}");
                    }
                } else {
                    let val = self.value(arg, param)?;
                    let _ = write!(code, "let a{index} = {val}; ");
                    let _ = write!(names, ", &a{index}");
                }
                continue;
            }
            let (value, part) = if scalar(param) {
                (self.value(arg, param)?, "")
            } else if !scalar(&ty) && !self.expr_is_native_struct(arg)? && !whole && self.place(arg)? {
                (self.borrow_place(arg, part(param))?, "")
            } else {
                (self.value(arg, param)?, if *param == Ty::Str { ".text()" } else { ".borrow()" })
            };
            let _ = write!(code, "let a{index} = {value}; ");
            let _ = write!(names, ", a{index}{part}");
        }
        Ok(format!("{code}xsh_{function}(rt, image{names}){left} }}"))
    }

    /// The Exit that returning an Err stands for.
    fn raised(&mut self, expr: &Expr) -> Emit {
        match expr {
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Bind(slot), arm)] => {
                    let ty = self.slots[*slot].clone();
                    Ok(format!("{{ let s{slot} = {}; {} }}", self.value(value, &ty)?, self.raised(arm)?))
                }
                _ => refuse("an error chosen by a match"),
            },
            Expr::Failure(message) => {
                if self.ty(message)? != Ty::Str { return refuse("a failure without a text"); }
                Ok(format!("failure({})", self.read(message)?))
            }
            Expr::Error { family, identity, variant, fields } => {
                let fields = fields.iter()
                    .map(|(name, value)| Ok(format!("({name:?}, {})", self.value(value, &Ty::Any)?)))
                    .collect::<Emit<Vec<_>>>()?;
                Ok(format!("raise({family:?}, {identity:?}, {variant:?}, vec![{}])", fields.join(", ")))
            }
            _ => refuse("an error that is not a constructor"),
        }
    }

    fn block(&mut self, body: &[Stmt]) -> Emit {
        let mut code = String::new();
        for statement in body {
            code.push_str(&self.statement(statement)?);
            code.push('\n');
        }
        Ok(code)
    }

    /// The start of a loop that binds each item of a list. Two braces close it.
    fn loop_head(&mut self, slot: usize, iter: &Expr, body: &[Stmt], span: At) -> Emit {
        let Ty::List(item) = self.ty(iter)? else { return refuse("a loop over anything but a list") };
        let slot_ty = self.slots[slot].clone();
        let value = match self.items.contains(&slot) && !scalar(&slot_ty) {
            true if *item == slot_ty => "value".into(),
            _ => Self::found(Found::Borrowed, &item, &slot_ty)?,
        };
        let (list, borrow) = match self.place(iter)? && !uses(iter).into_iter().any(|slot| written(body, slot)) {
            true => (self.borrow_place(iter, "")?, ""),
            false => (self.value(iter, &Ty::List(item))?, ".borrow()"),
        };
        Ok(format!(
            "{{ let list = {list}; let mut position = 0; while let Some(value) = list{borrow}.get(position) {{ rt.poll({})?; position += 1; let mut s{slot} = {value}; ",
            at(span),
        ))
    }

    fn statement(&mut self, statement: &Stmt) -> Emit {
        Ok(match statement {
            Stmt::Let { slot, value, .. } => {
                let ty = self.slots[*slot].clone();
                if ty == Ty::Unit { return refuse("a slot of Unit"); }
                format!("let mut s{slot} = {};", self.value(value, &ty)?)
            }
            Stmt::Guard { slot, value, otherwise } => {
                let ty = self.slots[*slot].clone();
                let otherwise = self.block(otherwise)?;
                let otherwise = format!("{{ {otherwise} unreachable!(\"a guard body that ends\") }}");
                match self.ty(value)? {
                    Ty::Result(_) if !matches!(value, Expr::Method { .. }) => format!(
                        "let mut s{slot} = match {} {{ Ok(value) => value, Err(Exit::Raised(_)) => {otherwise}, Err(fault) => return Err(fault) }};",
                        self.attempt(value, &ty)?,
                    ),
                    Ty::Result(found) | Ty::Optional(found) => {
                        let (lookup, kind) = self.option(value)?;
                        format!("let mut s{slot} = match {lookup} {{ Some(value) => {}, None => {otherwise} }};", Self::found(kind, &found, &ty)?)
                    }
                    other => return refuse(format!("a guard on {other:?}")),
                }
            }
            Stmt::Assign { slot, op, value, check, at: span } => {
                if self.param(*slot) { return refuse("an assignment to a parameter"); }
                let ty = self.slots[*slot].clone();
                let code = match (op, &ty, value) {
                    (AssignOp::Set, ..) => self.value(value, &ty)?,
                    (AssignOp::Add | AssignOp::Sub, Ty::Int, _) => {
                        let name = if *op == AssignOp::Add { "add" } else { "sub" };
                        format!("{{ let value = {}; rt.{name}(s{slot}, value, {})? }}", self.value(value, &Ty::Int)?, at(*span))
                    }
                    (AssignOp::Add, Ty::List(_), Expr::List(items)) if items.len() == 1 && check.is_none() => {
                        return Ok(format!("{{ let item = {}; rt.list_push(&mut s{slot}, item); }}", self.value(&items[0], &Ty::Any)?));
                    }
                    (op, ty, _) => return refuse(format!("assignment {op:?} to {ty:?}")),
                };
                let code = match check {
                    None => code,
                    Some(check) if check.ty == Ty::UInt && ty == Ty::Int => self.unsigned(check, "assignment", code, *span),
                    Some(check) if !unsigned(&check.ty) && fits(&self.ty(value)?, &check.ty) => code,
                    Some(_) => return refuse("a checked assignment"),
                };
                format!("s{slot} = {code};")
            }
            Stmt::Store { slot, path, op: AssignOp::Set, value, check: None, at: span } => {
                let index = match &path[..] {
                    [Step::Index(index)] => index,
                    [Step::Refused(construct), ..] => return refuse(construct),
                    _ => return refuse("a store through a path"),
                };
                if self.param(*slot) || self.ty(index)? != Ty::Int { return refuse("a store under a key that is not Int"); }
                let (key, value) = (self.value(index, &Ty::Int)?, self.value(value, &Ty::Any)?);
                let store = match self.slots[*slot] {
                    Ty::List(_) => format!("rt.list_store(&mut s{slot}, key, value, {})?", at(*span)),
                    Ty::Map(..) => format!("rt.int_map_store(&mut s{slot}, key, value)"),
                    _ => return refuse("a store into anything but a list or a map"),
                };
                format!("{{ let key = {key}; let value = {value}; {store}; }}")
            }
            Stmt::Store { .. } => return refuse("a checked or compound store"),
            Stmt::Expr { value: Expr::Block(body), .. } => format!("{{ {} }}", self.block(body)?),
            Stmt::Expr { value, at: span } => match self.ty(value)? {
                Ty::Result(ty) => {
                    format!("{};", self.propagated(value, if *ty == Ty::Unknown { &Ty::Any } else { &ty }, *span)?)
                }
                ty => format!("let _ = {};", self.value(value, &ty)?),
            },
            Stmt::If { branches, otherwise } => {
                let mut code = String::new();
                for (index, (condition, body)) in branches.iter().enumerate() {
                    let _ = write!(code, "{}if {} {{ {} }}", if index == 0 { "" } else { " else " }, self.read(condition)?, self.block(body)?);
                }
                if !otherwise.is_empty() { let _ = write!(code, " else {{ {} }}", self.block(otherwise)?); }
                code
            }
            Stmt::While { condition, body, at: span } => {
                format!("while {} {{ rt.poll({})?; {} }}", self.read(condition)?, at(*span), self.block(body)?)
            }
            Stmt::For { slot, iter: Expr::List(items), body, at: span } if self.slots[*slot] == Ty::Int && !items.is_empty() => {
                let items = items.iter().map(|item| self.value(item, &Ty::Int)).collect::<Emit<Vec<_>>>()?;
                format!("for mut s{slot} in [{}] {{ rt.poll({})?; {} }}", items.join(", "), at(*span), self.block(body)?)
            }
            Stmt::For { slot, iter, body, at: span } => {
                format!("{}{} }} }}", self.loop_head(*slot, iter, body, *span)?, self.block(body)?)
            }
            Stmt::Return(value) => {
                let outer = std::mem::replace(&mut self.last, used_once(value));
                let code = self.returned(value);
                self.last = outer;
                code?
            }
            Stmt::Break => "break;".into(),
            Stmt::Continue => "continue;".into(),
            Stmt::Value(_) => return refuse("a value that is not the last statement of a block"),
            Stmt::Refused(construct) => return refuse(construct),
        })
    }

    fn returned(&mut self, value: &Expr) -> Emit {
        if self.boxed_results.contains(&self.function.index) {
            let Returns::Result(want) = &self.function.returns else { return refuse("a boxed-only non-Result return"); };
            if let Expr::Ok(record) = value && let Expr::Record(fields) = &**record {
                let ty = self.ty(record)?;
                if !exact_type(&ty, want) { return refuse("a non-identical native record result conversion"); }
                return Ok(format!("return Ok::<V, Exit>({});", self.boxed_record(fields, &ty)?));
            }
            if let Expr::Err(_) = value {
                return Ok(format!("return {};", self.attempt(value, &Ty::Any)?));
            }
            return refuse("a non-constructor boxed-only return");
        }
        Ok(match (self.ty(value)?, &self.function.returns) {
            (Ty::Result(_), Returns::Result(want)) => {
                let want = want.clone();
                format!("return {};", self.attempt(value, &want)?)
            }
            (Ty::Any, Returns::Result(want)) if *want != Ty::Any => return refuse("a returned value that may be a Result"),
            (_, Returns::Plain(want) | Returns::Result(want)) => {
                let want = want.clone();
                format!("return Ok({});", self.value(value, &want)?)
            }
            (_, Returns::Other(kind)) => return refuse(format!("a function that returns {kind}")),
        })
    }
}

fn rust_type(ty: &Ty, param: bool, tables: &mut Tables) -> String {
    match ty {
        Ty::Int => "i64".into(),
        Ty::Bool => "bool".into(),
        Ty::Unit => "()".into(),
        _ if let Some(id) = tables.record_struct(ty) => {
            if param { format!("&Rec{id}") } else { format!("Rec{id}") }
        }
        Ty::Str if param => "&str".into(),
        _ if param => "R<'_>".into(),
        _ => "V".into(),
    }
}

fn recursive(functions: &[Function], function: &Function) -> bool {
    let mut pending = function.calls.clone();
    let mut seen = vec![false; functions.len()];
    while let Some(index) = pending.pop() {
        if index == function.index { return true; }
        if let Some(visited) = seen.get_mut(index) && !std::mem::replace(visited, true) {
            pending.extend(&functions[index].calls);
        }
    }
    false
}

/// A fallible record helper may return V directly when all known call sites
/// immediately put its successful result in a boxed list. No indirect or
/// mixed-use call is admitted, and externally invoked roots keep their ABI.
fn boxed_results(functions: &[Function], roots: &[usize]) -> Vec<usize> {
    let mut totals = vec![(0_usize, 0_usize); functions.len()];
    for own in functions {
        walk(&own.body, &mut |node| match node {
            Node::Expr(Expr::Call { function, .. }) => {
                if let Some(total) = totals.get_mut(*function) { total.0 += 1; }
            }
            Node::Expr(Expr::Comprehension { value, .. }) => {
                if let Expr::Try { value, .. } = &**value
                    && let Expr::Call { function, .. } = &**value
                    && let Some(total) = totals.get_mut(*function) {
                    total.1 += 1;
                }
            }
            _ => {}
        });
    }
    functions.iter().zip(totals).filter_map(|(own, (all, boxed))| {
        if all == 0 || all != boxed || roots.contains(&own.index)
            || !matches!(&own.returns, Returns::Result(ty) if is_struct(ty)) {
            return None;
        }
        // This is a representation choice only for exact direct constructors;
        // the regular translator still rejects all unsupported body constructs.
        let mut success = false;
        let mut eligible = true;
        walk(&own.body, &mut |node| {
            if let Node::Stmt(Stmt::Return(value)) = node {
                match value {
                    Expr::Ok(value) if matches!(&**value, Expr::Record(_)) => success = true,
                    Expr::Err(_) => {},
                    _ => eligible = false,
                }
            }
        });
        (eligible && success).then_some(own.index)
    }).collect()
}

fn function(functions: &[Function], function: &Function, boxed_results: &[usize], whole_program: bool, tables: &mut Tables) -> Emit {
    if recursive(functions, function) { return refuse("recursion"); }
    let mut captured = None;
    walk(&function.body, &mut |node| {
        if let Node::Expr(Expr::Slot(slot)) | Node::Stmt(Stmt::Assign { slot, .. } | Stmt::Store { slot, .. }) = node {
            captured = captured.or(function.captured.iter().find(|capture| capture.0 == *slot));
        }
    });
    if let Some((_, name)) = captured { return refuse(format!("the captured variable {name}")); }
    let returned = match &function.returns {
        Returns::Plain(ty) | Returns::Result(ty) if unsigned(ty) => return refuse("a UInt result"),
        Returns::Plain(ty) | Returns::Result(ty) => ty,
        Returns::Other(kind) => return refuse(format!("a function that returns {kind}")),
    };
    if let Some(ty) = function.params.iter().find(|ty| unsigned(ty) || matches!(ty, Ty::Unit | Ty::Other(_))) {
        return refuse(format!("a parameter of {ty:?}"));
    }
    let mut slots = vec![Ty::Unknown; function.slots];
    slots[..function.params.len()].clone_from_slice(&function.params);
    let mut translator = Translator { functions, function, boxed_results, whole_program, slots, items: items(&function.body), last: Vec::new(), tables };
    while translator.infer(&function.body)? {}
    let body = translator.block(&function.body)?;
    let params: String = function.params.iter().enumerate()
        .map(|(slot, ty)| format!(", s{slot}: {}", rust_type(ty, true, translator.tables)))
        .collect();
    let ret_ty = if boxed_results.contains(&function.index) { "V".into() } else { rust_type(returned, false, translator.tables) };
    let end = match (function.body.last(), returned) {
        (Some(Stmt::Return(_)), _) => "",
        (_, Ty::Unit) => "Ok(())\n",
        _ => "unreachable!(\"a body without a value\")\n",
    };
    Ok(format!(
        "\npub fn xsh_{}(rt: &mut Runtime<'_>, image: &Image{params}) -> Result<{ret_ty}, Exit> {{\n{body}{end}}}\n",
        function.index,
    ))
}

/// The experimental named roots must be unique. The translator and its
/// generated calls always identify their target by verified program index.
fn named(functions: &[Function], name: &str) -> Emit<usize> {
    let mut found = functions.iter().filter(|function| function.name == name);
    match (found.next(), found.next()) {
        (Some(function), None) => Ok(function.index),
        (None, _) => refuse(format!("no function {name}")),
        _ => refuse(format!("ambiguous function {name}")),
    }
}

fn reachable(functions: &[Function], roots: &[usize]) -> Vec<usize> {
    let mut pending = roots.to_vec();
    let mut seen = vec![false; functions.len()];
    while let Some(index) = pending.pop() {
        if let Some(visited) = seen.get_mut(index) && !std::mem::replace(visited, true) {
            pending.extend(&functions[index].calls);
        }
    }
    seen.into_iter().enumerate().filter_map(|(index, used)| used.then_some(index)).collect()
}

/// The Rust module for the functions, with a table of cases taking an Int and a Str.
pub fn translate(functions: &[Function], roots: &[String], cases: &[String]) -> Emit {
    let indices = roots.iter().map(|name| named(functions, name)).collect::<Emit<Vec<_>>>()?;
    let selected = reachable(functions, &indices);
    let mut tables = Tables::default();
    let mut code = String::new();
    let boxed_results = boxed_results(functions, &indices);
    for index in selected {
        let own = &functions[index];
        let rendered = function(functions, own, &boxed_results, false, &mut tables)
            .map_err(|construct| format!("{}: not covered: {construct}", own.name))?;
        code.push_str(&rendered);
    }
    for index in &indices {
        let name = &functions[*index].name;
        let _ = writeln!(code, "pub use xsh_{index} as xsh_{name};");
    }
    if !cases.is_empty() { code.push_str("\npub const CASES: &[Case<Image>] = &[\n"); }
    for name in cases {
        let case = &functions[named(functions, name)?];
        let (Returns::Plain(ty) | Returns::Result(ty)) = &case.returns else { return refuse("a case without a value") };
        let map_suffix = if scalar(ty) {
            format!(".map({})", boxed(ty))
        } else if is_struct(ty) {
            ".map(|v| v.into_v(image))".into()
        } else {
            String::new()
        };
        let _ = writeln!(
            code,
            "    Case {{ name: {name:?}, fallible: {}, run: |rt, image, number, text| xsh_{name}(rt, image, number, text){map_suffix} }},",
            matches!(case.returns, Returns::Result(_)),
        );
    }
    if !cases.is_empty() { code.push_str("];\n"); }
    Ok(render(&tables, &code))
}

/// The existing translator selects entire verified call closures. Each
/// candidate is checked with scratch tables; a refusal never changes the
/// image, and transitive refusals never leave dangling native references.
pub fn translate_program(functions: &[Function]) -> Emit<(String, Vec<String>)> {
    let direct_boxed = boxed_results(functions, &[]);
    let mut entries = vec![None; functions.len()];
    let mut reasons: Vec<Option<String>> = functions.iter().map(|own| {
        if own.name == "main" { return Some("the ordinary program driver".into()); }
        if !own.captured.is_empty() { return Some("captured values".into()); }
        if own.has_effects { return Some("effects or unresolved callable contract".into()); }
        function(functions, own, &direct_boxed, true, &mut Tables::default()).err()
    }).collect();
    loop {
        let mut changed = false;
        for own in functions {
            let index = own.index;
            if reasons[index].is_some() || entries[index].is_some() { continue; }
            if let Some(dep) = own.calls.iter().find(|dep| reasons[**dep].is_some()) {
                reasons[index] = Some(format!("calls refused function {} ({})", dep, functions[*dep].name));
                changed = true;
            } else if let Some(depths) = own.calls.iter().map(|dep| entries[*dep]).collect::<Option<Vec<usize>>>() {
                entries[index] = Some(1 + depths.into_iter().max().unwrap_or(0));
                changed = true;
            }
        }
        if !changed { break; }
    }
    // An exact record layout parameter can still be passed by another
    // compiled function. Until a checked boxed-to-concrete ABI exists, it
    // is not a native boundary from interpreter-owned arguments.
    let is_entry = |own: &Function| entries[own.index].is_some() && !own.params.iter().any(is_struct);
    let indices: Vec<usize> = functions.iter().filter(|own| is_entry(own)).map(|own| own.index).collect();
    if indices.is_empty() {
        let explanations = functions.iter().zip(&reasons).take(20).map(|(own, reason)| {
            format!("  {} {}: {}", own.index, own.name, reason.as_deref().unwrap_or("unproved entry ABI or call closure"))
        }).collect::<Vec<_>>().join("\n");
        return refuse(format!("no native entry in verified program:\n{explanations}"));
    }
    let mut tables = Tables::default();
    let mut code = String::new();
    let selected = reachable(functions, &indices);
    let mut report = Vec::with_capacity(functions.len());
    for own in functions {
        if selected.binary_search(&own.index).is_ok() {
            code.push_str(&function(functions, own, &direct_boxed, true, &mut tables)?);
        }
        let (label, detail) = if is_entry(own) {
            ("covered", format!("depth {}", entries[own.index].unwrap_or_default()))
        } else if selected.binary_search(&own.index).is_ok() {
            ("internal", "concrete record parameters".into())
        } else {
            ("refused", reasons[own.index].clone().unwrap_or_else(|| "unproved entry ABI or call closure".into()))
        };
        report.push(format!("{label}\t{}\t{}\t{detail}", own.index, own.name));
    }
    code.push_str("\npub const ENTRIES: &[NativeEntry<Image>] = &[\n");
    for index in indices {
        let own = &functions[index];
        let (Returns::Plain(ty) | Returns::Result(ty)) = &own.returns else { return refuse("no native return type"); };
        let args = own.params.iter().enumerate().map(|(slot, ty)| {
            let projection = match ty { Ty::Int => ".int()", Ty::Bool => ".bool()", Ty::Str => ".text()", _ => "" };
            format!(", args.get({slot}){projection}")
        }).collect::<String>();
        let result = if scalar(ty) {
            format!(".map({})", boxed(ty))
        } else if *ty == Ty::Unit {
            ".map(|()| V::unit())".into()
        } else if is_struct(ty) && !direct_boxed.contains(&index) {
            ".map(|value| value.into_v(image))".into()
        } else {
            String::new()
        };
        let _ = writeln!(code,
            "    NativeEntry {{ index: {index}, name: {:?}, depth: {}, arity: {}, fallible: {}, invoke: |rt, image, args| xsh_{index}(rt, image{args}){result} }},",
            own.name, entries[index].unwrap_or_default(), own.params.len(), matches!(own.returns, Returns::Result(_)));
    }
    code.push_str("];\n");
    Ok((render(&tables, &code), report))
}

fn render(tables: &Tables, code: &str) -> String {
    let mut structs = String::new();
    for (index, layout) in tables.structs.iter().enumerate() {
        let derive = if layout.is_copy() { "#[derive(Clone, Copy)]" } else { "#[derive(Clone)]" };
        let _ = writeln!(structs, "\n{derive}\npub struct Rec{index} {{");
        for (fi, (_, kind)) in layout.fields.iter().enumerate() {
            let _ = writeln!(structs, "    pub f{fi}: {},", kind.rust_type());
        }
        structs.push_str("}\n");
        let _ = writeln!(structs, "impl Rec{index} {{");
        let boxed_fields: Vec<String> = layout.fields.iter().enumerate().map(|(fi, (_, kind))| match kind {
            FieldKind::Int => format!("V::int(self.f{fi})"),
            FieldKind::Bool => format!("V::bool(self.f{fi})"),
            FieldKind::Value => format!("self.f{fi}"),
        }).collect();
        let _ = writeln!(
            structs,
            "    pub fn into_v(self, image: &Image) -> V {{ image.shape{}.record([{}]) }}",
            layout.shape,
            boxed_fields.join(", "),
        );
        structs.push_str("}\n");
    }
    let mut fields = String::new();
    let mut values = String::new();
    for (index, shape) in tables.shapes.iter().enumerate() {
        let _ = writeln!(fields, "    shape{index}: Shape<{}>,", shape.len());
        let _ = writeln!(values, "            shape{index}: rt.shape({shape:?}),");
    }
    for (index, constant) in tables.constants.iter().enumerate() {
        let _ = writeln!(fields, "    constant{index}: V,");
        let _ = writeln!(values, "            constant{index}: {constant},");
    }
    for (index, (function, id)) in tables.checks.iter().enumerate() {
        let _ = writeln!(fields, "    check{index}: Requirement,");
        let _ = writeln!(values, "            check{index}: rt.requirement({function:?}, {id})?,");
    }
    format!(
        "use xsh::native_lex::{{\n    At, Case, Exit, NativeEntry, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,\n}};\n\npub struct Image {{\n{fields}}}\n\nimpl Image {{\n    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {{\n        Ok(Self {{\n{values}        }})\n    }}\n}}\n{structs}{code}",
    )
}
