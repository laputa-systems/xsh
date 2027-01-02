//! Translates the tree of a function and its callees to Rust that calls the runtime.
//!
//! Integers and booleans are unboxed, every other value keeps the evaluator's representation.
//! A construct outside the coverage stops the translation with its name.

use std::fmt::Write;
use xsh::native_lex::read::{AssignOp, BinaryOp, Capture, Check, Clause, DeferKind, Effect, Expr, Function, ModuleCallSig, PackEndian, Part, Pattern, Returns, SqliteOp, Stage, Step, Stmt, Ty};
use xsh::native_lex::{effect_bits, At, Boundary, BoundaryReturn};

type Emit<T = String> = Result<T, String>;

fn refuse<T>(construct: impl Into<String>) -> Emit<T> { Err(construct.into()) }

/// The Rust code of a covered function and the boundary calls it makes.
struct Emitted {
    code: String,
    boundaries: Vec<Boundary>,
    /// The fallbacks of its guarded recursive calls, admitted when the guard first falls back.
    fallbacks: Vec<Boundary>,
}

fn effect_names(effects: &[Effect]) -> String {
    effects.iter().map(Effect::as_str).collect::<Vec<_>>().join(", ")
}

fn scalar(ty: &Ty) -> bool { matches!(ty, Ty::Int | Ty::Bool) }

/// The name of a type in a refusal.
fn described(ty: &Ty) -> String {
    if let Some(name) = ty.missing_abi() { return name.to_string(); }
    match ty {
        Ty::Other(name) => name.clone(),
        Ty::Error(name) if name.is_empty() => "Error".into(),
        other => format!("{other:?}"),
    }
}

fn sqlite_db() -> Ty { Ty::Other("SqliteDb".into()) }

/// Whether a parameter is refused for its type.
fn refused_param(ty: &Ty) -> bool {
    unsigned(ty) || matches!(ty, Ty::Unit | Ty::Union(_)) || !ty.value_abi()
}

/// Whether a result is refused for its type.
fn refused_result(ty: &Ty) -> bool {
    unsigned(ty) || matches!(ty, Ty::Union(_)) || !ty.value_abi()
}

/// Whether the type is `Float`.
fn is_float(ty: &Ty) -> bool { matches!(ty, Ty::Other(name) if name == "Float") }

/// Whether a type is a plain cell value that can join a union of cells.
fn cell_value(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Bool | Ty::Str | Ty::Bytes | Ty::Null => true,
        ty => is_float(ty),
    }
}

fn union_of(left: &Ty, right: &Ty) -> Ty {
    let mut members: Vec<Ty> = Vec::new();
    let mut push = |member: &Ty| {
        if !members.contains(member) { members.push(member.clone()); }
    };
    match left {
        Ty::Union(left) => left.iter().for_each(&mut push),
        other => push(other),
    }
    match right {
        Ty::Union(right) => right.iter().for_each(&mut push),
        other => push(other),
    }
    Ty::Union(members)
}

fn list(item: Ty) -> Ty { Ty::List(Box::new(item)) }

/// The Ok payload type of a sqlite operation.
fn sqlite_payload(op: SqliteOp) -> Ty {
    match op {
        SqliteOp::Execute => Ty::Int,
        SqliteOp::Query => {
            let cell = Ty::Optional(Box::new(Ty::Union(vec![
                Ty::Int, Ty::Other("Float".into()), Ty::Str, Ty::Bytes,
            ])));
            Ty::Record(vec![
                ("columns".into(), list(Ty::Str)),
                ("rows".into(), list(list(cell))),
            ])
        }
        SqliteOp::Begin | SqliteOp::Commit | SqliteOp::Rollback | SqliteOp::Close => Ty::Unit,
        SqliteOp::InTransaction => Ty::Bool,
    }
}

/// The type of a pure `Path` method.
fn path_method_ty(name: &str, count: usize) -> Option<Ty> {
    Some(match (name, count) {
        ("starts_with" | "ends_with", 1) => Ty::Bool,
        ("bytes" | "name_bytes" | "basename_bytes" | "ext_bytes", 0) | ("ext_bytes_or", 1) => Ty::Bytes,
        ("display" | "name" | "basename" | "ext", 0) | ("ext_or", 1) => Ty::Str,
        ("components", 0) => list(Ty::Other("Path".into())),
        ("dirname" | "normalize" | "parent", 0) | ("with_ext" | "with_ext_bytes", 1) => Ty::Other("Path".into()),
        ("strip_prefix" | "relative_to", 1) => Ty::Result(Box::new(Ty::Other("Path".into()))),
        _ => return None,
    })
}

/// The type of a pure `Float` method.
fn float_method_ty(name: &str, count: usize) -> Option<Ty> {
    Some(match (name, count) {
        ("sqrt" | "exp" | "ln" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs", 0)
        | ("pow" | "log" | "atan2", 1) => Ty::Other("Float".into()),
        ("floor" | "ceil" | "round", 0) => Ty::Result(Box::new(Ty::Int)),
        ("format", 0 | 1) => Ty::Str,
        ("format_number", 1 | 2) => Ty::Result(Box::new(Ty::Str)),
        _ => return None,
    })
}

fn optional(value: Ty) -> Ty {
    if matches!(value, Ty::Any | Ty::Null | Ty::Optional(_)) { value } else { Ty::Optional(Box::new(value)) }
}

/// Whether the type constrains an integer anywhere in it.
fn unsigned(ty: &Ty) -> bool {
    match ty {
        Ty::UInt => true,
        Ty::List(value) | Ty::Optional(value) | Ty::Result(value) | Ty::Set(value) => unsigned(value),
        Ty::Map(key, value) => unsigned(key) || unsigned(value),
        Ty::Record(fields) => fields.iter().any(|(_, field)| unsigned(field)),
        Ty::Union(members) => members.iter().any(unsigned),
        _ => false,
    }
}

fn join(left: &Ty, right: &Ty) -> Emit<Ty> {
    Ok(match (left, right) {
        (Ty::Unknown, other) | (other, Ty::Unknown) => other.clone(),
        (Ty::Any, _) | (_, Ty::Any) => Ty::Any,
        (left, right) if left == right => left.clone(),
        (Ty::Error(left), Ty::Error(right)) if left.is_empty() || right.is_empty() => Ty::Error(String::new()),
        (Ty::Error(left), Ty::Error(right)) if error_family(left) == error_family(right) => Ty::Error(left.clone()),
        (Ty::Null, other) | (other, Ty::Null) => optional(other.clone()),
        (Ty::Optional(value), Ty::Optional(other)) => optional(join(value, other)?),
        (Ty::Optional(value), other) | (other, Ty::Optional(value)) => optional(join(value, other)?),
        (Ty::List(left), Ty::List(right)) => list(join(left, right)?),
        (Ty::Result(left), Ty::Result(right)) => Ty::Result(Box::new(join(left, right)?)),
        (Ty::Map(key, value), Ty::Map(other_key, other_value)) => {
            Ty::Map(Box::new(join(key, other_key)?), Box::new(join(value, other_value)?))
        }
        (Ty::Set(left), Ty::Set(right)) => Ty::Set(Box::new(join(left, right)?)),
        (Ty::Record(left), Ty::Record(right)) if left.len() == right.len() => {
            Ty::Record(left.iter().zip(right).map(|((name, left), (other, right))| {
                if name != other { return refuse("records with different fields"); }
                Ok((name.clone(), join(left, right)?))
            }).collect::<Emit<_>>()?)
        }
        (Ty::Union(_), Ty::Union(_)) => union_of(left, right),
        (Ty::Union(_), right) if cell_value(right) => union_of(left, right),
        (left, Ty::Union(_)) if cell_value(left) => union_of(left, right),
        (left, right) if cell_value(left) && cell_value(right) => union_of(left, right),
        (left, right) => return refuse(format!("a value that is {left:?} here and {right:?} there")),
    })
}

/// The last segment of an error family name: a signature names the family `LinkError` where an
/// expression names it with its module path.
fn error_family(name: &str) -> &str {
    name.rsplit(['.', '/']).next().unwrap_or(name)
}

/// Whether a module call argument of type `from` fits a parameter of type `want`.
fn call_fits(from: &Ty, want: &Ty) -> bool {
    match (from, want) {
        (Ty::UInt, Ty::Int) | (Ty::Int, Ty::UInt) | (Ty::UInt, Ty::UInt) => true,
        _ => fits(from, want),
    }
}

fn sig_matches(sig: &ModuleCallSig, args: &[Option<Ty>]) -> bool {
    if args.len() > sig.params.len() { return false; }
    for (index, arg) in args.iter().enumerate() {
        match arg {
            Some(ty) if call_fits(ty, &sig.params[index].ty) => {}
            None if sig.params[index].defaulted => {}
            _ => return false,
        }
    }
    sig.params[args.len()..].iter().all(|param| param.defaulted)
}

/// Whether a value of type `from` needs no check to be used as `want`. The checker has narrowed an optional.
fn fits(from: &Ty, want: &Ty) -> bool {
    match (from, want) {
        (Ty::Unknown, _) | (_, Ty::Any | Ty::Unknown) => true,
        (Ty::Error(a), Ty::Error(b)) => b.is_empty() || (!a.is_empty() && error_family(a) == error_family(b)),
        (Ty::Null, Ty::Optional(_)) => true,
        (Ty::Optional(from), Ty::Optional(want)) => fits(from, want),
        (Ty::Optional(from), want) => fits(from, want),
        (from, Ty::Optional(want)) => fits(from, want),
        (Ty::List(from), Ty::List(want)) | (Ty::Result(from), Ty::Result(want)) => fits(from, want),
        (Ty::Map(key, value), Ty::Map(want_key, want_value)) => fits(key, want_key) && fits(value, want_value),
        (Ty::Set(from), Ty::Set(want)) => fits(from, want),
        (Ty::Record(from), Ty::Record(want)) => {
            want.iter().all(|(name, want)| from.iter().any(|(own, from)| own == name && fits(from, want)))
        }
        (Ty::Union(from), Ty::Union(want)) => {
            from.iter().all(|member| want.iter().any(|wanted| fits(member, wanted)))
        }
        (from, Ty::Union(want)) => want.iter().any(|wanted| fits(from, wanted)),
        (Ty::Union(from), want) => from.iter().all(|member| fits(member, want)),
        (from, want) => from == want,
    }
}

fn at(at: At) -> String { format!("At({}, {}, {})", at.0, at.1, at.2) }

fn children(expr: &Expr) -> Vec<&Expr> {
    match expr {
        Expr::ModuleCall { args, .. } => args.iter().filter_map(Option::as_ref).collect(),
        Expr::List(items) => items.iter().collect(),
        Expr::ListBuild { items } => items.iter().map(|(_, value, _)| value).collect(),
        Expr::PathFormat { parts, .. } => parts.iter().filter_map(|part| match part {
            Part::Value(value, _) => Some(value),
            Part::Text(_) => None,
        }).collect(),
        Expr::Abort { status, .. } => vec![status],
        Expr::Ok(value) | Expr::Err(value) | Expr::Try { value, .. } | Expr::Failure(value)
        | Expr::Checked { value, .. } | Expr::Require { value, .. } => vec![value],
        Expr::Field { base, .. } | Expr::FromEnd { base, .. } | Expr::Decode { text: base, .. } => vec![base],
        Expr::ReadBytes { data, width, offset, .. } => {
            let mut values = vec![&**data, &**width];
            if let Some(offset) = offset { values.push(offset); }
            values
        }
        Expr::PackBytes { value, width, endian, .. } => {
            let mut values = vec![&**value, &**width];
            if let PackEndian::Signed(endian) = endian { values.push(endian); }
            values
        }
        Expr::Enumerate { input } => vec![input],
        Expr::Pipeline { input, stages, .. } => {
            let mut values = vec![&**input];
            for stage in stages {
                match stage {
                    Stage::Where { predicate, .. } => values.push(predicate),
                    Stage::SortBy { key, descending, .. } => {
                        values.push(key);
                        if let Some(descending) = descending { values.push(descending); }
                    }
                    Stage::Sort { descending } => { if let Some(descending) = descending { values.push(descending); } }
                }
            }
            values
        }
        Expr::ZeroBytes { length, .. } => vec![length],
        Expr::BytesFromInts { values, .. } => vec![values],
        Expr::BytesFromText { text } => vec![text],
        Expr::BytesConcat { chunks, .. } => vec![chunks],
        Expr::BytesWith { data, offset, patch, .. } => vec![data, offset, patch],
        Expr::Binary { left, right, .. } | Expr::Fallback { left, right } | Expr::Range { start: left, end: right, .. } => vec![left, right],
        Expr::Index { base, index, .. } => vec![base, index],
        Expr::Slice { base, start, end, .. } => {
            let mut parts = vec![&**base];
            if let Some(start) = start { parts.push(&**start); }
            if let Some(end) = end { parts.push(&**end); }
            parts
        }
        Expr::If { branches, otherwise } => {
            branches.iter().flat_map(|(condition, value)| [condition, value]).chain([&**otherwise]).collect()
        }
        Expr::IfLet { value, then, otherwise, .. } | Expr::IfLetResult { value, then, otherwise, .. } => {
            vec![&**value, &**then, &**otherwise]
        }
        Expr::Record(fields) | Expr::Error { fields, .. } => fields.iter().map(|(_, value)| value).collect(),
        Expr::RecordSpread { base, fields } => {
            std::iter::once(&**base).chain(fields.iter().map(|(_, value)| value)).collect()
        }
        Expr::Method { receiver, args, .. } => std::iter::once(&**receiver).chain(args).collect(),
        Expr::Call { args, .. } => args.iter().collect(),
        Expr::SqliteCall { args, .. } => args.iter().filter_map(|arg| arg.as_ref()).collect(),
        Expr::Match { value, arms } => std::iter::once(&**value).chain(arms.iter().map(|(_, value)| value)).collect(),
        Expr::StrMatch { value, arms, fallback, .. } => std::iter::once(&**value)
            .chain(arms.iter().map(|(_, value)| value))
            .chain(fallback.iter().map(|value| &**value))
            .collect(),
        Expr::Format(parts) => parts.iter().filter_map(|part| match part {
            Part::Value(value, _) => Some(value),
            Part::Text(_) => None,
        }).collect(),
        Expr::Comprehension { value, clauses } => clauses.iter().map(|clause| match clause {
            Clause::For { iter, .. } | Clause::ForDiscard { iter, .. } | Clause::ForMap { iter, .. } => iter,
            Clause::If(condition) => condition,
        }).chain([&**value]).collect(),
        Expr::MapComprehension { key, value, clauses, .. } => clauses.iter().map(|clause| match clause {
            Clause::For { iter, .. } | Clause::ForDiscard { iter, .. } | Clause::ForMap { iter, .. } => iter,
            Clause::If(condition) => condition,
        }).chain([&**key, &**value]).collect(),
        Expr::Null | Expr::Unit | Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Str(_) | Expr::Bytes(_) | Expr::Path(_) | Expr::EmptyMap | Expr::Slot(_)
        | Expr::Tag { .. } | Expr::Prepared { .. } | Expr::PreparedDefault { .. } | Expr::Omitted(_) | Expr::Block(_) | Expr::Capture { .. } | Expr::Refused(_) => Vec::new(),
        Expr::Variant { fields, .. } => fields.iter().collect(),
    }
}

enum Node<'f> { Expr(&'f Expr), Stmt(&'f Stmt) }

fn walk_expr<'f>(expr: &'f Expr, visit: &mut dyn FnMut(Node<'f>)) {
    visit(Node::Expr(expr));
    if let Expr::Block(body) | Expr::Capture { body } = expr { walk(body, visit); }
    for child in children(expr) { walk_expr(child, visit); }
}

/// Visits every statement and expression of a body, nested blocks included.
fn walk<'f>(body: &'f [Stmt], visit: &mut dyn FnMut(Node<'f>)) {
    for statement in body {
        visit(Node::Stmt(statement));
        match statement {
            Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Expr { value, .. }
            | Stmt::Value(value) | Stmt::Return(value) | Stmt::Default { value, .. }
            | Stmt::Discard { value } | Stmt::LetRecord { source: value, .. } => walk_expr(value, visit),
            Stmt::IfLet { value, body, otherwise, .. } | Stmt::IfLetResult { value, body, otherwise, .. } => {
                walk_expr(value, visit);
                walk(body, visit);
                walk(otherwise, visit);
            }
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
            Stmt::Match { value, arms, .. } => {
                walk_expr(value, visit);
                for (_, body) in arms { walk(body, visit); }
            }
            Stmt::StrMatch { value, arms, fallback, .. } => {
                walk_expr(value, visit);
                for (_, body) in arms { walk(body, visit); }
                if let Some(body) = fallback { walk(body, visit); }
            }
            Stmt::While { condition: value, body, .. } | Stmt::For { iter: value, body, .. } => {
                walk_expr(value, visit);
                walk(body, visit);
            }
            Stmt::Loop { body, .. } => walk(body, visit),
            Stmt::ForEnumerate { iter, body, .. } | Stmt::ForMap { iter, body, .. } => {
                walk_expr(iter, visit);
                walk(body, visit);
            }
            Stmt::Print { args, .. } => { for arg in args { walk_expr(arg, visit); } }
            Stmt::Defer { value, .. } => walk_expr(value, visit),
            Stmt::Break | Stmt::Continue | Stmt::Refused(_) => {}
        }
    }
}

/// Every construct of a body that the reader refuses, once.
fn refused(body: &[Stmt]) -> Vec<&str> {
    let mut found = Vec::new();
    walk(body, &mut |node| {
        let constructs: Vec<&str> = match node {
            Node::Expr(Expr::Refused(construct)) | Node::Stmt(Stmt::Refused(construct)) => vec![construct],
            Node::Expr(Expr::Match { arms, .. }) => arms.iter().filter_map(|(pattern, _)| match pattern {
                Pattern::Refused(construct) => Some(construct.as_str()),
                _ => None,
            }).collect(),
            _ => Vec::new(),
        };
        for construct in constructs { if !found.contains(&construct) { found.push(construct); } }
    });
    found
}

/// Whether evaluating the expression needs the runtime for itself: a call, a loop or a statement.
fn calls(expr: &Expr) -> bool {
    match expr {
        Expr::Call { .. } | Expr::ModuleCall { .. } | Expr::SqliteCall { .. } | Expr::Comprehension { .. } | Expr::MapComprehension { .. } | Expr::Pipeline { .. } | Expr::Capture { .. } => true,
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

/// Whether a statement of the body, nested ones included, is a while loop.
fn body_has_while(body: &[Stmt]) -> bool {
    let mut found = false;
    walk(body, &mut |node| found |= matches!(node, Node::Stmt(Stmt::While { .. })));
    found
}

/// Which functions receive the logical call site: a while loop reports it, and a
/// function that calls one of them passes its own on to that call.
fn call_site_users(functions: &[Function], covered: Option<&[bool]>) -> Vec<bool> {
    let compiled = |index: usize| covered.is_none_or(|flags| flags.get(index).copied().unwrap_or(false));
    let mut needs = vec![false; functions.len()];
    loop {
        let mut changed = false;
        for (index, function) in functions.iter().enumerate() {
            if needs[index] || !compiled(index) { continue; }
            let calls_user = function.calls.iter().any(|callee| compiled(*callee) && needs[*callee]);
            if body_has_while(&function.body) || calls_user {
                needs[index] = true;
                changed = true;
            }
        }
        if !changed { return needs; }
    }
}

/// Whether the body reads the slot at all.
fn reads_slot(body: &[Stmt], slot: usize) -> bool {
    let mut found = false;
    walk(body, &mut |node| found |= matches!(node, Node::Expr(Expr::Slot(target)) if *target == slot));
    found
}

/// Whether the body reads the length of the slot as a list.
fn reads_length(body: &[Stmt], slot: usize) -> bool {
    let mut found = false;
    walk(body, &mut |node| {
        if let Node::Expr(Expr::Method { receiver, name, args, .. }) = node
            && args.is_empty()
            && matches!(name.as_str(), "len" | "is_empty" | "byte_len")
            && matches!(receiver.as_ref(), Expr::Slot(target) if *target == slot)
        {
            found = true;
        }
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
        Node::Expr(loops @ (Expr::Comprehension { .. } | Expr::MapComprehension { .. })) => repeated.extend(uses(loops)),
        Node::Stmt(Stmt::For { body, .. } | Stmt::While { body, .. } | Stmt::Loop { body, .. }) => {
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
        Node::Expr(Expr::Comprehension { clauses, .. } | Expr::MapComprehension { clauses, .. }) => items.extend(clauses.iter().flat_map(|clause| match clause {
            Clause::For { slot, .. } => vec![*slot],
            Clause::ForMap { .. } | Clause::ForDiscard { .. } | Clause::If(_) => Vec::new(),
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

/// The type of a literal expression, when the expression is one.
fn literal_type(expr: &Expr) -> Option<Ty> {
    Some(match expr {
        Expr::Null => Ty::Null,
        Expr::Unit => Ty::Unit,
        Expr::Int(_) => Ty::Int,
        Expr::Float(_) => Ty::Other("Float".into()),
        Expr::Bool(_) => Ty::Bool,
        Expr::Str(_) => Ty::Str,
        Expr::Bytes(_) => Ty::Bytes,
        Expr::Path(_) | Expr::PathFormat { .. } => Ty::Other("Path".into()),
        Expr::EmptyMap => Ty::Map(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
        Expr::Tag { family, .. } => Ty::Tag(family.clone()),
        Expr::Prepared { ty, .. } | Expr::PreparedDefault { ty, .. } => ty.clone(),
        Expr::List(items) => {
            let mut item = Ty::Unknown;
            for value in items { item = join(&item, &literal_type(value)?).ok()?; }
            Ty::List(Box::new(item))
        }
        Expr::ListBuild { items } => {
            let mut item = Ty::Unknown;
            for (splice, value, _) in items {
                let ty = literal_type(value)?;
                let ty = if *splice { match ty { Ty::List(item) => *item, _ => return None } } else { ty };
                item = join(&item, &ty).ok()?;
            }
            Ty::List(Box::new(item))
        }
        Expr::Record(fields) => {
            let mut fields: Vec<(String, Ty)> = fields.iter()
                .map(|(name, value)| Some((name.clone(), literal_type(value)?)))
                .collect::<Option<_>>()?;
            fields.sort_by(|left, right| left.0.cmp(&right.0));
            Ty::Record(fields)
        }
        _ => return None,
    })
}

/// The Rust for a value that never changes, if the expression is one.
fn literal(tables: &mut Tables, expr: &Expr) -> Option<String> {
    match expr {
        Expr::Null => Some("V::null()".into()),
        Expr::Unit => Some("V::unit()".into()),
        Expr::Int(value) => Some(format!("V::int({value}_i64)")),
        Expr::Float(value) => Some(format!("V::float(f64::from_bits(0x{:016x}_u64))", value.to_bits())),
        Expr::Bool(value) => Some(format!("V::bool({value})")),
        Expr::Str(value) => Some(format!("V::str({value:?})")),
        Expr::Bytes(value) => Some(format!("V::bytes(&{value:?})")),
        Expr::Path(value) => Some(format!("V::path(&{value:?})")),
        Expr::EmptyMap => Some("V::empty_map()".into()),
        Expr::Tag { function, id, .. } | Expr::Prepared { function, id, .. } => Some(format!("rt.prepared({function}, {id})?")),
        Expr::PreparedDefault { function, slot, .. } => Some(format!("rt.default_value({function}, {slot})?")),
        Expr::List(items) if items.is_empty() => Some("V::empty_list()".into()),
        Expr::List(items) => Some(format!("V::list(vec![{}])", items.iter().map(|item| literal(tables, item)).collect::<Option<Vec<_>>>()?.join(", "))),
        Expr::Record(fields) => {
            let mut names: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
            names.sort();
            let values: Vec<String> = names.iter().map(|name| {
                let value = fields.iter().find(|(field, _)| field == name)?.1.clone();
                literal(tables, &value)
            }).collect::<Option<Vec<_>>>()?;
            let shape = entry(&mut tables.shapes, names);
            Some(format!("shape{shape}.record([{}])", values.join(", ")))
        }
        Expr::Checked { value, check, .. } => {
            // A checked constant satisfies its check structurally; a failing check has no literal.
            if !fits(&literal_type(value)?, &check.ty) { return None; }
            literal(tables, value)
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

#[derive(Default)]
struct Tables {
    shapes: Vec<Vec<String>>,
    constants: Vec<String>,
    checks: Vec<(usize, u32)>,
}

fn entry<T: PartialEq>(table: &mut Vec<T>, value: T) -> usize {
    table.iter().position(|known| *known == value).unwrap_or_else(|| {
        table.push(value);
        table.len() - 1
    })
}

/// A record parameter that the body copies once, to change the copy: `var own = param`.
///
/// The function takes the record itself, and reads the fields it needs later before it changes it.
/// A caller that is done with the record then hands it over, and no field is copied.
struct Taken<'f> {
    param: usize,
    /// The statement of the body that copies the parameter.
    at: usize,
    /// The fields that the body reads from the parameter then or later.
    fields: Vec<&'f Expr>,
}

/// The slot that a chain of fields starts from, and the names after it.
fn chain(expr: &Expr) -> Option<(usize, String)> {
    match expr {
        Expr::Slot(slot) => Some((*slot, String::new())),
        Expr::Field { base, name, .. } => chain(base).map(|(slot, names)| (slot, format!("{names}.{name}"))),
        _ => None,
    }
}

/// Whether a parameter's default is computed: not a constant its callers can pass, so a
/// caller that omits the argument hands the callee the omitted marker instead and the callee
/// evaluates the default in its own frame.
fn computed_default(function: &Function, slot: usize, tables: &mut Tables) -> bool {
    match function.defaults.get(slot).and_then(Option::as_ref) {
        Some(default) if !matches!(default, Expr::PreparedDefault { .. }) => literal(tables, default).is_none(),
        _ => false,
    }
}

/// The parameters that a function takes from its callers.
fn taken(function: &Function) -> Vec<Taken<'_>> {
    let copies = function.body.iter().enumerate().filter_map(|(at, statement)| match statement {
        Stmt::Let { slot, value: Expr::Slot(param), .. } if matches!(function.params.get(*param), Some(Ty::Record(_))) => {
            written(&function.body, *slot).then_some((*param, at))
        }
        _ => None,
    });
    copies.filter_map(|(param, at)| {
        let mut chains: Vec<(String, &Expr, usize)> = Vec::new();
        walk(&function.body[at..], &mut |node| {
            if let Node::Expr(expr) = node && let Some((slot, names)) = chain(expr) && slot == param {
                match chains.iter_mut().find(|known| known.0 == names) {
                    Some(known) => known.2 += 1,
                    None => chains.push((names, expr, 1)),
                }
            }
        });
        // A chain is also visited inside each longer one.
        let alone = |names: &str, count: usize| {
            let longer = |other: &&(String, &Expr, usize)| {
                other.0.strip_prefix(names).is_some_and(|rest| rest.starts_with('.') && !rest[1..].contains('.'))
            };
            count > chains.iter().filter(longer).map(|other| other.2).sum()
        };
        let whole: usize = chains.iter().filter(|known| known.0.is_empty()).map(|known| known.2).sum();
        let inner: usize = chains.iter().filter(|known| known.0.matches('.').count() == 1).map(|known| known.2).sum();
        if whole != inner + 1 { return None; }
        let fields = chains.iter().filter(|known| !known.0.is_empty() && alone(&known.0, known.2)).map(|known| known.1).collect();
        Some(Taken { param, at, fields })
    }).collect()
}

/// The taken parameters of a function: a function whose body is wrapped for its
/// top-level defers keeps its record parameters borrowed, since the closure cannot
/// move a parameter out of the enclosing call.
fn handed(function: &Function) -> Vec<Taken<'_>> {
    if function.body.iter().any(|statement| matches!(statement, Stmt::Defer { .. })) {
        return Vec::new();
    }
    taken(function)
}

struct Translator<'f> {
    functions: &'f [Function],
    function: &'f Function,
    /// The fields of taken parameters that were read before the parameter was changed.
    kept: Vec<(usize, String)>,
    slots: Vec<Ty>,
    /// The loop items that stay borrowed, because nothing writes them.
    items: Vec<usize>,
    /// The slots whose only remaining use is in the expression at hand.
    last: Vec<usize>,
    /// The list parameters whose length is bound once as `len{slot}` because nothing writes them.
    lengths: Vec<usize>,
    /// The `List[Int]` parameters whose representation is matched once as `l{slot}`.
    int_lists: Vec<usize>,
    /// Which functions receive the logical call site as `call_site`.
    call_sites: &'f [bool],
    tables: &'f mut Tables,
    /// The functions compiled in this translation; `None` compiles every call directly.
    covered: Option<&'f [bool]>,
    /// The covered functions whose direct calls are guarded, because they can recurse.
    recursive: Option<&'f [bool]>,
    /// Whether this translation admits verified boundaries and gated effectful module calls.
    hybrid: bool,
    /// The effects the calling function's verified contract allows, when it has a finite one.
    allowed_effects: Option<u8>,
    /// The boundary calls this function makes, in the order they were emitted.
    boundaries: Vec<Boundary>,
    /// The recursive fallback boundaries this function makes, in the order they were emitted.
    fallbacks: Vec<Boundary>,
    /// The next name for an intermediate value of a nested store.
    temps: usize,
    /// How many generated block closures (defer blocks, try blocks) enclose the current code.
    closures: usize,
    /// The Rust loops enclosing the current position inside the innermost closure.
    loops: usize,
    /// The block slots whose declarations are hoisted out of a defer closure.
    hoisted: Vec<usize>,
    /// The captured slots the body reads or writes.
    used_captures: Vec<usize>,
}

impl Translator<'_> {
    /// The capture that holds the slot, when the slot is captured.
    fn capture(&self, slot: usize) -> Option<&Capture> {
        self.function.captured.iter().find(|capture| capture.slot == slot)
    }

    /// The captures the body reads or writes, in header order.
    fn used_captures(&self) -> Vec<&Capture> {
        self.function.captured.iter().filter(|capture| self.used_captures.contains(&capture.slot)).collect()
    }

    /// The runtime call that loads the captured binding's current value.
    fn capture_load(&self, capture: &Capture) -> String {
        match capture.ty {
            Ty::Int => format!("rt.capture_int({}, {})", self.function.index, capture.slot),
            Ty::Bool => format!("rt.capture_bool({}, {})", self.function.index, capture.slot),
            _ => format!("rt.capture_value({}, {})", self.function.index, capture.slot),
        }
    }

    /// The statement that stores the local capture back into its shared binding.
    fn publish_capture(&self, capture: &Capture) -> String {
        match capture.ty {
            Ty::Int => format!("__capture_stamp = rt.publish_capture_int({}, {}, s{})?;", self.function.index, capture.slot, capture.slot),
            Ty::Bool => format!("__capture_stamp = rt.publish_capture_bool({}, {}, s{})?;", self.function.index, capture.slot, capture.slot),
            _ => format!("__capture_stamp = rt.publish_capture_value({}, {}, s{}.clone())?;", self.function.index, capture.slot, capture.slot),
        }
    }

    /// The code that reloads every mutable capture whose shared binding changed since the last load.
    fn sync_captures(&self) -> String {
        let mutable: Vec<&Capture> = self.used_captures().into_iter().filter(|capture| capture.mutable).collect();
        if mutable.is_empty() { return String::new(); }
        let mut code = String::from("if __capture_stamp != rt.capture_stamp() {");
        for capture in mutable {
            let _ = write!(code, " s{} = {}?;", capture.slot, self.capture_load(capture));
        }
        code.push_str(" __capture_stamp = rt.capture_stamp(); }");
        code
    }

    /// A runtime call's `Result` expression with the mutable captures reloaded before it returns.
    fn sync_after(&self, call: String) -> String {
        let sync = self.sync_captures();
        if sync.is_empty() { call } else { format!("({{ let __outcome = {call}; {sync} __outcome }})") }
    }

    /// `rt.poll`, with the mutable captures reloaded afterwards.
    fn poll_sync(&self, span: At) -> String {
        format!("{}?", self.sync_after(format!("rt.poll({})", at(span))))
    }

    /// `rt.poll_while`, with the mutable captures reloaded afterwards.
    fn poll_while_sync(&self, span: At) -> String {
        format!("{}?", self.sync_after(format!("rt.poll_while(call_site, {})", at(span))))
    }

    /// The registry overload a module call selects for its arguments and the effects it requires.
    fn module_call_sig(&mut self, expr: &Expr) -> Emit<ModuleCallSig> {
        let Expr::ModuleCall { sigs, args, .. } = expr else { return refuse("a module call signature of another expression") };
        let mut arg_types = Vec::with_capacity(args.len());
        for arg in args {
            arg_types.push(match arg {
                Some(arg) => Some(self.ty(arg)?),
                None => None,
            });
        }
        let label = sigs.first().map(|sig| sig.label.clone()).unwrap_or_else(|| "module call".into());
        let matching: Vec<&ModuleCallSig> = sigs.iter().filter(|sig| sig_matches(sig, &arg_types)).collect();
        if matching.is_empty() {
            return refuse(format!("ExprModuleCall[{label}]: no overload matches these arguments"));
        }
        if matching.iter().all(|sig| sig.unsupported.is_some()) {
            return refuse(format!("ExprModuleCall[{label}]: {}", matching[0].unsupported.clone().unwrap_or_default()));
        }
        if matching.iter().any(|sig| sig.unsupported.is_some()) {
            return refuse(format!("ExprModuleCall[{label}]: an ambiguous overload"));
        }
        let first = matching[0];
        if matching.iter().any(|sig| sig.pure != first.pure || sig.effects != first.effects || sig.returns != first.returns) {
            return refuse(format!("ExprModuleCall[{label}]: an ambiguous overload"));
        }
        self.module_call_allowed(first)?;
        Ok(first.clone())
    }

    /// Whether the calling function may run this module call in this translation mode.
    fn module_call_allowed(&self, sig: &ModuleCallSig) -> Emit<()> {
        if sig.pure && sig.effects.is_empty() { return Ok(()); }
        if !self.hybrid {
            return refuse(format!(
                "ExprModuleCall[{}]: its effects [{}] are admitted only in hybrid translation",
                sig.label, effect_names(&sig.effects),
            ));
        }
        let Some(allowed) = self.allowed_effects else {
            return refuse(format!("ExprModuleCall[{}]: the caller has no finite effect contract", sig.label));
        };
        if effect_bits(&sig.effects) & !allowed != 0 {
            let caller_effects = self.function.effects.as_deref().unwrap_or(&[]);
            return refuse(format!(
                "ExprModuleCall[{}]: its effects [{}] are not within the caller's [{}]",
                sig.label, effect_names(&sig.effects), effect_names(caller_effects),
            ));
        }
        Ok(())
    }

    /// The Rust expression that runs the module call; its value is a `V` and its fault stays in `Result`.
    fn module_call_emit(&mut self, expr: &Expr) -> Emit<String> {
        let sig = self.module_call_sig(expr)?;
        let Expr::ModuleCall { op, args, at: span, .. } = expr else { return refuse("a module call of another expression") };
        let mut code = String::from("{ ");
        let mut values = Vec::with_capacity(args.len());
        for (index, arg) in args.iter().enumerate() {
            match arg {
                Some(arg) => {
                    let ty = self.ty(arg)?;
                    if ty == Ty::Unit { return refuse(format!("ExprModuleCall[{}]: a Unit argument", sig.label)); }
                    let Some(param) = sig.params.get(index) else {
                        return refuse(format!("ExprModuleCall[{}]: an argument of {ty:?}", sig.label));
                    };
                    if let Some(reason) = &param.unsupported {
                        return refuse(format!("ExprModuleCall[{}]: {reason}", sig.label));
                    }
                    if !call_fits(&ty, &param.ty) {
                        return refuse(format!("ExprModuleCall[{}]: an argument of {ty:?}", sig.label));
                    }
                    let value = self.value(arg, &Ty::Any)?;
                    let _ = write!(code, "let a{index} = {value}; ");
                    values.push(format!("Some(a{index})"));
                }
                None => values.push("None".to_string()),
            }
        }
        let bits = effect_bits(&sig.effects);
        let call = format!("rt.module_call(RuntimeOp::{op:?}, vec![{}], {}, {bits}u8)", values.join(", "), at(*span));
        let call = self.sync_after(call);
        Ok(format!("{code}{call} }}"))
    }

    fn ty(&mut self, expr: &Expr) -> Emit<Ty> {
        Ok(match expr {
            Expr::Null => Ty::Null,
            Expr::Unit => Ty::Unit,
            Expr::Int(_) => Ty::Int,
            Expr::Float(_) => Ty::Other("Float".into()),
            Expr::Bool(_) => Ty::Bool,
            Expr::Str(_) | Expr::Format(_) => Ty::Str,
            Expr::Bytes(_) => Ty::Bytes,
            Expr::Path(_) | Expr::PathFormat { .. } => Ty::Other("Path".into()),
            Expr::SqliteCall { op, .. } => Ty::Result(Box::new(sqlite_payload(*op))),
            Expr::ListBuild { items } => {
                let mut item = Ty::Unknown;
                for (splice, value, _) in items {
                    let ty = self.ty(value)?;
                    let ty = if *splice {
                        match ty {
                            Ty::List(item) => (*item).clone(),
                            Ty::Unknown => Ty::Unknown,
                            other => return refuse(format!("a splice of {other:?}")),
                        }
                    } else { ty };
                    item = join(&item, &ty)?;
                }
                list(item)
            }
            Expr::Abort { .. } => Ty::Any,
            Expr::Capture { body } => Ty::Result(Box::new(self.block_ty(body)?)),
            Expr::ReadBytes { .. } => optional(Ty::Int),
            Expr::PackBytes { .. } => Ty::Result(Box::new(Ty::Bytes)),
            Expr::ZeroBytes { .. } | Expr::BytesFromInts { .. } => Ty::Result(Box::new(Ty::Bytes)),
            Expr::BytesFromText { .. } | Expr::BytesConcat { .. } => Ty::Bytes,
            Expr::BytesWith { .. } => optional(Ty::Bytes),
            Expr::Tag { family, .. } | Expr::Variant { family, .. } => Ty::Tag(family.clone()),
            Expr::Error { family, .. } => Ty::Error(family.clone()),
            Expr::Prepared { ty, .. } | Expr::PreparedDefault { ty, .. } => ty.clone(),
            Expr::Decode { .. } => Ty::Result(Box::new(Ty::Any)),
            Expr::ModuleCall { .. } => self.module_call_sig(expr)?.returns,
            Expr::Omitted(_) => return refuse("a default outside a call"),
            Expr::Range { .. } => return refuse("a range outside a loop"),
            Expr::List(items) => {
                let mut item = Ty::Unknown;
                for value in items { item = join(&item, &self.ty(value)?)?; }
                list(item)
            }
            Expr::EmptyMap => Ty::Map(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
            Expr::Slot(slot) => self.slots[*slot].clone(),
            Expr::Binary { op, left, right, .. } => match op {
                BinaryOp::Add | BinaryOp::Mul | BinaryOp::Div => self.ty(left)?,
                BinaryOp::Rem => match self.ty(left)? {
                    ty if is_float(&ty) => return refuse("operator Rem on Float"),
                    ty => ty,
                },
                BinaryOp::Sub => match (self.ty(left)?, self.ty(right)?) {
                    (Ty::Set(left), Ty::Set(right)) => Ty::Set(Box::new(join(&left, &right)?)),
                    (left, _) => left,
                },
                BinaryOp::Union | BinaryOp::Intersect => match (self.ty(left)?, self.ty(right)?) {
                    (Ty::Set(left), Ty::Set(right)) => Ty::Set(Box::new(join(&left, &right)?)),
                    (left, right) => return refuse(format!("operator {op:?} on {left:?} and {right:?}")),
                },
                BinaryOp::And | BinaryOp::Or | BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le
                | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::In | BinaryOp::NotIn => Ty::Bool,
                other => return refuse(format!("operator {other:?}")),
            },
            Expr::If { branches, otherwise } => {
                let mut ty = self.ty(otherwise)?;
                for (_, value) in branches { ty = join(&ty, &self.ty(value)?)?; }
                ty
            }
            Expr::IfLet { then, otherwise, .. } | Expr::IfLetResult { then, otherwise, .. } => {
                join(&self.ty(then)?, &self.ty(otherwise)?)?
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
            Expr::RecordSpread { base, fields } => {
                let mut all = match self.ty(base)? {
                    Ty::Record(known) => known,
                    other => return refuse(format!("a record spread of {other:?}")),
                };
                for (name, value) in fields {
                    let ty = self.ty(value)?;
                    match all.iter_mut().find(|(field, _)| field == name) {
                        Some(field) => field.1 = ty,
                        None => all.push((name.clone(), ty)),
                    }
                }
                all.sort_by(|left, right| left.0.cmp(&right.0));
                Ty::Record(all)
            }
            Expr::Slice { base, .. } => match self.ty(base)? {
                Ty::List(_) | Ty::Str | Ty::Bytes => self.ty(base)?,
                other => return refuse(format!("a slice of {other:?}")),
            },
            Expr::Index { base, .. } | Expr::FromEnd { base, .. } => match self.ty(base)? {
                Ty::List(item) => *item,
                Ty::Map(key, value) if matches!(&*key, Ty::Int | Ty::Str) && matches!(expr, Expr::Index { .. }) => *value,
                Ty::Unknown => Ty::Unknown,
                other => return refuse(format!("an index into {other:?}")),
            },
            Expr::Field { base, name, error_ty, .. } => match self.ty(base)? {
                Ty::Record(fields) => match fields.into_iter().find(|field| field.0 == *name) {
                    Some((_, ty)) => ty,
                    None => return refuse(format!("the undeclared field {name}")),
                },
                Ty::Error(_) => match error_ty {
                    Some(ty) => ty.clone(),
                    None => return refuse(format!("a field of {name} on an error")),
                },
                Ty::Unknown => Ty::Unknown,
                other => return refuse(format!("a field of {other:?}")),
            },
            Expr::Method { receiver, name, args, .. } => {
                let receiver_ty = self.ty(receiver)?;
                if matches!(&receiver_ty, Ty::Other(known) if known == "Path") {
                    match path_method_ty(name, args.len()) {
                        Some(ty) => return Ok(ty),
                        None => return refuse(format!("method {name} with {} arguments on {receiver_ty:?}", args.len())),
                    }
                }
                if is_float(&receiver_ty) {
                    return match float_method_ty(name, args.len()) {
                        Some(ty) => Ok(ty),
                        None => refuse(format!("method {name} with {} arguments on {receiver_ty:?}", args.len())),
                    };
                }
                match (receiver_ty, name.as_str(), args.len()) {
                (Ty::Unknown, ..) => Ty::Unknown,
                (Ty::Str, "split", 1) => list(Ty::Str),
                (Ty::Str, "byte_len" | "count_chars", 0) | (Ty::List(_) | Ty::Map(..), "len", 0) => Ty::Int,
                (Ty::Str, "starts_with" | "ends_with", 1) | (Ty::Regex, "matches", 1) | (Ty::Str | Ty::List(_) | Ty::Map(..), "is_empty", 0) => Ty::Bool,
                (Ty::Str, "byte_slice", 1 | 2) | (Ty::Str, "lower" | "upper" | "trim" | "trim_end", 0) => Ty::Str,
                (Ty::Str, "translate" | "replace", 2) | (Ty::Bytes, "hex", 0) => Ty::Str,
                (Ty::Str, "fields", 0 | 1) => list(Ty::Str),
                (Ty::List(item), "join", 1) if *item == Ty::Str => Ty::Str,
                (Ty::Str, "find", 1 | 2) | (Ty::Str, "byte_at", 1) | (Ty::Str, "ord", 0) => optional(Ty::Int),
                (Ty::Str, "parse_int" | "parse_int_decimal", 0) => Ty::Result(Box::new(Ty::Int)),
                (Ty::Str, "repeat", 1) => Ty::Result(Box::new(Ty::Str)),
                (Ty::Int, "float", 0) => Ty::Other("Float".into()),
                (Ty::Int, "word_and" | "word_or" | "word_xor" | "word_shl" | "word_shr" | "word_sar", 1) => Ty::Int,
                (Ty::Bytes, "len" | "byte_len", 0) => Ty::Int,
                (Ty::Bytes, "is_empty", 0) | (Ty::Bytes, "starts_with" | "ends_with", 1) => Ty::Bool,
                (Ty::Bytes, "byte_at", 1) | (Ty::Bytes, "find", 1 | 2) => optional(Ty::Int),
                (Ty::Bytes, "slice", 1 | 2) => Ty::Bytes,
                (Ty::Bytes, "repeat", 1) => Ty::Result(Box::new(Ty::Bytes)),
                (Ty::Bytes, "compare", 1) => Ty::Record(vec![
                    ("byte".into(), Ty::Int), ("equal".into(), Ty::Bool), ("left".into(), Ty::Int),
                    ("line".into(), Ty::Int), ("right".into(), Ty::Int),
                ]),
                (Ty::Map(key, _), "keys", 0) => list((*key).clone()),
                (Ty::Bytes, "utf8", 0) => Ty::Result(Box::new(Ty::Str)),
                (Ty::Bytes, "decode_lossy", 0) => Ty::Str,
                (Ty::List(value) | Ty::Map(_, value), "get", 1) => Ty::Result(value),
                (Ty::List(item), "push" | "extend", 1) => Ty::List(item),
                (Ty::List(item), "to_set", 0) => Ty::Set(item),
                (Ty::Set(_), "len", 0) => Ty::Int,
                (Ty::Set(_), "is_empty", 0) => Ty::Bool,
                (Ty::Set(item), "to_list", 0) => list((*item).clone()),
                (Ty::Set(item), "add" | "remove", 1) => {
                    let argument = self.ty(&args[0])?;
                    Ty::Set(Box::new(if *item == Ty::Unknown { argument } else { (*item).clone() }))
                }
                (receiver, name, count) => return refuse(format!("method {name} with {count} arguments on {receiver:?}")),
                }
            }
            Expr::Call { function, .. } => match &self.functions[*function].returns {
                Returns::Plain(ty) => ty.clone(),
                Returns::Result(ty) => Ty::Result(Box::new(ty.clone())),
                Returns::Other(kind) => return refuse(format!("a call that returns {kind}")),
            },
            Expr::Match { arms, .. } => {
                let mut ty = Ty::Unknown;
                for (_, value) in arms { ty = join(&ty, &self.ty(value)?)?; }
                ty
            }
            Expr::StrMatch { value, arms, fallback, .. } => {
                if self.ty(value)? != Ty::Str { return refuse("a text match of a value that is not Str"); }
                let mut ty = Ty::Unknown;
                for (_, arm) in arms { ty = join(&ty, &self.ty(arm)?)?; }
                if let Some(fallback) = fallback { ty = join(&ty, &self.ty(fallback)?)?; }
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
            Expr::Require { ty, .. } if *ty == Ty::UInt => Ty::Result(Box::new(Ty::Int)),
            Expr::Require { ty, .. } if unsigned(ty) => return refuse("a requirement of UInt"),
            Expr::Require { ty, .. } => Ty::Result(Box::new(ty.clone())),
            Expr::Comprehension { value, .. } => list(self.ty(value)?),
            Expr::MapComprehension { key, value, .. } => {
                let key_ty = match self.ty(key)? {
                    key @ (Ty::Str | Ty::Int | Ty::Bool | Ty::Bytes) => key,
                    Ty::Other(name) if name == "Path" => Ty::Other(name),
                    Ty::Unknown => Ty::Unknown,
                    other => return refuse(format!("a map key of {other:?}")),
                };
                Ty::Map(Box::new(key_ty), Box::new(self.ty(value)?))
            }
            Expr::Pipeline { input, .. } => match self.ty(input)? {
                ty @ Ty::List(_) => ty,
                other => return refuse(format!("a pipeline over {other:?}")),
            },
            Expr::Block(body) => self.block_ty(body)?,
            Expr::Enumerate { .. } => return refuse("enumerate outside a loop"),
            Expr::Failure(_) => return refuse("an error outside Err"),
            Expr::Refused(construct) => return refuse(construct),
        })
    }

    /// The type of the value a block yields.
    fn block_ty(&mut self, body: &[Stmt]) -> Emit<Ty> {
        Ok(match body.last() {
            Some(Stmt::Value(value)) => self.ty(value)?,
            Some(Stmt::Return(_) | Stmt::Break | Stmt::Continue) => Ty::Unknown,
            _ => Ty::Unit,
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
            Expr::Block(body) | Expr::Capture { body } => return self.infer(body),
            Expr::If { .. } | Expr::Match { .. } | Expr::Fallback { .. } | Expr::Checked { .. }
            | Expr::IfLet { .. } | Expr::IfLetResult { .. }
            | Expr::Ok(_) | Expr::Err(_) | Expr::Try { .. } => {}
            expr if children(expr).into_iter().any(writes) => return refuse("a write inside an operand"),
            _ => {}
        }
        if let Expr::IfLet { slot, value, .. } = expr {
            changed |= self.infer_expr(value)?;
            changed |= self.learn_present(*slot, value)?;
        }
        if let Expr::IfLetResult { ok, slot: Some(slot), value, .. } = expr {
            changed |= self.infer_expr(value)?;
            let ty = self.ty(value)?;
            let Ty::Result(ok_ty) = ty else { return refuse(format!("a Result pattern on {ty:?}")) };
            let bound = if *ok { ok_ty } else { Box::new(Ty::Error(String::new())) };
            changed |= self.learn(*slot, &bound)?;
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
                    pattern => {
                        let ty = self.ty(value)?;
                        changed |= self.learn_pattern(pattern, &ty)?;
                    }
                }
            }
        }
        if let Expr::StrMatch { value, arms, fallback, .. } = expr {
            changed |= self.infer_expr(value)?;
            for (_, arm) in arms { changed |= self.infer_expr(arm)?; }
            if let Some(fallback) = fallback { changed |= self.infer_expr(fallback)?; }
        }
        if let Expr::Comprehension { clauses, .. } = expr {
            for clause in clauses {
                match clause {
                    Clause::For { slot, iter, .. } => {
                        changed |= self.infer_expr(iter)?;
                        changed |= self.learn_item(*slot, iter)?;
                    }
                    Clause::ForDiscard { iter, .. } => changed |= self.infer_expr(iter)?,
                    Clause::ForMap { .. } => return refuse("a map target in a list comprehension"),
                    Clause::If(_) => {}
                }
            }
        }
        if let Expr::MapComprehension { clauses, .. } = expr {
            for clause in clauses {
                match clause {
                    Clause::For { slot, iter, .. } => {
                        changed |= self.infer_expr(iter)?;
                        changed |= self.learn_item(*slot, iter)?;
                    }
                    Clause::ForDiscard { iter, .. } => changed |= self.infer_expr(iter)?,
                    Clause::ForMap { key, value, iter, .. } => {
                        changed |= self.infer_expr(iter)?;
                        if let Ty::Map(entry_key, entry_value) = self.ty(iter)? {
                            if let Some(slot) = key { changed |= self.learn(*slot, &entry_key)?; }
                            if let Some(slot) = value { changed |= self.learn(*slot, &entry_value)?; }
                        }
                    }
                    Clause::If(_) => {}
                }
            }
        }
        if let Expr::Pipeline { input, stages, .. } = expr {
            changed |= self.infer_expr(input)?;
            let Ty::List(item) = self.ty(input)? else { return refuse("a pipeline over anything but a list") };
            for stage in stages {
                match stage {
                    Stage::Where { slot, predicate } => {
                        changed |= self.learn(*slot, &item)?;
                        changed |= self.infer_expr(predicate)?;
                    }
                    Stage::SortBy { slot, key, descending } => {
                        changed |= self.learn(*slot, &item)?;
                        changed |= self.infer_expr(key)?;
                        if let Some(descending) = descending { changed |= self.infer_expr(descending)?; }
                    }
                    Stage::Sort { descending } => {
                        if let Some(descending) = descending { changed |= self.infer_expr(descending)?; }
                    }
                }
            }
        }
        for child in children(expr) { changed |= self.infer_expr(child)?; }
        Ok(changed)
    }

    fn learn_item(&mut self, slot: usize, iter: &Expr) -> Emit<bool> {
        if matches!(iter, Expr::Range { .. }) { return self.learn(slot, &Ty::Int); }
        match self.ty(iter)? {
            Ty::List(item) => self.learn(slot, &item),
            Ty::Bytes => self.learn(slot, &Ty::Int),
            other => refuse(format!("a loop over {other:?}")),
        }
    }

    /// Learns the types a Result pattern binds: the ok type of the subject, or an error.
    fn learn_pattern(&mut self, pattern: &Pattern, ty: &Ty) -> Emit<bool> {
        match pattern {
            Pattern::ResultOk(slot, _) => {
                let Some(slot) = slot else { return Ok(false) };
                let Ty::Result(ok) = ty else { return refuse(format!("a Result pattern on {ty:?}")) };
                self.learn(*slot, &ok)
            }
            Pattern::ResultErr(slot, _) => {
                let Some(slot) = slot else { return Ok(false) };
                self.learn(*slot, &Ty::Error(String::new()))
            }
            Pattern::ErrorTest { fields, .. } => {
                let mut changed = false;
                for (_, field, ty) in fields {
                    match field {
                        Pattern::Bind(slot) => {
                            let field_ty = ty.clone().unwrap_or(Ty::Any);
                            changed |= self.learn(*slot, &field_ty)?;
                        }
                        Pattern::Any | Pattern::Is(_) => {}
                        nested => changed |= self.learn_pattern(nested, &Ty::Error(String::new()))?,
                    }
                }
                Ok(changed)
            }
            Pattern::ResultTest { ok, inner } => {
                let Ty::Result(value) = ty else { return refuse(format!("a Result pattern on {ty:?}")) };
                let bound = if *ok { (**value).clone() } else { Ty::Error(String::new()) };
                self.learn_pattern(inner, &bound)
            }
            Pattern::TagFields { fields, types, .. } => {
                let mut changed = false;
                for (index, field) in fields.iter().enumerate() {
                    let field_ty = types.get(index).and_then(|ty| ty.clone()).unwrap_or(Ty::Any);
                    match field {
                        Pattern::Bind(slot) => changed |= self.learn(*slot, &field_ty)?,
                        Pattern::Any | Pattern::Is(_) | Pattern::Tag(_) => {}
                        nested => changed |= self.learn_pattern(nested, &field_ty)?,
                    }
                }
                Ok(changed)
            }
            Pattern::List { items } => {
                let Ty::List(item) = ty else { return refuse(format!("a list pattern on {ty:?}")) };
                let mut changed = false;
                for pattern in items {
                    match pattern {
                        Pattern::Bind(slot) => changed |= self.learn(*slot, item)?,
                        Pattern::Any | Pattern::Is(_) | Pattern::Tag(_) => {}
                        nested => changed |= self.learn_pattern(nested, item)?,
                    }
                }
                Ok(changed)
            }
            Pattern::Alternation(patterns) => {
                let mut changed = false;
                for pattern in patterns { changed |= self.learn_pattern(pattern, ty)?; }
                Ok(changed)
            }
            Pattern::Bind(_) | Pattern::Any | Pattern::Is(_) | Pattern::Tag(_) => Ok(false),
            Pattern::Refused(construct) => refuse(construct),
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
                Stmt::LetRecord { source, bindings, .. } => {
                    changed |= self.infer_expr(source)?;
                    let source_ty = self.ty(source)?;
                    for (path, slot) in bindings {
                        let mut ty = source_ty.clone();
                        for name in path {
                            let Ty::Record(fields) = ty else { break; };
                            match fields.iter().find(|(own, _)| own == name) {
                                Some((_, field)) => ty = field.clone(),
                                None => { ty = Ty::Unknown; break; }
                            }
                        }
                        if ty != Ty::Unknown { changed |= self.learn(*slot, &ty)?; }
                    }
                }
                Stmt::Guard { slot, value, otherwise } => {
                    changed |= self.infer_expr(value)?;
                    changed |= self.learn_present(*slot, value)?;
                    changed |= self.infer(otherwise)?;
                }
                Stmt::IfLet { slot, value, body, otherwise } => {
                    changed |= self.infer_expr(value)?;
                    changed |= self.learn_present(*slot, value)?;
                    changed |= self.infer(body)?;
                    changed |= self.infer(otherwise)?;
                }
                Stmt::IfLetResult { ok, slot: Some(slot), value, body, otherwise, .. } => {
                    changed |= self.infer_expr(value)?;
                    let ty = self.ty(value)?;
                    let Ty::Result(ok_ty) = ty else { return refuse(format!("a Result pattern on {ty:?}")) };
                    let bound = if *ok { ok_ty } else { Box::new(Ty::Error(String::new())) };
                    changed |= self.learn(*slot, &bound)?;
                    changed |= self.infer(body)?;
                    changed |= self.infer(otherwise)?;
                }
                Stmt::IfLetResult { value, body, otherwise, .. } => {
                    changed |= self.infer_expr(value)?;
                    changed |= self.infer(body)?;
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
                    if let ([Step::Field(name)], Ty::Record(mut fields)) = (&path[..], self.slots[*slot].clone())
                        && let Some(field) = fields.iter_mut().find(|field| field.0 == *name && field.1 == Ty::Null)
                    {
                        field.1 = (*value).clone();
                        changed |= self.learn(*slot, &Ty::Record(fields))?;
                    }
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
                Stmt::Expr { value, .. } | Stmt::Value(value) | Stmt::Return(value) | Stmt::Discard { value } => {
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
                Stmt::Loop { body, .. } => {
                    changed |= self.infer(body)?;
                }
                Stmt::Match { value, arms, .. } => {
                    changed |= self.infer_expr(value)?;
                    let ty = self.ty(value)?;
                    for (pattern, body) in arms {
                        changed |= self.learn_pattern(pattern, &ty)?;
                        changed |= self.infer(body)?;
                    }
                }
                Stmt::StrMatch { value, arms, fallback, .. } => {
                    changed |= self.infer_expr(value)?;
                    for (_, body) in arms { changed |= self.infer(body)?; }
                    if let Some(fallback) = fallback { changed |= self.infer(fallback)?; }
                }
                Stmt::For { slot, iter, body, .. } => {
                    changed |= self.infer_expr(iter)?;
                    changed |= self.learn_item(*slot, iter)?;
                    changed |= self.infer(body)?;
                }
                Stmt::ForEnumerate { index, value, iter, body, .. } => {
                    changed |= self.infer_expr(iter)?;
                    if let Some(slot) = index {
                        changed |= self.learn(*slot, &Ty::Int)?;
                    }
                    if let Some(slot) = value {
                        changed |= self.learn_item(*slot, iter)?;
                    }
                    changed |= self.infer(body)?;
                }
                Stmt::ForMap { key, value, iter, body, .. } => {
                    changed |= self.infer_expr(iter)?;
                    let Ty::Map(key_ty, value_ty) = self.ty(iter)? else { return refuse(format!("a record loop over {:?}", self.ty(iter)?)) };
                    if let Some(slot) = key {
                        changed |= self.learn(*slot, &key_ty)?;
                    }
                    if let Some(slot) = value {
                        changed |= self.learn(*slot, &value_ty)?;
                    }
                    changed |= self.infer(body)?;
                }
                Stmt::Print { args, .. } => {
                    for arg in args { changed |= self.infer_expr(arg)?; }
                }
                Stmt::Defer { value, .. } => {
                    changed |= self.infer_expr(value)?;
                }
                Stmt::Break | Stmt::Continue | Stmt::Default { .. } => {}
                Stmt::Refused(construct) => return refuse(construct),
            }
        }
        Ok(changed)
    }

    /// Reads fields of a parameter that is about to change.
    fn keep(&mut self, fields: &[&Expr]) -> Emit {
        let mut code = String::new();
        let mut kept = Vec::new();
        for field in fields {
            let ty = self.ty(field)?;
            let value = self.borrow_place(field, if scalar(&ty) { part(&ty) } else { ".to_owned()" })?;
            let _ = writeln!(code, "let k{} = {value};", self.kept.len() + kept.len());
            kept.extend(chain(field));
        }
        self.kept.extend(kept);
        Ok(code)
    }

    fn param(&self, slot: usize) -> bool { slot < self.function.params.len() }

    /// Whether the slot holds an R instead of a V.
    fn reference(&self, slot: usize) -> bool { self.param(slot) || self.items.contains(&slot) }

    fn shape(&mut self, ty: &Ty) -> Emit<(usize, Vec<String>)> {
        let Ty::Record(fields) = ty else { return refuse(format!("a record shape of {ty:?}")) };
        let names: Vec<String> = fields.iter().map(|field| field.0.clone()).collect();
        Ok((entry(&mut self.tables.shapes, names.clone()), names))
    }

    /// The shape of a record, and the place of a field in it.
    fn field(&mut self, record: &Ty, name: &str) -> Emit<(usize, usize)> {
        let (shape, names) = self.shape(record)?;
        Ok((shape, names.iter().position(|field| field == name).ok_or("an undeclared field")?))
    }

    fn constant(&mut self, expr: &Expr) -> Option<String> {
        literal(self.tables, expr).map(|code| format!("image.constants[{}]", entry(&mut self.tables.constants, code)))
    }

    /// An operand of a runtime call. When evaluating it needs the runtime for itself (a
    /// call, a comprehension, a pipeline), it is bound to a local first, because the call's
    /// own borrow of the runtime cannot overlap it. Returns the binding and the operand.
    fn operand_read(&mut self, name: &str, expr: &Expr) -> Emit<(String, String)> {
        if !calls(expr) { return Ok((String::new(), self.read(expr)?)); }
        let ty = self.ty(expr)?;
        Ok(match ty {
            Ty::Int | Ty::Bool => (format!("let {name} = {}; ", self.read(expr)?), name.into()),
            Ty::Str => (self.bind_text(name, expr)?, name.into()),
            _ => (self.bind_r(name, expr)?, name.into()),
        })
    }

    /// A runtime-call operand that the call borrows as an `R`.
    fn operand_whole(&mut self, name: &str, expr: &Expr) -> Emit<(String, String)> {
        if !calls(expr) { return Ok((String::new(), self.whole(expr)?)); }
        Ok((self.bind_member(name, expr)?, name.into()))
    }

    /// Wraps a runtime call with the bindings its operands need.
    fn operand_block(bindings: String, call: String) -> String {
        if bindings.is_empty() { call } else { format!("{{ {bindings}{call} }}") }
    }

    /// Whether borrowing the expression borrows something that outlives the statement.
    fn place(&mut self, expr: &Expr) -> Emit<bool> {
        Ok(match expr {
            // A mutable capture is reloaded after an interpreted call or a poll, which could
            // not assign to its local while a borrow of that local is held.
            Expr::Slot(slot) => self.capture(*slot).is_none_or(|capture| !capture.mutable),
            Expr::Str(_) | Expr::Float(_) | Expr::Bytes(_) | Expr::Path(_) | Expr::Tag { .. } | Expr::Prepared { .. } | Expr::PreparedDefault { .. } => true,
            Expr::Variant { .. } => false,
            Expr::List(_) => literal(self.tables, expr).is_some(),
            Expr::Field { base, .. } if matches!(self.ty(base)?, Ty::Error(_)) => false,
            Expr::Index { base, .. } | Expr::FromEnd { base, .. } | Expr::Field { base, .. } => self.place(base)?,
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
        if let Some(kept) = chain(expr).and_then(|own| self.kept.iter().position(|known| *known == own)) {
            return Ok(match (scalar(&self.ty(expr)?), part) {
                (true, "") => return refuse("a borrowed number"),
                (true, _) => format!("k{kept}"),
                (false, ".text()") => format!("k{kept}.text()"),
                (false, _) => format!("k{kept}.borrow(){part}"),
            });
        }
        Ok(match expr {
            Expr::Str(value) if part == ".text()" => format!("{value:?}"),
            Expr::Str(_) | Expr::Float(_) | Expr::List(_) | Expr::Bytes(_) | Expr::Path(_) | Expr::Tag { .. } | Expr::Prepared { .. } | Expr::PreparedDefault { .. } => {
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
                if part == ".int()" && matches!(self.ty(base)?, Ty::List(_)) {
                    if let Expr::Slot(slot) = &**base && self.int_lists.contains(slot) {
                        let (bind, index) = self.operand_read("a0", index)?;
                        return Ok(Self::operand_block(bind, format!("rt.int_list_at(l{slot}, {index}, {})?", at(*span))));
                    }
                    let (bind_base, base) = self.operand_read("a0", base)?;
                    let (bind_index, index) = self.operand_read("a1", index)?;
                    return Ok(Self::operand_block(
                        format!("{bind_base}{bind_index}"),
                        format!("rt.list_int_at({base}, {index}, {})?", at(*span)),
                    ));
                }
                let at_index = match self.ty(base)? {
                    Ty::Map(key, _) if *key == Ty::Str => "text_at",
                    Ty::Map(..) => "int_at",
                    _ => "list_at",
                };
                let (bind_base, base) = self.operand_read("a0", base)?;
                let (bind_index, index) = self.operand_read("a1", index)?;
                Self::operand_block(
                    format!("{bind_base}{bind_index}"),
                    format!("rt.{at_index}({base}, {index}, {})?{part}", at(*span)),
                )
            }
            Expr::FromEnd { base, distance, at: span } => {
                let (bind, base) = self.operand_read("a0", base)?;
                Self::operand_block(bind, format!("rt.from_end({base}, {distance}, {})?{part}", at(*span)))
            }
            Expr::Field { base, name, at: span, .. } if matches!(self.ty(base)?, Ty::Error(_)) => {
                return refuse("a borrowed error field")
            }
            Expr::Field { base, name, at: span, .. } => {
                let base_ty = self.ty(base)?;
                let (shape, field) = self.field(&base_ty, name)?;
                let (bind, base) = self.operand_read("a0", base)?;
                Self::operand_block(
                    bind,
                    format!("image.shape{shape}.field({base}, {field}, {})?{part}", at(*span)),
                )
            }
            Expr::ModuleCall { .. } => return refuse("a borrowed module call"),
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
        if let Expr::Abort { .. } = expr { return self.value(expr, &Ty::Any); }
        let ty = self.ty(expr)?;
        if scalar(&ty) { return self.value(expr, &ty); }
        if self.place(expr)? { return self.borrow_place(expr, part(&ty)); }
        Ok(format!("({}).borrow(){}", self.value(expr, &ty)?, part(&ty)))
    }

    /// Declares `let bytes` as an R for a loop over a value whose borrow must outlive the
    /// binding: a slice or `if` expression yields a temporary, so bind it before borrowing.
    fn bytes_bind(&mut self, expr: &Expr) -> Emit {
        Ok(if self.place(expr)? {
            format!("let bytes = {}; ", self.borrow_place(expr, "")?)
        } else {
            let value = self.value(expr, &Ty::Bytes)?;
            format!("let bytes_value = {value}; let bytes = bytes_value.borrow(); ")
        })
    }

    /// A declaration binding `expr` as an `R` to the local `name`, so a runtime call's
    /// receiver borrow (`&self`) cannot meet a mutable borrow from a call in its argument.
    fn bind_r(&mut self, name: &str, expr: &Expr) -> Emit<String> {
        Ok(if self.place(expr)? {
            format!("let {name} = {}; ", self.borrow_place(expr, "")?)
        } else {
            let value = self.value(expr, &Ty::Any)?;
            format!("let {name}_value = {value}; let {name} = {name}_value.borrow(); ")
        })
    }

    /// Like `bind_r`, for a `&str` argument.
    fn bind_text(&mut self, name: &str, expr: &Expr) -> Emit<String> {
        Ok(if self.place(expr)? {
            format!("let {name} = {}; ", self.borrow_place(expr, ".text()")?)
        } else {
            let value = self.value(expr, &Ty::Str)?;
            format!("let {name}_value = {value}; let {name} = {name}_value.text(); ")
        })
    }

    /// An expression of type R.
    fn whole(&mut self, expr: &Expr) -> Emit {
        let str_param = matches!(expr, Expr::Slot(slot) if self.param(*slot) && self.slots[*slot] == Ty::Str);
        if !scalar(&self.ty(expr)?) && self.place(expr)? && !str_param { return self.borrow_place(expr, ""); }
        Ok(format!("({}).borrow()", self.value(expr, &Ty::Any)?))
    }

    /// `slot = bytes.with_bytes(slot, offset, patch) ?? slot`: the slot hands
    /// its bytes to the patch, which copies only when another binding shares
    /// them, and puts the original back when the range does not fit.
    fn bytes_with_handover(&mut self, slot: usize, value: &Expr) -> Emit<Option<String>> {
        let (with, missing) = match value {
            Expr::Fallback { left, right } => (&**left, &**right),
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Is(Expr::Null), missing), (Pattern::Bind(bound), Expr::Slot(arm))] if *arm == *bound => {
                    (&**value, missing)
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let Expr::BytesWith { data, offset, patch, at: with_at } = with else { return Ok(None) };
        let (Expr::Slot(data_slot), Expr::Slot(fallback_slot)) = (&**data, missing) else { return Ok(None) };
        if *data_slot != slot || *fallback_slot != slot || self.reference(slot) { return Ok(None); }
        if self.ty(data)? != Ty::Bytes || self.ty(offset)? != Ty::Int || self.ty(patch)? != Ty::Bytes { return Ok(None); }
        if uses(offset).contains(&slot) || uses(patch).contains(&slot) { return Ok(None); }
        if writes(offset) || writes(patch) { return Ok(None); }
        let with_at = at(*with_at);
        let offset = self.value(offset, &Ty::Int)?;
        let patch = self.bind_r("patch", patch)?;
        Ok(Some(format!(
            "{{ let offset = {offset}; {patch}match rt.bytes_with_handover(&mut s{slot}, offset, patch, {with_at}) {{ Some(value) => s{slot} = value, None => () }} }}"
        )))
    }

    /// An Option of what the expression finds, for a caller that replaces a failure.
    fn option(&mut self, expr: &Expr) -> Emit<(String, Found)> {
        if let Expr::BytesWith { data, offset, patch, at: span } = expr {
            if self.ty(data)? != Ty::Bytes || self.ty(offset)? != Ty::Int || self.ty(patch)? != Ty::Bytes {
                return refuse("bytes.with_bytes of arguments that are not Bytes, Int and Bytes");
            }
            if calls(data) || calls(offset) || calls(patch) {
                let data = self.value(data, &Ty::Any)?;
                let offset = self.value(offset, &Ty::Int)?;
                let patch = self.value(patch, &Ty::Any)?;
                return Ok((
                    format!("{{ let a0 = {data}; let a1 = {offset}; let a2 = {patch}; rt.bytes_with(a0.borrow(), a1, a2.borrow(), {}) }}", at(*span)),
                    Found::Owned,
                ));
            }
            let offset = self.value(offset, &Ty::Int)?;
            return Ok((format!("rt.bytes_with({}, {offset}, {}, {})", self.read(data)?, self.read(patch)?, at(*span)), Found::Owned));
        }
        if let Expr::ReadBytes { data, width, offset, big, .. } = expr {
            if self.ty(data)? != Ty::Bytes || self.ty(width)? != Ty::Int { return refuse("bytes.read of arguments that are not Bytes and Int"); }
            let offset = match offset {
                Some(offset) if self.ty(offset)? == Ty::Int => Some(offset),
                Some(_) => return refuse("bytes.read with an offset that is not Int"),
                None => None,
            };
            let call = if *big { "bytes_read_be" } else { "bytes_read_le" };
            if calls(data) || calls(width) || offset.is_some_and(|offset| calls(offset)) {
                let data = self.value(data, &Ty::Any)?;
                let width = self.value(width, &Ty::Int)?;
                let offset = match offset { Some(offset) => self.value(offset, &Ty::Int)?, None => "(0_i64)".into() };
                return Ok((
                    format!("{{ let a0 = {data}; let a1 = {width}; let a2 = {offset}; rt.{call}(a0.borrow(), a1, a2) }}"),
                    Found::Int,
                ));
            }
            let offset = match offset { Some(offset) => self.value(offset, &Ty::Int)?, None => "(0_i64)".into() };
            let width = self.value(width, &Ty::Int)?;
            return Ok((format!("rt.{call}({}, {width}, {offset})", self.read(data)?), Found::Int));
        }
        if let Expr::Method { receiver, name, args, .. } = expr {
            match (self.ty(receiver)?, name.as_str(), &args[..]) {
                (Ty::List(_), "get", [index]) => {
                    if !calls(receiver) && !calls(index) {
                        return Ok((format!("{}.get({})", self.read(receiver)?, self.read(index)?), Found::Borrowed));
                    }
                    let index = self.value(index, &Ty::Int)?;
                    if self.place(receiver)? {
                        return Ok((format!("{{ let a1 = {index}; {}.get(a1) }}", self.borrow_place(receiver, "")?), Found::Borrowed));
                    }
                    let receiver = self.value(receiver, &Ty::Any)?;
                    return Ok((format!("{{ let a1 = {index}; ({receiver}).borrow().get(a1).map(|value| value.to_owned()) }}"), Found::Owned));
                }
                (Ty::Map(..), "get", [key]) => {
                    let lookup = match self.ty(key)? {
                        Ty::Str => "text_entry",
                        Ty::Int => "int_entry",
                        other => return refuse(format!("a map key of {other:?}")),
                    };
                    if !calls(receiver) && !calls(key) {
                        return Ok((format!("{}.{lookup}({})", self.read(receiver)?, self.read(key)?), Found::Borrowed));
                    }
                    let bound = if self.ty(key)? == Ty::Str {
                        self.bind_text("a1", key)?
                    } else {
                        format!("let a1 = {}; ", self.value(key, &Ty::Int)?)
                    };
                    if self.place(receiver)? {
                        return Ok((format!("{{ {bound}{}.{lookup}(a1) }}", self.borrow_place(receiver, "")?), Found::Borrowed));
                    }
                    let receiver = self.value(receiver, &Ty::Any)?;
                    return Ok((format!("{{ {bound}({receiver}).borrow().{lookup}(a1).map(|value| value.to_owned()) }}"), Found::Owned));
                }
                (Ty::Str, "find", [needle, start]) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    let needle = self.bind_text("a1", needle)?;
                    let start = self.value(start, &Ty::Int)?;
                    return Ok((format!("{{ {receiver}{needle}let a2 = {start}; rt.text_find(a0, a1, a2) }}"), Found::Int));
                }
                (Ty::Str, "find" | "byte_at", [arg]) => {
                    return Ok((format!("{name}({}, {})", self.read(receiver)?, self.read(arg)?), Found::Int));
                }
                (Ty::Bytes, "byte_at", [arg]) => {
                    return Ok((format!("rt.byte_at({}, {})", self.read(receiver)?, self.read(arg)?), Found::Int));
                }
                (Ty::Bytes, "find", [needle]) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    let needle = self.bind_r("a1", needle)?;
                    return Ok((format!("{{ {receiver}{needle}rt.bytes_find(a0, a1, 0_i64) }}"), Found::Int));
                }
                (Ty::Bytes, "find", [needle, start]) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    let needle = self.bind_r("a1", needle)?;
                    let start = self.value(start, &Ty::Int)?;
                    return Ok((format!("{{ {receiver}{needle}let a2 = {start}; rt.bytes_find(a0, a1, a2) }}"), Found::Int));
                }
                (Ty::Str, "ord" | "parse_int", []) => return Ok((format!("{name}({})", self.read(receiver)?), Found::Int)),
                (Ty::Str, "parse_int_decimal", []) => {
                    let Expr::Method { at: span, .. } = expr else { unreachable!("a method") };
                    return Ok((format!("present(rt.parse_int_decimal_result({}, {}))", self.read(receiver)?, at(*span)), Found::Owned));
                }
                (Ty::Str, "repeat", [count]) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    let count = self.value(count, &Ty::Int)?;
                    return Ok((format!("{{ {receiver}let a1 = {count}; present(rt.text_repeat(a0, a1)) }}"), Found::Owned));
                }
                (Ty::Bytes, "repeat", [count]) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    let count = self.value(count, &Ty::Int)?;
                    return Ok((format!("{{ {receiver}let a1 = {count}; present(rt.bytes_repeat(a0, a1)) }}"), Found::Owned));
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
        Ok(match (found, scalar(want)) {
            (Found::Int, true) => "value".into(),
            (Found::Int, false) => "V::int(value)".into(),
            (Found::Borrowed, true) => format!("value{}", part(want)),
            (Found::Borrowed, false) => "value.to_owned()".into(),
            (Found::Owned, true) => format!("value.borrow(){}", part(want)),
            (Found::Owned, false) => "value".into(),
        })
    }

    /// Binds `expr` as the `R` local `name`, owning its V first when it is a number or a `Str` parameter.
    fn bind_member(&mut self, name: &str, expr: &Expr) -> Emit<String> {
        let ty = self.ty(expr)?;
        let str_param = matches!(expr, Expr::Slot(slot) if self.param(*slot) && self.slots[*slot] == Ty::Str);
        if !scalar(&ty) && self.place(expr)? && !str_param {
            Ok(format!("let {name} = {}; ", self.borrow_place(expr, "")?))
        } else {
            let value = self.value(expr, &Ty::Any)?;
            Ok(format!("let {name}_value = {value}; let {name} = {name}_value.borrow(); "))
        }
    }

    /// A pure method call on a runtime value: the value it returns, or a `Result` raising its `Err`.
    fn method_call(&mut self, expr: &Expr, result: bool, plain: &str, failing: &str) -> Emit<String> {
        let Expr::Method { receiver, name, args, at: span } = expr else { return refuse("a method of nothing") };
        let receiver = self.bind_r("a0", receiver)?;
        let mut code = format!("{{ {receiver}");
        let mut names = Vec::new();
        for (index, arg) in args.iter().enumerate() {
            let value = self.value(arg, &Ty::Any)?;
            let _ = write!(code, "let a{} = {value}; ", index + 1);
            names.push(format!("a{}", index + 1));
        }
        let (method, unwrap) = if result { (failing, "") } else { (plain, "?") };
        let _ = write!(code, "rt.{method}(a0, {name:?}, vec![{}], {}){unwrap} }}", names.join(", "), at(*span));
        Ok(code)
    }

    /// A pure `Path` method call: the value it returns, or a `Result` raising its `Err`.
    fn path_method_call(&mut self, expr: &Expr, result: bool) -> Emit<String> {
        self.method_call(expr, result, "path_method", "path_method_result")
    }

    /// A pure `Float` method call: the value it returns, or a `Result` raising its `Err`.
    fn float_method_call(&mut self, expr: &Expr, result: bool) -> Emit<String> {
        self.method_call(expr, result, "value_method", "value_method_result")
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, span: At) -> Emit {
        let (left_ty, right_ty) = (self.ty(left)?, self.ty(right)?);
        if matches!(op, BinaryOp::In | BinaryOp::NotIn) {
            let found = match (right, &right_ty) {
                (Expr::List(items), _) if left_ty == Ty::Str && literal(self.tables, right).is_some() => {
                    let items: Vec<String> = items.iter().filter_map(|item| match item {
                        Expr::Str(value) => Some(format!("{value:?}")),
                        _ => None,
                    }).collect();
                    format!("matches!({}, {})", self.read(left)?, items.join(" | "))
                }
                (Expr::List(items), _) if left_ty == Ty::Int && literal(self.tables, right).is_some() => {
                    let items: Vec<String> = items.iter().filter_map(|item| match item {
                        Expr::Int(value) => Some(format!("{value}_i64")),
                        _ => None,
                    }).collect();
                    format!("matches!({}, {})", self.read(left)?, items.join(" | "))
                }
                (_, Ty::Str) if left_ty == Ty::Str => format!("text_in({}, {})", self.read(left)?, self.read(right)?),
                (_, Ty::List(item)) if left_ty == **item && (scalar(item) || matches!(**item, Ty::Str | Ty::Tag(_))) => {
                    if calls(left) || calls(right) {
                        let needle = self.bind_member("a0", left)?;
                        let list = self.bind_r("a1", right)?;
                        format!("{{ {needle}{list}rt.member(a0, a1, {})? }}", at(span))
                    } else {
                        format!("rt.member({}, {}, {})?", self.whole(left)?, self.read(right)?, at(span))
                    }
                }
                (_, Ty::Map(key, _)) if fits(&left_ty, key) => {
                    if calls(left) || calls(right) {
                        let needle = self.bind_member("a0", left)?;
                        let map = self.bind_r("a1", right)?;
                        format!("{{ {needle}{map}rt.member(a0, a1, {})? }}", at(span))
                    } else {
                        format!("rt.member({}, {}, {})?", self.whole(left)?, self.read(right)?, at(span))
                    }
                }
                (_, Ty::Set(item)) if fits(&left_ty, item) => {
                    if calls(left) || calls(right) {
                        let needle = self.bind_member("a0", left)?;
                        let set = self.bind_r("a1", right)?;
                        format!("{{ {needle}{set}rt.member(a0, a1, {})? }}", at(span))
                    } else {
                        format!("rt.member({}, {}, {})?", self.whole(left)?, self.read(right)?, at(span))
                    }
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
            BinaryOp::Div => "div",
            BinaryOp::Rem => "rem",
            other => return refuse(format!("operator {other:?}")),
        };
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne) && !(left_ty == right_ty && (scalar(&left_ty) || left_ty == Ty::Str)) {
            let not = if op == BinaryOp::Eq { "" } else { "!" };
            for (value, variant) in [(left, right), (right, left)] {
                if let Expr::Tag { variant, .. } = variant && left_ty == right_ty { return Ok(format!("{not}{}.is({variant:?})", self.whole(value)?)); }
            }
            if left_ty == optional(Ty::Int) && right_ty == Ty::Int && matches!(left, Expr::Method { .. }) {
                return Ok(format!("({} {symbol} Some({}))", self.option(left)?.0, self.read(right)?));
            }
            if !fits(&left_ty, &right_ty) && !fits(&right_ty, &left_ty) { return refuse(format!("operator {op:?} on {left_ty:?} and {right_ty:?}")); }
            return Ok(format!("{not}same({}, {})", self.whole(left)?, self.whole(right)?));
        }
        if left_ty == right_ty && is_float(&left_ty) && matches!(op, BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge) {
            return Ok(format!("({}.float() {symbol} {}.float())", self.read(left)?, self.read(right)?));
        }
        let covered = left_ty == right_ty && match op {
            BinaryOp::And | BinaryOp::Or => left_ty == Ty::Bool,
            BinaryOp::Eq | BinaryOp::Ne => scalar(&left_ty) || left_ty == Ty::Str,
            _ => left_ty == Ty::Int,
        };
        if !covered { return refuse(format!("operator {op:?} on {left_ty:?} and {right_ty:?}")); }
        let (left_code, right_code) = (self.read(left)?, self.read(right)?);
        Ok(match op {
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem if calls(left) || calls(right) => {
                format!("{{ let left = {left_code}; let right = {right_code}; rt.{symbol}(left, right, {})? }}", at(span))
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => format!("rt.{symbol}({left_code}, {right_code}, {})?", at(span)),
            _ => format!("({left_code} {symbol} {right_code})"),
        })
    }

    fn unsigned(&mut self, check: &Check, place: &str, value: String, span: At) -> String {
        format!("{{ let value = {value}; rt.unsigned(value, {place:?}, {:?}, {})? }}", check.name, at(span))
    }

    /// The statements of a block and then what `last` makes of its value.
    fn value_block(&mut self, body: &[Stmt], payload: &str, last: impl FnOnce(&mut Self, &Expr) -> Emit) -> Emit {
        if body.iter().any(|statement| matches!(statement, Stmt::Defer { .. })) {
            return match body.split_last() {
                Some((Stmt::Value(value), rest)) => {
                    self.flow_region(rest, payload, |own| last(own, value))
                }
                _ if payload == "()" => {
                    let region = self.flow_region(body, "()", |_| Ok("()".into()))?;
                    Ok(format!("{{ {region} }}"))
                }
                Some((Stmt::Return(_) | Stmt::Break | Stmt::Continue, _)) => {
                    let region = self.flow_region(body, "()", |_| Ok("()".into()))?;
                    Ok(format!("{{ {region} }}"))
                }
                _ => refuse("a block without a value"),
            };
        }
        Ok(match body.split_last() {
            Some((Stmt::Value(value), rest)) => {
                let code = self.block(rest)?;
                let mut own = used_once(value);
                own.retain(|own| rest.iter().any(|statement| matches!(statement, Stmt::Let { slot, .. } if slot == own)));
                let outer = self.last.len();
                if self.closures == 0 { self.last.extend(own); }
                let value = last(self, value);
                self.last.truncate(outer);
                format!("{{ {code}{} }}", value?)
            }
            Some((Stmt::Return(_) | Stmt::Break | Stmt::Continue, _)) => format!("{{ {} }}", self.block(body)?),
            _ if payload == "()" => format!("{{ {} }}", self.block(body)?),
            _ => return refuse("a block without a value"),
        })
    }

    /// The Rust type of the function's return value.
    fn ret_rust(&self) -> &'static str {
        match &self.function.returns {
            Returns::Plain(ty) | Returns::Result(ty) => rust_type(ty, false),
            Returns::Other(_) => "V",
        }
    }

    /// A `return` of the enclosing function with the shaped result in `result`.
    fn flow_return(&self, result: &str) -> String {
        if self.closures > 0 { format!("return Ok(Flow::Return({result}))") } else { format!("return {result}") }
    }

    fn flow_break(&self) -> String {
        if self.loops > 0 { "break".into() } else if self.closures > 0 { "return Ok(Flow::Break)".into() } else { "unreachable!(\"break outside a loop\")".into() }
    }

    fn flow_continue(&self) -> String {
        if self.loops > 0 { "continue".into() } else if self.closures > 0 { "return Ok(Flow::Continue)".into() } else { "unreachable!(\"continue outside a loop\")".into() }
    }

    /// `exit status`: a diverging expression that aborts the script.
    fn abort_code(&mut self, status: &Expr, span: At) -> Emit {
        if self.ty(status)? != Ty::Int { return refuse("an exit status that is not Int"); }
        let status = self.value(status, &Ty::Int)?;
        Ok(format!("{{ let status = {status}; return Err(rt.abort(status, {})) }}", at(span)))
    }

    /// Declarations for block slots hoisted out of a defer closure.
    fn hoist_declarations(&self, slots: &[usize]) -> String {
        let mut code = String::new();
        for slot in slots {
            let (rust, init) = match &self.slots[*slot] {
                Ty::Int => ("i64", "0"),
                Ty::Bool => ("bool", "false"),
                _ => ("V", "V::unit()"),
            };
            let _ = writeln!(code, "let mut s{slot}: {rust} = {init};");
        }
        code
    }

    /// A block that may have defers, as a `Result<Flow<payload, ret>, Exit>`.
    fn flow_outcome(&mut self, body: &[Stmt], payload: &str, tail: impl FnOnce(&mut Self) -> Emit<String>) -> Emit {
        let mut names: Vec<Option<String>> = Vec::with_capacity(body.len());
        let mut defers: Vec<(String, DeferKind, &Expr, At)> = Vec::new();
        for statement in body {
            match statement {
                Stmt::Defer { value, kind, at } => {
                    let name = format!("d{}", defers.len());
                    defers.push((name.clone(), *kind, value, *at));
                    names.push(Some(name));
                }
                _ => names.push(None),
            }
        }
        let ret = self.ret_rust();
        let mut hoisted: Vec<usize> = Vec::new();
        for statement in body {
            match statement {
                Stmt::Let { slot, .. } | Stmt::Guard { slot, .. } if !hoisted.contains(slot) => hoisted.push(*slot),
                _ => {}
            }
        }
        self.closures += 1;
        let saved_loops = std::mem::replace(&mut self.loops, 0);
        let outer_hoisted = self.hoisted.len();
        self.hoisted.extend(hoisted.iter().copied());
        let inner = (|| -> Emit<String> {
            let mut code = String::new();
            for (statement, name) in body.iter().zip(&names) {
                match (statement, name) {
                    (Stmt::Defer { .. }, Some(name)) => { let _ = writeln!(code, "__{name} = true;"); }
                    _ => {
                        let statement = self.statement(statement)?;
                        code.push_str(&statement);
                        code.push('\n');
                    }
                }
            }
            let tail = tail(self)?;
            let _ = writeln!(code, "let value = {{ {tail} }}; Ok(Flow::Normal(value))");
            Ok(code)
        })();
        self.loops = saved_loops;
        self.closures -= 1;
        self.hoisted.truncate(outer_hoisted);
        let inner = inner?;
        let mut code = String::from("{\n");
        code.push_str(&self.hoist_declarations(&hoisted));
        for (name, ..) in &defers { let _ = writeln!(code, "let mut __{name} = false;"); }
        let _ = writeln!(code, "let __outcome: Result<Flow<{payload}, {ret}>, Exit> = (|| -> Result<Flow<{payload}, {ret}>, Exit> {{\n{inner}}})();");
        let _ = writeln!(code, "let mut __failed: bool = match &__outcome {{ Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false }};");
        let _ = writeln!(code, "let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));");
        let _ = writeln!(code, "let mut __cleanup: Option<Exit> = None;");
        let cleanup = if matches!(self.function.returns, Returns::Result(_)) { "cleanup_exit_result" } else { "cleanup_exit" };
        for (name, kind, value, span) in defers.iter().rev() {
            let condition = match kind {
                DeferKind::Always => format!("__{name}"),
                DeferKind::OnError => format!("__{name} && __failed"),
                DeferKind::ManagedRelease => return refuse("a managed-release defer"),
            };
            let action = self.defer_action(value, *span)?;
            let at_text = at(*span);
            let _ = writeln!(code,
                "if {condition} {{\n    match (|| -> Result<(), Exit> {{ {action} Ok(()) }})() {{\n        Ok(()) => {{}}\n        Err(exit) => {{\n            let error = rt.defer_failure(exit, {at_text});\n            __failed = true;\n            if __cleanup.is_none() && __primary_failed {{ rt.report_cleanup_error(&error, {at_text}); }} else if __cleanup.is_none() {{ __cleanup = Some(rt.{cleanup}(error)); }} else {{ rt.report_cleanup_error(&error, {at_text}); }}\n        }}\n    }}\n}}");
        }
        let _ = writeln!(code, "match __cleanup {{ Some(exit) => Err(exit), None => __outcome }}");
        code.push('}');
        Ok(code)
    }

    /// A block that may have defers, as the value it completes with.
    fn flow_region(&mut self, body: &[Stmt], payload: &str, tail: impl FnOnce(&mut Self) -> Emit<String>) -> Emit {
        let outcome = self.flow_outcome(body, payload, tail)?;
        let returned = self.flow_return("result");
        let broken = self.flow_break();
        let continued = self.flow_continue();
        Ok(format!(
            "{{ match {outcome} {{ Ok(Flow::Normal(value)) => value, Ok(Flow::Return(result)) => {{ {returned} }}, Ok(Flow::Break) => {{ {broken} }}, Ok(Flow::Continue) => {{ {continued} }}, Err(exit) => return Err(exit) }} }}"
        ))
    }

    /// The statements of a deferred action, failing the action through `Exit`.
    fn defer_action(&mut self, value: &Expr, span: At) -> Emit<String> {
        Ok(match self.ty(value)? {
            Ty::Unit => format!("let _ = {}; ", self.value(value, &Ty::Unit)?),
            Ty::Result(_) | Ty::Unknown | Ty::Any => {
                let evaluated = self.value(value, &Ty::Any)?;
                format!("let value = {evaluated}; rt.defer_value(value, {})?; ", at(span))
            }
            other => return refuse(format!("a deferred {other:?}")),
        })
    }

    /// `try { ... }`: its body completes with `want`, or its failure is the Result's `Err`.
    fn capture_attempt(&mut self, body: &[Stmt], want: &Ty) -> Emit {
        let payload = rust_type(want, false);
        let outcome = match body.split_last() {
            Some((Stmt::Value(value), rest)) => {
                let region = self.flow_outcome(rest, payload, |own| own.value(value, want));
                self.capture_outcome(region?, want)?
            }
            _ => {
                let region = self.flow_outcome(body, "()", |_| Ok("()".into()))?;
                self.capture_outcome(region, want)?
            }
        };
        Ok(outcome)
    }

    fn capture_outcome(&mut self, outcome: String, want: &Ty) -> Emit<String> {
        let returned = self.flow_return("result");
        let broken = self.flow_break();
        let continued = self.flow_continue();
        let payload = rust_type(want, false);
        let normal = if *want == Ty::Unit { "Ok(value)".to_string() } else { format!("Ok::<{payload}, Exit>(value)") };
        Ok(format!(
            "{{ match {outcome} {{ Ok(Flow::Normal(value)) => {normal}, Ok(Flow::Return(result)) => {{ {returned} }}, Ok(Flow::Break) => {{ {broken} }}, Ok(Flow::Continue) => {{ {continued} }}, Err(exit) => Err(rt.captured(exit)) }} }}"
        ))
    }

    /// An expression that a slot of type `want` can own: i64, bool, () or V.
    fn value(&mut self, expr: &Expr, want: &Ty) -> Emit {
        Ok(match expr {
            Expr::Abort { status, at } => self.abort_code(status, *at)?,
            Expr::If { branches, otherwise } => {
                if let Some(value) = negated(expr) && *want == Ty::Bool { return Ok(format!("!({})", self.read(value)?)); }
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.read(condition)?, self.value(value, want)?);
                }
                format!("({code}{{ {} }})", self.value(otherwise, want)?)
            }
            Expr::IfLet { slot, value, then, otherwise } => {
                let ty = self.slots[*slot].clone();
                let Ty::Optional(found) = self.ty(value)? else { return refuse("an if let on a value that is never null") };
                let (lookup, kind) = self.option(value)?;
                let (then_code, otherwise_code) = (self.value(then, want)?, self.value(otherwise, want)?);
                let bound = Self::found(kind, &found, &ty)?;
                format!("match {lookup} {{ Some(value) => {{ let mut s{slot} = {bound}; {then_code} }}, None => {{ {otherwise_code} }} }}")
            }
            Expr::IfLetResult { ok, slot, unit_only, value, then, otherwise } => {
                let Ty::Result(ok_ty) = self.ty(value)? else { return refuse("a Result condition on a value that is not a Result") };
                let (then_code, otherwise_code) = (self.value(then, want)?, self.value(otherwise, want)?);
                let test = format!("subject.borrow().{}({unit_only})", if *ok { "result_ok" } else { "result_err" });
                match slot {
                    Some(slot) => {
                        let bound_ty = if *ok { (*ok_ty).clone() } else { Ty::Error(String::new()) };
                        let bound = Self::found(Found::Owned, &bound_ty, &self.slots[*slot])?;
                        format!(
                            "{{ let subject = {}; match {test} {{ Some(value) => {{ let mut s{slot} = {bound}; {then_code} }}, None => {{ {otherwise_code} }} }} }}",
                            self.value(value, &Ty::Any)?,
                        )
                    }
                    None => format!(
                        "{{ let subject = {}; if {test}.is_some() {{ {then_code} }} else {{ {otherwise_code} }} }}",
                        self.value(value, &Ty::Any)?,
                    ),
                }
            }
            Expr::StrMatch { value, arms, fallback, at: _ } => {
                if self.ty(value)? != Ty::Str { return refuse("a text match of a value that is not Str"); }
                let Some(fallback) = fallback else { return refuse("a text match without an else arm") };
                let mut code = format!("{{ let subject = {}; match subject.borrow().text() {{ ", self.value(value, &Ty::Any)?);
                for (key, arm) in arms {
                    let _ = write!(code, "{key:?} => {{ {} }}, ", self.value(arm, want)?);
                }
                let _ = write!(code, "_ => {{ {} }}", self.value(fallback, want)?);
                format!("{code} }} }}")
            }
            Expr::Block(body) if body.is_empty() => self.converted("()".into(), &Ty::Unit, want)?,
            Expr::Block(body) => {
                let payload = rust_type(want, false);
                self.value_block(body, payload, |own, value| own.value(value, want))?
            }
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Bind(slot), arm)] => self.bound(*slot, value, arm, want)?,
                [(Pattern::Is(Expr::Null), missing), (Pattern::Bind(slot), arm)] => {
                    let ty = match self.ty(value)? {
                        Ty::Optional(ty) => ty,
                        Ty::Null | Ty::Any | Ty::Unknown => return refuse("a match for null on a value that may be null"),
                        _ => return self.bound(*slot, value, arm, want),
                    };
                    let (lookup, found) = self.option(value)?;
                    let bound = Self::found(found, &ty, &self.slots[*slot])?;
                    let (missing, arm) = (self.value(missing, want)?, self.value(arm, want)?);
                    format!("match {lookup} {{ None => {missing}, Some(value) => {{ let s{slot} = {bound}; {arm} }} }}")
                }
                _ => self.choice(value, arms, want)?,
            },
            Expr::Fallback { left, right } => {
                let right = self.value(right, want)?;
                let raised = match **left {
                    Expr::Method { ref name, .. } => name == "utf8",
                    _ => true,
                };
                match self.ty(left)? {
                    Ty::Result(_) if raised => format!(
                        "match {} {{ Ok(value) => value, Err(exit) => {{ rt.caught(exit)?; {right} }} }}",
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
                let code = if scalar(&ty) { self.scalar(expr)? } else { self.owned(expr)? };
                self.converted(code, &ty, want)?
            }
        })
    }

    /// The arms of a match over a value of type `ty` tried in order; `body` is the Rust of one arm.
    fn chain<'p>(
        &mut self,
        value: &Expr,
        ty: &Ty,
        patterns: impl Iterator<Item = &'p Pattern>,
        mut body: impl FnMut(&mut Self, usize) -> Emit<String>,
    ) -> Emit<String> {
        let mut code = format!("{{ let subject = {}; ", self.value(value, &Ty::Any)?);
        for (index, pattern) in patterns.enumerate() {
            let arm = body(self, index)?;
            match pattern {
                Pattern::Any => return Ok(format!("{code}{{ {arm} }} }}")),
                Pattern::Tag(variant) if matches!(ty, Ty::Tag(_)) => {
                    let _ = write!(code, "if subject.borrow().is({variant:?}) {{ {arm} }} else ");
                }
                Pattern::TagFields { variant, fields, types } if matches!(ty, Ty::Tag(_)) => {
                    let mut conds = vec![
                        format!("subject.borrow().is({variant:?})"),
                        format!("subject.borrow().tag_arity() == {}", fields.len()),
                    ];
                    let mut binds = String::new();
                    for (index, field) in fields.iter().enumerate() {
                        let field_ty = types.get(index).and_then(|ty| ty.clone()).unwrap_or(Ty::Any);
                        let place = format!("subject.borrow().tag_field({index}, {})?", at(At(0, 0, 0)));
                        self.field_match(&place, &field_ty, field, &mut conds, &mut binds)?;
                    }
                    let _ = write!(code, "if {} {{ {binds}{arm} }} else ", conds.join(" && "));
                }
                Pattern::List { items } if matches!(ty, Ty::List(_)) => {
                    let Ty::List(item) = ty else { unreachable!("a list subject") };
                    let mut conds = vec![format!("subject.borrow().list_count() == {}", items.len())];
                    let mut binds = String::new();
                    for (index, pattern) in items.iter().enumerate() {
                        let place = format!("subject.borrow().get({index}_i64).expect(\"index in list\")");
                        self.field_match(&place, item, pattern, &mut conds, &mut binds)?;
                    }
                    let _ = write!(code, "if {} {{ {binds}{arm} }} else ", conds.join(" && "));
                }
                Pattern::Is(literal) => {
                    let _ = write!(code, "if same(subject.borrow(), {}) {{ {arm} }} else ", self.whole(literal)?);
                }
                Pattern::ErrorTest { family, variant, fields } => {
                    let mut conds = vec![format!("subject.borrow().error_is({family:?}, {variant:?})")];
                    let mut binds = String::new();
                    for (name, field, field_ty) in fields {
                        match field {
                            Pattern::Any => {}
                            Pattern::Bind(slot) => {
                                conds.push(format!("subject.borrow().error_field({name:?}).is_some()"));
                                let bound = self.bound_field(slot, field_ty)?;
                                let _ = write!(binds, "let field{slot} = subject.borrow().error_field({name:?}).expect(\"a checked error field\"); let mut s{slot} = {bound}; ");
                            }
                            Pattern::Is(literal) => {
                                let whole = self.whole(literal)?;
                                conds.push(format!("subject.borrow().error_field({name:?}).is_some_and(|field| same(field.borrow(), {whole}))"));
                            }
                            _ => return refuse("a nested pattern inside an error pattern"),
                        }
                    }
                    let _ = write!(code, "if {} {{ {binds}{arm} }} else ", conds.join(" && "));
                }
                Pattern::ResultTest { ok, inner } => {
                    let test = format!("subject.borrow().{}", if *ok { "result_ok(false)" } else { "result_err(false)" });
                    let mut conds: Vec<String> = Vec::new();
                    let mut binds = String::new();
                    self.inner_match("value", inner, &mut conds, &mut binds)?;
                    let guard = if conds.is_empty() { String::new() } else { format!(" && {}", conds.join(" && ")) };
                    let _ = write!(code, "if let Some(value) = {test}{guard} {{ {binds}{arm} }} else ");
                }
                Pattern::ResultOk(slot, unit_only) if matches!(ty, Ty::Result(_)) => {
                    let Ty::Result(ok) = ty else { unreachable!("a Result subject") };
                    let test = format!("subject.borrow().result_ok({unit_only})");
                    match slot {
                        Some(slot) => {
                            let bound = Self::found(Found::Owned, ok, &self.slots[*slot])?;
                            let _ = write!(code, "if let Some(value) = {test} {{ let mut s{slot} = {bound}; {arm} }} else ");
                        }
                        None => { let _ = write!(code, "if {test}.is_some() {{ {arm} }} else "); }
                    }
                }
                Pattern::ResultErr(slot, unit_only) if matches!(ty, Ty::Result(_)) => {
                    let test = format!("subject.borrow().result_err({unit_only})");
                    match slot {
                        Some(slot) => {
                            let error = Ty::Error(String::new());
                            let bound = Self::found(Found::Owned, &error, &self.slots[*slot])?;
                            let _ = write!(code, "if let Some(value) = {test} {{ let mut s{slot} = {bound}; {arm} }} else ");
                        }
                        None => { let _ = write!(code, "if {test}.is_some() {{ {arm} }} else "); }
                    }
                }
                Pattern::Alternation(patterns) => {
                    let condition = self.alternative_conditions("subject.borrow()", ty, patterns)?;
                    let _ = write!(code, "if {condition} {{ {arm} }} else ");
                }
                _ => return refuse("a match with a pattern among others"),
            }
        }
        if !matches!(ty, Ty::Tag(_) | Ty::Result(_)) { return refuse(format!("a match on {ty:?} without a last arm")); }
        Ok(format!("{code}{{ unreachable!(\"a match that names every variant\") }} }}"))
    }

    /// The condition under which an or-pattern arm matches `place`; its alternatives
    /// bind nothing.
    fn alternative_conditions(&mut self, place: &str, ty: &Ty, patterns: &[Pattern]) -> Emit<String> {
        let mut parts = Vec::new();
        for pattern in patterns {
            if matches!(pattern, Pattern::Any) { return Ok("true".into()); }
            let mut conds = Vec::new();
            let mut binds = String::new();
            self.field_match(place, ty, pattern, &mut conds, &mut binds)?;
            if !binds.is_empty() { return refuse("a binding in an alternation pattern"); }
            parts.push(if conds.is_empty() { "true".into() } else { format!("({})", conds.join(" && ")) });
        }
        Ok(parts.join(" || "))
    }

    /// The value bound from the owned `field{slot}` of an error payload to the slot's type.
    fn bound_field(&mut self, slot: &usize, field_ty: &Option<Ty>) -> Emit<String> {
        let field_ty = field_ty.clone().unwrap_or(Ty::Any);
        let want = &self.slots[*slot];
        if !fits(&field_ty, want) || scalar(want) && field_ty != *want {
            return refuse(format!("an error field of {field_ty:?} for {want:?}"));
        }
        Ok(match scalar(want) {
            true => format!("field{slot}.borrow(){}", part(want)),
            false => format!("field{slot}"),
        })
    }

    /// Conditions and bindings that match `pattern` against the owned `place` of a
    /// nested Result or error value (an `R`-borrowed check on `place.borrow()`).
    fn inner_match(&mut self, place: &str, pattern: &Pattern, conds: &mut Vec<String>, binds: &mut String) -> Emit<()> {
        match pattern {
            Pattern::Any => {}
            Pattern::Bind(slot) => {
                let _ = write!(binds, "let mut s{slot} = {place}; ");
            }
            Pattern::Is(literal) => {
                let whole = self.whole(literal)?;
                conds.push(format!("same({place}.borrow(), {whole})"));
            }
            Pattern::ErrorTest { family, variant, fields } => {
                conds.push(format!("{place}.borrow().error_is({family:?}, {variant:?})"));
                for (name, field, field_ty) in fields {
                    match field {
                        Pattern::Any => {}
                        Pattern::Bind(slot) => {
                            conds.push(format!("{place}.borrow().error_field({name:?}).is_some()"));
                            let bound = self.bound_field(slot, field_ty)?;
                            let _ = write!(binds, "let field{slot} = {place}.borrow().error_field({name:?}).expect(\"a checked error field\"); let mut s{slot} = {bound}; ");
                        }
                        Pattern::Is(literal) => {
                            let whole = self.whole(literal)?;
                            conds.push(format!("{place}.borrow().error_field({name:?}).is_some_and(|field| same(field.borrow(), {whole}))"));
                        }
                        _ => return refuse("a nested pattern inside an error pattern"),
                    }
                }
            }
            _ => return refuse("a nested pattern inside a Result pattern"),
        }
        Ok(())
    }

    /// One field pattern of a `TagFields` arm: conditions on the borrowed `place`
    /// and the bindings its slots receive when the whole arm matches.
    fn field_match(
        &mut self,
        place: &str,
        ty: &Ty,
        pattern: &Pattern,
        conds: &mut Vec<String>,
        binds: &mut String,
    ) -> Emit<()> {
        match pattern {
            Pattern::Any => {}
            Pattern::Bind(slot) => {
                let want = &self.slots[*slot];
                if !fits(ty, want) || scalar(want) && ty != want {
                    return refuse(format!("a lookup of {ty:?} for {want:?}"));
                }
                let bound = match scalar(want) {
                    true => format!("field{slot}{}", part(want)),
                    false => format!("field{slot}.to_owned()"),
                };
                let _ = write!(binds, "let field{slot} = {place}; let mut s{slot} = {bound}; ");
            }
            Pattern::Is(literal) => {
                let whole = self.whole(literal)?;
                conds.push(format!("same({place}, {whole})"));
            }
            Pattern::Tag(variant) if matches!(ty, Ty::Tag(_)) => {
                conds.push(format!("({place}).is({variant:?})"));
            }
            Pattern::TagFields { variant, fields, types } if matches!(ty, Ty::Tag(_)) => {
                conds.push(format!("({place}).is({variant:?})"));
                conds.push(format!("({place}).tag_arity() == {}", fields.len()));
                for (index, field) in fields.iter().enumerate() {
                    let field_ty = types.get(index).and_then(|ty| ty.clone()).unwrap_or(Ty::Any);
                    let child = format!("({place}).tag_field({index}, {})?", at(At(0, 0, 0)));
                    self.field_match(&child, &field_ty, field, conds, binds)?;
                }
            }
            Pattern::List { items } if matches!(ty, Ty::List(_)) => {
                let Ty::List(item) = ty else { unreachable!("a list field") };
                conds.push(format!("({place}).list_count() == {}", items.len()));
                for (index, pattern) in items.iter().enumerate() {
                    let child = format!("({place}).get({index}_i64).expect(\"index in list\")");
                    self.field_match(&child, item, pattern, conds, binds)?;
                }
            }
            _ => return refuse("a nested pattern inside a variant pattern"),
        }
        Ok(())
    }

    /// List pipeline stages (`where`, `sort-by`, `sort`) over the input list, in order.
    fn pipeline(&mut self, input: &Expr, stages: &[Stage], span: At) -> Emit {
        let Ty::List(item) = self.ty(input)? else { return refuse("a pipeline over anything but a list") };
        let item = *item;
        let span_at = at(span);
        let mut code = format!("{{ let mut pipeline = {}; ", self.value(input, &Ty::Any)?);
        for stage in stages {
            match stage {
                Stage::Where { slot, predicate } => {
                    let bound = Self::found(Found::Borrowed, &item, &self.slots[*slot])?;
                    let keep = self.read(predicate)?;
                    let poll = self.poll_sync(span);
                    let _ = write!(code,
                        "pipeline = {{ let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count {{ {poll}; let value = input.borrow().get(position).expect(\"index in list\"); let mut s{slot} = {bound}; if {keep} {{ out.push(value.to_owned()); }} position += 1; }} V::list(out) }}; ",
                    );
                }
                Stage::SortBy { slot, key, descending } => {
                    let bound = Self::found(Found::Borrowed, &item, &self.slots[*slot])?;
                    let key_value = self.value(key, &Ty::Any)?;
                    let desc = match descending { Some(desc) => self.read(desc)?, None => "false".into() };
                    let poll = self.poll_sync(span);
                    let _ = write!(code,
                        "pipeline = {{ let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count {{ {poll}; let value = input.borrow().get(position).expect(\"index in list\"); let mut s{slot} = {bound}; let key = {key_value}; pairs.push((key, value.to_owned())); position += 1; }} rt.sort_pairs(&mut pairs, {desc}, {span_at})? }}; ",
                    );
                }
                Stage::Sort { descending } => {
                    let desc = match descending { Some(desc) => self.read(desc)?, None => "false".into() };
                    let poll = self.poll_sync(span);
                    let _ = write!(code,
                        "pipeline = {{ let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count {{ {poll}; let value = input.borrow().get(position).expect(\"index in list\").to_owned(); pairs.push((value.to_owned(), value)); position += 1; }} rt.sort_pairs(&mut pairs, {desc}, {span_at})? }}; ",
                    );
                }
            }
        }
        Ok(format!("{code}pipeline }}"))
    }

    /// A match that tests its arms in order.
    fn choice(&mut self, value: &Expr, arms: &[(Pattern, Expr)], want: &Ty) -> Emit {
        let ty = self.ty(value)?;
        self.chain(value, &ty, arms.iter().map(|(pattern, _)| pattern), |own, index| own.value(&arms[index].1, want))
    }

    /// An arm that always runs, with its binding.
    fn bound(&mut self, slot: usize, value: &Expr, arm: &Expr, want: &Ty) -> Emit {
        let ty = self.slots[slot].clone();
        Ok(format!("{{ let s{slot} = {}; {} }}", self.value(value, &ty)?, self.value(arm, want)?))
    }

    fn converted(&self, code: String, ty: &Ty, want: &Ty) -> Emit {
        if !fits(ty, want) || (*ty == Ty::Unit) != (*want == Ty::Unit) { return refuse(format!("{ty:?} as {want:?}")); }
        Ok(match (scalar(ty), scalar(want)) {
            (true, false) => format!("{}({code})", boxed(ty)),
            (false, true) => format!("({code}).borrow(){}", part(want)),
            _ => code,
        })
    }

    fn scalar(&mut self, expr: &Expr) -> Emit {
        let ty = self.ty(expr)?;
        Ok(match expr {
            Expr::Abort { status, at } => self.abort_code(status, *at)?,
            Expr::Int(value) => format!("({value}_i64)"),
            Expr::Bool(value) => value.to_string(),
            Expr::Slot(slot) => format!("s{slot}"),
            Expr::Index { .. } | Expr::FromEnd { .. } | Expr::Field { .. } => self.element(expr, part(&ty))?,
            Expr::Binary { op, left, right, at: span } => self.binary(*op, left, right, *span)?,
            Expr::Method { receiver, name, args, .. } if matches!(self.ty(receiver)?, Ty::Other(known) if known == "Path") => {
                let call = self.path_method_call(expr, false)?;
                match path_method_ty(name, args.len()) {
                    Some(Ty::Bool) => format!("({call})?.borrow().bool()"),
                    Some(Ty::Int) => format!("({call})?.borrow().int()"),
                    other => return refuse(format!("a scalar path method {name} returning {other:?}")),
                }
            }
            Expr::Method { receiver, name, args, .. } => match (name.as_str(), &args[..]) {
                ("len", []) => {
                    if let Expr::Slot(slot) = &**receiver && self.lengths.contains(slot) {
                        format!("len{slot}")
                    } else {
                        match self.ty(receiver)? {
                            Ty::List(item) if *item == Ty::Int => format!("{}.list_int_count()", self.read(receiver)?),
                            Ty::List(_) => format!("{}.list_count()", self.read(receiver)?),
                            Ty::Bytes => format!("{}.bytes_count()", self.read(receiver)?),
                            _ => format!("{}.count()", self.read(receiver)?),
                        }
                    }
                }
                ("is_empty", []) if self.ty(receiver)? == Ty::Str => format!("{}.is_empty()", self.read(receiver)?),
                ("is_empty", []) => {
                    if let Expr::Slot(slot) = &**receiver && self.lengths.contains(slot) {
                        format!("(len{slot} == 0)")
                    } else {
                        match self.ty(receiver)? {
                            Ty::List(item) if *item == Ty::Int => format!("({}.list_int_count() == 0)", self.read(receiver)?),
                            Ty::List(_) => format!("({}.list_count() == 0)", self.read(receiver)?),
                            Ty::Bytes => format!("({}.bytes_count() == 0)", self.read(receiver)?),
                            _ => format!("({}.count() == 0)", self.read(receiver)?),
                        }
                    }
                },
                ("count_chars", []) => format!("count_chars({})", self.read(receiver)?),
                ("byte_len", []) if self.ty(receiver)? == Ty::Str => {
                    if let Expr::Slot(slot) = &**receiver && self.lengths.contains(slot) {
                        format!("len{slot}")
                    } else {
                        format!("({}.len() as i64)", self.read(receiver)?)
                    }
                }
                ("byte_len", []) if self.ty(receiver)? == Ty::Bytes => {
                    if let Expr::Slot(slot) = &**receiver && self.lengths.contains(slot) {
                        format!("len{slot}")
                    } else {
                        format!("{}.bytes_count()", self.read(receiver)?)
                    }
                }
                ("byte_len", []) => format!("{}.count()", self.read(receiver)?),
                ("matches", [text]) => {
                    let text = self.value(text, &Ty::Str)?;
                    let (bind, receiver) = self.operand_read("a0", receiver)?;
                    let Expr::Method { at: span, .. } = expr else { unreachable!("a method") };
                    let call = format!("rt.matches({receiver}, text.text(), {})", at(*span));
                    let call = self.sync_after(call);
                    format!("{{ let text = {text}; {bind}{call}? }}")
                }
                ("starts_with" | "ends_with", [needle]) if self.ty(receiver)? == Ty::Bytes => {
                    let receiver = self.bind_r("a0", receiver)?;
                    // A UTF-8 predicate needle arrives as a `Str` literal; the runtime compares bytes.
                    let needle = match needle {
                        Expr::Str(text) => {
                            let constant = self.constant(&Expr::Bytes(text.as_bytes().to_vec())).ok_or("a list that changes")?;
                            format!("let a1 = {constant}.borrow(); ")
                        }
                        needle => self.bind_r("a1", needle)?,
                    };
                    format!("{{ {receiver}{needle}rt.bytes_{name}(a0, a1) }}")
                }
                ("starts_with" | "ends_with", [needle]) => format!("{}.{name}({})", self.read(receiver)?, self.read(needle)?),
                ("word_and" | "word_or" | "word_xor", [other]) => {
                    let symbol = match name.as_str() { "word_and" => "&", "word_or" => "|", _ => "^" };
                    format!("({} {symbol} {})", self.read(receiver)?, self.read(other)?)
                }
                ("word_shl" | "word_shr" | "word_sar", [count]) => {
                    let Expr::Method { at: span, .. } = expr else { unreachable!("a method") };
                    if calls(receiver) || calls(count) {
                        format!("{{ let value = {}; let count = {}; rt.{name}(value, count, {})? }}", self.read(receiver)?, self.read(count)?, at(*span))
                    } else {
                        format!("rt.{name}({}, {}, {})?", self.read(receiver)?, self.read(count)?, at(*span))
                    }
                }
                _ => return refuse(format!("method {name}")),
            },
            Expr::Call { function, args, at: span } => format!("{}?", self.call(*function, args, *span)?),
            Expr::ModuleCall { .. } => {
                let call = self.module_call_emit(expr)?;
                match ty {
                    Ty::Int => format!("{{ {call}?.borrow().int() }}"),
                    Ty::Bool => format!("{{ {call}?.borrow().bool() }}"),
                    other => return refuse(format!("a scalar module call of {other:?}")),
                }
            }
            _ => return refuse(format!("a computed {ty:?}")),
        })
    }

    /// What an index or a field takes from its base, which may be a value that nothing holds.
    fn element(&mut self, expr: &Expr, part: &str) -> Emit {
        let part = if part.is_empty() { ".to_owned()" } else { part };
        let (Expr::Index { base, .. } | Expr::FromEnd { base, .. } | Expr::Field { base, .. }) = expr else { return refuse("an element of nothing") };
        // An error payload field is returned owned by the runtime, never borrowed in place.
        let owned_error_field = matches!(expr, Expr::Field { .. }) && matches!(self.ty(base)?, Ty::Error(_));
        if !owned_error_field && self.place(base)? { return self.borrow_place(expr, part); }
        let ty = self.ty(base)?;
        let base = self.value(base, &ty)?;
        let element = match expr {
            Expr::Field { name, at: span, .. } if matches!(ty, Ty::Error(_)) => {
                format!("rt.error_value_field(base.borrow(), {name:?}, {})?{part}", at(*span))
            }
            Expr::Field { name, at: span, .. } => {
                let (shape, field) = self.field(&ty, name)?;
                format!("image.shape{shape}.field(base.borrow(), {field}, {})?{part}", at(*span))
            }
            Expr::Index { index, at: span, .. } => match &ty {
                Ty::List(_) => {
                    let index = self.value(index, &Ty::Int)?;
                    format!("{{ let index = {index}; rt.list_at(base.borrow(), index, {})?{part} }}", at(*span))
                }
                Ty::Map(key, _) if **key == Ty::Str => {
                    let key = self.value(index, &Ty::Str)?;
                    format!("{{ let key = {key}; rt.text_at(base.borrow(), key.text(), {})?{part} }}", at(*span))
                }
                Ty::Map(key, _) if **key == Ty::Int => {
                    let key = self.value(index, &Ty::Int)?;
                    format!("{{ let key = {key}; rt.int_at(base.borrow(), key, {})?{part} }}", at(*span))
                }
                other => return refuse(format!("an index into a computed value of {}", described(other))),
            },
            Expr::FromEnd { distance, at: span, .. } => match &ty {
                Ty::List(_) => format!("rt.from_end(base.borrow(), {distance}, {})?{part}", at(*span)),
                other => return refuse(format!("an index from the end of a computed value of {}", described(other))),
            },
            _ => unreachable!("an index, a field or an index from the end"),
        };
        Ok(format!("{{ let base = {base}; let element = {element}; element }}"))
    }

    /// The texts of a sum, from left to right.
    fn texts<'e>(expr: &'e Expr) -> Vec<&'e Expr> {
        match expr {
            Expr::Binary { op: BinaryOp::Add, left, right, .. } => {
                let mut texts = Self::texts(left);
                texts.extend(Self::texts(right));
                texts
            }
            _ => vec![expr],
        }
    }

    fn items(&mut self, items: &[Expr]) -> Emit<Vec<String>> {
        items.iter().map(|item| self.value(item, &Ty::Any)).collect()
    }

    /// An expression of type V, or of type () for Unit.
    fn owned(&mut self, expr: &Expr) -> Emit {
        if let Expr::Abort { status, at } = expr { return self.abort_code(status, *at); }
        let ty = self.ty(expr)?;
        Ok(match expr {
            Expr::Null => "V::null()".into(),
            Expr::Unit => "()".into(),
            Expr::Slot(slot) if self.param(*slot) && ty == Ty::Str => format!("V::str(s{slot})"),
            Expr::Slot(slot) if self.reference(*slot) => format!("s{slot}.to_owned()"),
            Expr::Slot(slot) if self.last.contains(slot) => format!("s{slot}"),
            Expr::Slot(slot) => format!("s{slot}.clone()"),
            Expr::List(items) if items.is_empty() => "V::empty_list()".into(),
            Expr::Str(_) | Expr::Float(_) | Expr::List(_) | Expr::Bytes(_) | Expr::Path(_) | Expr::Tag { .. } | Expr::Prepared { .. } | Expr::PreparedDefault { .. } => match (self.constant(expr), expr) {
                (Some(constant), _) => format!("{constant}.clone()"),
                (None, Expr::List(items)) if items.len() > 4 => {
                    let mut code = format!("{{ let mut items = Vec::with_capacity({}); ", items.len());
                    for item in self.items(items)? {
                        let _ = write!(code, "let item = {item}; items.push(item); ");
                    }
                    format!("{code}V::list(items) }}")
                }
                (None, Expr::List(items)) => format!("V::list(vec![{}])", self.items(items)?.join(", ")),
                _ => return refuse("a text that changes"),
            },
            Expr::ListBuild { items } => {
                let mut code = format!("{{ let mut __items = rt.list_builder({}); ", items.len());
                for (splice, value, span) in items {
                    let value = self.value(value, &Ty::Any)?;
                    let method = if *splice { "splice" } else { "push" };
                    let _ = write!(code, "let item = {value}; __items.{method}(item, {})?; ", at(*span));
                }
                format!("{code}__items.finish() }}")
            }
            Expr::PathFormat { parts, at: span } => {
                let mut code = String::from("{ let mut __path: Vec<u8> = Vec::new(); ");
                for part in parts {
                    match part {
                        Part::Text(text) => { let _ = write!(code, "rt.path_text(&mut __path, {text:?}); "); }
                        Part::Value(value, span) => {
                            let value = self.value(value, &Ty::Any)?;
                            let _ = write!(code, "let part = {value}; rt.path_value(&mut __path, part.borrow(), {})?; ", at(*span));
                        }
                    }
                }
                format!("{code}rt.path_finish(__path, {})? }}", at(*span))
            }
            Expr::Variant { family, variant, fields } => {
                // Bind each field first: a field that calls or loops borrows rt mutably,
                // which conflicts with the receiver borrow of the `rt.tag` call.
                let values = fields.iter().map(|field| self.value(field, &Ty::Any)).collect::<Emit<Vec<_>>>()?;
                let mut code = String::from("{ ");
                for (index, value) in values.iter().enumerate() {
                    let _ = write!(code, "let f{index} = {value}; ");
                }
                let names: Vec<String> = (0..values.len()).map(|index| format!("f{index}")).collect();
                format!("{code}rt.tag({family:?}, {variant:?}, vec![{}]) }}", names.join(", "))
            }
            Expr::Slice { base, start, end, at: span } => {
                let (bind_base, base) = self.operand_whole("a0", base)?;
                let bound = |own: &mut Self, name: &str, value: &Expr| -> Emit<(String, String)> {
                    if calls(value) {
                        Ok((format!("let {name} = {}; ", own.value(value, &Ty::Int)?), format!("Some({name})")))
                    } else {
                        Ok((String::new(), format!("Some({})", own.value(value, &Ty::Int)?)))
                    }
                };
                let (bind_start, start) = match start {
                    Some(start) => bound(self, "a1", start)?,
                    None => (String::new(), "Option::<i64>::None".into()),
                };
                let (bind_end, end) = match end {
                    Some(end) => bound(self, "a2", end)?,
                    None => (String::new(), "Option::<i64>::None".into()),
                };
                Self::operand_block(
                    format!("{bind_base}{bind_start}{bind_end}"),
                    format!("rt.slice_value({base}, {start}, {end}, {})?", at(*span)),
                )
            }
            Expr::EmptyMap => "V::empty_map()".into(),
            Expr::Error { family, identity, variant, fields } => {
                let fields = fields.iter()
                    .map(|(name, value)| Ok(format!("({name:?}, {})", self.value(value, &Ty::Any)?)))
                    .collect::<Emit<Vec<_>>>()?;
                format!("error_value({family:?}, {identity:?}, {variant:?}, vec![{}])", fields.join(", "))
            }
            Expr::Index { .. } | Expr::FromEnd { .. } | Expr::Field { .. } => self.element(expr, "")?,
            Expr::Binary { op: BinaryOp::Add, left, right, .. } if matches!(ty, Ty::List(_)) => {
                if !matches!(self.ty(right)?, Ty::List(_)) { return refuse("a sum of a list and another value"); }
                if calls(right) {
                    // A calling operand can borrow the runtime mutably; bind it before `rt.list_concat` borrows it.
                    let left_value = self.value(left, &ty)?;
                    let right_value = self.value(right, &ty)?;
                    format!("{{ let a0 = {left_value}; let a1 = {right_value}; rt.list_concat(a0, a1.borrow()) }}")
                } else {
                    let left_value = self.value(left, &ty)?;
                    let right_value = self.whole(right)?;
                    if calls(left) {
                        format!("{{ let a0 = {left_value}; rt.list_concat(a0, {right_value}) }}")
                    } else {
                        format!("rt.list_concat({left_value}, {right_value})")
                    }
                }
            }
            Expr::Binary { op: BinaryOp::Add, .. } if ty == Ty::Str => {
                let mut texts = Vec::new();
                for text in Self::texts(expr) {
                    if self.ty(text)? != Ty::Str { return refuse("a sum of a text and another value"); }
                    texts.push(self.read(text)?);
                }
                format!("V::concat(&[{}])", texts.join(", "))
            }
            Expr::Binary { op: op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div), left, right, at: span } if is_float(&ty) => {
                let (left_code, right_code) = (self.value(left, &Ty::Any)?, self.value(right, &Ty::Any)?);
                if calls(left) || calls(right) {
                    format!("{{ let left = {left_code}; let right = {right_code}; rt.value_binary(xsh::native_lex::read::BinaryOp::{op:?}, left, right, {})? }}", at(*span))
                } else {
                    format!("rt.value_binary(xsh::native_lex::read::BinaryOp::{op:?}, {left_code}, {right_code}, {})?", at(*span))
                }
            }
            Expr::Binary { op: op @ (BinaryOp::Union | BinaryOp::Intersect | BinaryOp::Sub), left, right, at: span } if matches!(ty, Ty::Set(_)) => {
                let (left_code, right_code) = (self.value(left, &Ty::Any)?, self.value(right, &Ty::Any)?);
                if calls(left) || calls(right) {
                    format!("{{ let left = {left_code}; let right = {right_code}; rt.set_binary(xsh::native_lex::read::BinaryOp::{op:?}, left, right, {})? }}", at(*span))
                } else {
                    format!("rt.set_binary(xsh::native_lex::read::BinaryOp::{op:?}, {left_code}, {right_code}, {})?", at(*span))
                }
            }
            Expr::Method { name, .. } if matches!(name.as_str(), "find" | "byte_at" | "ord") => format!("V::optional({})", self.option(expr)?.0),
            Expr::ReadBytes { .. } => format!("V::optional({})", self.option(expr)?.0),
            Expr::PackBytes { .. } => format!("{{ let result = {}; rt.settle(result)? }}", self.attempt(expr, &Ty::Any)?),
            Expr::ZeroBytes { .. } | Expr::BytesFromInts { .. } => format!("{{ let result = {}; rt.settle(result)? }}", self.attempt(expr, &Ty::Any)?),
            Expr::BytesFromText { text } => {
                if self.ty(text)? != Ty::Str { return refuse("bytes.from_text of a value that is not Str"); }
                format!("V::bytes({}.as_bytes())", self.read(text)?)
            }
            Expr::BytesConcat { chunks, at: span } => {
                let Ty::List(item) = self.ty(chunks)? else { return refuse(format!("bytes.concat of {:?}", self.ty(chunks)?)); };
                if !fits(&item, &Ty::Bytes) { return refuse(format!("bytes.concat of {:?}", self.ty(chunks)?)); }
                if calls(chunks) {
                    format!("{{ let a0 = {}; rt.bytes_concat(a0.borrow(), {})? }}", self.value(chunks, &Ty::Any)?, at(*span))
                } else {
                    format!("rt.bytes_concat({}, {})?", self.whole(chunks)?, at(*span))
                }
            }
            Expr::Record(fields) => {
                let (shape, names) = self.shape(&ty)?;
                let mut code = String::from("{ ");
                for (field, (_, value)) in fields.iter().enumerate() {
                    let _ = write!(code, "let f{field} = {}; ", self.value(value, &Ty::Any)?);
                }
                let sorted: Vec<String> = names.iter()
                    .filter_map(|name| fields.iter().position(|field| field.0 == *name))
                    .map(|field| format!("f{field}"))
                    .collect();
                format!("{code}image.shape{shape}.record([{}]) }}", sorted.join(", "))
            }
            Expr::RecordSpread { base, fields } => {
                let mut code = format!("{{ let base = {}; let mut record = rt.record_spread(base)?; ", self.value(base, &Ty::Any)?);
                for (name, value) in fields {
                    let _ = write!(code, "let field = {}; record.field({name:?}, field); ", self.value(value, &Ty::Any)?);
                }
                format!("{code}record.finish()? }}")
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
            Expr::Pipeline { input, stages, at: span } => self.pipeline(input, stages, *span)?,
            Expr::Comprehension { value, clauses } => {
                // A comprehension of Ints builds its numbers directly, as the evaluator's
                // list builder does: no intermediate list of boxed values, and dense
                // storage from the shared-list threshold up.
                let ints = self.ty(expr)? == Ty::List(Box::new(Ty::Int));
                let mut code = if ints {
                    String::from("{ let mut items: Vec<i64> = Vec::new(); ")
                } else {
                    String::from("{ let mut items = Vec::new(); ")
                };
                for clause in clauses {
                    match clause {
                        Clause::For { slot, iter, at: span } => code.push_str(&self.loop_head(*slot, iter, &[], *span)?),
                        Clause::ForDiscard { iter, at: span } => code.push_str(&self.loop_head_discard(iter, *span)?),
                        Clause::ForMap { .. } => return refuse("a map target in a list comprehension"),
                        Clause::If(condition) => { let _ = write!(code, "if {} {{ ", self.read(condition)?); }
                    }
                }
                if ints {
                    let _ = write!(code, "let item = {}; items.push(item.borrow().int()); ", self.value(value, &Ty::Any)?);
                } else {
                    let _ = write!(code, "let item = {}; items.push(item); ", self.value(value, &Ty::Any)?);
                }
                for clause in clauses { code.push_str(if matches!(clause, Clause::For { .. } | Clause::ForDiscard { .. }) { "} } " } else { "} " }); }
                format!("{code}{} }}", if ints { "rt.int_list(items)" } else { "V::list(items)" })
            }
            Expr::MapComprehension { key, value, clauses, at: span } => {
                let mut code = String::from("{ let mut map = V::empty_map(); ");
                for clause in clauses {
                    match clause {
                        Clause::For { slot, iter, at: span } => code.push_str(&self.loop_head(*slot, iter, &[], *span)?),
                        Clause::ForDiscard { iter, at: span } => code.push_str(&self.loop_head_discard(iter, *span)?),
                        Clause::ForMap { key: key_slot, value: value_slot, iter, at: span } => {
                            code.push_str(&self.map_head(*key_slot, *value_slot, iter, *span)?);
                        }
                        Clause::If(condition) => { let _ = write!(code, "if {} {{ ", self.read(condition)?); }
                    }
                }
                let key_value = self.value(key, &Ty::Any)?;
                let item_value = self.value(value, &Ty::Any)?;
                let _ = write!(code, "let key = {key_value}; let item = {item_value}; rt.map_insert(&mut map, &key, item, {})?; ", at(*span));
                for clause in clauses {
                    code.push_str(match clause {
                        Clause::For { .. } | Clause::ForDiscard { .. } | Clause::ForMap { .. } => "} } ",
                        Clause::If(_) => "} ",
                    });
                }
                code.push_str("map }");
                code
            }
            Expr::Method { receiver, .. } if matches!(self.ty(receiver)?, Ty::Other(known) if known == "Path") => {
                let Expr::Method { name, args, .. } = expr else { unreachable!("a method") };
                if matches!(path_method_ty(name, args.len()), Some(Ty::Result(_))) { return refuse(format!("a path method {name} that may fail")); }
                self.path_method_call(expr, false)?
            }
            Expr::Method { receiver, name, args, at: span } => match (name.as_str(), &args[..]) {
                ("split", [separator]) => {
                    let (bind_receiver, receiver) = self.operand_read("a0", receiver)?;
                    let (bind_separator, separator) = self.operand_read("a1", separator)?;
                    Self::operand_block(format!("{bind_receiver}{bind_separator}"), format!("rt.split({receiver}, {separator})"))
                }
                ("byte_slice", [offset, length]) => {
                    let (bind_receiver, receiver) = self.operand_read("a0", receiver)?;
                    let (bind_offset, offset) = self.operand_read("a1", offset)?;
                    let (bind_length, length) = self.operand_read("a2", length)?;
                    Self::operand_block(
                        format!("{bind_receiver}{bind_offset}{bind_length}"),
                        format!("rt.byte_slice({receiver}, {offset}, {length}, {})?", at(*span)),
                    )
                }
                ("byte_slice", [offset]) => {
                    let (bind_receiver, receiver) = self.operand_read("a0", receiver)?;
                    let (bind_offset, offset) = self.operand_read("a1", offset)?;
                    Self::operand_block(
                        format!("{bind_receiver}{bind_offset}"),
                        format!("rt.byte_slice_to_end({receiver}, {offset}, {})?", at(*span)),
                    )
                }
                ("join", [separator]) => {
                    let (bind_receiver, receiver) = self.operand_read("a0", receiver)?;
                    let (bind_separator, separator) = self.operand_whole("a1", separator)?;
                    Self::operand_block(
                        format!("{bind_receiver}{bind_separator}"),
                        format!("rt.join({receiver}, {separator}, {})?", at(*span)),
                    )
                }
                ("lower", []) => {
                    let (bind, receiver) = self.operand_read("a0", receiver)?;
                    Self::operand_block(bind, format!("rt.lower({receiver}, {})?", at(*span)))
                }
                ("upper", []) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    format!("{{ {receiver}rt.text_upper(a0) }}")
                }
                ("trim", []) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    format!("{{ {receiver}rt.text_trim(a0) }}")
                }
                ("trim_end", []) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    format!("{{ {receiver}rt.text_trim_end(a0) }}")
                }
                ("translate", [from, to]) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    let from = self.bind_text("a1", from)?;
                    let to = self.bind_text("a2", to)?;
                    format!("{{ {receiver}{from}{to}rt.text_translate(a0, a1, a2) }}")
                }
                ("fields", []) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    format!("{{ {receiver}rt.text_fields(a0, \"\") }}")
                }
                ("fields", [delimiter]) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    let delimiter = self.bind_text("a1", delimiter)?;
                    format!("{{ {receiver}{delimiter}rt.text_fields(a0, a1) }}")
                }
                ("keys", []) if matches!(self.ty(receiver)?, Ty::Map(..)) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    format!("{{ {receiver}rt.map_keys(a0) }}")
                }
                ("compare", [other]) if self.ty(receiver)? == Ty::Bytes => {
                    let receiver = self.bind_r("a0", receiver)?;
                    let other = self.bind_r("a1", other)?;
                    format!("{{ {receiver}{other}rt.bytes_compare(a0, a1) }}")
                }
                ("parse_int_decimal", []) => {
                    let (bind, receiver) = self.operand_read("a0", receiver)?;
                    Self::operand_block(bind, format!("rt.parse_int_decimal_result({receiver}, {})", at(*span)))
                }
                ("repeat", [count]) => {
                    let count = self.value(count, &Ty::Int)?;
                    if self.ty(receiver)? == Ty::Str {
                        let receiver = self.bind_text("a0", receiver)?;
                        format!("{{ {receiver}let a1 = {count}; rt.text_repeat(a0, a1) }}")
                    } else {
                        let receiver = self.bind_r("a0", receiver)?;
                        format!("{{ {receiver}let a1 = {count}; rt.bytes_repeat(a0, a1) }}")
                    }
                }
                ("slice", [offset]) if self.ty(receiver)? == Ty::Bytes => {
                    let (bind_receiver, receiver) = self.operand_read("a0", receiver)?;
                    let (bind_offset, offset) = self.operand_read("a1", offset)?;
                    Self::operand_block(
                        format!("{bind_receiver}{bind_offset}"),
                        format!("rt.bytes_slice({receiver}, {offset}, Option::<i64>::None, {})?", at(*span)),
                    )
                }
                ("slice", [offset, length]) if self.ty(receiver)? == Ty::Bytes => {
                    let (bind_receiver, receiver) = self.operand_read("a0", receiver)?;
                    let (bind_offset, offset) = self.operand_read("a1", offset)?;
                    let (bind_length, length) = self.operand_read("a2", length)?;
                    Self::operand_block(
                        format!("{bind_receiver}{bind_offset}{bind_length}"),
                        format!("rt.bytes_slice({receiver}, {offset}, Some({length}), {})?", at(*span)),
                    )
                }
                ("parse_int", []) => {
                    let (bind, receiver) = self.operand_read("a0", receiver)?;
                    Self::operand_block(bind, format!("rt.parse_int_result({receiver}, {})", at(*span)))
                }
                ("get", [_]) if matches!(self.ty(receiver)?, Ty::List(_) | Ty::Map(..)) => {
                    format!("{{ let result = {}; rt.settle(result)? }}", self.attempt(expr, &Ty::Any)?)
                }
                ("hex", []) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    format!("{{ {receiver}rt.bytes_hex(a0) }}")
                }
                ("utf8", []) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    format!("{{ {receiver}rt.bytes_utf8(a0) }}")
                }
                ("decode_lossy", []) => {
                    let receiver = self.bind_r("a0", receiver)?;
                    format!("{{ {receiver}rt.bytes_decode_lossy(a0) }}")
                }
                ("replace", [from, to]) => {
                    let receiver = self.bind_text("a0", receiver)?;
                    let from = self.bind_text("a1", from)?;
                    let to = self.bind_text("a2", to)?;
                    format!("{{ {receiver}{from}{to}rt.text_replace(a0, a1, a2) }}")
                }
                ("push", [value]) if matches!(self.ty(receiver)?, Ty::List(_)) => {
                    let receiver_ty = self.ty(receiver)?;
                    let list = self.value(receiver, &receiver_ty)?;
                    let item = self.value(value, &Ty::Any)?;
                    format!("{{ let mut list = {list}; let item = {item}; rt.list_push(&mut list, item); list }}")
                }
                ("extend", [other]) if matches!(self.ty(receiver)?, Ty::List(_)) => {
                    let receiver_ty = self.ty(receiver)?;
                    let list = self.value(receiver, &receiver_ty)?;
                    let other = self.value(other, &Ty::Any)?;
                    format!("{{ let mut list = {list}; let other = {other}; rt.list_extend(&mut list, &other); list }}")
                }
                ("add", [item]) if matches!(self.ty(receiver)?, Ty::Set(_)) => {
                    let set_ty = self.ty(receiver)?;
                    let set = self.value(receiver, &set_ty)?;
                    let item = self.value(item, &Ty::Any)?;
                    format!("{{ let set = {set}; let item = {item}; rt.set_add(set, item, {})? }}", at(*span))
                }
                ("remove", [item]) if matches!(self.ty(receiver)?, Ty::Set(_)) => {
                    let set_ty = self.ty(receiver)?;
                    let set = self.value(receiver, &set_ty)?;
                    let item = self.value(item, &Ty::Any)?;
                    format!("{{ let set = {set}; let item = {item}; rt.set_remove(set, item, {})? }}", at(*span))
                }
                ("to_list", []) if matches!(self.ty(receiver)?, Ty::Set(_)) => {
                    let set_ty = self.ty(receiver)?;
                    let set = self.value(receiver, &set_ty)?;
                    format!("{{ let set = {set}; rt.set_to_list(set, {})? }}", at(*span))
                }
                ("to_set", []) if matches!(self.ty(receiver)?, Ty::List(_)) => {
                    let list_ty = self.ty(receiver)?;
                    let list = self.value(receiver, &list_ty)?;
                    format!("{{ let list = {list}; rt.list_to_set(list, {})? }}", at(*span))
                }
                ("float", []) if self.ty(receiver)? == Ty::Int => format!("rt.int_float({})", self.value(receiver, &Ty::Int)?),
                ("floor" | "ceil" | "round", []) | ("format_number", [_]) | ("format_number", [_, _]) if is_float(&self.ty(receiver)?) => {
                    format!("{{ let result = {}; rt.settle(result)? }}", self.attempt(expr, &Ty::Any)?)
                }
                _ if is_float(&self.ty(receiver)?) => {
                    if matches!(float_method_ty(name, args.len()), Some(Ty::Result(_))) {
                        return refuse(format!("a Float method {name} whose value may fail"));
                    }
                    self.float_method_call(expr, false)?
                }
                _ => return refuse(format!("method {name}")),
            },
            Expr::Call { .. } | Expr::SqliteCall { .. } | Expr::Ok(_) | Expr::Err(_) | Expr::Require { .. } | Expr::Decode { .. } | Expr::Capture { .. } | Expr::ModuleCall { .. } if matches!(ty, Ty::Result(_)) => self.settled(expr, &ty)?,
            Expr::Call { function, args, at: span } => format!("{}?", self.call(*function, args, *span)?),
            Expr::ModuleCall { .. } => match ty {
                Ty::Unit => format!("{{ {}?; () }}", self.module_call_emit(expr)?),
                _ => format!("{}?", self.module_call_emit(expr)?),
            },
            _ => return refuse(format!("an owned {ty:?}")),
        })
    }

    /// A Result value as an owned `V`; a Unit payload is mapped to `V::unit()`.
    fn settled(&mut self, expr: &Expr, ty: &Ty) -> Emit<String> {
        if let Ty::Result(inner) = ty && **inner == Ty::Unit {
            let result = self.attempt(expr, &Ty::Unit)?;
            return Ok(format!("{{ let result = {result}; rt.settle(result.map(|()| V::unit()))? }}"));
        }
        let result = self.attempt(expr, &Ty::Any)?;
        Ok(format!("{{ let result = {result}; rt.settle(result)? }}"))
    }

    /// An expression of type Result<want, Exit>: what a Result holds, before anything decides about its error.
    fn attempt(&mut self, expr: &Expr, want: &Ty) -> Emit {
        let rust = rust_type(want, false);
        Ok(match expr {
            Expr::Abort { status, at } => self.abort_code(status, *at)?,
            Expr::Capture { body } => self.capture_attempt(body, want)?,
            Expr::Ok(value) => format!("Ok::<{rust}, Exit>({})", self.value(value, want)?),
            Expr::Err(error) => format!("Err::<{rust}, Exit>({})", self.raised(error)?),
            Expr::If { branches, otherwise } => {
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.read(condition)?, self.attempt(value, want)?);
                }
                format!("({code}{{ {} }})", self.attempt(otherwise, want)?)
            }
            Expr::IfLet { slot, value, then, otherwise } => {
                let ty = self.slots[*slot].clone();
                let Ty::Optional(found) = self.ty(value)? else { return refuse("an if let on a value that is never null") };
                let (lookup, kind) = self.option(value)?;
                let (then_code, otherwise_code) = (self.attempt(then, want)?, self.attempt(otherwise, want)?);
                let bound = Self::found(kind, &found, &ty)?;
                format!("match {lookup} {{ Some(value) => {{ let mut s{slot} = {bound}; {then_code} }}, None => {{ {otherwise_code} }} }}")
            }
            Expr::IfLetResult { ok, slot, unit_only, value, then, otherwise } => {
                let Ty::Result(ok_ty) = self.ty(value)? else { return refuse("a Result condition on a value that is not a Result") };
                let (then_code, otherwise_code) = (self.attempt(then, want)?, self.attempt(otherwise, want)?);
                let test = format!("subject.borrow().{}({unit_only})", if *ok { "result_ok" } else { "result_err" });
                match slot {
                    Some(slot) => {
                        let bound_ty = if *ok { (*ok_ty).clone() } else { Ty::Error(String::new()) };
                        let bound = Self::found(Found::Owned, &bound_ty, &self.slots[*slot])?;
                        format!(
                            "{{ let subject = {}; match {test} {{ Some(value) => {{ let mut s{slot} = {bound}; {then_code} }}, None => {{ {otherwise_code} }} }} }}",
                            self.value(value, &Ty::Any)?,
                        )
                    }
                    None => format!(
                        "{{ let subject = {}; if {test}.is_some() {{ {then_code} }} else {{ {otherwise_code} }} }}",
                        self.value(value, &Ty::Any)?,
                    ),
                }
            }
            Expr::Block(body) if body.is_empty() => return refuse("an error of a value that has none"),
            Expr::Block(body) => {
                let payload = rust_type(want, false);
                self.value_block(body, payload, |own, value| own.attempt(value, want))?
            }
            Expr::StrMatch { value, arms, fallback, at: _ } => {
                if self.ty(value)? != Ty::Str { return refuse("a text match of a value that is not Str"); }
                let Some(fallback) = fallback else { return refuse("a text match without an else arm") };
                let mut code = format!("{{ let subject = {}; match subject.borrow().text() {{ ", self.value(value, &Ty::Any)?);
                for (key, arm) in arms {
                    let _ = write!(code, "{key:?} => {{ {} }}, ", self.attempt(arm, want)?);
                }
                let _ = write!(code, "_ => {{ {} }}", self.attempt(fallback, want)?);
                format!("{code} }} }}")
            }
            Expr::Checked { value, check, .. } if !unsigned(&check.ty) => self.attempt(value, want)?,
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Bind(slot), arm)] => {
                    let ty = self.slots[*slot].clone();
                    format!("{{ let s{slot} = {}; {} }}", self.value(value, &ty)?, self.attempt(arm, want)?)
                }
                _ => {
                    let Ty::Result(ok) = self.ty(expr)? else { return refuse("an error of a value that has none") };
                    if !fits(&ok, want) || *ok == Ty::Unit || *want == Ty::Unit { return refuse(format!("{ok:?} as {want:?}")); }
                    let ty = self.ty(value)?;
                    self.chain(value, &ty, arms.iter().map(|(pattern, _)| pattern), |own, index| own.attempt(&arms[index].1, want))?
                }
            },
            _ => {
                let Ty::Result(ty) = self.ty(expr)? else { return refuse("an error of a value that has none") };
                let code = match expr {
                    Expr::Call { function, args, at: span } => {
                        let code = self.call(*function, args, *span)?;
                        if scalar(&ty) == scalar(want) { return self.converted(code, &ty, want); }
                        if !scalar(&ty) || !fits(&ty, want) { return refuse(format!("{ty:?} as {want:?}")); }
                        return Ok(format!("{code}.map({})", boxed(&ty)));
                    }
                    Expr::Require { value, id, at: span, .. } => {
                        let check = entry(&mut self.tables.checks, (self.function.index, *id));
                        format!("{{ let value = {}; rt.require(value, &image.checks[{check}], {}) }}", self.value(value, &Ty::Any)?, at(*span))
                    }
                    Expr::SqliteCall { op, args, at: span } => {
                        let code = self.sqlite_call(*op, args, *span)?;
                        if scalar(&ty) == scalar(want) { return self.converted(code, &ty, want); }
                        if !scalar(&ty) || !fits(&ty, want) { return refuse(format!("{ty:?} as {want:?}")); }
                        return Ok(format!("{code}.map({})", boxed(&ty)));
                    }
                    Expr::Decode { text, at: span } => {
                        if self.ty(text)? != Ty::Str { return refuse("json.decode of a value that is not Str"); }
                        format!("{{ let text = {}; rt.decode(text.text(), {}) }}", self.value(text, &Ty::Str)?, at(*span))
                    }
                    Expr::ModuleCall { .. } => {
                        if !fits(&ty, want) { return refuse(format!("{ty:?} as {want:?}")); }
                        let base = format!("unwrap({}?)", self.module_call_emit(expr)?);
                        return Ok(match want {
                            Ty::Unit => format!("{base}.map(|_| ())"),
                            Ty::Int => format!("{base}.map(|value| value.borrow().int())"),
                            Ty::Bool => format!("{base}.map(|value| value.borrow().bool())"),
                            _ => base,
                        });
                    }
                    Expr::PackBytes { value, width, endian, at: span } => {
                        if self.ty(value)? != Ty::Int || self.ty(width)? != Ty::Int { return refuse("bytes.pack of a value that is not Int"); }
                        let computed = calls(value) || calls(width) || matches!(endian, PackEndian::Signed(endian) if calls(endian));
                        let width_code = self.value(width, &Ty::Int)?;
                        let value_code = self.value(value, &Ty::Int)?;
                        let signed = match endian {
                            PackEndian::Signed(endian) => {
                                if self.ty(endian)? != Ty::Str { return refuse("bytes.pack_signed with an endian that is not Str"); }
                                Some(self.value(endian, &Ty::Str)?)
                            }
                            _ => None,
                        };
                        match (computed, endian) {
                            (true, PackEndian::Little) => format!("{{ let a0 = {value_code}; let a1 = {width_code}; rt.bytes_pack_le(a0, a1, {}) }}", at(*span)),
                            (true, PackEndian::Big) => format!("{{ let a0 = {value_code}; let a1 = {width_code}; rt.bytes_pack_be(a0, a1, {}) }}", at(*span)),
                            (true, PackEndian::Signed(_)) => format!(
                                "{{ let a0 = {value_code}; let a1 = {width_code}; let a2 = {}; rt.bytes_pack_signed(a0, a1, a2.text(), {}) }}",
                                signed.unwrap_or_default(), at(*span),
                            ),
                            (false, PackEndian::Little) => format!("rt.bytes_pack_le({value_code}, {width_code}, {})", at(*span)),
                            (false, PackEndian::Big) => format!("rt.bytes_pack_be({value_code}, {width_code}, {})", at(*span)),
                            (false, PackEndian::Signed(_)) => format!(
                                "{{ let endian = {}; rt.bytes_pack_signed({value_code}, {width_code}, endian.text(), {}) }}",
                                signed.unwrap_or_default(), at(*span),
                            ),
                        }
                    }
                    Expr::ZeroBytes { length, at: span } => {
                        if self.ty(length)? != Ty::Int { return refuse("bytes.zero of a value that is not Int"); }
                        if calls(length) {
                            format!("{{ let a0 = {}; rt.bytes_zero(a0, {}) }}", self.value(length, &Ty::Int)?, at(*span))
                        } else {
                            format!("rt.bytes_zero({}, {})", self.value(length, &Ty::Int)?, at(*span))
                        }
                    }
                    Expr::BytesFromInts { values, at: span } => {
                        let Ty::List(item) = self.ty(values)? else { return refuse("bytes.from_ints of a value that is not List[Int]"); };
                        if !fits(&item, &Ty::Int) { return refuse("bytes.from_ints of a value that is not List[Int]"); }
                        if calls(values) {
                            format!("{{ let a0 = {}; rt.bytes_from_ints(a0.borrow(), {}) }}", self.value(values, &Ty::Any)?, at(*span))
                        } else {
                            format!("rt.bytes_from_ints({}, {})", self.whole(values)?, at(*span))
                        }
                    }
                    Expr::Method { receiver, name, args, .. } if name == "utf8" && args.is_empty() => {
                        let receiver = self.bind_r("a0", receiver)?;
                        format!("{{ {receiver}rt.bytes_utf8_result(a0) }}")
                    }
                    Expr::Method { receiver, name, args, .. } if name == "parse_int_decimal" && args.is_empty() => {
                        let receiver = self.bind_text("a0", receiver)?;
                        let Expr::Method { at: span, .. } = expr else { unreachable!("a method") };
                        format!("{{ {receiver}rt.parse_int_decimal_exit(a0, {}) }}", at(*span))
                    }
                    Expr::Method { receiver, name, args, .. } if name == "repeat" && args.len() == 1 => {
                        let count = self.value(&args[0], &Ty::Int)?;
                        if self.ty(receiver)? == Ty::Str {
                            let receiver = self.bind_text("a0", receiver)?;
                            format!("{{ {receiver}let a1 = {count}; rt.text_repeat_exit(a0, a1) }}")
                        } else {
                            let receiver = self.bind_r("a0", receiver)?;
                            format!("{{ {receiver}let a1 = {count}; rt.bytes_repeat_exit(a0, a1) }}")
                        }
                    }
                    Expr::Method { receiver, name, args, .. } if name == "get" && args.len() == 1 => {
                        let bound = self.bind_r("a0", receiver)?;
                        match self.ty(receiver)? {
                            Ty::List(_) => {
                                let index = self.value(&args[0], &Ty::Int)?;
                                format!("{{ {bound}let a1 = {index}; rt.list_get(a0, a1) }}")
                            }
                            Ty::Map(..) => match self.ty(&args[0])? {
                                Ty::Str => {
                                    let key = self.bind_text("a1", &args[0])?;
                                    format!("{{ {bound}{key}rt.text_map_get(a0, a1) }}")
                                }
                                Ty::Int => {
                                    let key = self.value(&args[0], &Ty::Int)?;
                                    format!("{{ {bound}let a1 = {key}; rt.int_map_get(a0, a1) }}")
                                }
                                other => return refuse(format!("a map key of {other:?}")),
                            },
                            other => return refuse(format!("a get on {other:?}")),
                        }
                    }
                    Expr::Method { receiver, .. } if matches!(self.ty(receiver)?, Ty::Other(known) if known == "Path") => {
                        self.path_method_call(expr, true)?
                    }
                    Expr::Method { receiver, name, args, .. } if is_float(&self.ty(receiver)?) => {
                        if matches!(float_method_ty(name, args.len()), Some(Ty::Result(_))) {
                            self.float_method_call(expr, true)?
                        } else {
                            return refuse(format!("the error of {name}"));
                        }
                    }
                    Expr::Method { name, .. } => return refuse(format!("the error of {name}")),
                    _ => format!("unwrap({})", self.owned(expr)?),
                };
                if !fits(&ty, want) { return refuse(format!("{ty:?} as {want:?}")); }
                if *want == Ty::Unit { format!("{code}.map(|_| ())") }
                else if scalar(want) { format!("{code}.map(|value| value.borrow(){})", part(want)) }
                else { code }
            }
        })
    }

    /// The value of a Result, whose error leaves the function at `span`. A plain-returning
    /// function's caller observes it as that call failing, not as a Result.
    fn propagated(&mut self, value: &Expr, want: &Ty, span: At) -> Emit {
        let value = self.attempt(value, want)?;
        Ok(format!("match {value} {{ Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, {})) }}", at(span)))
    }

    fn call(&mut self, function: usize, args: &[Expr], span: At) -> Emit {
        if self.covered.is_some_and(|covered| !covered.get(function).copied().unwrap_or(false)) {
            if !self.hybrid {
                return refuse(format!("a call to {}, which is not covered", self.functions[function].name));
            }
            return self.call_boundary(function, args, span);
        }
        if self.recursive.is_some_and(|recursive| recursive.get(function).copied().unwrap_or(false)) {
            let direct = self.direct_call(function, args, span)?;
            // The two branches share the caller's slots, so the interpreted fallback copies the
            // arguments that the direct branch borrows instead of moving them.
            let last = std::mem::take(&mut self.last);
            let fallback = self.recursive_boundary(function, args, span);
            self.last = last;
            return Ok(format!("if rt.native_room() {{ {direct} }} else {{ {} }}", fallback?));
        }
        self.direct_call(function, args, span)
    }

    /// A direct call from compiled code to a covered function.
    fn direct_call(&mut self, function: usize, args: &[Expr], span: At) -> Emit {
        let callee = &self.functions[function];
        let left = match callee.returns {
            Returns::Result(_) => format!(".map_err(|exit| rt.left(exit, {function}, {}))", at(span)),
            Returns::Plain(_) => format!(".map_err(|exit| rt.escaped(exit, {function}, {}))", at(span)),
            Returns::Other(_) => String::new(),
        };
        let params = callee.params.clone();
        let defaults = callee.defaults.clone();
        let callee_name = callee.name.clone();
        let handed: Vec<usize> = handed(callee).into_iter().map(|taken| taken.param).collect();
        let defaulted: Vec<usize> = (0..params.len()).filter(|slot| computed_default(callee, *slot, self.tables)).collect();
        let args: Vec<Option<&Expr>> = (0..params.len()).map(|slot| match args.get(slot) {
            Some(Expr::Omitted(_)) | None => match &defaults[slot] {
                Some(default) if literal(self.tables, default).is_some() => Ok(Some(default)),
                Some(_) if defaulted.contains(&slot) => Ok(None),
                _ => refuse(format!("a computed default of {callee_name}")),
            },
            Some(arg) => Ok(Some(arg)),
        }).collect::<Emit<_>>()?;
        let mut code = String::from("{ ");
        let mut names = String::new();
        for (index, (arg, param)) in args.into_iter().zip(&params).enumerate() {
            let Some(arg) = arg else {
                let _ = write!(code, "let a{index} = V::omitted(); ");
                let _ = write!(names, ", a{index}");
                continue;
            };
            let ty = self.ty(arg)?;
            if !fits(&ty, param) { return refuse(format!("an argument {ty:?} for a parameter {param:?}")); }
            let whole = !matches!(param, Ty::Str) && ty == Ty::Str;
            let (value, part) = if defaulted.contains(&index) {
                (self.value(arg, &Ty::Any)?, "")
            } else if scalar(param) || handed.contains(&index) {
                (self.value(arg, param)?, "")
            } else if !scalar(&ty) && !whole && self.place(arg)? {
                (self.borrow_place(arg, part(param))?, "")
            } else {
                (self.value(arg, param)?, if *param == Ty::Str { ".text()" } else { ".borrow()" })
            };
            let _ = write!(code, "let a{index} = {value}; ");
            let _ = write!(names, ", a{index}{part}");
        }
        let call_site = if self.call_sites.get(function).copied().unwrap_or(false) {
            format!(", call_site.called_at({}, {}, {})", span.0, span.1, span.2)
        } else {
            String::new()
        };
        let sync = self.sync_captures();
        let sync = if sync.is_empty() { sync } else { format!("{sync} ") };
        Ok(format!("{code}rt.enter_call({function}); let result = {}(rt, image{call_site}{names}); {sync}result{left} }}", symbol(callee)))
    }

    /// A sqlite operation on a handle: the evaluator's own helper, with its `Result` payload
    /// converted to the Rust value its signature calls for.
    fn sqlite_call(&mut self, op: SqliteOp, args: &[Option<Expr>], span: At) -> Emit<String> {
        let Some(allowed) = self.allowed_effects else {
            return refuse("a sqlite call in a function without a finite effect contract");
        };
        if effect_bits(&[Effect::Fs]) & !allowed != 0 {
            let caller_effects = self.function.effects.as_deref().unwrap_or(&[]);
            return refuse(format!(
                "a sqlite call whose effects [fs] are not within the caller's [{}]",
                effect_names(caller_effects),
            ));
        }
        let arity = match op {
            SqliteOp::Execute | SqliteOp::Query => 3,
            SqliteOp::Begin => 2,
            SqliteOp::Commit | SqliteOp::Rollback | SqliteOp::InTransaction | SqliteOp::Close => 1,
        };
        if args.len() > arity {
            return refuse(format!("a {op:?} sqlite call with {} arguments", args.len()));
        }
        let Some(db) = args.first().and_then(Option::as_ref) else {
            return refuse(format!("a {op:?} sqlite call without its database"));
        };
        let db_ty = self.ty(db)?;
        if !fits(&db_ty, &sqlite_db()) {
            return refuse(format!("a {op:?} sqlite call on {db_ty:?}"));
        }
        let mut code = String::from("{ ");
        let _ = write!(code, "let a0 = {}; ", self.value(db, &sqlite_db())?);
        let mut arguments = vec![String::from("Some(a0)")];
        match op {
            SqliteOp::Execute | SqliteOp::Query => {
                let Some(sql) = args.get(1).and_then(Option::as_ref) else {
                    return refuse(format!("a {op:?} sqlite call without its SQL"));
                };
                let _ = write!(code, "let a1 = {}; ", self.value(sql, &Ty::Str)?);
                arguments.push(String::from("Some(a1)"));
                let params = match args.get(2).and_then(Option::as_ref) {
                    Some(params) => {
                        let _ = write!(code, "let a2 = {}; ", self.value(params, &list(Ty::Any))?);
                        String::from("Some(a2)")
                    }
                    None => String::from("None"),
                };
                arguments.push(params);
            }
            SqliteOp::Begin => match args.get(1).and_then(Option::as_ref) {
                Some(mode) => {
                    let _ = write!(code, "let a1 = {}; ", self.value(mode, &Ty::Any)?);
                    arguments.push(String::from("Some(a1)"));
                }
                None => arguments.push(String::from("None")),
            },
            _ => {}
        }
        let name = match op {
            SqliteOp::Execute => "Execute",
            SqliteOp::Query => "Query",
            SqliteOp::Begin => "Begin",
            SqliteOp::Commit => "Commit",
            SqliteOp::Rollback => "Rollback",
            SqliteOp::InTransaction => "InTransaction",
            SqliteOp::Close => "Close",
        };
        let call = format!(
            "rt.sqlite_call(xsh::native_lex::read::SqliteOp::{name}, vec![{}], {})",
            arguments.join(", "),
            at(span),
        );
        let call = self.sync_after(call);
        let call = match sqlite_payload(op) {
            Ty::Int => format!("{call}.map(|value| value.borrow().int())"),
            Ty::Bool => format!("{call}.map(|value| value.borrow().bool())"),
            Ty::Unit => format!("{call}.map(|_| ())"),
            _ => call,
        };
        Ok(format!("{code}{call} }}"))
    }

    /// A direct call to an interpreted function through a verified boundary.
    fn call_boundary(&mut self, function: usize, args: &[Expr], span: At) -> Emit {
        let why = format!("a call to {}, which is not covered", self.functions[function].name);
        self.boundary_call(function, args, span, &why, false)
    }

    /// The interpreted call a recursive direct call falls back to when compiled recursion has
    /// used its stack budget.
    fn recursive_boundary(&mut self, function: usize, args: &[Expr], span: At) -> Emit {
        let why = format!("a recursive call to {} without an interpreted boundary", self.functions[function].name);
        self.boundary_call(function, args, span, &why, true)
    }

    /// A call to an interpreted function through a verified boundary, refused with `why`. A
    /// fallback boundary is admitted the first time it is used, not when the program loads.
    fn boundary_call(&mut self, function: usize, args: &[Expr], span: At, why: &str, fallback: bool) -> Emit {
        let callee = &self.functions[function];
        let name = callee.name.clone();
        if let Some(slot) = callee.rest {
            return refuse(format!("{why}: rest parameter {slot}"));
        }
        let params = callee.params.clone();
        let defaults = callee.defaults.clone();
        let returns = callee.returns.clone();
        let callee_effects = callee.effects.clone();
        if let Some(ty) = params.iter().find(|ty| refused_param(ty)) {
            return refuse(format!("{why}: a parameter of {}", described(ty)));
        }
        let (shape, returned) = match &returns {
            Returns::Plain(Ty::Unit) => (BoundaryReturn::Unit, Ty::Unit),
            Returns::Plain(ty) => (BoundaryReturn::Plain, ty.clone()),
            Returns::Result(ty) => (BoundaryReturn::Result, ty.clone()),
            Returns::Other(kind) => return refuse(format!("{why}: it returns {kind}")),
        };
        if refused_result(&returned) {
            return refuse(format!("{why}: a result of {}", described(&returned)));
        }
        let Some(allowed) = self.allowed_effects else {
            return refuse(format!("{why}: the caller has no finite effect contract"));
        };
        let Some(target_effects) = callee_effects else {
            return refuse(format!("{why}: the callee has no finite effect contract"));
        };
        if effect_bits(&target_effects) & !allowed != 0 {
            let caller_effects = self.function.effects.as_deref().unwrap_or(&[]);
            return refuse(format!(
                "{why}: its effects [{}] are not within the caller's [{}]",
                effect_names(&target_effects), effect_names(caller_effects),
            ));
        }
        let defaulted: Vec<usize> = (0..params.len()).filter(|slot| computed_default(callee, *slot, self.tables)).collect();
        let args: Vec<Option<&Expr>> = (0..params.len()).map(|slot| match args.get(slot) {
            Some(Expr::Omitted(_)) | None => match &defaults[slot] {
                Some(default) if literal(self.tables, default).is_some() => Ok(Some(default)),
                Some(_) if defaulted.contains(&slot) => Ok(None),
                _ => refuse(format!("a computed default of {name}")),
            },
            Some(arg) => Ok(Some(arg)),
        }).collect::<Emit<_>>()?;
        let mut code = String::from("{ ");
        for (index, (arg, param)) in args.iter().zip(&params).enumerate() {
            let Some(arg) = arg else {
                let _ = write!(code, "let a{index} = V::omitted(); ");
                continue;
            };
            let ty = self.ty(arg)?;
            if !fits(&ty, param) { return refuse(format!("an argument {ty:?} for a parameter {param:?}")); }
            let value = if *param == Ty::Int {
                format!("V::int({})", self.value(arg, &Ty::Int)?)
            } else if *param == Ty::Bool {
                format!("V::bool({})", self.value(arg, &Ty::Bool)?)
            } else {
                self.value(arg, param)?
            };
            let _ = write!(code, "let a{index} = {value}; ");
        }
        let own = self.function.index;
        let boundary = Boundary { target: function, arity: params.len(), returns: shape, effects: allowed };
        let names = (0..params.len()).map(|index| format!("a{index}")).collect::<Vec<_>>().join(", ");
        let conversion = match shape {
            BoundaryReturn::Unit => ".map(|_| ())",
            BoundaryReturn::Plain | BoundaryReturn::Result => match returned {
                Ty::Int => ".map(|value| value.borrow().int())",
                Ty::Bool => ".map(|value| value.borrow().bool())",
                Ty::Unit => ".map(|_| ())",
                _ => "",
            },
        };
        let sync = self.sync_captures();
        let sync = if sync.is_empty() { sync } else { format!("{sync} ") };
        let call = if fallback {
            let slot = self.fallbacks.len();
            self.fallbacks.push(boundary);
            format!("rt.call_interpreted_deferred({own}, FALLBACKS_{own}[{slot}], vec![{names}], {})", at(span))
        } else {
            let slot = self.boundaries.len();
            self.boundaries.push(boundary);
            format!("rt.call_interpreted(BOUNDARIES_{own}[{slot}], vec![{names}], {})", at(span))
        };
        Ok(format!("{code}rt.enter_call({function}); let result = {call}; {sync}result{conversion} }}"))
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
            Expr::Call { function, args, at: span } if matches!(self.functions[*function].returns, Returns::Plain(Ty::Error(_))) => {
                let call = self.call(*function, args, *span)?;
                Ok(format!("{{ let error = {call}?; raise_value(error) }}"))
            }
            _ => {
                if self.ty(expr)? == Ty::Unit { return refuse("an error that is a Unit"); }
                Ok(format!("{{ let error = {}; raise_value(error) }}", self.value(expr, &Ty::Any)?))
            }
        }
    }

    fn block(&mut self, body: &[Stmt]) -> Emit {
        if body.iter().any(|statement| matches!(statement, Stmt::Defer { .. })) {
            return self.flow_region(body, "()", |_| Ok("()".into()));
        }
        let mut code = String::new();
        for statement in body {
            code.push_str(&self.statement(statement)?);
            code.push('\n');
        }
        Ok(code)
    }

    /// The start of a loop that binds each item of a list. Two braces close it.
    fn loop_head(&mut self, slot: usize, iter: &Expr, body: &[Stmt], span: At) -> Emit {
        if let Expr::Range { start, end, at: bounds } = iter {
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ let start = {}; let end = {}; let range = rt.range(start, end, {})?; for value in range {{ {poll}; let mut s{slot} = value; ",
                self.value(start, &Ty::Int)?, self.value(end, &Ty::Int)?, at(*bounds),
            ));
        }
        if self.ty(iter)? == Ty::Bytes {
            if self.slots[slot] != Ty::Int { return refuse("a loop over bytes into a slot that is not Int"); }
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ {}for byte in bytes.bytes() {{ {poll}; let mut s{slot} = *byte as i64; ",
                self.bytes_bind(iter)?,
            ));
        }
        let Ty::List(item) = self.ty(iter)? else { return refuse("a loop over anything but a list") };
        let dense_int = *item == Ty::Int;
        let value = match self.items.contains(&slot) && !scalar(&self.slots[slot]) {
            true if *item == self.slots[slot] => "value".into(),
            _ => Self::found(if dense_int { Found::Int } else { Found::Borrowed }, &item, &self.slots[slot])?,
        };
        let view = match iter {
            Expr::Slot(list_slot) if self.int_lists.contains(list_slot) => Some(*list_slot),
            _ => None,
        };
        if let Some(list_slot) = view {
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ let mut position = 0; while let Some(value) = l{list_slot}.get(position) {{ {poll}; position += 1; let mut s{slot} = {value}; ",
            ));
        }
        let (list, borrow) = match self.place(iter)? && !uses(iter).into_iter().any(|slot| written(body, slot)) {
            true => (self.borrow_place(iter, "")?, ""),
            false => (self.value(iter, &Ty::List(item))?, ".borrow()"),
        };
        let lookup = if dense_int { "get_int" } else { "get" };
        let poll = self.poll_sync(span);
        Ok(format!(
            "{{ let list = {list}; let mut position = 0; while let Some(value) = list{borrow}.{lookup}(position) {{ {poll}; position += 1; let mut s{slot} = {value}; ",
        ))
    }

    /// The start of a counted loop `for index, value in iter` over a list, range or bytes. Two
    /// braces close it.
    fn enumerate_head(&mut self, index: Option<usize>, value: Option<usize>, iter: &Expr, body: &[Stmt], span: At) -> Emit {
        let index_bind = |slot: Option<usize>, counter: &str| match slot {
            Some(slot) => format!("let mut s{slot} = {counter};"),
            None => String::new(),
        };
        if let Expr::Range { start, end, at: bounds } = iter {
            let counter = index.is_some().then_some("let mut count = 0_i64; ").unwrap_or("");
            let bind = index_bind(index, "count");
            let bump = if index.is_some() { "count += 1; " } else { "" };
            let value_bind = match value {
                Some(slot) => format!("let mut s{slot} = value;"),
                None => String::new(),
            };
            if value.is_some_and(|slot| self.slots[slot] != Ty::Int) { return refuse("a counted range loop into a value that is not Int"); }
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ {counter}let start = {}; let end = {}; let range = rt.range(start, end, {})?; for value in range {{ {poll}; {bind} {bump}{value_bind} ",
                self.value(start, &Ty::Int)?, self.value(end, &Ty::Int)?, at(*bounds),
            ));
        }
        if self.ty(iter)? == Ty::Bytes {
            let counter = index.is_some().then_some("let mut count = 0_i64; ").unwrap_or("");
            let bind = index_bind(index, "count");
            let bump = if index.is_some() { "count += 1; " } else { "" };
            let value_bind = match value {
                Some(slot) => {
                    if self.slots[slot] != Ty::Int { return refuse("a counted loop over bytes into a value that is not Int"); }
                    format!("let mut s{slot} = *byte as i64;")
                }
                None => String::new(),
            };
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ {counter}{}for byte in bytes.bytes() {{ {poll}; {bind} {bump}{value_bind} ",
                self.bytes_bind(iter)?,
            ));
        }
        let Ty::List(item) = self.ty(iter)? else { return refuse(format!("a counted loop over {:?}", self.ty(iter)?)) };
        let dense_int = *item == Ty::Int;
        let bind = index_bind(index, "position");
        let value_bind = match value {
            Some(slot) => {
                let ty = self.slots[slot].clone();
                format!("let mut s{slot} = {};", Self::found(if dense_int { Found::Int } else { Found::Borrowed }, &item, &ty)?)
            }
            None => String::new(),
        };
        let view = match iter {
            Expr::Slot(list_slot) if self.int_lists.contains(list_slot) => Some(*list_slot),
            _ => None,
        };
        if let Some(list_slot) = view {
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ let mut position = 0; while let Some(value) = l{list_slot}.get(position) {{ {poll}; {bind} position += 1; {value_bind} ",
            ));
        }
        let (list, borrow) = match self.place(iter)? && !uses(iter).into_iter().any(|slot| written(body, slot)) {
            true => (self.borrow_place(iter, "")?, ""),
            false => (self.value(iter, &Ty::List(item))?, ".borrow()"),
        };
        let lookup = if dense_int { "get_int" } else { "get" };
        let poll = self.poll_sync(span);
        Ok(format!(
            "{{ let list = {list}; let mut position = 0; while let Some(value) = list{borrow}.{lookup}(position) {{ {poll}; {bind} position += 1; {value_bind} ",
        ))
    }

    /// The start of `for {key, value} in map`. Two braces close it.
    fn map_head(&mut self, key: Option<usize>, value: Option<usize>, iter: &Expr, span: At) -> Emit {
        let Ty::Map(key_ty, value_ty) = self.ty(iter)? else { return refuse(format!("a map loop over {:?}", self.ty(iter)?)) };
        let bind = |slot: Option<usize>, ty: &Ty, name: &str| match slot {
            Some(slot) => {
                if scalar(ty) { format!("let mut s{slot} = {name}.borrow(){};", part(ty)) } else { format!("let mut s{slot} = {name};") }
            }
            None => String::new(),
        };
        let key_bind = bind(key, &key_ty, "key");
        let value_bind = bind(value, &value_ty, "value");
        // A call in the iterable is evaluated before `rt.map_entries` borrows the runtime.
        let entries = if calls(iter) {
            let bound = self.bind_r("__map", iter)?;
            format!("{{ {bound}rt.map_entries(__map) }}")
        } else {
            format!("rt.map_entries({})", self.whole(iter)?)
        };
        let poll = self.poll_sync(span);
        Ok(format!(
            "{{ let entries = {entries}; for (key, value) in entries {{ {poll}; {key_bind} {value_bind} ",
        ))
    }

    /// The start of a comprehension loop that binds nothing (`for _ in iter`). Two braces close it.
    fn loop_head_discard(&mut self, iter: &Expr, span: At) -> Emit {
        if let Expr::Range { start, end, at: bounds } = iter {
            let poll = self.poll_sync(span);
            return Ok(format!(
                "{{ let start = {}; let end = {}; let range = rt.range(start, end, {})?; for _ in range {{ {poll}; ",
                self.value(start, &Ty::Int)?, self.value(end, &Ty::Int)?, at(*bounds),
            ));
        }
        if self.ty(iter)? == Ty::Bytes {
            let poll = self.poll_sync(span);
            return Ok(format!("{{ {}for _ in bytes.bytes() {{ {poll}; ", self.bytes_bind(iter)?));
        }
        let Ty::List(item) = self.ty(iter)? else { return refuse("a loop over anything but a list") };
        if let Expr::Slot(slot) = iter {
            if self.int_lists.contains(slot) {
                let poll = self.poll_sync(span);
                return Ok(format!(
                    "{{ let mut position = 0; while position < l{slot}.len() {{ {poll}; position += 1; ",
                ));
            }
            if self.lengths.contains(slot) {
                let poll = self.poll_sync(span);
                return Ok(format!(
                    "{{ let mut position = 0; while position < len{slot} {{ {poll}; position += 1; ",
                ));
            }
        }
        let count = if *item == Ty::Int { "list_int_count" } else { "list_count" };
        let (list, borrow) = match self.place(iter)? {
            true => (self.borrow_place(iter, "")?, ""),
            false => (self.value(iter, &Ty::Any)?, ".borrow()"),
        };
        let poll = self.poll_sync(span);
        Ok(format!(
            "{{ let list = {list}; let mut position = 0; while position < list{borrow}.{count}() {{ {poll}; position += 1; ",
        ))
    }

    /// A fresh local name for an intermediate value of a nested store.
    fn temp(&mut self) -> String {
        let name = format!("t{}", self.temps);
        self.temps += 1;
        name
    }

    /// Stores through a path that starts with a field, updating each record, list or map on the way.
    fn path_store(&mut self, root: &str, ty: &Ty, path: &[Step], op: AssignOp, value: &Expr, span: At) -> Emit<String> {
        match path {
            [Step::Field(name)] => self.field_store(root, ty, name, op, value, span),
            [Step::Index(index)] => self.index_store(root, ty, index, op, value, span),
            [Step::Field(name), rest @ ..] => {
                let Ty::Record(fields) = ty else { return refuse("a field of anything but a record") };
                let (shape, field) = self.field(ty, name)?;
                let field_ty = fields[field].1.clone();
                let at = at(span);
                // A write into a map field changes the field in place: cloning the field
                // first makes the map shared, so every write copies the whole map.
                if let ([Step::Index(index)], AssignOp::Set) = (rest, op) {
                    let found = self.ty(value)?;
                    match (&field_ty, self.ty(index)?) {
                        (Ty::Map(key_ty, item), index_ty) if **key_ty == Ty::Str && index_ty == Ty::Str => {
                            if !fits(&found, item) { return refuse(format!("a store of {found:?} into a map of {item:?}")); }
                            let key_value = self.value(index, &Ty::Str)?;
                            let value = self.value(value, &Ty::Any)?;
                            return Ok(format!("{{ let key_value = {key_value}; let value = {value}; image.shape{shape}.field_text_map_store(&mut {root}, {field}, key_value.text(), value, {at})?; }}"));
                        }
                        (Ty::Map(key_ty, item), index_ty) if **key_ty == Ty::Int && index_ty == Ty::Int => {
                            if !fits(&found, item) { return refuse(format!("a store of {found:?} into a map of {item:?}")); }
                            let key = self.value(index, &Ty::Int)?;
                            let value = self.value(value, &Ty::Any)?;
                            return Ok(format!("{{ let key = {key}; let value = {value}; image.shape{shape}.field_int_map_store(&mut {root}, {field}, key, value, {at})?; }}"));
                        }
                        _ => ()
                    }
                }
                let inner = self.temp();
                let nested = self.path_store(&inner, &field_ty, rest, op, value, span)?;
                Ok(format!(
                    "{{ let mut {inner} = image.shape{shape}.field({root}.borrow(), {field}, {at})?.to_owned(); {nested} image.shape{shape}.store(&mut {root}, {field}, {inner}, {at})?; }}"
                ))
            }
            [Step::Index(index), rest @ ..] => {
                let at = at(span);
                match ty {
                    Ty::List(item) if self.ty(index)? == Ty::Int => {
                        let key = self.value(index, &Ty::Int)?;
                        let inner = self.temp();
                        let nested = self.path_store(&inner, item, rest, op, value, span)?;
                        Ok(format!(
                            "{{ let key = {key}; let mut {inner} = rt.list_at({root}.borrow(), key, {at})?.to_owned(); {nested} rt.list_store(&mut {root}, key, {inner}, {at})?; }}"
                        ))
                    }
                    Ty::Map(key_ty, item) if **key_ty == Ty::Int && self.ty(index)? == Ty::Int => {
                        let key = self.value(index, &Ty::Int)?;
                        let inner = self.temp();
                        let nested = self.path_store(&inner, item, rest, op, value, span)?;
                        Ok(format!(
                            "{{ let key = {key}; let mut {inner} = rt.int_at({root}.borrow(), key, {at})?.to_owned(); {nested} rt.int_map_store(&mut {root}, key, {inner}); }}"
                        ))
                    }
                    Ty::Map(key_ty, item) if **key_ty == Ty::Str && self.ty(index)? == Ty::Str => {
                        let key = if self.place(index)? {
                            format!("let key = {}; ", self.read(index)?)
                        } else {
                            let key_value = self.value(index, &Ty::Str)?;
                            format!("let key_value = {key_value}; let key = key_value.text(); ")
                        };
                        let inner = self.temp();
                        let nested = self.path_store(&inner, item, rest, op, value, span)?;
                        Ok(format!(
                            "{{ {key}let mut {inner} = rt.text_at({root}.borrow(), key, {at})?.to_owned(); {nested} rt.text_map_store(&mut {root}, key, {inner}); }}"
                        ))
                    }
                    other => refuse(format!("a store through an index into {other:?}")),
                }
            }
            [] => refuse("a store with no path"),
        }
    }

    /// Stores into one field of the owned record `root`.
    fn field_store(&mut self, root: &str, ty: &Ty, name: &str, op: AssignOp, value: &Expr, span: At) -> Emit<String> {
        let Ty::Record(fields) = ty else { return refuse("a field of anything but a record") };
        let (shape, field) = self.field(ty, name)?;
        let field_ty = fields[field].1.clone();
        let at = at(span);
        let place = format!("image.shape{shape}.field({root}.borrow(), {field}, {at})?");
        let stored = match (op, &field_ty, value) {
            (AssignOp::Set, ..) => {
                let found = self.ty(value)?;
                if !fits(&found, &field_ty) { return refuse(format!("a store of {found:?} to a field of {field_ty:?}")); }
                self.value(value, &Ty::Any)?
            }
            (AssignOp::Add | AssignOp::Sub, Ty::Int, _) => {
                let symbol = if op == AssignOp::Add { "add" } else { "sub" };
                format!("{{ let value = {}; let old = {place}.int(); V::int(rt.{symbol}(old, value, {at})?) }}", self.value(value, &Ty::Int)?)
            }
            (AssignOp::Add, Ty::Str, _) => {
                format!("{{ let value = {}; V::concat(&[{place}.text(), value.text()]) }}", self.value(value, &Ty::Str)?)
            }
            (AssignOp::Add, Ty::List(_), Expr::List(items)) if items.len() == 1 => {
                return Ok(format!(
                    "{{ let item = {}; image.shape{shape}.push(&mut {root}, {field}, item, {at})?; }}",
                    self.value(&items[0], &Ty::Any)?,
                ));
            }
            (AssignOp::Add, Ty::List(_), _) if matches!(self.ty(value)?, Ty::List(_)) => {
                return Ok(format!(
                    "{{ let value = {}; image.shape{shape}.extend(&mut {root}, {field}, &value, {at})?; }}",
                    self.value(value, &field_ty)?,
                ));
            }
            (op, ty, _) => return refuse(format!("assignment {op:?} to a field of {ty:?}")),
        };
        Ok(format!("{{ let value = {stored}; image.shape{shape}.store(&mut {root}, {field}, value, {at})?; }}"))
    }

    /// Stores into one index of the owned list or map `root`.
    fn index_store(&mut self, root: &str, ty: &Ty, index: &Expr, op: AssignOp, value: &Expr, span: At) -> Emit<String> {
        let at = at(span);
        match op {
            AssignOp::Set => Ok(match ty {
                Ty::List(_) if self.ty(index)? == Ty::Int => {
                    let (key, value) = (self.value(index, &Ty::Int)?, self.value(value, &Ty::Any)?);
                    format!("{{ let key = {key}; let value = {value}; rt.list_store(&mut {root}, key, value, {at})?; }}")
                }
                Ty::Map(key_ty, _) if **key_ty == Ty::Str && self.ty(index)? == Ty::Str => {
                    let key = if self.place(index)? {
                        format!("let key = {}; ", self.read(index)?)
                    } else {
                        let key_value = self.value(index, &Ty::Str)?;
                        format!("let key_value = {key_value}; let key = key_value.text(); ")
                    };
                    let value = self.value(value, &Ty::Any)?;
                    format!("{{ {key}let value = {value}; rt.text_map_store(&mut {root}, key, value); }}")
                }
                Ty::Map(key_ty, _) if **key_ty == Ty::Int && self.ty(index)? == Ty::Int => {
                    let (key, value) = (self.value(index, &Ty::Int)?, self.value(value, &Ty::Any)?);
                    format!("{{ let key = {key}; let value = {value}; rt.int_map_store(&mut {root}, key, value); }}")
                }
                other => return refuse(format!("a store into {other:?}")),
            }),
            _ => {
                if self.ty(index)? != Ty::Int { return refuse("a store under a key that is not Int"); }
                let key = self.value(index, &Ty::Int)?;
                let Ty::List(item) = ty else { return refuse("a compound store into anything but a list") };
                let rhs_ty = self.ty(value)?;
                Ok(match (&**item, op, &rhs_ty) {
                    (Ty::Int, AssignOp::Add | AssignOp::Sub, Ty::Int) => {
                        let symbol = if op == AssignOp::Add { "add" } else { "sub" };
                        let rhs = self.value(value, &Ty::Int)?;
                        format!("{{ let key = {key}; let rhs = {rhs}; let old = rt.list_at({root}.borrow(), key, {at})?.int(); let value = rt.{symbol}(old, rhs, {at})?; rt.list_store(&mut {root}, key, V::int(value), {at})?; }}")
                    }
                    (Ty::List(element), AssignOp::Add, Ty::List(rhs_item)) if fits(rhs_item, element) => {
                        match value {
                            Expr::List(items) if items.len() == 1 => {
                                let item = self.value(&items[0], &Ty::Any)?;
                                format!("{{ let key = {key}; let item = {item}; rt.list_row_push(&mut {root}, key, item, {at})?; }}")
                            }
                            _ => {
                                let rhs = self.value(value, &Ty::Any)?;
                                format!("{{ let key = {key}; let rhs = {rhs}; rt.list_row_extend(&mut {root}, key, &rhs, {at})?; }}")
                            }
                        }
                    }
                    (element, op, rhs) => return refuse(format!("a compound store of {op:?} to {element:?} of {rhs:?}")),
                })
            }
        }
    }

    fn statement(&mut self, statement: &Stmt) -> Emit {
        let written = match statement {
            Stmt::Assign { slot, .. } | Stmt::Store { slot, .. } => Some(*slot),
            _ => None,
        };
        if let Some(slot) = written && let Some(capture) = self.capture(slot) && !capture.mutable {
            return refuse(format!("an assignment to the immutable captured variable {}", capture.name));
        }
        let code = self.statement_inner(statement)?;
        let Some(slot) = written else { return Ok(code) };
        let Some(capture) = self.capture(slot) else { return Ok(code) };
        let publish = self.publish_capture(capture);
        Ok(format!("{{ {code}\n{publish} }}"))
    }

    fn statement_inner(&mut self, statement: &Stmt) -> Emit {
        Ok(match statement {
            Stmt::Let { slot, value, .. } => {
                let ty = self.slots[*slot].clone();
                if ty == Ty::Unit { return refuse("a slot of Unit"); }
                let value = self.value(value, &ty)?;
                if self.hoisted.contains(slot) {
                    format!("s{slot} = {value};")
                } else {
                    format!("let mut s{slot} = {value};")
                }
            }
            Stmt::LetRecord { source, bindings, at: span } => {
                let source_ty = self.ty(source)?;
                let source = self.value(source, &source_ty)?;
                let temp = self.temps;
                self.temps += 1;
                let mut code = format!("let __record{temp} = {source}; let __source{temp} = __record{temp}.borrow(); ");
                for (path, slot) in bindings {
                    let want = self.slots[*slot].clone();
                    if want == Ty::Unit { return refuse("a slot of Unit"); }
                    let mut ty = source_ty.clone();
                    let mut place = format!("__source{temp}");
                    for name in path {
                        let field_ty = match &ty {
                            Ty::Record(fields) => fields.iter().find(|(own, _)| own == name).map(|(_, field)| field.clone()),
                            _ => return refuse(format!("a record target field {name} on {ty:?}")),
                        };
                        let Some(field_ty) = field_ty else { return refuse(format!("the undeclared field {name}")); };
                        let (shape, field) = self.field(&ty, name)?;
                        place = format!("image.shape{shape}.field({place}, {field}, {})?", at(*span));
                        ty = field_ty;
                    }
                    let bound = Self::found(Found::Borrowed, &ty, &want)?;
                    let assignment = format!("let value = {place}; {bound}");
                    if self.hoisted.contains(slot) {
                        let _ = write!(code, "s{slot} = {{ {assignment} }}; ");
                    } else {
                        let _ = write!(code, "let mut s{slot} = {{ {assignment} }}; ");
                    }
                }
                code
            }
            Stmt::Guard { slot, value, otherwise } => {
                let ty = self.slots[*slot].clone();
                let otherwise = self.block(otherwise)?;
                let otherwise = format!("{{ {otherwise} unreachable!(\"a guard body that ends\") }}");
                let binding = if self.hoisted.contains(slot) { format!("s{slot} = ") } else { format!("let mut s{slot} = ") };
                match self.ty(value)? {
                    Ty::Result(_) if !matches!(value, Expr::Method { .. }) => format!(
                        "{binding}match {} {{ Ok(value) => value, Err(exit) => {{ rt.caught(exit)?; {otherwise} }} }};",
                        self.attempt(value, &ty)?,
                    ),
                    Ty::Result(found) | Ty::Optional(found) => {
                        let (lookup, kind) = self.option(value)?;
                        format!("{binding}match {lookup} {{ Some(value) => {}, None => {otherwise} }};", Self::found(kind, &found, &ty)?)
                    }
                    other => return refuse(format!("a guard on {other:?}")),
                }
            }
            Stmt::IfLet { slot, value, body, otherwise } => {
                let ty = self.slots[*slot].clone();
                let Ty::Optional(found) = self.ty(value)? else { return refuse("an if let on a value that is never null") };
                let (lookup, kind) = self.option(value)?;
                let (body, otherwise) = (self.block(body)?, self.block(otherwise)?);
                format!("match {lookup} {{ Some(value) => {{ let mut s{slot} = {}; {body} }}, None => {{ {otherwise} }} }}", Self::found(kind, &found, &ty)?)
            }
            Stmt::IfLetResult { ok, slot, unit_only, value, body, otherwise } => {
                let Ty::Result(ok_ty) = self.ty(value)? else { return refuse("a Result condition on a value that is not a Result") };
                let (body, otherwise) = (self.block(body)?, self.block(otherwise)?);
                let test = format!("subject.borrow().{}({unit_only})", if *ok { "result_ok" } else { "result_err" });
                match slot {
                    Some(slot) => {
                        let bound_ty = if *ok { (*ok_ty).clone() } else { Ty::Error(String::new()) };
                        let bound = Self::found(Found::Owned, &bound_ty, &self.slots[*slot])?;
                        format!(
                            "{{ let subject = {}; match {test} {{ Some(value) => {{ let mut s{slot} = {bound}; {body} }}, None => {{ {otherwise} }} }} }}",
                            self.value(value, &Ty::Any)?,
                        )
                    }
                    None => format!(
                        "{{ let subject = {}; if {test}.is_some() {{ {body} }} else {{ {otherwise} }} }}",
                        self.value(value, &Ty::Any)?,
                    ),
                }
            }
            // A literal default is passed by its callers, and a computed default is evaluated
            // in the parameter prologue when the argument is omitted.
            Stmt::Default { .. } => String::new(),
            Stmt::Assign { slot, op, value, check, at: span } => {
                if self.param(*slot) { return refuse("an assignment to a parameter"); }
                let ty = self.slots[*slot].clone();
                if *op == AssignOp::Set && check.is_none() && ty == Ty::Bytes
                    && let Some(code) = self.bytes_with_handover(*slot, value)?
                {
                    return Ok(format!("{code};"));
                }
                let code = match (op, &ty, value) {
                    (AssignOp::Set, ..) => {
                        let outer = self.last.len();
                        if self.closures == 0 { self.last.extend(used_once(value).into_iter().filter(|used| used == slot)); }
                        let code = self.value(value, &ty);
                        self.last.truncate(outer);
                        code?
                    }
                    (AssignOp::Add | AssignOp::Sub, Ty::Int, _) => {
                        let name = if *op == AssignOp::Add { "add" } else { "sub" };
                        format!("{{ let value = {}; rt.{name}(s{slot}, value, {})? }}", self.value(value, &Ty::Int)?, at(*span))
                    }
                    (AssignOp::Add, Ty::List(_), Expr::List(items)) if items.len() == 1 && check.is_none() => {
                        return Ok(format!("{{ let item = {}; rt.list_push(&mut s{slot}, item); }}", self.value(&items[0], &Ty::Any)?));
                    }
                    (AssignOp::Add, Ty::List(_), _) if check.is_none() && matches!(self.ty(value)?, Ty::List(_)) => {
                        return Ok(format!("{{ let value = {}; rt.list_extend(&mut s{slot}, &value); }}", self.value(value, &ty)?));
                    }
                    (AssignOp::Add, Ty::Str, _) => {
                        format!("{{ let value = {}; V::concat(&[s{slot}.text(), value.text()]) }}", self.value(value, &Ty::Str)?)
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
            Stmt::Store { slot, path, op, value, check: None, at: span } if matches!(&path[..], [Step::Field(_)]) => {
                let [Step::Field(name)] = &path[..] else { unreachable!("a field") };
                if self.param(*slot) { return refuse("a store to a parameter"); }
                let record = self.slots[*slot].clone();
                self.field_store(&format!("s{slot}"), &record, name, *op, value, *span)?
            }
            Stmt::Store { slot, path, op, value, check: None, at: span } if matches!(&path[..], [Step::Index(_)]) => {
                let [Step::Index(index)] = &path[..] else { unreachable!("an index") };
                if self.param(*slot) { return refuse("a store to a parameter"); }
                let ty = self.slots[*slot].clone();
                self.index_store(&format!("s{slot}"), &ty, index, *op, value, *span)?
            }
            Stmt::Store { slot, path, op: AssignOp::Set, value, check: None, at: span } if matches!(&path[..], [Step::Index(_), Step::Field(_)]) => {
                let [Step::Index(index), Step::Field(name)] = &path[..] else { unreachable!("an index and a field") };
                if self.param(*slot) { return refuse("a store to a parameter"); }
                if self.ty(index)? != Ty::Int { return refuse("a field store under a key that is not Int"); }
                let Ty::List(item) = self.slots[*slot].clone() else { return refuse("a field store through anything but a list of records") };
                let Ty::Record(fields) = &*item else { return refuse(format!("a field store through a list of {item:?}")) };
                let (shape, field) = self.field(&item, name)?;
                let ty = fields[field].1.clone();
                let found = self.ty(value)?;
                if !fits(&found, &ty) { return refuse(format!("a store of {found:?} to a field of {ty:?}")); }
                let (key, value) = (self.value(index, &Ty::Int)?, self.value(value, &Ty::Any)?);
                format!("{{ let key = {key}; let value = {value}; image.shape{shape}.element_store(&mut s{slot}, key, {field}, value, {})?; }}", at(*span))
            }
            Stmt::Store { slot, path, op, value, check: None, at: span } if matches!(&path[..], [Step::Index(_), Step::Field(_)]) && *op != AssignOp::Set => {
                let [Step::Index(index), Step::Field(name)] = &path[..] else { unreachable!("an index and a field") };
                if self.param(*slot) { return refuse("a store to a parameter"); }
                if self.ty(index)? != Ty::Int { return refuse("a field store under a key that is not Int"); }
                let Ty::List(item) = self.slots[*slot].clone() else { return refuse("a compound field store through anything but a list of records") };
                let Ty::Record(fields) = &*item else { return refuse(format!("a compound field store through a list of {item:?}")) };
                let (shape, field) = self.field(&item, name)?;
                let field_ty = fields[field].1.clone();
                let key = self.value(index, &Ty::Int)?;
                let at = at(*span);
                match (&field_ty, *op, value) {
                    (Ty::List(_), AssignOp::Add, Expr::List(items)) if items.len() == 1 => {
                        let item = self.value(&items[0], &Ty::Any)?;
                        format!("{{ let key = {key}; let item = {item}; image.shape{shape}.element_push(&mut s{slot}, key, {field}, item, {at})?; }}")
                    }
                    (Ty::List(_), AssignOp::Add, _) if matches!(self.ty(value)?, Ty::List(_)) => {
                        let rhs = self.value(value, &Ty::Any)?;
                        format!("{{ let key = {key}; let rhs = {rhs}; image.shape{shape}.element_extend(&mut s{slot}, key, {field}, &rhs, {at})?; }}")
                    }
                    (Ty::Int, AssignOp::Add | AssignOp::Sub, _) if self.ty(value)? == Ty::Int => {
                        let name = if *op == AssignOp::Add { "add" } else { "sub" };
                        let rhs = self.value(value, &Ty::Int)?;
                        format!("{{ let key = {key}; let rhs = {rhs}; let mut record = rt.list_at(s{slot}.borrow(), key, {at})?.to_owned(); let old = image.shape{shape}.field(record.borrow(), {field}, {at})?.int(); let value = rt.{name}(old, rhs, {at})?; image.shape{shape}.store(&mut record, {field}, V::int(value), {at})?; rt.list_store(&mut s{slot}, key, record, {at})?; }}")
                    }
                    (ty, op, rhs) => return refuse(format!("a compound store of {op:?} to field {name} of {ty:?} from {rhs:?}")),
                }
            }
            Stmt::Store { slot, path, op: AssignOp::Set, value, check: None, at: span } if matches!(&path[..], [Step::Index(_), Step::Index(_)]) => {
                let [Step::Index(outer), Step::Index(inner)] = &path[..] else { unreachable!("two indexes") };
                if self.param(*slot) { return refuse("a store to a parameter"); }
                if self.ty(outer)? != Ty::Int || self.ty(inner)? != Ty::Int { return refuse("a nested store under a key that is not Int"); }
                let Ty::List(item) = self.slots[*slot].clone() else { return refuse("a nested store into anything but a list") };
                let found = self.ty(value)?;
                let (outer, inner, value) = (self.value(outer, &Ty::Int)?, self.value(inner, &Ty::Int)?, self.value(value, &Ty::Any)?);
                let at = at(*span);
                match &*item {
                    Ty::List(element) => {
                        if !fits(&found, element) { return refuse(format!("a store of {found:?} into a list of {element:?}")); }
                        format!("{{ let outer = {outer}; let inner = {inner}; let value = {value}; rt.list_row_store(&mut s{slot}, outer, inner, value, {at})?; }}")
                    }
                    Ty::Map(key_ty, element) if **key_ty == Ty::Int => {
                        if !fits(&found, element) { return refuse(format!("a store of {found:?} into a map of {element:?}")); }
                        format!("{{ let outer = {outer}; let inner = {inner}; let value = {value}; rt.list_row_map_store(&mut s{slot}, outer, inner, value, {at})?; }}")
                    }
                    other => return refuse(format!("a nested store into a list of {other:?}")),
                }
            }
            Stmt::Store { slot, path, op: AssignOp::Set, value, check: None, at: span } if matches!(&path[..], [Step::Field(_), Step::Index(_)]) => {
                let [Step::Field(name), Step::Index(index)] = &path[..] else { unreachable!("a field and an index") };
                if self.param(*slot) { return refuse("a store to a parameter"); }
                let ty = self.slots[*slot].clone();
                let list_field = match &ty {
                    Ty::Record(fields) => fields.iter().position(|known| known.0 == *name)
                        .is_some_and(|field| matches!(fields[field].1, Ty::List(_))),
                    _ => false,
                };
                if !list_field || self.ty(index)? != Ty::Int {
                    self.path_store(&format!("s{slot}"), &ty, path, AssignOp::Set, value, *span)?
                } else {
                    let (shape, field) = self.field(&ty, name)?;
                    let key = self.value(index, &Ty::Int)?;
                    let stored = self.value(value, &Ty::Any)?;
                    format!(
                        "{{ let key = {key}; let value = {stored}; image.shape{shape}.field_list_store(&mut s{slot}, {field}, key, value, {})?; }}",
                        at(*span),
                    )
                }
            }
            Stmt::Store { slot, path, op, value, check: None, at: span } if path.len() > 1 && matches!(&path[0], Step::Field(_)) => {
                if self.param(*slot) { return refuse("a store to a parameter"); }
                let ty = self.slots[*slot].clone();
                self.path_store(&format!("s{slot}"), &ty, path, *op, value, *span)?
            }
            Stmt::Store { .. } => return refuse("a checked or compound store"),
            Stmt::Discard { value } => {
                let ty = self.ty(value)?;
                format!("let _ = {};", self.value(value, &ty)?)
            }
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
            Stmt::Match { value, arms, .. } => {
                let ty = self.ty(value)?;
                self.chain(value, &ty, arms.iter().map(|(pattern, _)| pattern), |own, index| own.block(&arms[index].1))?
            }
            Stmt::StrMatch { value, arms, fallback, at: _ } => {
                if self.ty(value)? != Ty::Str { return refuse("a text match of a value that is not Str"); }
                let Some(fallback) = fallback else { return refuse("a text match without an else arm") };
                let mut code = format!("{{ let subject = {}; match subject.borrow().text() {{ ", self.value(value, &Ty::Any)?);
                for (key, body) in arms {
                    let _ = write!(code, "{key:?} => {{ {} }}, ", self.block(body)?);
                }
                let _ = write!(code, "_ => {{ {} }}", self.block(fallback)?);
                format!("{code} }} }}")
            }
            Stmt::While { condition, body, at: span } => {
                let condition = self.read(condition)?;
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                let poll = self.poll_while_sync(*span);
                format!("while {condition} {{ {poll}; {} }}", body?)
            }
            Stmt::Loop { body, at: span } => {
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                let poll = self.poll_sync(*span);
                format!("loop {{ {poll}; {} }}", body?)
            }
            Stmt::For { slot, iter: Expr::List(items), body, at: span } if self.slots[*slot] == Ty::Int && !items.is_empty() => {
                let items = items.iter().map(|item| self.value(item, &Ty::Int)).collect::<Emit<Vec<_>>>()?;
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                let poll = self.poll_sync(*span);
                format!("for mut s{slot} in [{}] {{ {poll}; {} }}", items.join(", "), body?)
            }
            Stmt::For { slot, iter, body, at: span } => {
                let head = self.loop_head(*slot, iter, body, *span)?;
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                format!("{head}{} }} }}", body?)
            }
            Stmt::ForEnumerate { index, value, iter, body, at: span } => {
                let head = self.enumerate_head(*index, *value, iter, body, *span)?;
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                format!("{head}{} }} }}", body?)
            }
            Stmt::ForMap { key, value, iter, body, at: span } => {
                let head = self.map_head(*key, *value, iter, *span)?;
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                format!("{head}{} }} }}", body?)
            }
            Stmt::Return(value) => {
                let outer = if self.closures == 0 { std::mem::replace(&mut self.last, used_once(value)) } else { Vec::new() };
                let result = self.returned_result(value);
                self.last = outer;
                format!("{};", self.flow_return(&result?))
            }
            Stmt::Break => format!("{};", self.flow_break()),
            Stmt::Continue => format!("{};", self.flow_continue()),
            Stmt::Print { args, stderr, flush, propagate_result, at: span } => {
                if *propagate_result { return refuse("a print that propagates a result"); }
                let mut code = String::from("{ let mut line = String::new(); ");
                for (index, arg) in args.iter().enumerate() {
                    let value = self.value(arg, &Ty::Any)?;
                    let _ = write!(code, "let value = {value}; rt.show(&mut line, &value, {})?; ", at(*span));
                    if index + 1 < args.len() { code.push_str("line.push(' '); "); }
                }
                let method = match (stderr, flush) {
                    (false, false) => "print_stdout",
                    (false, true) => "print_stdout_flush",
                    (true, false) => "print_stderr",
                    (true, true) => "print_stderr_flush",
                };
                let _ = write!(code, "rt.{method}(&line); }}");
                code
            }
            Stmt::Defer { .. } => return refuse("a defer outside a block"),
            Stmt::Value(_) => return refuse("a value that is not the last statement of a block"),
            Stmt::Refused(construct) => return refuse(construct),
        })
    }

    fn returned_result(&mut self, value: &Expr) -> Emit {
        Ok(match (self.ty(value)?, &self.function.returns) {
            (Ty::Result(_), Returns::Result(want)) => {
                let want = want.clone();
                self.attempt(value, &want)?
            }
            (Ty::Any, Returns::Result(want)) if *want != Ty::Any => return refuse("a returned value that may be a Result"),
            (_, Returns::Plain(want) | Returns::Result(want)) => {
                let want = want.clone();
                format!("Ok({})", self.value(value, &want)?)
            }
            (_, Returns::Other(kind)) => return refuse(format!("a function that returns {kind}")),
        })
    }
}

fn rust_type(ty: &Ty, param: bool) -> &'static str {
    match ty {
        Ty::Int => "i64",
        Ty::Bool => "bool",
        Ty::Unit => "()",
        Ty::Str if param => "&str",
        _ if param => "R<'_>",
        _ => "V",
    }
}

/// Whether the body reads or writes the slot.
fn slot_used(body: &[Stmt], slot: usize) -> bool {
    let mut found = false;
    walk(body, &mut |node| {
        found |= match node {
            Node::Expr(Expr::Slot(target)) => *target == slot,
            Node::Stmt(Stmt::Assign { slot: target, .. } | Stmt::Store { slot: target, .. }) => *target == slot,
            _ => false,
        };
    });
    found
}

/// The name of the Rust function for a function.
fn symbol(function: &Function) -> String {
    let name = function.name.rsplit('.').next().unwrap_or_default();
    format!("xsh_{}_{name}", function.index)
}

fn function(functions: &[Function], function: &Function, tables: &mut Tables, covered: Option<&[bool]>, recursive: Option<&[bool]>, hybrid: bool, precomputed_call_sites: Option<&[bool]>) -> Emit<Emitted> {
    let used_captures: Vec<usize> = function.captured.iter()
        .filter(|capture| slot_used(&function.body, capture.slot))
        .map(|capture| capture.slot)
        .collect();
    for capture in &function.captured {
        if !used_captures.contains(&capture.slot) { continue; }
        if let Some(reason) = &capture.refused { return refuse(reason.clone()); }
        if unsigned(&capture.ty) { return refuse(format!("the captured variable {} of UInt", capture.name)); }
        if capture.ty == Ty::Unknown { return refuse(format!("the captured variable {} of unknown type", capture.name)); }
        if capture.ty == Ty::Unit { return refuse(format!("the captured variable {} of Unit", capture.name)); }
        if let Some(name) = capture.ty.missing_handle_abi() { return refuse(format!("the captured variable {} of {name}", capture.name)); }
    }
    let returned = match &function.returns {
        Returns::Plain(ty) | Returns::Result(ty) if unsigned(ty) => return refuse("a UInt result"),
        Returns::Plain(ty) | Returns::Result(ty) => ty,
        Returns::Other(kind) => return refuse(format!("a function that returns {kind}")),
    };
    if let Some(name) = returned.missing_handle_abi() { return refuse(format!("a result of {name}")); }
    if let Some(ty) = function.params.iter().find(|ty| refused_param(ty)) {
        return refuse(format!("a parameter of {}", described(ty)));
    }
    let mut slots = vec![Ty::Unknown; function.slots];
    slots[..function.params.len()].clone_from_slice(&function.params);
    for capture in &function.captured { slots[capture.slot] = capture.ty.clone(); }
    let allowed_effects = function.effects.as_ref().map(|effects| effect_bits(effects));
    let int_lists: Vec<usize> = function.params.iter().enumerate().filter_map(|(slot, ty)| {
        (matches!(ty, Ty::List(item) if **item == Ty::Int) && !written(&function.body, slot) && reads_slot(&function.body, slot)).then_some(slot)
    }).collect();
    let lengths: Vec<usize> = function.params.iter().enumerate().filter_map(|(slot, ty)| {
        (matches!(ty, Ty::List(_) | Ty::Bytes | Ty::Str) && !written(&function.body, slot) && reads_length(&function.body, slot)).then_some(slot)
    }).collect();
    let taken = handed(function);
    let defaulted: Vec<usize> = (0..function.params.len()).filter(|slot| computed_default(function, *slot, tables)).collect();
    if defaulted.iter().any(|slot| taken.iter().any(|taken| taken.param == *slot)) {
        return refuse("a parameter with a computed default and a field read before it was changed");
    }
    let computed;
    let call_sites = match precomputed_call_sites {
        Some(sites) => sites,
        None => {
            computed = call_site_users(functions, covered);
            &computed
        }
    };
    let needs_call_site = call_sites.get(function.index).copied().unwrap_or(false);
    let mut translator = Translator {
        functions, function, kept: Vec::new(), slots, items: items(&function.body), last: Vec::new(), lengths: lengths.clone(),
        int_lists: int_lists.clone(), call_sites, tables, covered, recursive, hybrid, allowed_effects, boundaries: Vec::new(), fallbacks: Vec::new(), temps: 0,
        closures: 0, loops: 0, hoisted: Vec::new(), used_captures,
    };
    while translator.infer(&function.body)? {}
    let deferred = function.body.iter().any(|statement| matches!(statement, Stmt::Defer { .. }));
    let mut prefix: String = String::new();
    if translator.used_captures.iter().any(|slot| translator.capture(*slot).is_some_and(|capture| capture.mutable)) {
        prefix.push_str("let mut __capture_stamp: u64 = rt.capture_stamp();\n");
    }
    for capture in &function.captured {
        if !translator.used_captures.contains(&capture.slot) { continue; }
        let declaration = if capture.mutable { "let mut" } else { "let" };
        let _ = writeln!(prefix, "{declaration} s{}: {} = {}?;", capture.slot, rust_type(&capture.ty, false), translator.capture_load(capture));
    }
    prefix.push_str(&taken.iter().map(|taken| format!("let s{0} = p{0}.borrow();\n", taken.param)).collect::<String>());
    for slot in &defaulted {
        let ty = function.params[*slot].clone();
        let default = function.defaults[*slot].as_ref().expect("a computed default");
        let _ = writeln!(prefix, "let mut __default{slot}: Option<V> = None;");
        let binding = match &ty {
            ty if scalar(ty) => {
                let value = translator.value(default, ty)?;
                format!("let s{slot}: {} = if p{slot}.borrow().is_omitted() {{ {value} }} else {{ p{slot}.borrow(){part} }};", rust_type(ty, false), part = part(ty))
            }
            Ty::Str => {
                let value = translator.value(default, &Ty::Str)?;
                format!("let s{slot}: &str = if p{slot}.borrow().is_omitted() {{ __default{slot} = Some({value}); __default{slot}.as_ref().expect(\"a default\").borrow().text() }} else {{ p{slot}.borrow().text() }};")
            }
            _ => {
                let value = translator.value(default, &ty)?;
                format!("let s{slot} = if p{slot}.borrow().is_omitted() {{ __default{slot} = Some({value}); __default{slot}.as_ref().expect(\"a default\").borrow() }} else {{ p{slot}.borrow() }};")
            }
        };
        prefix.push_str(&binding);
        prefix.push('\n');
    }
    for slot in &int_lists {
        let _ = writeln!(prefix, "let l{slot} = s{slot}.int_list();");
    }
    for slot in &lengths {
        let count = match &function.params[*slot] {
            Ty::List(item) if **item == Ty::Int => format!("l{slot}.len()"),
            Ty::Bytes => format!("s{slot}.bytes_count()"),
            Ty::Str => format!("(s{slot}.len() as i64)"),
            _ => format!("s{slot}.list_count()"),
        };
        let _ = writeln!(prefix, "let len{slot} = {count};");
    }
    let mut body = prefix.clone();
    if deferred {
        // The function body is one block whose defers run on every way out.
        let mut names: Vec<Option<String>> = Vec::with_capacity(function.body.len());
        let mut defers = 0usize;
        for statement in &function.body {
            if matches!(statement, Stmt::Defer { .. }) {
                names.push(Some(format!("d{defers}")));
                defers += 1;
            } else {
                names.push(None);
            }
        }
        let ret = translator.ret_rust();
        let mut hoisted: Vec<usize> = Vec::new();
        for statement in &function.body {
            match statement {
                Stmt::Let { slot, .. } | Stmt::Guard { slot, .. } if !hoisted.contains(slot) => hoisted.push(*slot),
                Stmt::LetRecord { bindings, .. } => {
                    for (_, slot) in bindings { if !hoisted.contains(slot) { hoisted.push(*slot); } }
                }
                _ => {}
            }
        }
        translator.closures += 1;
        let saved_loops = std::mem::replace(&mut translator.loops, 0);
        let outer_hoisted = translator.hoisted.len();
        translator.hoisted.extend(hoisted.iter().copied());
        let inner = (|| -> Emit<String> {
            let mut code = String::new();
            for ((at, statement), name) in function.body.iter().enumerate().zip(&names) {
                match (taken.iter().find(|taken| taken.at == at), statement, name) {
                    (Some(taken), Stmt::Let { slot, .. }, _) => {
                        code.push_str(&translator.keep(&taken.fields)?);
                        if translator.hoisted.contains(slot) {
                            let _ = writeln!(code, "s{slot} = p{};", taken.param);
                        } else {
                            let _ = writeln!(code, "let mut s{slot} = p{};", taken.param);
                        }
                    }
                    (_, Stmt::Defer { .. }, Some(name)) => {
                        let _ = writeln!(code, "__{name} = true;");
                    }
                    _ => {
                        code.push_str(&translator.statement(statement)?);
                        code.push('\n');
                    }
                }
            }
            let _ = writeln!(code, "Ok(Flow::Normal(()))");
            Ok(code)
        })();
        translator.loops = saved_loops;
        translator.closures -= 1;
        translator.hoisted.truncate(outer_hoisted);
        let inner = inner?;
        let mut code = String::from("{\n");
        code.push_str(&translator.hoist_declarations(&hoisted));
        for name in names.iter().flatten() { let _ = writeln!(code, "let mut __{name} = false;"); }
        let _ = writeln!(code, "let __outcome: Result<Flow<(), {ret}>, Exit> = (|| -> Result<Flow<(), {ret}>, Exit> {{\n{inner}}})();");
        let _ = writeln!(code, "let mut __failed: bool = match &__outcome {{ Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false }};");
        let _ = writeln!(code, "let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));");
        let _ = writeln!(code, "let mut __cleanup: Option<Exit> = None;");
        let cleanup = if matches!(function.returns, Returns::Result(_)) { "cleanup_exit_result" } else { "cleanup_exit" };
        for (statement, name) in function.body.iter().zip(&names).rev() {
            let (Some(name), Stmt::Defer { value, kind, at: span }) = (name, statement) else { continue };
            let condition = match kind {
                DeferKind::Always => format!("__{name}"),
                DeferKind::OnError => format!("__{name} && __failed"),
                DeferKind::ManagedRelease => return refuse("a managed-release defer"),
            };
            let action = translator.defer_action(value, *span)?;
            let at_text = at(*span);
            let _ = writeln!(code,
                "if {condition} {{\n    match (|| -> Result<(), Exit> {{ {action} Ok(()) }})() {{\n        Ok(()) => {{}}\n        Err(exit) => {{\n            let error = rt.defer_failure(exit, {at_text});\n            __failed = true;\n            if __cleanup.is_none() && __primary_failed {{ rt.report_cleanup_error(&error, {at_text}); }} else if __cleanup.is_none() {{ __cleanup = Some(rt.{cleanup}(error)); }} else {{ rt.report_cleanup_error(&error, {at_text}); }}\n        }}\n    }}\n}}");
        }
        let returned = translator.flow_return("result");
        let broken = translator.flow_break();
        let continued = translator.flow_continue();
        let _ = writeln!(code, "match __outcome {{ Ok(Flow::Normal(())) => {{}}, Ok(Flow::Return(result)) => {{ {returned} }}, Ok(Flow::Break) => {{ {broken} }}, Ok(Flow::Continue) => {{ {continued} }}, Err(exit) => return Err(exit) }}");
        code.push('}');
        // A cleanup failure becomes primary; its error leaves the function.
        code = code.replace("match __outcome {", "if let Some(exit) = __cleanup { return Err(exit); } match __outcome {");
        body = format!("{prefix}{code}\n");
    } else {
        for (at, statement) in function.body.iter().enumerate() {
            match (taken.iter().find(|taken| taken.at == at), statement) {
                (Some(taken), Stmt::Let { slot, .. }) => {
                    body.push_str(&translator.keep(&taken.fields)?);
                    let _ = writeln!(body, "let mut s{slot} = p{};", taken.param);
                }
                _ => body.push_str(&translator.block(std::slice::from_ref(statement))?),
            }
        }
    }
    let params: String = function.params.iter().enumerate()
        .map(|(slot, ty)| match defaulted.contains(&slot) || taken.iter().any(|taken| taken.param == slot) {
            true => format!(", p{slot}: V"),
            false => format!(", s{slot}: {}", rust_type(ty, true)),
        })
        .collect();
    let end = match (function.body.last(), returned) {
        (Some(Stmt::Return(_)), _) if !deferred => "",
        (_, Ty::Unit) => "Ok(())\n",
        _ => "unreachable!(\"a body without a value\")\n",
    };
    let call_site_param = if needs_call_site { ", call_site: CallSite" } else { "" };
    let code = format!(
        "\nfn {}(rt: &mut Runtime<'_>, image: &Image{call_site_param}{params}) -> Result<{}, Exit> {{\nlet _profile_frame = rt.profile_frame({});\n{body}{end}}}\n",
        symbol(function), rust_type(returned, false), function.index,
    );
    Ok(Emitted { code, boundaries: translator.boundaries, fallbacks: translator.fallbacks })
}

/// The functions that the roots call, directly or not, and the roots.
pub fn reachable(functions: &[Function], roots: &[usize]) -> Vec<usize> {
    let mut found = vec![false; functions.len()];
    let mut pending = roots.to_vec();
    while let Some(index) = pending.pop() {
        if !std::mem::replace(&mut found[index], true) { pending.extend(&functions[index].calls); }
    }
    (0..functions.len()).filter(|index| found[*index]).collect()
}

/// The functions of `covered` that can reach themselves through calls to covered functions.
/// Their direct calls are guarded: compiled recursion must stay within its stack budget.
fn cyclic_functions(functions: &[Function], covered: &[bool]) -> Vec<bool> {
    struct Search<'a> {
        functions: &'a [Function],
        covered: &'a [bool],
        index: Vec<usize>,
        low: Vec<usize>,
        open: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        cyclic: Vec<bool>,
    }
    fn visit(node: usize, search: &mut Search<'_>) {
        search.index[node] = search.next;
        search.low[node] = search.next;
        search.next += 1;
        search.stack.push(node);
        search.open[node] = true;
        let functions = search.functions;
        for &callee in &functions[node].calls {
            if !search.covered.get(callee).copied().unwrap_or(false) { continue; }
            if search.index[callee] == usize::MAX {
                visit(callee, search);
                search.low[node] = search.low[node].min(search.low[callee]);
            } else if search.open[callee] {
                search.low[node] = search.low[node].min(search.index[callee]);
            }
        }
        if search.low[node] != search.index[node] { return; }
        let mut start = search.stack.len() - 1;
        while search.stack[start] != node { start -= 1; }
        let members: Vec<usize> = search.stack[start..].to_vec();
        let cyclic = members.len() > 1
            || functions[node].calls.iter().any(|callee| members.contains(callee));
        if cyclic {
            for member in members { search.cyclic[member] = true; }
        }
        for &member in &search.stack[start..] { search.open[member] = false; }
        search.stack.truncate(start);
    }
    let n = functions.len();
    let mut search = Search {
        functions, covered, index: vec![usize::MAX; n], low: vec![0; n], open: vec![false; n],
        stack: Vec::new(), next: 0, cyclic: vec![false; n],
    };
    for node in 0..n {
        if covered.get(node).copied().unwrap_or(false) && search.index[node] == usize::MAX {
            visit(node, &mut search);
        }
    }
    search.cyclic
}

/// The Rust module for the functions that the translator covers, and why it refuses each other one.
pub struct Translation {
    pub code: String,
    pub covered: usize,
    /// What stops each refused function outright, as the package output prints it.
    pub refusals: Vec<(usize, String)>,
    /// Every construct that must be admitted before each refused function can compile, its
    /// refused callees included, sorted and unique.
    pub required: Vec<(usize, Vec<String>)>,
    /// The boundary calls of each covered function, in emission order.
    pub boundaries: Vec<(usize, Vec<Boundary>)>,
    /// The recursive fallback boundaries of each covered function, in emission order.
    pub fallbacks: Vec<(usize, Vec<Boundary>)>,
}

/// Translates the functions at the given indexes. Those they call have to be among them.
pub fn translate(functions: &[Function], wanted: &[usize]) -> Emit<Translation> {
    translate_with(functions, wanted, false)
}

/// Translates with hybrid admission: a direct call to a refused in-program function becomes a
/// verified boundary call instead of refusing its caller.
pub fn translate_hybrid(functions: &[Function], wanted: &[usize]) -> Emit<Translation> {
    translate_with(functions, wanted, true)
}

/// The static native-call depth of a covered function, its own call included. The calls below
/// a guarded recursive function are bounded by its guard, so only its own frame is counted.
fn depth_of(index: usize, functions: &[Function], covered: &[bool], cyclic: &[bool], memo: &mut [Option<usize>]) -> usize {
    if let Some(depth) = memo[index] { return depth; }
    let mut depth = 1;
    for &callee in &functions[index].calls {
        if !covered.get(callee).copied().unwrap_or(false) { continue; }
        let below = if cyclic[callee] { 1 } else { depth_of(callee, functions, covered, cyclic, memo) };
        depth = depth.max(1usize.saturating_add(below));
    }
    memo[index] = Some(depth);
    depth
}

/// Whether the function's body translates when every call is direct.
fn own_body(functions: &[Function], index: usize, hybrid: bool, call_sites: &[bool]) -> Result<(), String> {
    let mut tables = Tables::default();
    function(functions, &functions[index], &mut tables, None, None, hybrid, Some(call_sites)).map(|_| ())
}

fn translate_with(functions: &[Function], wanted: &[usize], hybrid: bool) -> Emit<Translation> {
    let unmasked_call_sites = call_site_users(functions, None);
    let mut wanted_flags = vec![false; functions.len()];
    for index in wanted { wanted_flags[*index] = true; }
    // Start with every wanted function covered and drop the ones that cannot translate, or that
    // call a dropped function without a boundary. A recursive group stays covered together while
    // its members translate, so its calls to covered functions remain direct.
    let mut covered_flags = wanted_flags.clone();
    let mut own_results: Vec<Option<Result<(), String>>> = vec![None; functions.len()];
    let mut removal_reason: Vec<Option<String>> = vec![None; functions.len()];
    for &index in wanted {
        let result = own_body(functions, index, hybrid, &unmasked_call_sites);
        if result.is_err() { covered_flags[index] = false; }
        own_results[index] = Some(result);
    }
    let mut callers: Vec<Vec<usize>> = vec![Vec::new(); functions.len()];
    for &index in wanted {
        for &callee in &functions[index].calls { callers[callee].push(index); }
    }
    // Probe the callers of dropped functions one round at a time, so a function is probed
    // once per round rather than once per callee that drops.
    let mut dirty: Vec<usize> = Vec::new();
    let mut marked = vec![false; functions.len()];
    for index in 0..functions.len() {
        if covered_flags[index] { continue; }
        for &caller in &callers[index] {
            if wanted_flags[caller] && covered_flags[caller] && !marked[caller] {
                marked[caller] = true;
                dirty.push(caller);
            }
        }
    }
    while !dirty.is_empty() {
        let recursive = cyclic_functions(functions, &covered_flags);
        let mut removed: Vec<(usize, String)> = Vec::new();
        for &index in &dirty {
            marked[index] = false;
            if !covered_flags[index] { continue; }
            let mut probe_tables = Tables::default();
            if let Err(reason) = function(functions, &functions[index], &mut probe_tables, Some(&covered_flags), Some(&recursive), hybrid, None) {
                removed.push((index, reason));
            }
        }
        dirty.clear();
        if removed.is_empty() { break; }
        for (index, reason) in removed {
            covered_flags[index] = false;
            removal_reason[index] = Some(reason);
            for &caller in &callers[index] {
                if wanted_flags[caller] && covered_flags[caller] && !marked[caller] {
                    marked[caller] = true;
                    dirty.push(caller);
                }
            }
        }
    }
    let recursive = cyclic_functions(functions, &covered_flags);
    // Every construct that must be admitted before a refused function can compile, its refused
    // callees included.
    let mut required_of: Vec<Vec<String>> = vec![Vec::new(); functions.len()];
    for &index in wanted {
        if covered_flags[index] { continue; }
        if let Some(Some(Err(construct))) = own_results.get(index) { required_of[index].push(construct.clone()); }
    }
    loop {
        let mut changed = false;
        for &index in wanted {
            if covered_flags[index] { continue; }
            for &callee in &functions[index].calls {
                if covered_flags.get(callee).copied().unwrap_or(true) { continue; }
                let inherited = required_of[callee].clone();
                for construct in inherited {
                    if !required_of[index].contains(&construct) {
                        required_of[index].push(construct);
                        changed = true;
                    }
                }
            }
        }
        if !changed { break; }
    }
    for constructs in &mut required_of { constructs.sort(); constructs.dedup(); }
    let mut depths = vec![None; functions.len()];
    let masked_call_sites;
    let call_sites = if hybrid {
        masked_call_sites = call_site_users(functions, Some(&covered_flags));
        &masked_call_sites[..]
    } else {
        &unmasked_call_sites[..]
    };
    let mut tables = Tables::default();
    let mut code = String::new();
    let mut boundary_consts = String::new();
    let mut entries = String::new();
    let mut covered = 0;
    let mut refusals = Vec::new();
    let mut required = Vec::new();
    let mut boundaries = Vec::new();
    let mut fallbacks = Vec::new();
    for index in wanted {
        let own = &functions[*index];
        if !covered_flags[*index] {
            let direct = match own_results.get(*index) {
                Some(Some(Err(construct))) => {
                    let mut direct: Vec<String> = refused(&own.body).into_iter().map(str::to_string).collect();
                    direct.retain(|other| other != construct);
                    if direct.is_empty() { construct.clone() } else { format!("{construct}, {}", direct.join(", ")) }
                }
                _ => removal_reason[*index].clone().unwrap_or_else(|| {
                    own.calls.iter()
                        .find(|callee| !covered_flags.get(**callee).copied().unwrap_or(false))
                        .map(|callee| format!("a call to {}, which is not covered", functions[*callee].name))
                        .unwrap_or_else(|| "a function without a translation".into())
                }),
            };
            refusals.push((*index, direct));
            required.push((*index, required_of[*index].clone()));
            continue;
        }
        covered += 1;
        let depth = depth_of(*index, functions, &covered_flags, &recursive, &mut depths);
        let Emitted { code: body, boundaries: function_boundaries, fallbacks: function_fallbacks } =
            function(functions, own, &mut tables, Some(&covered_flags), Some(&recursive), hybrid, Some(call_sites))?;
        code.push_str(&body);
        let boundary_list = if function_boundaries.is_empty() {
            "&[]".to_string()
        } else {
            let mut list = String::new();
            for boundary in &function_boundaries {
                let returns = match boundary.returns {
                    BoundaryReturn::Plain => "BoundaryReturn::Plain",
                    BoundaryReturn::Result => "BoundaryReturn::Result",
                    BoundaryReturn::Unit => "BoundaryReturn::Unit",
                };
                let _ = writeln!(
                    list,
                    "    Boundary {{ target: {}, arity: {}, returns: {returns}, effects: {} }},",
                    boundary.target, boundary.arity, boundary.effects,
                );
            }
            let _ = writeln!(boundary_consts, "const BOUNDARIES_{index}: &[Boundary] = &[\n{list}];\n");
            boundaries.push((*index, function_boundaries));
            format!("BOUNDARIES_{index}")
        };
        let fallback_list = if function_fallbacks.is_empty() {
            "&[]".to_string()
        } else {
            let mut list = String::new();
            for boundary in &function_fallbacks {
                let returns = match boundary.returns {
                    BoundaryReturn::Plain => "BoundaryReturn::Plain",
                    BoundaryReturn::Result => "BoundaryReturn::Result",
                    BoundaryReturn::Unit => "BoundaryReturn::Unit",
                };
                let _ = writeln!(
                    list,
                    "    Boundary {{ target: {}, arity: {}, returns: {returns}, effects: {} }},",
                    boundary.target, boundary.arity, boundary.effects,
                );
            }
            let _ = writeln!(boundary_consts, "const FALLBACKS_{index}: &[Boundary] = &[\n{list}];\n");
            fallbacks.push((*index, function_fallbacks));
            format!("FALLBACKS_{index}")
        };
        let handed = handed(own);
        let defaulted: Vec<usize> = (0..own.params.len()).filter(|slot| computed_default(own, *slot, &mut tables)).collect();
        let args: String = own.params.iter().zip(&own.defaults).enumerate().map(|(slot, (ty, default))| {
            if defaulted.contains(&slot) { return format!(", args.at({slot}).to_owned()"); }
            let own = if handed.iter().any(|taken| taken.param == slot) { ".to_owned()" } else { part(ty) };
            match default.as_ref().and_then(|default| literal(&mut tables, default)) {
                Some(code) => format!(", args.or({slot}, &image.constants[{}]){own}", entry(&mut tables.constants, code)),
                None => format!(", args.at({slot}){own}"),
            }
        }).collect();
        let (Returns::Plain(ty) | Returns::Result(ty)) = &own.returns else { return refuse("a covered function without a value") };
        let value = match ty {
            Ty::Unit => ".map(|()| V::unit())".into(),
            ty if scalar(ty) => format!(".map({})", boxed(ty)),
            _ => String::new(),
        };
        let run = if call_sites[*index] {
            format!("|rt, image, args| {{ let call_site = rt.entry_call_site(); {}(rt, image, call_site{args}){value} }}", symbol(own))
        } else {
            format!("|rt, image, args| {}(rt, image{args}){value}", symbol(own))
        };
        let _ = writeln!(
            entries,
            "    Native {{ index: {index}, name: {:?}, depth: {depth}, fallible: {}, run: {run}, boundaries: {boundary_list}, fallbacks: {fallback_list} }},",
            own.name, matches!(own.returns, Returns::Result(_)),
        );
    }
    let mut fields = String::new();
    let mut values = String::new();
    let mut init = String::new();
    for (index, shape) in tables.shapes.iter().enumerate() {
        let _ = writeln!(fields, "    shape{index}: Shape<{}>,", shape.len());
        let _ = writeln!(init, "        let shape{index} = rt.shape({shape:?});");
        let _ = writeln!(values, "            shape{index},");
    }
    if !tables.constants.is_empty() {
        fields.push_str("    constants: Vec<V>,\n");
        let _ = writeln!(init, "        let mut constants = Vec::with_capacity({});", tables.constants.len());
        for constant in &tables.constants {
            let _ = writeln!(init, "        constants.push({constant});");
        }
        values.push_str("            constants,\n");
    }
    if !tables.checks.is_empty() {
        fields.push_str("    checks: Vec<Requirement>,\n");
        let _ = writeln!(init, "        let mut checks = Vec::with_capacity({});", tables.checks.len());
        for (function, id) in &tables.checks {
            let _ = writeln!(init, "        checks.push(rt.requirement({function}, {id})?);");
        }
        values.push_str("            checks,\n");
    }
    Ok(Translation {
        code: format!(
            "use xsh::native_lex::{{\n    At, Boundary, BoundaryReturn, CallSite, Exit, Flow, Native, R, Requirement, Runtime, RuntimeOp, Shape, V, byte_at, count_chars, error_value, failure, find,\n    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,\n}};\n\n{boundary_consts}pub struct Image {{\n{fields}}}\n\nimpl Image {{\n    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {{\n{init}        Ok(Self {{\n{values}        }})\n    }}\n}}\n{code}\npub const NATIVE: &[Native<Image>] = &[\n{entries}];\n",
        ),
        covered,
        refusals,
        required,
        boundaries,
        fallbacks,
    })
}
