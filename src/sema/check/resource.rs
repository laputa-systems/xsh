use crate::syntax::arena::{
    ArenaAssignTargetKind, ArenaBindingTargetKind, ArenaCallArgKind, ArenaChild,
    ArenaExprKind, ArenaExprOrRun, ArenaProgram, ArenaRange, ArenaStmtKind, ArenaUserModule,
    AssignTargetId, BlockId, ExprId, StmtId, SugarView,
};
use crate::syntax::node::AssignOp;
use super::{BindingId, CheckBundleView, Checker, Diagnostic, DiagnosticCode, Label, Name, Span, Type};
use rustc_hash::{FxHashMap, FxHashSet};
use crate::modules::{ManagedResource, RuntimeOp};
use xsh_registry::managed_resource::ResourceConsumption;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ResourceTransferSite {
    Return(StmtId),
    BlockValue(BlockId),
    Break(StmtId),
    /// A resolved assignment target; same-scope assignments carry `false`.
    Assignment(StmtId),
    Yield(StmtId),
}

pub type ResourceTransferFacts = FxHashMap<ResourceTransferSite, bool>;

pub(super) struct ResourceCheck {
    pub diagnostics: Vec<Diagnostic>,
    pub transfers: ResourceTransferFacts,
    pub same_scope_assignments: FxHashSet<StmtId>,
    /// Transfer facts that remain knowable when embedded bodies are suppressed.
    pub suppressed_body_transfers: ResourceTransferFacts,
}

#[cfg(test)]
thread_local! {
    pub(super) static W9_RESOURCE_VISITS: std::cell::RefCell<(usize, std::collections::BTreeMap<crate::source::SourceId, usize>)> = const { std::cell::RefCell::new((0, std::collections::BTreeMap::new())) };
}

pub(super) fn check(checker: &Checker, view: &CheckBundleView<'_>) -> ResourceCheck {
    check_scopes(checker, view, view.modules.clone())
}

/// The entry owns its statement range; imported ranges are analyzed by their cached records.
pub(super) fn check_root_owner(checker: &Checker, view: &CheckBundleView<'_>) -> ResourceCheck {
    check_scopes(checker, view, Vec::new())
}

fn check_scopes<'a>(
    checker: &Checker,
    view: &CheckBundleView<'a>,
    modules: Vec<&'a ArenaUserModule>,
) -> ResourceCheck {
    let scheme_body_resource_facts = checker
        .declaration_inference
        .pending_entries()
        .flat_map(|(_, signature)| {
            let expression_types = signature
                .generalized_body_types()
                .into_iter()
                .flat_map(|types| {
                    types.iter().filter_map(|(&expression, ty)| {
                        ty.contains_parameter().then_some((
                            view.program.arena.expr_span(expression),
                            ty.may_hold_resource(),
                        ))
                    })
                });
            let tail_types = signature
                .generalized_tail_types()
                .into_iter()
                .flat_map(|types| {
                    types.iter().filter_map(|(&statement, ty)| {
                        ty.contains_parameter().then_some((
                            view.program.arena.stmt_span(statement),
                            ty.may_hold_resource(),
                        ))
                    })
                });
            let noncompleting = signature
                .generalized_noncompleting_expressions()
                .into_iter()
                .flat_map(|expressions| expressions.iter().map(|&expression| (view.program.arena.expr_span(expression), false)));
            expression_types.chain(tail_types).chain(noncompleting)
        })
        .collect();
    Analyzer {
        checker,
        program: view.program,
        root_statements: view.root_statements,
        modules,
        blocks: FxHashSet::default(),
        diagnostics: Vec::new(),
        transfers: FxHashMap::default(),
        same_scope_assignments: FxHashSet::default(),
        suppressed_body_transfers: FxHashMap::default(),
        scheme_body_resource_facts,
        diagnosed: FxHashSet::default(),
        cancel_calls: std::cell::OnceCell::new(),
        value_sites_by_binding: std::cell::OnceCell::new(),
        declaration_sites_by_source: std::cell::RefCell::default(),
    }
    .run()
}

struct Analyzer<'a> {
    checker: &'a Checker,
    program: &'a ArenaProgram,
    root_statements: ArenaRange,
    modules: Vec<&'a ArenaUserModule>,
    blocks: FxHashSet<BlockId>,
    diagnostics: Vec<Diagnostic>,
    transfers: ResourceTransferFacts,
    same_scope_assignments: FxHashSet<StmtId>,
    suppressed_body_transfers: ResourceTransferFacts,
    scheme_body_resource_facts: FxHashMap<Span, bool>,
    diagnosed: FxHashSet<(BindingId, Span)>,
    // The three tables below index checker facts that every statement of every
    // scope would otherwise rescan in full, which is quadratic in the program.
    // Each is built on first use and holds exactly what the scan it replaces
    // visited.
    cancel_calls: std::cell::OnceCell<Vec<CancelCall>>,
    value_sites_by_binding: std::cell::OnceCell<FxHashMap<BindingId, Vec<ValueSite>>>,
    declaration_sites_by_source: std::cell::RefCell<FxHashMap<crate::source::SourceId, std::rc::Rc<FxHashMap<Span, Vec<BindingId>>>>>,
}

/// A `cancel` call on a process handle whose receiver is a bare identifier
/// that resolved to a binding.
struct CancelCall {
    call: Span,
    receiver: Span,
    binding: BindingId,
}

/// One resolved use of a binding. `order` is the position in the checker's
/// value-site table iteration, which is the order diagnostics are reported in.
struct ValueSite {
    order: usize,
    span: Span,
    name: Name,
}

impl Analyzer<'_> {
    fn run(mut self) -> ResourceCheck {
        #[cfg(test)]
        W9_RESOURCE_VISITS.with(|visits| {
            let mut visits = visits.borrow_mut();
            visits.0 += 1;
            for module in &self.modules {
                let source = self
                    .program
                    .module_statements(module)
                    .next()
                    .map(|statement| self.program.arena.stmt_span(statement).source_id)
                    .or_else(|| self.program.module_doc_for(module.statements).map(|span| span.source_id));
                if let Some(source) = source {
                    *visits.1.entry(source).or_default() += 1;
                }
            }
        });
        let root = self.program.arena.stmt_ids(self.root_statements).collect::<Vec<_>>();
        self.analyze_scope(&root);
        let modules = self.modules.iter().map(|module| {
            self.program.module_statements(module).collect::<Vec<_>>()
        }).collect::<Vec<_>>();
        for statements in &modules {
            self.analyze_scope(statements);
        }
        let mut pending = root
            .into_iter()
            .chain(modules.into_iter().flatten())
            .map(ArenaChild::Stmt)
            .collect::<Vec<_>>();

        while let Some(child) = pending.pop() {
            match child {
                ArenaChild::Block(block) => {
                    if !self.blocks.insert(block) {
                        continue;
                    }
                    self.analyze_block(block);
                    self.program
                        .arena
                        .for_each_block_child(block, |child| pending.push(child));
                }
                ArenaChild::Stmt(stmt) => self.program.arena.for_each_stmt_child(
                    stmt,
                    SugarView::Core,
                    |child| pending.push(child),
                ),
                ArenaChild::Expr(expr) => self
                    .program
                    .arena
                    .for_each_expr_child(expr, |child| pending.push(child)),
                ArenaChild::Pattern(pattern) => self
                    .program
                    .arena
                    .for_each_pattern_child(pattern, |child| pending.push(child)),
                ArenaChild::AssignTarget(target) => self
                    .program
                    .arena
                    .for_each_assign_target_child(target, |child| pending.push(child)),
                ArenaChild::BindingTarget(target) => self
                    .program
                    .arena
                    .for_each_binding_target_child(target, |child| pending.push(child)),
                ArenaChild::TypeExpr(_) => {}
            }
        }

        ResourceCheck {
            diagnostics: self.diagnostics,
            transfers: self.transfers,
            same_scope_assignments: self.same_scope_assignments,
            suppressed_body_transfers: self.suppressed_body_transfers,
        }
    }

    fn analyze_block(&mut self, block: BlockId) {
        let statements = self.program.arena.stmt_ids(self.program.arena.block(block).statements)
            .collect::<Vec<_>>();
        self.analyze_scope(&statements);
        self.publish_block_transfer(block, &statements);
    }

    fn analyze_scope(&mut self, statements: &[StmtId]) {
        let declaration_spans = statements
            .iter()
            .filter_map(|&stmt| match self.program.arena.stmt_kind(stmt) {
                ArenaStmtKind::Let { .. } | ArenaStmtKind::Var { .. } => {
                    Some(self.program.arena.stmt_span(stmt))
                }
                _ => None,
            })
            .collect::<FxHashSet<_>>();
        let mut declared_bindings = FxHashSet::default();
        for span in &declaration_spans {
            if let Some(bindings) = self.declaration_sites_in(span.source_id).get(span) {
                declared_bindings.extend(bindings.iter().copied());
            }
        }
        let locals = statements
            .iter()
            .filter_map(|&stmt| self.local_resource(stmt))
            .collect::<FxHashMap<_, _>>();
        let mut released = FxHashMap::<BindingId, Span>::default();

        for &stmt in statements {
            let statement = self.program.arena.stmt(stmt);
            self.publish_statement_transfer(stmt, &statement.kind, &declared_bindings);
            let releases = self.statement_releases(stmt, &locals);
            let mut exempt = self.process_cancel_sites(statement.span, &locals);
            if let ArenaStmtKind::Assign { target, op: AssignOp::Set, .. } = statement.kind
                && let Some((name, true)) = self.simple_assignment_target(target)
                && let Some(binding) = self.checker.resolved_bindings.at(statement.span, name)
                && locals.contains_key(&binding)
            {
                exempt.insert((binding, statement.span));
            }
            for (binding, release) in releases {
                released.entry(binding).or_insert(release);
            }
            self.report_released_mentions(statement.span, &locals, &released, &exempt);

            if let ArenaStmtKind::Assign { target, op: AssignOp::Set, .. } = statement.kind
                && let Some((name, true)) = self.simple_assignment_target(target)
                && let Some(binding) = self.checker.resolved_bindings.at(statement.span, name)
                && locals.contains_key(&binding)
            {
                released.remove(&binding);
            }
        }

    }

    fn declaration_sites_in(&self, source: crate::source::SourceId) -> std::rc::Rc<FxHashMap<Span, Vec<BindingId>>> {
        if let Some(sites) = self.declaration_sites_by_source.borrow().get(&source) {
            return std::rc::Rc::clone(sites);
        }
        let mut sites = FxHashMap::<Span, Vec<BindingId>>::default();
        for (&(span, _), &binding) in &self.checker.resolved_bindings.declaration_sites {
            if span.source_id == source {
                sites.entry(span).or_default().push(binding);
            }
        }
        let sites = std::rc::Rc::new(sites);
        self.declaration_sites_by_source.borrow_mut().insert(source, std::rc::Rc::clone(&sites));
        sites
    }

    fn value_sites_by_binding(&self) -> &FxHashMap<BindingId, Vec<ValueSite>> {
        self.value_sites_by_binding.get_or_init(|| {
            let mut sites = FxHashMap::<BindingId, Vec<ValueSite>>::default();
            for (order, (&(span, name), &binding)) in
                self.checker.resolved_bindings.value_sites.iter().enumerate()
            {
                sites.entry(binding).or_default().push(ValueSite { order, span, name });
            }
            sites
        })
    }

    /// Process-handle `cancel` calls with an identifier receiver, sorted by
    /// where the call starts so a statement's calls are one contiguous run.
    fn cancel_calls(&self) -> &[CancelCall] {
        self.cancel_calls.get_or_init(|| {
            let arena = &self.program.arena;
            // Only a call the checker resolved to a cancel can qualify, and
            // the resolved calls are far fewer than the expressions.
            if !self.checker.api_calls.values().any(|api| {
                api.sig.op == crate::modules::RuntimeOp::ProcessHandleCancel
            }) {
                return Vec::new();
            }
            let mut calls = Vec::new();
            for index in 0..arena.expr_tags.len() {
                let node = arena.expr(ExprId::from_index(index));
                let ArenaExprKind::Call { callee, .. } = node.kind else { continue };
                if !self.checker.api_calls.get(&node.span).is_some_and(|api| {
                    api.sig.op == crate::modules::RuntimeOp::ProcessHandleCancel
                }) {
                    continue;
                }
                let ArenaExprKind::Field { base, .. } = arena.expr_kind(callee) else { continue };
                if !matches!(arena.expr_kind(base), ArenaExprKind::Ident(_)) {
                    continue;
                }
                if let Some(binding) = self.checker.resolved_bindings.expressions.get(&base).copied() {
                    calls.push(CancelCall {
                        call: node.span,
                        receiver: arena.expr_span(base),
                        binding,
                    });
                }
            }
            calls.sort_unstable_by_key(|call| (call.call.source_id, call.call.start()));
            calls
        })
    }

    fn local_resource(&self, stmt: StmtId) -> Option<(BindingId, ManagedResource)> {
        let node = self.program.arena.stmt(stmt);
        let (target, initializer) = match node.kind {
            ArenaStmtKind::Let { target, initializer, .. }
            | ArenaStmtKind::Var { target, initializer, .. } => (target, initializer),
            _ => return None,
        };
        if let ArenaExprOrRun::Expr(expr) = initializer {
            let expr = self.unwrap_try(expr);
            if matches!(
                self.program.arena.expr_kind(expr),
                ArenaExprKind::Ident(_)
                    | ArenaExprKind::Field { .. }
                    | ArenaExprKind::NullSafeField { .. }
                    | ArenaExprKind::Index { .. }
                    | ArenaExprKind::Slice { .. }
                    | ArenaExprKind::Binary { .. }
                    | ArenaExprKind::If { .. }
                    | ArenaExprKind::Match { .. }
                    | ArenaExprKind::ValuePipelineCall { .. }
                    | ArenaExprKind::Pipeline { .. }
                    | ArenaExprKind::StructuredPipeline { .. }
                    | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
                    | ArenaExprKind::Convert { .. }
            ) {
                return None;
            }
        }
        let ArenaBindingTargetKind::Name(name) = self.program.arena.binding_target(target).kind else {
            return None;
        };
        let ty = self.checker.local_inference.checked_bindings.get(&node.span)?;
        let resource = match ty {
            Type::ProcessHandle => ManagedResource::ProcessHandle,
            Type::NetJob => ManagedResource::NetJob,
            Type::FsRoot => ManagedResource::FsRoot,
            Type::FsFile => ManagedResource::FsFile,
            Type::SharedMap => ManagedResource::SharedMap,
            Type::FsLock => ManagedResource::FsLock,
            Type::SshSession => ManagedResource::SshSession,
            Type::SqliteDb => ManagedResource::SqliteDb,
            Type::TcpListener => ManagedResource::TcpListener,
            Type::TcpConnection => ManagedResource::TcpConnection,
            Type::UdpSocket => ManagedResource::UdpSocket,
            Type::HttpStream => ManagedResource::HttpStream,
            Type::Http2Connection => ManagedResource::Http2Connection,
            _ => return None,
        };
        if resource == ManagedResource::Stream {
            return None;
        }
        let binding = self.checker.resolved_bindings.declaration_sites.get(&(node.span, name)).copied()?;
        Some((binding, resource))
    }

    fn publish_statement_transfer(
        &mut self,
        stmt: StmtId,
        kind: &ArenaStmtKind,
        declared_bindings: &FxHashSet<BindingId>,
    ) {
        match *kind {
            ArenaStmtKind::Return(value) => {
                if let Some(value) = value {
                    let holds = self.expr_or_run_may_hold(value).or_else(|| {
                        let ArenaExprOrRun::Expr(expression) = value else { return None; };
                        if self.checker.statement_positions.get(&self.program.arena.stmt_span(stmt)) != Some(&super::StatementPosition::Statement)
                            || self.checker.statement_positions.get(&self.program.arena.expr_span(expression)) != Some(&super::StatementPosition::Statement)
                            || !matches!(self.program.arena.expr_kind(expression), ArenaExprKind::If { .. } | ArenaExprKind::Match { .. })
                        { return None; }
                        self.proc_completion_may_hold(expression)
                    });
                    if let Some(holds) = holds {
                        self.transfers.insert(ResourceTransferSite::Return(stmt), holds);
                    }
                } else {
                    self.transfers.insert(ResourceTransferSite::Return(stmt), false);
                    self.suppressed_body_transfers
                        .insert(ResourceTransferSite::Return(stmt), false);
                }
            }
            ArenaStmtKind::Break { value: Some(expr) } => {
                if let Some(holds) = self.expr_may_hold(expr) {
                    self.transfers.insert(ResourceTransferSite::Break(stmt), holds);
                }
            }
            ArenaStmtKind::Break { value: None } => {
                self.transfers.insert(ResourceTransferSite::Break(stmt), false);
                self.suppressed_body_transfers
                    .insert(ResourceTransferSite::Break(stmt), false);
            }
            ArenaStmtKind::Yield(value) => {
                if let Some(holds) = self.expr_or_run_may_hold(value) {
                    self.transfers.insert(ResourceTransferSite::Yield(stmt), holds);
                }
            }
            ArenaStmtKind::YieldDelegate(expr) => {
                if let Some(holds) = self.expr_may_hold(expr) {
                    self.transfers.insert(ResourceTransferSite::Yield(stmt), holds);
                }
            }
            ArenaStmtKind::Assign { target, value, .. } => {
                if let Some((name, _)) = self.assignment_root(target)
                    && let Some(binding) = self.checker.resolved_bindings.at(
                        self.program.arena.stmt_span(stmt),
                        name,
                    )
                {
                    let holds = if declared_bindings.contains(&binding) {
                        self.same_scope_assignments.insert(stmt);
                        self.suppressed_body_transfers
                            .insert(ResourceTransferSite::Assignment(stmt), false);
                        Some(false)
                    } else {
                        self.expr_or_run_may_hold(value)
                    };
                    if let Some(holds) = holds {
                        self.transfers.insert(ResourceTransferSite::Assignment(stmt), holds);
                    }
                }
            }
            _ => {}
        }
    }

    fn publish_block_transfer(&mut self, block: BlockId, statements: &[StmtId]) {
        self.suppressed_body_transfers
            .insert(ResourceTransferSite::BlockValue(block), false);
        let holds = match statements.last() {
            None => Some(false),
            Some(stmt) => {
                let node = self.program.arena.stmt(*stmt);
                match node.kind {
                    ArenaStmtKind::Expr(expr)
                        if self.checker.statement_positions.get(&node.span).is_some_and(|position|
                            *position == super::StatementPosition::Value
                        ) => self.expr_may_hold(expr),
                    ArenaStmtKind::TailBareIdent(_)
                        if self.checker.statement_positions.get(&node.span).is_some_and(|position|
                            *position == super::StatementPosition::Value
                        ) => self.expression_may_hold_resource(node.span),
                    ArenaStmtKind::Match { arms, .. }
                        if self.checker.statement_positions.get(&node.span).is_some_and(|position|
                            *position == super::StatementPosition::Value
                        ) => {
                            let arm_blocks = self
                                .program
                                .arena
                                .match_arms(arms)
                                .iter()
                                .map(|arm| arm.block)
                                .collect::<Vec<_>>();
                            let mut holds_resource = false;
                            let mut unresolved = false;
                            for arm_block in arm_blocks {
                                let statements = self
                                    .program
                                    .arena
                                    .stmt_ids(self.program.arena.block(arm_block).statements)
                                    .collect::<Vec<_>>();
                                self.publish_block_transfer(arm_block, &statements);
                                match self
                                    .transfers
                                    .get(&ResourceTransferSite::BlockValue(arm_block))
                                    .copied()
                                {
                                    Some(true) => holds_resource = true,
                                    Some(false) => {}
                                    None => unresolved = true,
                                }
                            }
                            if holds_resource {
                                Some(true)
                            } else if unresolved {
                                None
                            } else {
                                Some(false)
                            }
                        }
                    _ => Some(false),
                }
            }
        };
        if let Some(holds) = holds {
            self.transfers.insert(ResourceTransferSite::BlockValue(block), holds);
        }
    }

    fn proc_completion_may_hold(&self, expression: ExprId) -> Option<bool> {
        let mut pending = vec![ArenaChild::Expr(expression)];
        let mut holds_resource = false;
        let mut checked_leaf = false;
        while let Some(child) = pending.pop() {
            match child {
                ArenaChild::Expr(expression) => {
                    if let Some(holds) = self.expr_may_hold(expression) {
                        holds_resource |= holds;
                        checked_leaf = true;
                        continue;
                    }
                    if self.checker.statement_positions.get(&self.program.arena.expr_span(expression)) != Some(&super::StatementPosition::Statement) { return None; }
                    match self.program.arena.expr_kind(expression) {
                        ArenaExprKind::If { branches, else_value } => {
                            pending.extend(self.program.arena.if_expr_branches(branches).iter().map(|branch| ArenaChild::Expr(branch.value)));
                            pending.push(ArenaChild::Expr(else_value));
                        }
                        ArenaExprKind::Match { arms, .. } => {
                            let arms = self.program.arena.match_expr_arms(arms);
                            if arms.is_empty() { return None; }
                            pending.extend(arms.iter().map(|arm| ArenaChild::Expr(arm.value)));
                        }
                        ArenaExprKind::ValueBlock(block) => pending.push(ArenaChild::Block(block)),
                        _ => return None,
                    }
                }
                ArenaChild::Block(block) => {
                    let tail = self.program.arena.stmt_ids(self.program.arena.block(block).statements).last()?;
                    pending.push(ArenaChild::Stmt(tail));
                }
                ArenaChild::Stmt(statement) => {
                    let node = self.program.arena.stmt(statement);
                    if let Some(holds) = self.expression_may_hold_resource(node.span) {
                        holds_resource |= holds;
                        checked_leaf = true;
                        continue;
                    }
                    match node.kind {
                        ArenaStmtKind::Expr(expression) | ArenaStmtKind::Return(Some(ArenaExprOrRun::Expr(expression))) => pending.push(ArenaChild::Expr(expression)),
                        ArenaStmtKind::If { branches, else_block: Some(else_block) }
                            if self.checker.statement_positions.get(&node.span) == Some(&super::StatementPosition::Statement) =>
                        {
                            pending.extend(self.program.arena.if_branches(branches).iter().map(|branch| ArenaChild::Block(branch.block)));
                            pending.push(ArenaChild::Block(else_block));
                        }
                        ArenaStmtKind::Match { arms, .. }
                            if self.checker.statement_positions.get(&node.span) == Some(&super::StatementPosition::Statement) =>
                        {
                            let arms = self.program.arena.match_arms(arms);
                            if arms.is_empty() { return None; }
                            pending.extend(arms.iter().map(|arm| ArenaChild::Block(arm.block)));
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        checked_leaf.then_some(holds_resource)
    }

    fn expr_or_run_may_hold(&self, value: ArenaExprOrRun) -> Option<bool> {
        let span = super::expr::expr_or_run_span_arena(self.program, value);
        self.expression_may_hold_resource(span)
    }

    fn expr_may_hold(&self, expr: ExprId) -> Option<bool> {
        let span = self.program.arena.expr_span(expr);
        self.expression_may_hold_resource(span)
    }

    fn expression_may_hold_resource(&self, span: Span) -> Option<bool> {
        self.checker
            .expr_types
            .get(&span)
            .map(Type::may_hold_resource)
            .or_else(|| self.scheme_body_resource_facts.get(&span).copied())
    }

    fn report_released_mentions(
        &mut self,
        statement_span: Span,
        locals: &FxHashMap<BindingId, ManagedResource>,
        released: &FxHashMap<BindingId, Span>,
        exempt: &FxHashSet<(BindingId, Span)>,
    ) {
        if released.is_empty() {
            return;
        }
        let by_binding = self.value_sites_by_binding();
        let mut mentions = Vec::new();
        for &binding in released.keys() {
            if !locals.contains_key(&binding) {
                continue;
            }
            if let Some(sites) = by_binding.get(&binding) {
                mentions.extend(
                    sites
                        .iter()
                        .filter(|site| {
                            span_in(statement_span, site.span)
                                && site.span.start() >= released[&binding].end()
                        })
                        .map(|site| (site.order, binding, site.span, site.name)),
                );
            }
        }
        mentions.sort_unstable_by_key(|&(order, ..)| order);
        for (_, binding, span, name) in mentions {
            let released_at = released[&binding];
            if exempt.contains(&(binding, span)) || !self.diagnosed.insert((binding, span)) {
                continue;
            }
            self.diagnostics.push(
                Diagnostic::error(format!("`{name}` is used after it was released"))
                    .with_code(DiagnosticCode::CheckUseAfterRelease)
                    .with_label(Label::primary(span, "released local used here"))
                    .with_label(Label::secondary(released_at, "resource released here")),
            );
        }
    }

    fn statement_releases(
        &self,
        stmt: StmtId,
        locals: &FxHashMap<BindingId, ManagedResource>,
    ) -> Vec<(BindingId, Span)> {
        let statement = self.program.arena.stmt(stmt);
        let mut pending = match statement.kind {
            ArenaStmtKind::Expr(expr)
            | ArenaStmtKind::YieldDelegate(expr)
            | ArenaStmtKind::Break { value: Some(expr) }
            | ArenaStmtKind::Exit(expr) => vec![expr],
            ArenaStmtKind::Let { initializer: ArenaExprOrRun::Expr(expr), .. }
            | ArenaStmtKind::Var { initializer: ArenaExprOrRun::Expr(expr), .. }
            | ArenaStmtKind::Assign { value: ArenaExprOrRun::Expr(expr), .. }
            | ArenaStmtKind::Return(Some(ArenaExprOrRun::Expr(expr)))
            | ArenaStmtKind::Yield(ArenaExprOrRun::Expr(expr)) => vec![expr],
            ArenaStmtKind::Assert { condition, .. } => vec![condition],
            ArenaStmtKind::Let { initializer: ArenaExprOrRun::Run(_), .. }
            | ArenaStmtKind::Var { initializer: ArenaExprOrRun::Run(_), .. }
            | ArenaStmtKind::Assign { value: ArenaExprOrRun::Run(_), .. }
            | ArenaStmtKind::Return(Some(ArenaExprOrRun::Run(_)))
            | ArenaStmtKind::Return(None)
            | ArenaStmtKind::Yield(ArenaExprOrRun::Run(_))
            | ArenaStmtKind::Break { value: None }
            | ArenaStmtKind::Const { .. }
            | ArenaStmtKind::Use(_)
            | ArenaStmtKind::Export(_)
            | ArenaStmtKind::TypeDef(_)
            | ArenaStmtKind::ErrorDef(_)
            | ArenaStmtKind::ProcDef(_)
            | ArenaStmtKind::CliMain(_)
            | ArenaStmtKind::PureDef(_)
            | ArenaStmtKind::StreamDef(_)
            | ArenaStmtKind::SignalHook(_)
            | ArenaStmtKind::Defer(_, _)
            | ArenaStmtKind::If { .. }
            | ArenaStmtKind::While { .. }
            | ArenaStmtKind::For { .. }
            | ArenaStmtKind::Loop { .. }
            | ArenaStmtKind::Guard { .. }
            | ArenaStmtKind::Sugar { .. }
            | ArenaStmtKind::Continue
            | ArenaStmtKind::Match { .. }
            | ArenaStmtKind::Command(_)
            | ArenaStmtKind::TailBareIdent(_) => return Vec::new(),
        };
        let mut releases = Vec::new();
        let mut seen = FxHashSet::default();
        while let Some(expr) = pending.pop() {
            let node = self.program.arena.expr(expr);
            let lazy = match node.kind {
                ArenaExprKind::Binary { op, .. } => matches!(
                    op,
                    crate::syntax::node::BinaryOp::ResultFallback
                        | crate::syntax::node::BinaryOp::Or
                        | crate::syntax::node::BinaryOp::And
                ),
                ArenaExprKind::PatternTest { value, .. }
                | ArenaExprKind::PatternCondition { value, .. } => {
                    pending.push(value);
                    true
                }
                ArenaExprKind::If { .. }
                | ArenaExprKind::Match { .. }
                | ArenaExprKind::ValuePipelineCall { .. }
                | ArenaExprKind::Pipeline { .. }
                | ArenaExprKind::StructuredPipeline { .. }
                | ArenaExprKind::ContextScope { .. }
                | ArenaExprKind::Loop { .. }
                | ArenaExprKind::ListComp { .. }
                | ArenaExprKind::MapComp { .. } => true,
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
                | ArenaExprKind::List(_)
                | ArenaExprKind::Record(_)
                | ArenaExprKind::Unary { .. }
                | ArenaExprKind::Call { .. }
                | ArenaExprKind::Field { .. }
                | ArenaExprKind::NullSafeField { .. }
                | ArenaExprKind::Index { .. }
                | ArenaExprKind::Slice { .. }
                | ArenaExprKind::EnvString(_)
                | ArenaExprKind::EnvPathList
                | ArenaExprKind::Run(_)
                | ArenaExprKind::Spawn(_)
                | ArenaExprKind::Wait(_)
                | ArenaExprKind::Try(_)
                | ArenaExprKind::Capture(_)
                | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
                | ArenaExprKind::Convert { .. }
                | ArenaExprKind::Collect { .. }
                | ArenaExprKind::Retry { .. }
                | ArenaExprKind::ValueBlock(_)
                | ArenaExprKind::ErrorContext { .. }
                | ArenaExprKind::TempDirScope { .. }
                | ArenaExprKind::ResourceScope { .. } => false,
            };
            if let Some(release) = self.expression_release(expr, locals)
                && seen.insert(release)
            {
                releases.push((release.0, node.span));
            }
            if lazy {
                continue;
            }
            self.program.arena.for_each_expr_child(expr, |child| {
                if let ArenaChild::Expr(child) = child {
                    pending.push(child);
                }
            });
        }
        releases.sort_unstable_by_key(|(_, span)| span.end());
        releases
    }

    fn expression_release(
        &self,
        expr: ExprId,
        locals: &FxHashMap<BindingId, ManagedResource>,
    ) -> Option<(BindingId, Span)> {
        let expr = self.unwrap_try(expr);
        match self.program.arena.expr_kind(expr) {
            ArenaExprKind::Wait(form) => {
                let ArenaExprKind::Ident(_) = self.program.arena.expr_kind(form.target) else {
                    return None;
                };
                let span = self.program.arena.expr_span(form.target);
                let id = self.checker.resolved_bindings.expressions.get(&form.target).copied()?;
                let kind = locals.get(&id)?;
                kind.rule().consuming.contains(&ResourceConsumption::Wait).then_some((id, span))
            }
            ArenaExprKind::Call { callee, args } => {
                let api = self.checker.api_calls.get(&self.program.arena.expr_span(expr))?;
                if api.receiver.is_some()
                    && let ArenaExprKind::Field { base, .. } = self.program.arena.expr_kind(callee)
                    && let ArenaExprKind::Ident(_) = self.program.arena.expr_kind(base)
                {
                    let id = self.checker.resolved_bindings.expressions.get(&base).copied()?;
                    let kind = locals.get(&id)?;
                    let op = api.sig.op;
                    if kind.rule().consuming.iter().any(|consumption| {
                        matches!(consumption, ResourceConsumption::Operation(consuming)
                            | ResourceConsumption::Conversion(consuming) if *consuming == op)
                    }) {
                        Some((id, self.program.arena.expr_span(base)))
                    } else {
                        None
                    }
                } else if api.receiver.is_none() {
                    if matches!(api.sig.op, RuntimeOp::ProcessWaitAny | RuntimeOp::ProcessWaitReady) {
                        for argument in self.program.arena.call_args(args) {
                            let expr = match &argument.kind {
                                ArenaCallArgKind::Positional(expr)
                                | ArenaCallArgKind::Named { value: expr, .. } => *expr,
                                _ => continue,
                            };
                            let ArenaExprKind::List(elements) = self.program.arena.expr_kind(expr) else {
                                continue;
                            };
                            let mut elements = self.program.arena.list_elements(elements);
                            let (Some(element), None) = (elements.next(), elements.next()) else {
                                continue;
                            };
                            if element.splice_span.is_some()
                                || !matches!(self.program.arena.expr_kind(element.value), ArenaExprKind::Ident(_))
                            {
                                continue;
                            }
                            let Some(id) = self.checker.resolved_bindings.expressions.get(&element.value).copied() else {
                                continue;
                            };
                            let Some(kind) = locals.get(&id) else { continue };
                            if kind.rule().consuming.contains(&ResourceConsumption::SelectedOperation(api.sig.op)) {
                                return Some((id, self.program.arena.expr_span(element.value)));
                            }
                        }
                    }
                    let mut consumed = None;
                    for argument in self.program.arena.call_args(args) {
                        let (ArenaCallArgKind::Positional(expr) | ArenaCallArgKind::Named { value: expr, .. }) = &argument.kind else {
                            continue;
                        };
                        if !matches!(self.program.arena.expr_kind(*expr), ArenaExprKind::Ident(_)) {
                            continue;
                        }
                        let Some(id) = self.checker.resolved_bindings.expressions.get(expr).copied() else { continue };
                        let Some(kind) = locals.get(&id) else { continue };
                        if kind.rule().consuming.contains(&ResourceConsumption::Operation(api.sig.op)) {
                            consumed = Some((id, self.program.arena.expr_span(*expr)));
                            break;
                        }
                    }
                    consumed
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn process_cancel_sites(
        &self,
        statement: Span,
        locals: &FxHashMap<BindingId, ManagedResource>,
    ) -> FxHashSet<(BindingId, Span)> {
        let mut sites = FxHashSet::default();
        if locals.is_empty() {
            return sites;
        }
        let calls = self.cancel_calls();
        let first = calls.partition_point(|call| {
            (call.call.source_id, call.call.start()) < (statement.source_id, statement.start())
        });
        for call in &calls[first..] {
            if call.call.source_id != statement.source_id || call.call.start() > statement.end() {
                break;
            }
            if span_in(statement, call.call)
                && locals.get(&call.binding) == Some(&ManagedResource::ProcessHandle)
            {
                sites.insert((call.binding, call.receiver));
            }
        }
        sites
    }

    fn unwrap_try(&self, mut expr: ExprId) -> ExprId {
        while let ArenaExprKind::Try(inner) = self.program.arena.expr_kind(expr) {
            expr = inner;
        }
        expr
    }

    fn simple_assignment_target(&self, target: AssignTargetId) -> Option<(Name, bool)> {
        match self.program.arena.assign_target(target).kind {
            ArenaAssignTargetKind::Name(name) => Some((name, true)),
            _ => None,
        }
    }

    fn assignment_root(&self, target: AssignTargetId) -> Option<(Name, bool)> {
        let mut target = target;
        loop {
            match self.program.arena.assign_target(target).kind {
                ArenaAssignTargetKind::Name(name) => return Some((name, true)),
                ArenaAssignTargetKind::Field { base, .. }
                | ArenaAssignTargetKind::Index { base, .. } => target = base,
                ArenaAssignTargetKind::Env(_) => return None,
            }
        }
    }
}

fn span_in(container: Span, span: Span) -> bool {
    container.source_id == span.source_id
        && container.start() <= span.start()
        && span.end() <= container.end()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    fn return_stmt(program: &ArenaProgram, name: &str) -> StmtId {
        let function = program
            .statement_ids()
            .find_map(|stmt| match program.arena.stmt_kind(stmt) {
                ArenaStmtKind::ProcDef(function)
                    if program.arena.function_def(function).name.as_str() == name => Some(function),
                _ => None,
            })
            .expect("test function exists");
        let body = program.arena.function_def(function).body;
        program
            .arena
            .stmt_ids(program.arena.block(body).statements)
            .find(|&stmt| matches!(program.arena.stmt_kind(stmt), ArenaStmtKind::Return(_)))
            .expect("test function returns")
    }

    fn function_body(program: &ArenaProgram, name: &str) -> BlockId {
        program
            .statement_ids()
            .find_map(|stmt| match program.arena.stmt_kind(stmt) {
                ArenaStmtKind::ProcDef(function) | ArenaStmtKind::PureDef(function)
                    if program.arena.function_def(function).name.as_str() == name =>
                {
                    Some(program.arena.function_def(function).body)
                }
                _ => None,
            })
            .expect("test function exists")
    }

    fn assignment_stmt(program: &ArenaProgram, name: &str) -> StmtId {
        (0..program.arena.stmt_tags.len())
            .map(StmtId::from_index)
            .find(|&stmt| match program.arena.stmt_kind(stmt) {
                ArenaStmtKind::Assign { target, .. } => {
                    matches!(program.arena.assign_target(target).kind,
                        ArenaAssignTargetKind::Name(actual) if actual.as_str() == name)
                }
                _ => false,
            })
            .expect("test assignment exists")
    }

    #[test]
    #[ignore = "manual source-specific resource traversal attribution"]
    fn w9_resource_scope_attribution() {
        use crate::frontend::load::{
            entry_source_from_text, parse_load_entry_source_arena_only, project_module_roots,
        };
        use std::path::PathBuf;

        let input_root = PathBuf::from(
            std::env::var("W9_RESOURCE_INPUT_ROOT").expect("W9_RESOURCE_INPUT_ROOT"),
        );
        let relative = PathBuf::from(
            std::env::var("W9_RESOURCE_SOURCE").expect("W9_RESOURCE_SOURCE"),
        );
        let path = input_root.join(&relative);
        let file = path.to_str().expect("source path is UTF-8");
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let entry = entry_source_from_text(file, source);
        let entry_source_id = entry.source_id;
        let (sources, parsed) = parse_load_entry_source_arena_only(
            file,
            entry,
            project_module_roots(&path).expect("resolve project module roots"),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        W9_RESOURCE_VISITS.with(|visits| *visits.borrow_mut() = (0, Default::default()));
        let output = Checker::check_arena_with_sources_and_options(
            &parsed.arena,
            &sources,
            entry_source_id,
            super::super::CheckOptions::default(),
        );
        let visits = W9_RESOURCE_VISITS.with(|visits| visits.borrow().clone());
        eprintln!("resource_analyzer_runs\t{}", visits.0);
        for (source, count) in visits.1 {
            let name = sources.get(source).expect("visited source belongs to input").name();
            eprintln!("module_scope_visits\t{name}\t{count}");
            assert_eq!(count, 1, "module resource scope visited more than once: {name}");
        }
        assert!(!output.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == Some(DiagnosticCode::CheckUseAfterRelease)
        }));
    }

    #[test]
    fn declaration_sites_index_each_source_like_the_whole_table() {
        let source = "let first = 1\nvar second = 2\nlet { third, fourth } = { third: 3, fourth: 4 }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        program.symbol_owner().with_current(|| {
            let mut checker = Checker::new(super::super::CheckOptions::for_execution());
            let mut bindings = super::super::ResolvedBindings::collect(program);
            let copied = bindings.declaration_sites.iter()
                .map(|(&(span, name), &binding)| ((Span::new(SourceId::new(1), span.start(), span.end()), name), binding))
                .collect::<Vec<_>>();
            bindings.declaration_sites.extend(copied);
            checker.resolved_bindings = std::sync::Arc::new(bindings);
            let analyzer = Analyzer {
                checker: &checker, program, root_statements: program.statements, modules: Vec::new(),
                blocks: FxHashSet::default(), diagnostics: Vec::new(), transfers: FxHashMap::default(),
                same_scope_assignments: FxHashSet::default(), suppressed_body_transfers: FxHashMap::default(),
                scheme_body_resource_facts: FxHashMap::default(), diagnosed: FxHashSet::default(),
                cancel_calls: std::cell::OnceCell::new(), value_sites_by_binding: std::cell::OnceCell::new(),
                declaration_sites_by_source: std::cell::RefCell::default(),
            };
            for source in [0, 1, 2].map(SourceId::new) {
                let mut whole = FxHashMap::<Span, Vec<BindingId>>::default();
                for (&(span, _), &binding) in &checker.resolved_bindings.declaration_sites {
                    if span.source_id == source { whole.entry(span).or_default().push(binding); }
                }
                let indexed = analyzer.declaration_sites_in(source);
                assert_eq!(*indexed, whole);
                assert!(std::rc::Rc::ptr_eq(&indexed, &analyzer.declaration_sites_in(source)));
            }
            assert!(!analyzer.declaration_sites_in(SourceId::new(0)).is_empty());
        });
    }

    #[test]
    fn structured_return_resource_publication_requires_every_checked_leaf() {
        let source = concat!(
            "pure number(value: Int) -> Int { value }\n",
            "pure text(value: Str) -> Str { value }\n",
            "proc left(action, value, count: Int) { return if count == 0 { action(value) } else { right(action, value, count - 1) } }\n",
            "proc right(action, value, count: Int) { left(action, value, count) }\n",
            "let integer: Result[Int] = left(number, 7, 2)\n",
            "let string: Result[Str] = right(text, \"kept\", 2)\n",
        );
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let checked = Checker::check_arena_with_options(program, source, super::super::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let returned = return_stmt(program, "left");
        let site = ResourceTransferSite::Return(returned);
        assert_eq!(checked.resource_transfer(site), Some(true));
        let facts = checked.checked_declarations.functions.values().find(|declaration| declaration.name.as_str() == "left")
            .and_then(|declaration| declaration.scheme_body_facts.as_ref()).unwrap();
        let resource_facts = facts.expression_types().iter().filter_map(|(&expression, ty)| {
            ty.contains_parameter().then_some((program.arena.expr_span(expression), ty.may_hold_resource()))
        }).chain(facts.tail_types().iter().filter_map(|(&statement, ty)| {
            ty.contains_parameter().then_some((program.arena.stmt_span(statement), ty.may_hold_resource()))
        })).collect();
        let ArenaStmtKind::Return(Some(ArenaExprOrRun::Expr(control))) = program.arena.stmt_kind(returned) else { panic!("expected actual structured return"); };
        let control_span = program.arena.expr_span(control);
        assert_eq!(checked.statement_positions.get(&program.arena.stmt_span(returned)), Some(&super::super::StatementPosition::Statement));
        assert_eq!(checked.statement_positions.get(&control_span), Some(&super::super::StatementPosition::Statement));
        assert!(!facts.expression_types().contains_key(&control));
        assert!(!checked.expr_types.contains_key(&control_span));
        let missing_leaf = facts.expression_types().iter().find_map(|(&expression, ty)| {
            let ArenaExprKind::Call { callee, .. } = program.arena.expr_kind(expression) else { return None; };
            matches!(program.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name.as_str() == "action")
                .then_some((expression, ty))
        }).map(|(expression, ty)| {
            assert!(ty.contains_parameter());
            program.arena.expr_span(expression)
        }).unwrap();
        assert!(!checked.expr_types.contains_key(&missing_leaf));
        program.symbol_owner().with_current(|| {
            let mut checker = Checker::new(super::super::CheckOptions::for_execution());
            checker.expr_types = checked.expr_types.clone().into();
            checker.statement_positions = checked.statement_positions.clone();
            let mut analyzer = Analyzer {
                checker: &checker, program, root_statements: program.statements, modules: Vec::new(),
                blocks: FxHashSet::default(), diagnostics: Vec::new(), transfers: FxHashMap::default(),
                same_scope_assignments: FxHashSet::default(), suppressed_body_transfers: FxHashMap::default(),
                scheme_body_resource_facts: resource_facts, diagnosed: FxHashSet::default(),
                cancel_calls: std::cell::OnceCell::new(), value_sites_by_binding: std::cell::OnceCell::new(),
                declaration_sites_by_source: std::cell::RefCell::default(),
            };
            assert!(!analyzer.scheme_body_resource_facts.contains_key(&control_span));
            analyzer.publish_statement_transfer(returned, &program.arena.stmt_kind(returned), &FxHashSet::default());
            assert_eq!(analyzer.transfers.get(&site), Some(&true));
            assert_eq!(analyzer.scheme_body_resource_facts.remove(&missing_leaf), Some(true));
            assert_eq!(analyzer.transfers.remove(&site), Some(true));
            analyzer.publish_statement_transfer(returned, &program.arena.stmt_kind(returned), &FxHashSet::default());
            assert!(!analyzer.transfers.contains_key(&site));
        });
    }

    #[test]
    fn transfer_facts_retain_resource_and_scalar_results_through_compaction() {
        let source = "proc transfer() [fs, error] -> Result[FsRoot] { let root = fs.tempdir()?; return root }\nproc tail() [fs, error] -> Result[FsRoot] { let root = fs.tempdir()?; root }\nproc scalar() -> Int { return 0 }\n";
        let program = Parser::parse_source_arena_only(SourceId::new(0), source).arena;
        let checked = Checker::check_arena_with_options(
            &program,
            source,
            super::super::CheckOptions {
                embedded_bodies: true,
                ..super::super::CheckOptions::default()
            },
        );
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let resource_return = ResourceTransferSite::Return(return_stmt(&program, "transfer"));
        let bare_tail = ResourceTransferSite::BlockValue(function_body(&program, "tail"));
        let scalar_return = ResourceTransferSite::Return(return_stmt(&program, "scalar"));
        assert_eq!(checked.resource_transfer(resource_return), Some(true));
        assert_eq!(checked.resource_transfer(bare_tail), Some(true));
        assert_eq!(checked.resource_transfer(scalar_return), Some(false));

        let compact = Checker::compact_declarations(&program, checked);
        assert_eq!(compact.bodies.resource_transfer(resource_return), Some(true));
        assert_eq!(compact.bodies.resource_transfer(bare_tail), Some(true));
        assert_eq!(compact.bodies.resource_transfer(scalar_return), Some(false));
    }

    #[test]
    fn generic_body_resource_transfer_uses_its_scheme_fact() {
        let source = "pure identity(value) { value }\n";
        let program = Parser::parse_source_arena_only(SourceId::new(0), source).arena;
        let checked = Checker::check_arena_with_options(
            &program,
            source,
            super::super::CheckOptions {
                embedded_bodies: true,
                ..super::super::CheckOptions::default()
            },
        );
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let body = function_body(&program, "identity");
        let tail = program
            .arena
            .stmt_ids(program.arena.block(body).statements)
            .last()
            .expect("identity has a tail value");
        let tail_span = program.arena.stmt_span(tail);
        assert!(!checked.expr_types.contains_key(&tail_span));
        assert_eq!(
            checked.resource_transfer(ResourceTransferSite::BlockValue(body)),
            Some(true)
        );
        let declaration = checked
            .checked_declarations
            .functions
            .values()
            .find(|declaration| declaration.name.as_str() == "identity")
            .expect("checked identity declaration");
        assert!(declaration
            .scheme_body_facts
            .as_ref()
            .expect("generic identity body facts")
            .tail_types()
            .values()
            .any(|ty| matches!(ty, crate::sema::schemes::SchemeType::Parameter(_))));
    }

    #[test]
    fn match_tail_transfer_fact_uses_its_checked_arm_values() {
        let source = "proc tail_match() [fs, process] -> FsRoot { let opened = fs.tempdir(); match opened { Ok(root) => root; Err(_) => exit 1 } }\n";
        let program = Parser::parse_source_arena_only(SourceId::new(0), source).arena;
        let checked = Checker::check_arena_with_options(
            &program,
            source,
            super::super::CheckOptions {
                embedded_bodies: true,
                ..super::super::CheckOptions::default()
            },
        );
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let tail = ResourceTransferSite::BlockValue(function_body(&program, "tail_match"));
        assert_eq!(checked.resource_transfer(tail), Some(true));

        let compact = Checker::compact_declarations(&program, checked);
        assert_eq!(compact.bodies.resource_transfer(tail), Some(true));
    }

    #[test]
    fn transfer_facts_distinguish_outer_and_same_block_assignments() {
        let source = "proc transfers() [fs, error] -> Result[Unit] { var local: FsRoot? = null; local = fs.tempdir()?; var outer: FsRoot? = null; { outer = fs.tempdir()? }; return Ok() }\n";
        let program = Parser::parse_source_arena_only(SourceId::new(0), source).arena;
        let checked = Checker::check_arena_with_options(
            &program,
            source,
            super::super::CheckOptions {
                embedded_bodies: true,
                ..super::super::CheckOptions::default()
            },
        );
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let local = ResourceTransferSite::Assignment(assignment_stmt(&program, "local"));
        let outer = ResourceTransferSite::Assignment(assignment_stmt(&program, "outer"));
        assert_eq!(checked.resource_transfer(local), Some(false));
        assert_eq!(checked.resource_transfer(outer), Some(true));

        let compact = Checker::compact_declarations(&program, checked);
        assert_eq!(compact.bodies.resource_transfer(local), Some(false));
        assert_eq!(compact.bodies.resource_transfer(outer), Some(true));
    }

    #[test]
    fn run_assignment_to_an_outer_binding_publishes_and_compacts_its_transfer_fact() {
        let source = "proc inspect(repo: Path) [env, process, error] -> Result[Str] { var revision = \"\"; cd (repo) { revision = run.text /bin/pwd ? }; revision = revision.trim(); revision }\nproc transfer_stream() [process, error] -> Result[Unit] { var output: Any = null; { output = run.stream --text /bin/pwd ? }; return Ok() }\n";
        let program = Parser::parse_source_arena_only(SourceId::new(0), source).arena;
        let checked = Checker::check_arena_with_options(
            &program,
            source,
            super::super::CheckOptions {
                embedded_bodies: true,
                ..super::super::CheckOptions::default()
            },
        );
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);

        let assignment = assignment_stmt(&program, "revision");
        let site = ResourceTransferSite::Assignment(assignment);
        let declaration = (0..program.arena.stmt_tags.len())
            .map(StmtId::from_index)
            .find(|&stmt| match program.arena.stmt_kind(stmt) {
                ArenaStmtKind::Var { target, .. } => matches!(
                    program.arena.binding_target(target).kind,
                    ArenaBindingTargetKind::Name(found) if found.as_str() == "revision"
                ),
                _ => false,
            })
            .expect("revision declaration exists");
        let name = match program.arena.stmt_kind(declaration) {
            ArenaStmtKind::Var { target, .. } => match program.arena.binding_target(target).kind {
                ArenaBindingTargetKind::Name(name) => name,
                _ => unreachable!("revision declaration uses a name target"),
            },
            _ => unreachable!("revision declaration is a var"),
        };
        let assigned_binding = checked
            .resolved_bindings
            .at(program.arena.stmt_span(assignment), name);
        let declared_binding = checked
            .resolved_bindings
            .declaration_sites
            .get(&(program.arena.stmt_span(declaration), name))
            .copied();
        assert_eq!(assigned_binding, declared_binding);
        assert_eq!(checked.resource_transfer(site), Some(false));
        let run = match program.arena.stmt_kind(assignment) {
            ArenaStmtKind::Assign {
                value: ArenaExprOrRun::Run(run),
                ..
            } => run,
            _ => unreachable!("revision assignment uses a run form"),
        };
        let run_span = program.arena.span(program.arena.run_form(run).span);
        assert_eq!(checked.expr_types.get(&run_span), Some(&Type::Str));
        let stream = ResourceTransferSite::Assignment(assignment_stmt(&program, "output"));
        assert_eq!(checked.resource_transfer(stream), Some(true));

        let compact = Checker::compact_declarations(&program, checked);
        assert_eq!(compact.bodies.resource_transfer(site), Some(false));
        assert_eq!(compact.bodies.resource_transfer(stream), Some(true));
    }
}
