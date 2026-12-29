use super::{BindingId, BTreeMap, CheckBundleView, Checker, Diagnostic, Label, Span, Type};
use crate::diagnostic::DiagnosticCode;
use crate::syntax::arena::{
    ArenaBindingTargetKind, ArenaChild, ArenaExprKind, ArenaExprOrRun, ArenaProgram,
    ArenaRecordFieldKind, ArenaStmtKind, BindingTargetId, BlockId, ExprId, StmtId, SugarView,
};
use crate::syntax::node::{AssignOp, BinaryOp};

/// Where an empty list without an element type was written.
#[derive(Clone, Copy)]
struct UntypedList {
    literal: Span,
    bound: Option<Bound>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Bound {
    Binding,
    LoopItem,
    /// The module contract of an importer fixes the element type.
    Export,
}

struct UntypedLists<'a> {
    checker: &'a Checker,
    program: &'a ArenaProgram,
    bindings: BTreeMap<BindingId, UntypedList>,
    uses: BTreeMap<Span, (Span, &'static str)>,
}

impl Checker {
    /// Check the script once as one inference problem, and keep the types its
    /// uses fix for the empty lists bound outside functions. The check that
    /// reports then treats each such binding as annotated, also in a function
    /// that reads it before the use that fixes its type.
    pub(super) fn infer_script_lists(
        &mut self,
        bundle: &CheckBundleView<'_>,
        source: &str,
        statements: &[StmtId],
    ) {
        let program = bundle.program;
        if self.options.interactive_commands.is_some() { return; }
        if statements.iter().any(|&statement| matches!(program.arena.stmt_kind(statement), ArenaStmtKind::Export(inner) if declares_untyped_list(program, inner))) {
            self.query_untyped_lists();
        }
        let declarations = script_list_declarations(program, statements);
        let (Some(&first), Some(&last)) = (declarations.first(), declarations.last()) else { return; };
        let mut probe = self.constraint_probe();
        let body = probe.begin_script_probe(&declarations);
        probe.infer_local_pure_returns(bundle, source, statements);
        probe.infer_default_parameter_types(program, source, statements);
        for &statement in statements { probe.check_stmt_arena(program, source, statement); }
        probe.finish_local_body_constraints(program, Span::new(first.source_id, first.start(), last.end().max(first.end())), body);
        for declaration in declarations {
            match probe.inferred_binding_type(declaration) {
                Some(ty) => self.keep_script_list_type(declaration, ty),
                None => self.query_untyped_lists(),
            }
        }
    }

    pub(super) fn report_untyped_lists(&mut self, program: &ArenaProgram, statements: &[StmtId]) {
        if !self.untyped_lists_queried()
            || self.options.interactive_commands.is_some()
            || self.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
        {
            return;
        }
        let mut lists = UntypedLists { checker: self, program, bindings: BTreeMap::new(), uses: BTreeMap::new() };
        for &statement in statements { lists.visit_stmt(statement, false); }
        for (literal, (at, reason)) in lists.uses {
            self.diagnostics.push(
                Diagnostic::error("local type needs an annotation")
                    .with_code(DiagnosticCode::CheckLocalInference)
                    .with_label(Label::primary(literal, "no unique concrete type is established for this initializer"))
                    .with_label(Label::secondary(at, reason))
                    .with_note("give the empty list the intended element type where it is created, for example `let values: List[Int] = []`"),
            );
        }
    }
}

impl UntypedLists<'_> {
    fn holds_untyped_list(&self, expression: ExprId) -> bool {
        self.checker.expr_types.get_expr(self.program, expression).is_some_and(holds_untyped_list)
    }

    /// The list whose element type the value of this expression lacks.
    fn origin(&self, expression: ExprId) -> Option<UntypedList> {
        if !self.holds_untyped_list(expression) { return None; }
        let arena = &self.program.arena;
        match arena.expr_kind(expression) {
            ArenaExprKind::List(elements) if elements.is_empty() =>
                Some(UntypedList { literal: arena.expr_span(expression), bound: None }),
            ArenaExprKind::List(elements) => arena.list_elements(elements).find_map(|element| self.origin(element.value)),
            ArenaExprKind::Record(fields) => arena.record_fields(fields).iter().find_map(|field| match field.kind {
                ArenaRecordFieldKind::Named { value, .. } | ArenaRecordFieldKind::Spread { expr: value, .. } => self.origin(value),
                ArenaRecordFieldKind::Shorthand { name, span } => self.checker.resolved_bindings.value_sites
                    .get(&(arena.span(span), name)).and_then(|binding| self.bindings.get(binding)).copied(),
                _ => None,
            }),
            ArenaExprKind::Ident(_) => self.checker.resolved_bindings.expressions.get(&expression)
                .and_then(|binding| self.bindings.get(binding)).copied(),
            ArenaExprKind::If { branches, else_value } => self.shared_origin(arena.if_expr_branches(branches).iter()
                .map(|branch| branch.value).chain([else_value])),
            ArenaExprKind::Match { arms, .. } => self.shared_origin(arena.match_expr_arms(arms).iter().map(|arm| arm.value)),
            ArenaExprKind::ValueBlock(block) => {
                let tail = arena.stmt_ids(arena.block(block).statements).last()?;
                match arena.stmt_kind(tail) {
                    ArenaStmtKind::Expr(value) => self.origin(value),
                    ArenaStmtKind::TailBareIdent(_) => self.checker.resolved_bindings.tails.get(&tail)
                        .and_then(|binding| self.bindings.get(binding)).copied(),
                    _ => None,
                }
            }
            _ => {
                let mut origin = None;
                arena.for_each_expr_child(expression, |child| if let (None, ArenaChild::Expr(operand)) = (origin, child) {
                    origin = self.origin(operand);
                });
                origin
            }
        }
    }

    /// A branch with an element type gives it to the whole expression.
    fn shared_origin(&self, mut values: impl Iterator<Item = ExprId>) -> Option<UntypedList> {
        let first = self.origin(values.next()?)?;
        values.all(|value| self.origin(value).is_some()).then_some(first)
    }

    fn record_use(&mut self, origin: UntypedList, at: Span, reason: &'static str) {
        self.uses.entry(origin.literal).or_insert((at, reason));
    }

    fn bind(&mut self, target: BindingTargetId, origin: Option<UntypedList>, bound: Bound) {
        if matches!(self.program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name != "_")
            && let Some(origin) = origin
            && let Some(binding) = self.checker.resolved_bindings.target(target)
        {
            self.bindings.insert(binding, UntypedList { bound: Some(origin.bound.unwrap_or(bound)), ..origin });
        }
    }

    fn visit_stmt(&mut self, statement: StmtId, exported: bool) {
        let arena = &self.program.arena;
        match arena.stmt_kind(statement) {
            ArenaStmtKind::Export(inner) => self.visit_stmt(inner, true),
            ArenaStmtKind::Let { target, initializer: ArenaExprOrRun::Expr(value), .. }
            | ArenaStmtKind::Var { target, initializer: ArenaExprOrRun::Expr(value), .. } => {
                self.visit_expr(value, true);
                let origin = self.origin(value);
                self.bind(target, origin, if exported { Bound::Export } else { Bound::Binding });
            }
            ArenaStmtKind::Assign { op: AssignOp::Set, value: ArenaExprOrRun::Expr(value), .. } => self.visit_expr(value, true),
            ArenaStmtKind::For { target, iter, block } => {
                let origin = self.origin(iter);
                let kept = origin.is_none_or(|origin| origin.bound.is_none());
                self.visit_expr(iter, kept);
                self.bind(target, origin, Bound::LoopItem);
                self.visit_block(block, false);
            }
            _ => arena.for_each_stmt_child(statement, SugarView::Core, |child| self.visit_child(child)),
        }
    }

    fn visit_block(&mut self, block: BlockId, tail_kept: bool) {
        let statements = self.program.arena.stmt_ids(self.program.arena.block(block).statements).collect::<Vec<_>>();
        for (index, &statement) in statements.iter().enumerate() {
            match self.program.arena.stmt_kind(statement) {
                ArenaStmtKind::Expr(value) if tail_kept && index + 1 == statements.len() => self.visit_expr(value, true),
                _ => self.visit_stmt(statement, false),
            }
        }
    }

    fn visit_child(&mut self, child: ArenaChild) {
        match child {
            ArenaChild::Stmt(statement) => self.visit_stmt(statement, false),
            ArenaChild::Expr(expression) => self.visit_expr(expression, false),
            ArenaChild::Block(block) => self.visit_block(block, false),
            ArenaChild::AssignTarget(target) => self.program.arena.for_each_assign_target_child(target, |child| self.visit_child(child)),
            ArenaChild::Pattern(_) | ArenaChild::BindingTarget(_) | ArenaChild::TypeExpr(_) => {}
        }
    }

    /// `kept` says that the value only moves into a binding, a container or a
    /// branch, which needs no element type.
    fn visit_expr(&mut self, expression: ExprId, kept: bool) {
        let arena = &self.program.arena;
        if !kept
            && let Some(origin) = self.origin(expression)
            && matches!(origin.bound, Some(Bound::Binding | Bound::LoopItem))
        {
            self.record_use(origin, arena.expr_span(expression), "this use requires a concrete element type");
        }
        match arena.expr_kind(expression) {
            ArenaExprKind::List(elements) => for element in arena.list_elements(elements) {
                self.visit_expr(element.value, element.splice_span.is_none());
            },
            ArenaExprKind::Record(fields) => for field in arena.record_fields(fields) {
                match field.kind {
                    ArenaRecordFieldKind::Named { value, .. } | ArenaRecordFieldKind::Spread { expr: value, .. } => self.visit_expr(value, true),
                    ArenaRecordFieldKind::Computed { key, value, .. } => { self.visit_expr(key, false); self.visit_expr(value, false); }
                    ArenaRecordFieldKind::Path { value, .. } => self.visit_expr(value, false),
                    ArenaRecordFieldKind::Shorthand { .. } => {}
                }
            },
            ArenaExprKind::If { branches, else_value } => {
                for branch in arena.if_expr_branches(branches) {
                    self.visit_expr(branch.condition, false);
                    self.visit_expr(branch.value, true);
                }
                self.visit_expr(else_value, true);
            }
            ArenaExprKind::Match { value, arms } => {
                self.visit_expr(value, false);
                for arm in arena.match_expr_arms(arms) {
                    if let Some(guard) = arm.guard { self.visit_expr(guard, false); }
                    self.visit_expr(arm.value, true);
                }
            }
            ArenaExprKind::ValueBlock(block) => self.visit_block(block, true),
            ArenaExprKind::Binary { op: BinaryOp::Add, left, right } => for operand in [left, right] {
                self.visit_expr(operand, false);
                if let Some(origin @ UntypedList { bound: Some(Bound::Export), .. }) = self.origin(operand) {
                    self.record_use(origin, arena.expr_span(operand), "this use requires a concrete element type");
                }
            },
            ArenaExprKind::Field { base, .. } => self.visit_expr(base, true),
            ArenaExprKind::Index { base, index, .. } => {
                self.visit_expr(base, true);
                self.visit_expr(index, false);
            }
            ArenaExprKind::Call { callee, .. } => {
                if let ArenaExprKind::Field { base, name } = arena.expr_kind(callee)
                    && let Some(origin) = self.origin(base)
                    && (origin.bound.is_some() || matches!(name.as_str().as_str(), "len" | "is_empty" | "join" | "push" | "extend"))
                {
                    self.record_use(origin, arena.expr_span(expression), "this list method requires a concrete receiver type");
                }
                arena.for_each_expr_child(expression, |child| self.visit_child(child));
            }
            ArenaExprKind::Null
            | ArenaExprKind::Bool(_)
            | ArenaExprKind::Int(_)
            | ArenaExprKind::Float(_)
            | ArenaExprKind::Duration(_)
            | ArenaExprKind::Str(_)
            | ArenaExprKind::PathStr(_)
            | ArenaExprKind::GlobStr(_)
            | ArenaExprKind::FmtString(_)
            | ArenaExprKind::PathFmtString(_)
            | ArenaExprKind::Bytes(_)
            | ArenaExprKind::Regex(_)
            | ArenaExprKind::Ident(_)
            | ArenaExprKind::Item
            | ArenaExprKind::ListComp { .. }
            | ArenaExprKind::MapComp { .. }
            | ArenaExprKind::PatternTest { .. }
            | ArenaExprKind::PatternCondition { .. }
            | ArenaExprKind::Unary { .. }
            | ArenaExprKind::Binary { .. }
            | ArenaExprKind::ValuePipelineCall { .. }
            | ArenaExprKind::NullSafeField { .. }
            | ArenaExprKind::Slice { .. }
            | ArenaExprKind::EnvString(_)
            | ArenaExprKind::EnvPathList
            | ArenaExprKind::Pipeline { .. }
            | ArenaExprKind::StructuredPipeline { .. }
            | ArenaExprKind::Run(_)
            | ArenaExprKind::Spawn(_)
            | ArenaExprKind::Wait(_)
            | ArenaExprKind::Try(_)
            | ArenaExprKind::Capture(_)
            | ArenaExprKind::CodecSchema { .. }
            | ArenaExprKind::JsonSchema(_)
            | ArenaExprKind::Require { .. }
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ErrorContext { .. }
            | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. }
            | ArenaExprKind::ResourceScope { .. } => arena.for_each_expr_child(expression, |child| self.visit_child(child)),
        }
    }
}

fn holds_untyped_list(ty: &Type) -> bool {
    match ty {
        Type::List(item) => item.as_ref() == &Type::Unknown || holds_untyped_list(item),
        Type::Record(fields) => fields.values().any(holds_untyped_list),
        _ => false,
    }
}

fn declares_untyped_list(program: &ArenaProgram, statement: StmtId) -> bool {
    matches!(program.arena.stmt_kind(statement),
        ArenaStmtKind::Let { target, ty: None, initializer } | ArenaStmtKind::Var { target, ty: None, initializer }
            if super::local_inference::seeds_empty_list(program, target, initializer))
}

fn script_list_declarations(program: &ArenaProgram, statements: &[StmtId]) -> Vec<Span> {
    let arena = &program.arena;
    let mut declarations = Vec::new();
    let mut pending = statements.iter().rev().map(|&statement| ArenaChild::Stmt(statement)).collect::<Vec<_>>();
    while let Some(child) = pending.pop() {
        let first = pending.len();
        match child {
            ArenaChild::Stmt(statement) => match arena.stmt_kind(statement) {
                ArenaStmtKind::ProcDef(_) | ArenaStmtKind::CliMain(_) | ArenaStmtKind::PureDef(_) | ArenaStmtKind::StreamDef(_)
                | ArenaStmtKind::Export(_) => {}
                _ => {
                    if declares_untyped_list(program, statement) { declarations.push(arena.stmt_span(statement)); }
                    arena.for_each_stmt_child(statement, SugarView::Core, |child| pending.push(child));
                }
            },
            ArenaChild::Expr(expression) => arena.for_each_expr_child(expression, |child| pending.push(child)),
            ArenaChild::Block(block) => arena.for_each_block_child(block, |child| pending.push(child)),
            ArenaChild::Pattern(_) | ArenaChild::BindingTarget(_) | ArenaChild::AssignTarget(_) | ArenaChild::TypeExpr(_) => {}
        }
        pending[first..].reverse();
    }
    declarations
}
