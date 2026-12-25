//! Translates the tree of a function and its callees to Rust that calls the runtime.
//!
//! Integers and booleans are unboxed, every other value keeps the evaluator's representation.
//! A construct outside the coverage stops the translation with its name.

use std::fmt::Write;
use xsh::native_lex::At;
use xsh::native_lex::read::{AssignOp, BinaryOp, Expr, Function, Pattern, Returns, Step, Stmt, Ty};

type Emit<T = String> = Result<T, String>;

fn refuse<T>(construct: impl Into<String>) -> Emit<T> { Err(construct.into()) }

fn join(left: &Ty, right: &Ty) -> Emit<Ty> {
    Ok(match (left, right) {
        (Ty::Unknown, other) | (other, Ty::Unknown) => other.clone(),
        (Ty::List(left), Ty::List(right)) => Ty::List(Box::new(join(left, right)?)),
        (Ty::Map(key, value), Ty::Map(other_key, other_value)) => {
            Ty::Map(Box::new(join(key, other_key)?), Box::new(join(value, other_value)?))
        }
        (left, right) if left == right => left.clone(),
        (left, right) => return refuse(format!("a value that is {left:?} here and {right:?} there")),
    })
}

fn at(at: At) -> String { format!("At({}, {})", at.0, at.1) }

fn children(expr: &Expr) -> Vec<&Expr> {
    match expr {
        Expr::List(items) => items.iter().collect(),
        Expr::Err(value) | Expr::Checked { value, .. } => vec![value],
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
        Expr::Null | Expr::Int(_) | Expr::Bool(_) | Expr::Str(_) | Expr::EmptyMap | Expr::Slot(_)
        | Expr::Block(_) | Expr::Refused(_) => Vec::new(),
    }
}

fn calls(expr: &Expr) -> bool {
    matches!(expr, Expr::Call { .. } | Expr::Block(_)) && !matches!(expr, Expr::Block(body) if matches!(&body[..], [Stmt::Value(value)] if !calls(value)))
        || children(expr).into_iter().any(calls)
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

struct Translator<'f> {
    functions: &'f [Function],
    function: &'f Function,
    slots: Vec<Ty>,
    shapes: &'f mut Vec<Vec<String>>,
}

impl Translator<'_> {
    fn callee(&self, name: &str) -> Emit<&Function> {
        self.functions.iter().find(|function| function.name == name).ok_or_else(|| format!("a call to {name}"))
    }

    fn ty(&self, expr: &Expr) -> Emit<Ty> {
        Ok(match expr {
            Expr::Int(_) => Ty::Int,
            Expr::Bool(_) => Ty::Bool,
            Expr::Str(_) => Ty::Str,
            Expr::List(items) => {
                let mut item = Ty::Unknown;
                for value in items { item = join(&item, &self.ty(value)?)?; }
                Ty::List(Box::new(item))
            }
            Expr::EmptyMap => Ty::Map(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
            Expr::Slot(slot) => self.slots[*slot].clone(),
            Expr::Binary { op, left, .. } => match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => self.ty(left)?,
                BinaryOp::And | BinaryOp::Or | BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le
                | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::In => Ty::Bool,
                other => return refuse(format!("operator {other:?}")),
            },
            Expr::If { branches, otherwise } => {
                let mut ty = self.ty(otherwise)?;
                for (_, value) in branches { ty = join(&ty, &self.ty(value)?)?; }
                ty
            }
            Expr::Fallback { left, right } => match self.ty(left)? {
                Ty::Result(value) => join(&value, &self.ty(right)?)?,
                _ => self.ty(right)?,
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
                (Ty::Str, "split", 1) => Ty::List(Box::new(Ty::Str)),
                (Ty::Str, "byte_len", 0) | (Ty::List(_), "len", 0) => Ty::Int,
                (Ty::Str, "starts_with" | "ends_with", 1) => Ty::Bool,
                (Ty::Str, "byte_slice", 2) | (Ty::Str, "lower", 0) => Ty::Str,
                (Ty::Str, "find", 1) => Ty::Result(Box::new(Ty::Int)),
                (Ty::List(item), "get", 1) => Ty::Result(item),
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
            Expr::Checked { ty, .. } => ty.clone(),
            Expr::Block(body) => match body.last() {
                Some(Stmt::Value(value)) => self.ty(value)?,
                _ => Ty::Unit,
            },
            Expr::Refused(construct) => return refuse(construct),
            other => return refuse(format!("{other:?}").split([' ', '(']).next().unwrap_or_default()),
        })
    }

    fn learn(&mut self, slot: usize, ty: &Ty) -> Emit<bool> {
        let joined = join(&self.slots[slot], ty)?;
        let changed = joined != self.slots[slot];
        self.slots[slot] = joined;
        Ok(changed)
    }

    fn infer_expr(&mut self, expr: &Expr) -> Emit<bool> {
        let mut changed = false;
        if let Expr::Block(body) = expr { changed |= self.infer(body)?; }
        if let Expr::Match { value, arms } = expr {
            let ty = match self.ty(value)? { Ty::Result(ty) => *ty, ty => ty };
            for (pattern, _) in arms {
                if let Pattern::Bind(slot) = pattern { changed |= self.learn(*slot, &ty)?; }
            }
        }
        for child in children(expr) { changed |= self.infer_expr(child)?; }
        Ok(changed)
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
                    if let Ty::List(item) = self.ty(iter)? { changed |= self.learn(*slot, &item)?; }
                    changed |= self.infer(body)?;
                }
                Stmt::Break | Stmt::Continue => {}
                Stmt::Refused(construct) => return refuse(construct),
            }
        }
        Ok(changed)
    }

    fn param(&self, slot: usize) -> bool { slot < self.function.params.len() }

    fn shape(&mut self, ty: &Ty) -> Emit<(usize, Vec<String>)> {
        let Ty::Record(fields) = ty else { return refuse(format!("a record shape of {ty:?}")) };
        let names: Vec<String> = fields.iter().map(|field| field.0.clone()).collect();
        let shape = self.shapes.iter().position(|shape| *shape == names).unwrap_or_else(|| {
            self.shapes.push(names.clone());
            self.shapes.len() - 1
        });
        Ok((shape, names))
    }

    /// An operand of an operation that already borrows the runtime.
    fn operand(&mut self, expr: &Expr) -> Emit {
        if calls(expr) { return refuse("a call inside an operand"); }
        self.borrowed(expr)
    }

    /// A lookup whose failure the caller replaces, as an Option of a value or of an Int.
    fn lookup(&mut self, expr: &Expr) -> Emit<(String, bool)> {
        match expr {
            Expr::Method { receiver, name, args, .. } => match (self.ty(receiver)?, name.as_str(), &args[..]) {
                (Ty::List(_), "get", [index]) => {
                    Ok((format!("{}.get({})", self.operand(receiver)?, self.operand(index)?), true))
                }
                (Ty::Str, "find", [needle]) => {
                    Ok((format!("find({}, {})", self.operand(receiver)?, self.operand(needle)?), false))
                }
                (receiver, name, _) => refuse(format!("a fallback for method {name} on {receiver:?}")),
            },
            _ => refuse("a fallback for anything but a lookup"),
        }
    }

    fn unboxed(ty: &Ty) -> &'static str {
        match ty {
            Ty::Int => ".int()",
            Ty::Bool => ".bool()",
            Ty::Str => ".text()",
            _ => "",
        }
    }

    /// An expression of type i64, bool, &str or R, whichever the value's type calls for.
    fn borrowed(&mut self, expr: &Expr) -> Emit {
        let ty = self.ty(expr)?;
        let part = Self::unboxed(&ty);
        Ok(match expr {
            Expr::Int(value) => format!("({value}_i64)"),
            Expr::Bool(value) => value.to_string(),
            Expr::Str(value) => format!("{value:?}"),
            Expr::Slot(slot) => match ty {
                Ty::Int | Ty::Bool => format!("s{slot}"),
                Ty::Str if self.param(*slot) => format!("s{slot}"),
                Ty::Str => format!("s{slot}.text()"),
                _ => format!("s{slot}.borrow()"),
            },
            Expr::Index { base, index, at: span } => {
                format!("rt.list_at({}, {}, {})?{part}", self.operand(base)?, self.operand(index)?, at(*span))
            }
            Expr::Field { base, name, at: span } => {
                let record = self.ty(base)?;
                let (shape, names) = self.shape(&record)?;
                let field = names.iter().position(|field| field == name).ok_or("an undeclared field")?;
                format!("image.shape{shape}.field({}, {field}, {}, rt)?{part}", self.operand(base)?, at(*span))
            }
            Expr::Fallback { left, right } => {
                let (lookup, value) = self.lookup(left)?;
                let part = if value { part } else { "" };
                format!("match {lookup} {{ Some(value) => value{part}, None => {} }}", self.borrowed(right)?)
            }
            Expr::If { branches, otherwise } => {
                if let Some(value) = negated(expr) { return Ok(format!("!({})", self.borrowed(value)?)); }
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.borrowed(condition)?, self.borrowed(value)?);
                }
                format!("({code}{{ {} }})", self.borrowed(otherwise)?)
            }
            Expr::Binary { op, left, right, at: span } => self.binary(*op, left, right, *span)?,
            Expr::Method { receiver, name, args, .. } => match (name.as_str(), &args[..]) {
                ("len", []) => format!("{}.count()", self.borrowed(receiver)?),
                ("byte_len", []) => format!("({}.len() as i64)", self.borrowed(receiver)?),
                ("starts_with" | "ends_with", [needle]) => {
                    format!("{}.{name}({})", self.borrowed(receiver)?, self.borrowed(needle)?)
                }
                _ => format!("{}{part}", self.stored(expr)?),
            },
            Expr::Block(body) => match &body[..] {
                [Stmt::Value(value)] => self.borrowed(value)?,
                _ => return refuse("a borrowed block"),
            },
            Expr::Call { .. } | Expr::Match { .. } if matches!(ty, Ty::Int | Ty::Bool) => self.stored(expr)?,
            Expr::Checked { value, .. } if self.ty(value)? == ty => self.borrowed(value)?,
            _ => return refuse(format!("a borrowed {ty:?}")),
        })
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, span: At) -> Emit {
        if op == BinaryOp::In {
            return Ok(match (right, self.ty(right)?) {
                (Expr::List(items), _) if self.ty(left)? == Ty::Str && !items.is_empty() => {
                    let items = items.iter().map(|item| match item {
                        Expr::Str(value) => Ok(format!("{value:?}")),
                        _ => refuse("membership in a list that is not literal"),
                    }).collect::<Emit<Vec<_>>>()?;
                    format!("matches!({}, {})", self.borrowed(left)?, items.join(" | "))
                }
                (_, Ty::Str) => format!("text_in({}, {})", self.borrowed(left)?, self.borrowed(right)?),
                (_, other) => return refuse(format!("membership in {other:?}")),
            });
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
        let (left_ty, right_ty) = (self.ty(left)?, self.ty(right)?);
        let covered = left_ty == right_ty && match op {
            BinaryOp::And | BinaryOp::Or => left_ty == Ty::Bool,
            BinaryOp::Eq | BinaryOp::Ne => matches!(left_ty, Ty::Int | Ty::Bool | Ty::Str),
            _ => left_ty == Ty::Int,
        };
        if !covered { return refuse(format!("operator {op:?} on {left_ty:?} and {right_ty:?}")); }
        if matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul) {
            return Ok(format!("rt.{symbol}({}, {}, {})?", self.operand(left)?, self.operand(right)?, at(span)));
        }
        Ok(format!("({} {symbol} {})", self.borrowed(left)?, self.borrowed(right)?))
    }

    /// An expression whose value a slot can own.
    fn stored(&mut self, expr: &Expr) -> Emit {
        let ty = self.ty(expr)?;
        Ok(match expr {
            Expr::Call { function, args, .. } => self.call(function, args)?,
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Bind(slot), arm)] => {
                    format!("{{ let s{slot} = {}; {} }}", self.stored(value)?, self.stored(arm)?)
                }
                [(Pattern::Is(Expr::Null), missing), (Pattern::Bind(slot), found)] => {
                    let (lookup, value) = self.lookup(value)?;
                    let part = match (value, &self.slots[*slot]) {
                        (false, _) => "",
                        (true, ty @ (Ty::Int | Ty::Bool)) => Self::unboxed(ty),
                        (true, _) => ".to_owned()",
                    };
                    let (missing, found) = (self.stored(missing)?, self.stored(found)?);
                    format!("match {lookup} {{ None => {missing}, Some(value) => {{ let s{slot} = value{part}; {found} }} }}")
                }
                _ => return refuse("a match on anything but a binding or null"),
            },
            Expr::Block(body) => {
                let Some((Stmt::Value(value), rest)) = body.split_last() else { return refuse("a block without a value") };
                let value = match value {
                    Expr::Slot(slot) if rest.iter().any(|statement| matches!(statement, Stmt::Let { slot: own, .. } if own == slot)) => {
                        format!("s{slot}")
                    }
                    value => self.stored(value)?,
                };
                format!("{{ {} {value} }}", self.block(rest)?)
            }
            Expr::Checked { value, .. } => {
                let found = self.ty(value)?;
                if found != ty { return refuse(format!("a check that {found:?} is {ty:?}")); }
                self.stored(value)?
            }
            _ if matches!(ty, Ty::Int | Ty::Bool) => self.borrowed(expr)?,
            Expr::Str(value) => format!("V::str({value:?})"),
            Expr::Slot(slot) if ty == Ty::Str && self.param(*slot) => format!("V::str(s{slot})"),
            Expr::Slot(slot) => format!("s{slot}.clone()"),
            Expr::List(items) if items.is_empty() => "V::empty_list()".into(),
            Expr::EmptyMap => "V::empty_map()".into(),
            Expr::Index { .. } | Expr::Field { .. } => {
                let place = self.borrowed(expr)?;
                format!("{}.to_owned()", place.strip_suffix(".text()").unwrap_or(&place))
            }
            Expr::Fallback { left, right } => {
                let (lookup, _) = self.lookup(left)?;
                format!("match {lookup} {{ Some(value) => value.to_owned(), None => {} }}", self.stored(right)?)
            }
            Expr::If { branches, otherwise } => {
                let mut code = String::new();
                for (condition, value) in branches {
                    let _ = write!(code, "if {} {{ {} }} else ", self.borrowed(condition)?, self.stored(value)?);
                }
                format!("{code}{{ {} }}", self.stored(otherwise)?)
            }
            Expr::Record(fields) => {
                let (shape, names) = self.shape(&ty)?;
                let mut code = String::from("{ ");
                for (field, (_, value)) in fields.iter().enumerate() {
                    let _ = write!(code, "let f{field} = {}; ", self.boxed(value)?);
                }
                let sorted: Vec<String> = names.iter()
                    .filter_map(|name| fields.iter().position(|field| field.0 == *name))
                    .map(|field| format!("f{field}"))
                    .collect();
                format!("{code}image.shape{shape}.record([{}]) }}", sorted.join(", "))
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
            _ => return refuse(format!("an owned {ty:?}")),
        })
    }

    /// An expression of type V.
    fn boxed(&mut self, expr: &Expr) -> Emit {
        Ok(match self.ty(expr)? {
            Ty::Int => format!("V::int({})", self.stored(expr)?),
            Ty::Bool => format!("V::bool({})", self.stored(expr)?),
            _ => self.stored(expr)?,
        })
    }

    fn call(&mut self, function: &str, args: &[Expr]) -> Emit {
        let params = self.callee(function)?.params.clone();
        if params.len() != args.len() { return refuse(format!("a call to {function} with defaults")); }
        let mut code = String::from("{ ");
        let mut names = String::new();
        for (index, (arg, param)) in args.iter().zip(&params).enumerate() {
            let ty = self.ty(arg)?;
            if ty != *param { return refuse(format!("an argument {ty:?} for a parameter {param:?}")); }
            let temporary = ty == Ty::Str && matches!(arg, Expr::Method { .. } | Expr::Call { .. } | Expr::Match { .. });
            let (value, part) = if temporary { (self.stored(arg)?, ".text()") } else { (self.borrowed(arg)?, "") };
            let _ = write!(code, "let a{index} = {value}; ");
            let _ = write!(names, ", a{index}{part}");
        }
        Ok(format!("{code}xsh_{function}(rt, image{names})? }}"))
    }

    /// The Exit that returning an Err stands for.
    fn raised(&mut self, expr: &Expr) -> Emit {
        match expr {
            Expr::Match { value, arms } => match &arms[..] {
                [(Pattern::Bind(slot), arm)] => {
                    Ok(format!("{{ let s{slot} = {}; {} }}", self.stored(value)?, self.raised(arm)?))
                }
                _ => refuse("an error chosen by a match"),
            },
            Expr::Error { family, identity, variant, fields } => {
                let fields = fields.iter()
                    .map(|(name, value)| Ok(format!("({name:?}, {})", self.boxed(value)?)))
                    .collect::<Emit<Vec<_>>>()?;
                Ok(format!("rt.raise({family:?}, {identity:?}, {variant:?}, vec![{}])", fields.join(", ")))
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

    fn statement(&mut self, statement: &Stmt) -> Emit {
        Ok(match statement {
            Stmt::Let { slot, value, .. } => format!("let mut s{slot} = {};", self.stored(value)?),
            Stmt::Assign { slot, op, value, check, at: span } => {
                if self.param(*slot) { return refuse("an assignment to a parameter"); }
                let ty = self.slots[*slot].clone();
                if check.as_ref().is_some_and(|check| *check != ty) { return refuse("a checked assignment"); }
                match (op, &ty, value) {
                    (AssignOp::Set, ..) => format!("s{slot} = {};", self.stored(value)?),
                    (AssignOp::Add, Ty::Int, _) => format!("s{slot} = rt.add(s{slot}, {}, {})?;", self.operand(value)?, at(*span)),
                    (AssignOp::Sub, Ty::Int, _) => format!("s{slot} = rt.sub(s{slot}, {}, {})?;", self.operand(value)?, at(*span)),
                    (AssignOp::Add, Ty::List(_), Expr::List(items)) if items.len() == 1 => {
                        format!("{{ let item = {}; rt.list_push(&mut s{slot}, item); }}", self.boxed(&items[0])?)
                    }
                    (op, ty, _) => return refuse(format!("assignment {op:?} to {ty:?}")),
                }
            }
            Stmt::Store { slot, path, op: AssignOp::Set, value, check: None, at: span } => {
                let index = match &path[..] {
                    [Step::Index(index)] => index,
                    [Step::Refused(construct), ..] => return refuse(construct),
                    _ => return refuse("a store through a path"),
                };
                if self.param(*slot) || self.ty(index)? != Ty::Int { return refuse("a store under a key that is not Int"); }
                let (key, value) = (self.stored(index)?, self.boxed(value)?);
                let store = match self.slots[*slot] {
                    Ty::List(_) => format!("rt.list_store(&mut s{slot}, key, value, {})?", at(*span)),
                    Ty::Map(..) => format!("rt.int_map_store(&mut s{slot}, key, value)"),
                    _ => return refuse("a store into anything but a list or a map"),
                };
                format!("{{ let key = {key}; let value = {value}; {store}; }}")
            }
            Stmt::Store { .. } => return refuse("a checked or compound store"),
            Stmt::Expr { value: Expr::Block(body), .. } => format!("{{ {} }}", self.block(body)?),
            Stmt::Expr { value: Expr::Call { function, args, .. }, .. } => format!("{};", self.call(function, args)?),
            Stmt::Expr { .. } => return refuse("a discarded value"),
            Stmt::If { branches, otherwise } => {
                let mut code = String::new();
                for (index, (condition, body)) in branches.iter().enumerate() {
                    let _ = write!(code, "{}if {} {{ {} }}", if index == 0 { "" } else { " else " }, self.borrowed(condition)?, self.block(body)?);
                }
                if !otherwise.is_empty() { let _ = write!(code, " else {{ {} }}", self.block(otherwise)?); }
                code
            }
            Stmt::While { condition, body, at: span } => {
                format!("while {} {{ rt.poll({})?; {} }}", self.borrowed(condition)?, at(*span), self.block(body)?)
            }
            Stmt::For { slot, iter: Expr::List(items), body, at: span } if self.slots[*slot] == Ty::Int => {
                let items = items.iter().map(|item| self.stored(item)).collect::<Emit<Vec<_>>>()?;
                format!("for mut s{slot} in [{}] {{ rt.poll({})?; {} }}", items.join(", "), at(*span), self.block(body)?)
            }
            Stmt::For { slot, iter, body, at: span } => {
                if !matches!(self.ty(iter)?, Ty::List(_)) { return refuse("a loop over anything but a list"); }
                let part = match &self.slots[*slot] {
                    ty @ (Ty::Int | Ty::Bool) => Self::unboxed(ty),
                    _ => ".to_owned()",
                };
                format!(
                    "{{ let list = {}; let mut position = 0; while let Some(item) = list.borrow().get(position) {{ rt.poll({})?; position += 1; let mut s{slot} = item{part}; {} }} }}",
                    self.stored(iter)?, at(*span), self.block(body)?,
                )
            }
            Stmt::Return(value) => match (value, &self.function.returns) {
                (Expr::Err(error), Returns::Result(_)) => format!("return Err({});", self.raised(error)?),
                (value, Returns::Plain(_) | Returns::Result(_)) if !matches!(self.ty(value)?, Ty::Result(_)) => {
                    format!("return Ok({});", self.stored(value)?)
                }
                _ => return refuse("a returned Result"),
            },
            Stmt::Break => "break;".into(),
            Stmt::Continue => "continue;".into(),
            Stmt::Value(_) => return refuse("a value that is not the last statement of a block"),
            Stmt::Refused(construct) => return refuse(construct),
        })
    }
}

fn rust_type(ty: &Ty, param: bool) -> &'static str {
    match ty {
        Ty::Int => "i64",
        Ty::Bool => "bool",
        Ty::Unit => "()",
        Ty::Str if param => "&str",
        _ if param => "&V",
        _ => "V",
    }
}

fn callees<'f>(body: &'f [Stmt], found: &mut Vec<&'f str>) {
    fn expr<'f>(value: &'f Expr, found: &mut Vec<&'f str>) {
        if let Expr::Call { function, .. } = value { found.push(function); }
        if let Expr::Block(body) = value { callees(body, found); }
        for child in children(value) { expr(child, found); }
    }
    for statement in body {
        match statement {
            Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Expr { value, .. }
            | Stmt::Value(value) | Stmt::Return(value) => expr(value, found),
            Stmt::Store { path, value, .. } => {
                for step in path { if let Step::Index(index) = step { expr(index, found); } }
                expr(value, found);
            }
            Stmt::If { branches, otherwise } => {
                for (condition, body) in branches { expr(condition, found); callees(body, found); }
                callees(otherwise, found);
            }
            Stmt::While { condition: value, body, .. } | Stmt::For { iter: value, body, .. } => {
                expr(value, found);
                callees(body, found);
            }
            Stmt::Break | Stmt::Continue | Stmt::Refused(_) => {}
        }
    }
}

fn recursive(functions: &[Function], function: &Function) -> bool {
    let mut pending = Vec::new();
    callees(&function.body, &mut pending);
    let mut seen: Vec<&str> = Vec::new();
    while let Some(name) = pending.pop() {
        if name == function.name { return true; }
        if seen.contains(&name) { continue; }
        seen.push(name);
        if let Some(callee) = functions.iter().find(|callee| callee.name == name) { callees(&callee.body, &mut pending); }
    }
    false
}

pub fn translate(functions: &[Function]) -> Emit {
    let mut shapes = Vec::new();
    let mut code = String::new();
    for function in functions {
        let mut slots = vec![Ty::Unknown; function.slots];
        slots[..function.params.len()].clone_from_slice(&function.params);
        let mut translator = Translator { functions, function, slots, shapes: &mut shapes };
        let mut body = || {
            if recursive(functions, function) { return refuse("recursion"); }
            while translator.infer(&function.body)? {}
            translator.block(&function.body)
        };
        let body = body().map_err(|construct| format!("{}: not covered: {construct}", function.name))?;
        let (Returns::Plain(returned) | Returns::Result(returned)) = &function.returns else {
            return refuse(format!("{}: not covered: {:?}", function.name, function.returns));
        };
        let params: String = function.params.iter().enumerate()
            .map(|(slot, ty)| format!(", s{slot}: {}", rust_type(ty, true)))
            .collect();
        let falls_through = !matches!(function.body.last(), Some(Stmt::Return(_)));
        let _ = write!(
            code,
            "\npub fn xsh_{}(rt: &mut Runtime<'_>, image: &Image{params}) -> Result<{}, Exit> {{\n{body}{}}}\n",
            function.name, rust_type(returned, false), if falls_through { "Ok(())\n" } else { "" },
        );
    }
    let fields: String = shapes.iter().enumerate().map(|(index, shape)| format!("    shape{index}: Shape<{}>,\n", shape.len())).collect();
    let values: String = shapes.iter().enumerate().map(|(index, shape)| format!("shape{index}: rt.shape({shape:?}), ")).collect();
    Ok(format!(
        "use xsh::native_lex::{{At, Exit, Runtime, Shape, V, find, text_in}};\n\npub struct Image {{\n{fields}}}\n\nimpl Image {{\n    pub fn new(rt: &Runtime<'_>) -> Self {{ Self {{ {values}}} }}\n}}\n{code}",
    ))
}
