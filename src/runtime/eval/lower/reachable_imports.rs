use crate::sema::check::{BindingId, BindingKind, CompactBodyFacts, CompactDeclOutput};
use crate::sema::types::Type;
use crate::source::{SourceMap, Span};
use crate::symbol::Name;
use crate::syntax::arena::{
    ArenaCallArgKind, ArenaChild, ArenaCommand, ArenaExprKind, ArenaProgram, ArenaRecordFieldKind,
    ArenaStmtKind, ArenaTypeDefBody, ArenaUserModule, ExprId, FunctionDefId, StmtId, SugarView,
};
use rustc_hash::{FxHashMap, FxHashSet};

use super::CompactRootScope;

struct ImportFunction {
    module: usize,
    definition: FunctionDefId,
    statement: StmtId,
}

struct ImportModule {
    functions: FxHashMap<String, Vec<usize>>,
    exports: FxHashSet<Name>,
    linked_tags: Option<LinkedTags>,
    context: ImportContext,
}

struct LinkedTags {
    module_key: Name,
    variants: FxHashMap<Name, Option<(Name, usize)>>,
}

struct ImportContext {
    module: Option<usize>,
    aliases: FxHashMap<Name, usize>,
    alias_words: FxHashMap<String, usize>,
}

impl ImportContext {
    fn new(
        program: &ArenaProgram,
        module: Option<usize>,
        statements: impl Iterator<Item = StmtId>,
        module_index: &FxHashMap<&str, usize>,
    ) -> Self {
        let aliases = statement_aliases(program, statements, module_index);
        let alias_words = aliases.iter().map(|(alias, &module)| (alias.as_str().to_string(), module)).collect();
        Self { module, aliases, alias_words }
    }
}

pub(super) fn unreachable_import_functions(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    scope: &CompactRootScope<'_>,
    sources: &SourceMap,
) -> FxHashSet<FunctionDefId> {
    unreachable_import_functions_excluding(program, bodies, scope, sources, &FxHashSet::default(), &[]).0
}

/// The functions `scope` does not reach when it keeps every function of the
/// modules `whole`, and the modules of its linked set that escape as a value,
/// by key: only a copy of their functions can serve that use. Functions of
/// linked modules are never reached: another unit serves their calls, so
/// nothing they call is reached through them.
pub(super) fn unreachable_and_escaped(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    scope: &CompactRootScope<'_>,
    sources: &SourceMap,
    whole: &[&str],
) -> (FxHashSet<FunctionDefId>, FxHashSet<String>) {
    unreachable_import_functions_excluding(program, bodies, scope, sources, &FxHashSet::default(), whole)
}

fn unreachable_import_functions_excluding(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    scope: &CompactRootScope<'_>,
    sources: &SourceMap,
    excluded_root: &FxHashSet<FunctionDefId>,
    whole: &[&str],
) -> (FxHashSet<FunctionDefId>, FxHashSet<String>) {
    let user_modules = scope
        .modules
        .iter()
        .copied()
        .filter(|module| !module.internal)
        .collect::<Vec<_>>();
    if user_modules.is_empty() {
        return (FxHashSet::default(), FxHashSet::default());
    }
    let module_index = user_modules
        .iter()
        .enumerate()
        .map(|(index, module)| (module.key.as_str(), index))
        .collect::<FxHashMap<_, _>>();
    let mut functions = Vec::new();
    let mut modules = Vec::with_capacity(user_modules.len());
    for (module, user_module) in user_modules.iter().enumerate() {
        let mut by_name = FxHashMap::<String, Vec<usize>>::default();
        for statement in program.module_statements(user_module) {
            let Some(definition) = module_function_definition(program, statement) else { continue };
            if scope.test_only_functions.contains(&definition) { continue; }
            let name = program.arena.function_def(definition).name.as_str().to_string();
            if !name.bytes().all(is_word_byte) {
                return (FxHashSet::default(), (*scope.linked_modules).clone());
            }
            by_name.entry(name).or_default().push(functions.len());
            functions.push(ImportFunction { module, definition, statement });
        }
        let (exports, linked_tags) = module_exports(
            program, user_module, scope.linked_modules.contains(&user_module.key),
        );
        modules.push(ImportModule {
            functions: by_name,
            exports,
            linked_tags,
            context: ImportContext::new(program, Some(module), program.module_statements(user_module), &module_index),
        });
    }
    if functions.is_empty() {
        return (FxHashSet::default(), FxHashSet::default());
    }
    let root = ImportContext::new(program, None, program.arena.stmt_ids(scope.root_statements), &module_index);
    let typed_namespaces = program
        .arena
        .stmt_ids(scope.root_statements)
        .chain(user_modules.iter().flat_map(|module| program.module_statements(module)))
        .filter_map(|statement| typed_namespace_module(program, bodies, statement, &module_index))
        .collect::<Vec<_>>();

    let mut reach = Reach {
        program,
        bodies,
        sources,
        functions: &functions,
        modules: &modules,
        kept: vec![false; functions.len()],
        whole: vec![false; modules.len()],
        pending: Vec::new(),
        linked: user_modules.iter().map(|module| scope.linked_modules.contains(module.key.as_str())).collect(),
        escaped: FxHashSet::default(),
    };
    reach.keep_modules(typed_namespaces);
    let Some(whole) = whole.iter().map(|key| module_index.get(key).copied()).collect::<Option<Vec<_>>>() else {
        return (FxHashSet::default(), (*scope.linked_modules).clone());
    };
    reach.keep_modules(whole);
    for statement in program.arena.stmt_ids(scope.root_statements) {
        if module_function_definition(program, statement).is_none_or(|definition| !excluded_root.contains(&definition) && !scope.test_only_functions.contains(&definition)) {
            reach.visit(statement, &root);
        }
    }
    for (module, user_module) in user_modules.iter().enumerate() {
        if reach.linked[module] { continue; }
        for statement in program.module_statements(user_module) {
            if module_function_definition(program, statement).is_none() && statement_may_run_code(program, statement) {
                reach.visit(statement, &modules[module].context);
            }
        }
    }
    while let Some(function) = reach.pending.pop() {
        let function = &functions[function];
        reach.visit(function.statement, &modules[function.module].context);
    }
    let unreachable = functions
        .iter()
        .zip(&reach.kept)
        .filter(|(_, kept)| !**kept)
        .map(|(function, _)| function.definition)
        .collect();
    let escaped = reach.escaped.into_iter().map(|module| user_modules[module].key.clone()).collect();
    (unreachable, escaped)
}

pub(super) fn unreachable_for_entry(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    scope: &CompactRootScope<'_>,
    sources: &SourceMap,
    selected: Option<FunctionDefId>,
) -> FxHashSet<FunctionDefId> {
    let root = program.arena.stmt_ids(scope.root_statements).collect::<Vec<_>>();
    let mut functions = FxHashMap::<String, Vec<(FunctionDefId, StmtId)>>::default();
    let mut excluded = FxHashSet::default();
    let mut pending = Vec::new();
    for &statement in &root {
        if let Some(definition) = module_function_definition(program, statement) {
            excluded.insert(definition);
            if Some(definition) == selected {
                pending.push(statement);
                excluded.remove(&definition);
            }
            if !matches!(program.arena.stmt_kind(statement), ArenaStmtKind::CliMain(_)) {
                let name = program.arena.function_def(definition).name.as_str().to_string();
                if !name.bytes().all(is_word_byte) {
                    return FxHashSet::default();
                }
                functions.entry(name).or_default().push((definition, statement));
            }
        } else {
            pending.push(statement);
        }
    }
    while let Some(statement) = pending.pop() {
        let span = program.arena.stmt_span(statement);
        let Some(text) = sources.get(span.source_id).and_then(|source| source.text().get(span.start()..span.end())) else {
            return FxHashSet::default();
        };
        for word in text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_') {
            if let Some(candidates) = functions.get(word) {
                for &(definition, statement) in candidates {
                    if excluded.remove(&definition) { pending.push(statement); }
                }
            }
        }
    }
    let (imports, _) = unreachable_import_functions_excluding(program, bodies, scope, sources, &excluded, &[]);
    excluded.extend(imports);
    excluded
}

struct Reach<'a> {
    program: &'a ArenaProgram,
    bodies: &'a CompactBodyFacts,
    sources: &'a SourceMap,
    functions: &'a [ImportFunction],
    modules: &'a [ImportModule],
    kept: Vec<bool>,
    whole: Vec<bool>,
    pending: Vec<usize>,
    linked: Vec<bool>,
    escaped: FxHashSet<usize>,
}

impl Reach<'_> {
    fn visit(&mut self, statement: StmtId, context: &ImportContext) {
        self.keep_named_in(statement, context);
        let mut escapes = Vec::new();
        namespace_escapes(self.program, self.bodies, ArenaChild::Stmt(statement), &context.aliases, self.modules, &mut escapes);
        self.keep_modules(escapes);
    }

    fn keep_modules(&mut self, modules: Vec<usize>) {
        for module in modules {
            if self.linked[module] {
                self.escaped.insert(module);
                continue;
            }
            if std::mem::replace(&mut self.whole[module], true) {
                continue;
            }
            for (function, candidate) in self.functions.iter().enumerate() {
                if candidate.module == module {
                    self.keep(function);
                }
            }
        }
    }

    fn keep_named_in(&mut self, statement: StmtId, context: &ImportContext) {
        let span = self.program.arena.stmt_span(statement);
        let text = self
            .sources
            .get(span.source_id)
            .and_then(|source| source.text().get(span.start()..span.end()));
        let Some(text) = text else {
            for function in 0..self.functions.len() {
                self.keep(function);
            }
            return;
        };
        let bytes = text.as_bytes();
        let mut namespace = None;
        let mut after_word = None;
        let mut position = 0;
        while position < bytes.len() {
            let byte = bytes[position];
            if is_word_byte(byte) {
                let start = position;
                while position < bytes.len() && is_word_byte(bytes[position]) {
                    position += 1;
                }
                let word = &text[start..position];
                if let Some(module) = namespace.take() {
                    self.keep_word(module, word);
                }
                if let Some(module) = context.module {
                    self.keep_word(module, word);
                }
                after_word = context.alias_words.get(word).copied();
                continue;
            }
            position += 1;
            match byte {
                b'.' => namespace = after_word.take(),
                b'?' if bytes.get(position) == Some(&b'.') => {}
                b' ' | b'\t' | b'\r' | b'\n' => {}
                _ => {
                    namespace = None;
                    after_word = None;
                }
            }
        }
    }

    fn keep_word(&mut self, module: usize, word: &str) {
        if let Some(functions) = self.modules[module].functions.get(word) {
            for &function in functions {
                self.keep(function);
            }
        }
    }

    fn keep(&mut self, function: usize) {
        if self.linked[self.functions[function].module] {
            return;
        }
        if !std::mem::replace(&mut self.kept[function], true) {
            self.pending.push(function);
        }
    }
}

fn statement_may_run_code(program: &ArenaProgram, statement: StmtId) -> bool {
    match program.arena.stmt_kind(statement) {
        ArenaStmtKind::Export(inner) => statement_may_run_code(program, inner),
        ArenaStmtKind::Use(_) | ArenaStmtKind::Const { .. } | ArenaStmtKind::TypeDef(_) | ArenaStmtKind::ErrorDef(_) => false,
        _ => true,
    }
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub(super) fn module_function_definition(program: &ArenaProgram, statement: StmtId) -> Option<FunctionDefId> {
    match program.arena.stmt_kind(statement) {
        ArenaStmtKind::Export(inner) => module_function_definition(program, inner),
        ArenaStmtKind::PureDef(definition)
        | ArenaStmtKind::ProcDef(definition)
        | ArenaStmtKind::StreamDef(definition)
        | ArenaStmtKind::CliMain(definition) => Some(definition),
        _ => None,
    }
}

fn typed_namespace_module(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    statement: StmtId,
    module_index: &FxHashMap<&str, usize>,
) -> Option<usize> {
    let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement) else { return None };
    let module = *module_index.get(program.arena.use_stmt(use_id).resolved.as_deref()?)?;
    let namespace = super::compact_use_import_namespace(program, use_id)?;
    let bindings = &bodies.resolved_bindings;
    let binding = bindings.declaration_sites.get(&(program.arena.stmt_span(statement), namespace))?;
    if !matches!(bindings.declarations.get(binding)?.kind, BindingKind::Module(_)) {
        return None;
    }
    bodies
        .binding_reads
        .expressions_reading(*binding)
        .iter()
        .any(|(_, expression)| matches!(bodies.expr_types.get(expression), Some(Type::Module(_))))
        .then_some(module)
}

fn statement_aliases(
    program: &ArenaProgram,
    statements: impl Iterator<Item = StmtId>,
    module_index: &FxHashMap<&str, usize>,
) -> FxHashMap<Name, usize> {
    let mut aliases = FxHashMap::default();
    for statement in statements {
        let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement) else { continue };
        let Some(key) = program.arena.use_stmt(use_id).resolved.as_deref() else { continue };
        let Some(&module) = module_index.get(key) else { continue };
        if let Some(namespace) = super::compact_use_import_namespace(program, use_id) {
            aliases.insert(namespace, module);
        }
    }
    aliases
}

fn module_exports(
    program: &ArenaProgram,
    module: &ArenaUserModule,
    linking: bool,
) -> (FxHashSet<Name>, Option<LinkedTags>) {
    let mut exports = FxHashSet::default();
    let mut linked_tags = linking.then(|| LinkedTags {
        module_key: Name::intern(&module.key),
        variants: FxHashMap::default(),
    });
    for statement in program.module_statements(module) {
        let ArenaStmtKind::Export(inner) = program.arena.stmt_kind(statement) else { continue };
        match program.arena.stmt_kind(inner) {
            ArenaStmtKind::Let { target, .. }
            | ArenaStmtKind::Const { target, .. }
            | ArenaStmtKind::Var { target, .. } => {
                if let crate::syntax::arena::ArenaBindingTargetKind::Name(name) = program.arena.binding_target(target).kind {
                    exports.insert(name);
                }
            }
            ArenaStmtKind::PureDef(definition)
            | ArenaStmtKind::ProcDef(definition)
            | ArenaStmtKind::StreamDef(definition)
            | ArenaStmtKind::CliMain(definition) => {
                exports.insert(program.arena.function_def(definition).name);
            }
            ArenaStmtKind::TypeDef(definition) => {
                let definition = program.arena.type_def(definition);
                exports.insert(definition.name);
                if let Some(tags) = &mut linked_tags
                    && definition.type_parameters.is_empty()
                    && let ArenaTypeDefBody::TagUnion(variants) = definition.body
                {
                    let nominal = crate::sema::wire_enums::nominal_enum_name(
                        Some(module.name), definition.name,
                    );
                    for variant in program.arena.tag_variants(variants) {
                        tags.variants.entry(variant.name).and_modify(|existing| *existing = None)
                            .or_insert(Some((nominal, variant.fields.len())));
                    }
                }
            }
            ArenaStmtKind::ErrorDef(definition) => {
                exports.insert(program.arena.error_def(definition).name);
            }
            ArenaStmtKind::Use(_)
            | ArenaStmtKind::Export(_)
            | ArenaStmtKind::Assign { .. }
            | ArenaStmtKind::SignalHook(_)
            | ArenaStmtKind::Return(_)
            | ArenaStmtKind::Yield(_)
            | ArenaStmtKind::YieldDelegate(_)
            | ArenaStmtKind::Defer(..)
            | ArenaStmtKind::If { .. }
            | ArenaStmtKind::While { .. }
            | ArenaStmtKind::For { .. }
            | ArenaStmtKind::Loop { .. }
            | ArenaStmtKind::Guard { .. }
            | ArenaStmtKind::Sugar { .. }
            | ArenaStmtKind::Assert { .. }
            | ArenaStmtKind::Break { .. }
            | ArenaStmtKind::Continue
            | ArenaStmtKind::Exit(_)
            | ArenaStmtKind::Match { .. }
            | ArenaStmtKind::Command(_)
            | ArenaStmtKind::TailBareIdent(_)
            | ArenaStmtKind::Expr(_) => {}
        }
    }
    (exports, linked_tags)
}

/// The ordinary tag lowering uses the checked constructor, not a module
/// value. Match only a checked occurrence of that exact declaration.
fn is_linked_tag_qualification(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    aliases: &FxHashMap<Name, usize>,
    modules: &[ImportModule],
    expression: ExprId,
    field: ExprId,
    arity: usize,
) -> bool {
    let arena = &program.arena;
    let ArenaExprKind::Field { base, name } = arena.expr_kind(field) else { return false };
    let ArenaExprKind::Ident(alias) = arena.expr_kind(base) else { return false };
    // Environment fields have special lowering ahead of ordinary tags.
    if alias == "env" { return false; }
    let Some(&module) = aliases.get(&alias) else { return false };
    let module = &modules[module];
    if module.exports.contains(&name) { return false; }
    let Some(tags) = &module.linked_tags else { return false };
    let Some(Some((nominal, declared_arity))) = tags.variants.get(&name) else { return false };
    if *declared_arity != arity || bodies.expr_types.get(&expression) != Some(&Type::Tag(*nominal)) {
        return false;
    }
    let bindings = &bodies.resolved_bindings;
    let Some(binding) = bindings.expressions.get(&base)
        .and_then(|binding| bindings.declarations.get(binding))
    else { return false };
    binding.global && binding.name == alias && binding.kind == BindingKind::Module(tags.module_key)
}

fn namespace_escapes(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    root: ArenaChild,
    aliases: &FxHashMap<Name, usize>,
    modules: &[ImportModule],
    escapes: &mut Vec<usize>,
) {
    let arena = &program.arena;
    let mut stack = vec![root];
    while let Some(child) = stack.pop() {
        let mut push = |child| stack.push(child);
        match child {
            ArenaChild::Stmt(statement) => {
                match arena.stmt_kind(statement) {
                    ArenaStmtKind::TailBareIdent(name) => escapes.extend(aliases.get(&name)),
                    ArenaStmtKind::Command(command) => {
                        if let ArenaCommand::Proc { name, .. } = &arena.command_stmt(command).command {
                            escapes.extend(aliases.get(name));
                        }
                    }
                    ArenaStmtKind::Sugar { .. } => arena.for_each_stmt_child(statement, SugarView::Source, &mut push),
                    _ => {}
                }
                arena.for_each_stmt_child(statement, SugarView::Core, push);
            }
            ArenaChild::Expr(expression) => match arena.expr_kind(expression) {
                ArenaExprKind::Call { callee, args }
                    if is_linked_tag_qualification(
                        program, bodies, aliases, modules, expression, callee, arena.call_args(args).len(),
                    ) && arena.call_args(args).iter().all(|arg| matches!(&arg.kind, ArenaCallArgKind::Positional(_))) =>
                {
                    // The qualification is static; its argument expressions
                    // still contribute every real namespace use.
                    for arg in arena.call_args(args) {
                        if let ArenaCallArgKind::Positional(value) = &arg.kind {
                            push(ArenaChild::Expr(*value));
                        }
                    }
                }
                ArenaExprKind::Field { .. }
                    if is_linked_tag_qualification(program, bodies, aliases, modules, expression, expression, 0) => {}
                ArenaExprKind::Field { base, name } | ArenaExprKind::NullSafeField { base, name }
                    if let ArenaExprKind::Ident(namespace) = arena.expr_kind(base)
                        && let Some(&module) = aliases.get(&namespace) =>
                {
                    if !modules[module].exports.contains(&name) {
                        escapes.push(module);
                    }
                }
                ArenaExprKind::Ident(name) => escapes.extend(aliases.get(&name)),
                ArenaExprKind::Record(fields) => {
                    for field in arena.record_fields(fields) {
                        if let ArenaRecordFieldKind::Shorthand { name, .. } = field.kind {
                            escapes.extend(aliases.get(&name));
                        }
                    }
                    arena.for_each_expr_child(expression, push);
                }
                _ => arena.for_each_expr_child(expression, push),
            },
            ArenaChild::Block(block) => arena.for_each_block_child(block, push),
            ArenaChild::Pattern(pattern) => arena.for_each_pattern_child(pattern, push),
            ArenaChild::BindingTarget(target) => arena.for_each_binding_target_child(target, push),
            ArenaChild::AssignTarget(target) => arena.for_each_assign_target_child(target, push),
            ArenaChild::TypeExpr(ty) => arena.for_each_type_expr_child(ty, push),
        }
    }
}

/// The modules whose bindings no function reaches as a value: every read of
/// a binding to one is the base of a qualified function call or record
/// constructor the checker resolves without the module value, so functions
/// need no capture of it. A binding read anywhere else keeps its module's
/// key out of the set, since skipping the binding stops lowering there.
pub(super) fn unbound_modules(
    program: &ArenaProgram,
    bodies: &CompactBodyFacts,
    declarations: &CompactDeclOutput,
    scope: &CompactRootScope<'_>,
) -> FxHashSet<String> {
    let arena = &program.arena;
    let bindings = &bodies.resolved_bindings;
    let module_names = program.modules.iter()
        .map(|module| (module.key.as_str(), module.name))
        .collect::<FxHashMap<_, _>>();
    let module_binding = |expression: ExprId| -> Option<BindingId> {
        let binding = *bindings.expressions.get(&expression)?;
        let declaration = bindings.declarations.get(&binding)?;
        (declaration.global && matches!(declaration.kind, BindingKind::Module(_))).then_some(binding)
    };
    let mut safe_expressions = FxHashSet::<ExprId>::default();
    let mut safe_spans = FxHashMap::<Span, BindingId>::default();
    let mut pending = Vec::new();
    for statement in arena.stmt_ids(scope.root_statements)
        .chain(scope.modules.iter().flat_map(|module| program.module_statements(module)))
    {
        pending.push(ArenaChild::Stmt(statement));
    }
    let mut visited = FxHashSet::default();
    while let Some(child) = pending.pop() {
        if !visited.insert(child) { continue; }
        let mut push = |child| pending.push(child);
        match child {
            ArenaChild::Stmt(statement) => {
                if matches!(arena.stmt_kind(statement), ArenaStmtKind::Sugar { .. }) {
                    arena.for_each_stmt_child(statement, SugarView::Source, &mut push);
                }
                arena.for_each_stmt_child(statement, SugarView::Core, push);
            }
            ArenaChild::Expr(expression) => {
                if let ArenaExprKind::Call { callee, .. } = arena.expr_kind(expression)
                    && let ArenaExprKind::Field { base, .. } = arena.expr_kind(callee)
                    && matches!(arena.expr_kind(base), ArenaExprKind::Ident(_))
                    && let Some(binding) = module_binding(base)
                    && let Some(declaration) = bindings.declarations.get(&binding)
                    && let BindingKind::Module(key) = &declaration.kind
                {
                    let resolves_statically = !declarations.static_callable_aliases.contains_key(&arena.expr_span(callee))
                        && !bodies.typed_callable_calls.contains_key(&expression)
                        && !bodies.scheme_callable_calls.contains_key(&crate::sema::schemes::InstantiationSite::call(expression))
                        && !bodies.error_constructors.contains_key(&expression);
                    let qualified_call = bodies.selected_function_calls.get(&expression)
                        .is_some_and(|target| module_names.get(key.as_str().as_ref() as &str).is_some_and(|name| target.namespace == Some(*name)));
                    let record_construction = bodies.resolved_type_expressions.instantiations.contains_key(&expression)
                        && bodies.record_constructor_fields.contains_key(&expression)
                        && bodies.expr_types.get(&expression).is_some_and(|ty| matches!(ty.unvalidated(), Type::Record(_)));
                    if resolves_statically && (qualified_call || record_construction) {
                        safe_expressions.insert(base);
                        safe_spans.insert(arena.expr_span(base), binding);
                    }
                }
                arena.for_each_expr_child(expression, push);
            }
            ArenaChild::Block(block) => arena.for_each_block_child(block, push),
            ArenaChild::Pattern(pattern) => arena.for_each_pattern_child(pattern, push),
            ArenaChild::BindingTarget(target) => arena.for_each_binding_target_child(target, push),
            ArenaChild::AssignTarget(target) => arena.for_each_assign_target_child(target, push),
            ArenaChild::TypeExpr(ty) => arena.for_each_type_expr_child(ty, push),
        }
    }
    let module_bindings = bindings.declarations.iter()
        .filter_map(|(&id, declaration)| {
            (declaration.global && matches!(declaration.kind, BindingKind::Module(_))).then_some((id, declaration))
        })
        .collect::<Vec<_>>();
    let mut candidates = FxHashSet::default();
    for &(_, declaration) in &module_bindings {
        let BindingKind::Module(key) = &declaration.kind else { unreachable!() };
        if module_names.contains_key(key.as_str().as_ref() as &str) { candidates.insert(key.as_str().to_string()); }
    }
    let mut unsafe_keys = FxHashSet::default();
    let module_key = |binding: BindingId| -> Option<String> {
        let declaration = bindings.declarations.get(&binding)?;
        if !declaration.global { return None; }
        match declaration.kind {
            BindingKind::Module(key) => Some(key.as_str().to_string()),
            _ => None,
        }
    };
    let mut mark = |binding: BindingId| {
        if let Some(key) = module_key(binding) { unsafe_keys.insert(key); }
    };
    for (&expression, &binding) in &bindings.expressions {
        if safe_spans.get(&arena.expr_span(expression)) != Some(&binding) || !safe_expressions.contains(&expression) {
            mark(binding);
        }
    }
    for (&(span, _), &binding) in &bindings.value_sites {
        if safe_spans.get(&span) != Some(&binding) { mark(binding); }
    }
    for &binding in bindings.tails.values() {
        mark(binding);
    }
    for &binding in bodies.module_tail_types.keys() {
        mark(binding);
    }
    candidates.retain(|key| !unsafe_keys.contains(key));
    candidates
}
