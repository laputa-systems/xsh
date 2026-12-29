//! Writes the parse trees of the spec case files as Lean modules.
//!
//! The case files in `formal/tests/spec/` are XSH programs. This test parses
//! each one with the production parser and writes the tree of each top-level
//! statement in the `Xsh.Syntax.Core` form, so that Lean evaluates exactly the
//! trees the Rust parser builds. It stands in for a Lean parser that builds
//! trees, which does not exist yet.
//!
//! Each case file gets its own module, `Trees/<File>.lean`, with its own name
//! table, and `Trees.lean` lists them; lanes that add case files only touch
//! their own module and one line of the list. The exporter's own sample,
//! `formal/tests/spec-trees/sample.xsh`, has one statement of each form and
//! goes to `Sample.lean`, outside the list, so Lean still checks its trees.
//!
//! The arena keeps some forms that Core does not represent (formatted
//! strings, run forms in value positions, codec schemas and others). The
//! export panics on them, naming the form, the file and the line, because a
//! case that Lean cannot see as written is not a case of the spec.

use crate::source::{SourceId, Span};
use crate::symbol::Name;
use crate::syntax::arena::{
    ArenaBindingTargetKind, ArenaCallArgKind, ArenaCommand, ArenaCommandArg, ArenaCommandArgKind,
    ArenaCompQualifier, ArenaEnvAssignmentValue, ArenaExprKind, ArenaExprOrRun, ArenaIntBound,
    ArenaModuleContractEntryKind, ArenaParam, ArenaPatternKind, ArenaPipeStageKind,
    ArenaProgramBuilder, ArenaRange, ArenaRecordFieldKind, ArenaRedirectionTarget,
    ArenaRunTailOperand, ArenaSpawnTarget, ArenaStmtKind, ArenaStreamStage, ArenaTypeDefBody,
    ArenaTypeExprTag, ArenaWordPart, AssignTargetId, AstArena, BindingTargetId, BlockId,
    ContextScopeKind, DeferTrigger, ExprId, PatternId, RetrySchedule, StmtId, SugarForm,
    TypeExprId, UnknownFields,
};
use crate::syntax::grammar::RunOption;
use crate::syntax::node::{
    AssignOp, BinaryOp, CoreCommand, Effect, RedirectionKind, RunKind, StreamStageKind, UnaryOp,
};
use crate::syntax::parser::Parser;
use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The directory of the case files, relative to the repository root.
const CASE_DIR: &str = "formal/tests/spec";
/// The generated index module, relative to the repository root.
const INDEX: &str = "formal/Xsh/Conformance/Spec/Trees.lean";
/// The directory of the generated per-file modules.
const MODULE_DIR: &str = "formal/Xsh/Conformance/Spec/Trees";
/// The exporter's own sample, which uses forms the spec machine does not run
/// yet; its module is not one of the case files.
const SAMPLE: &str = "formal/tests/spec-trees/sample.xsh";
/// The generated module of `SAMPLE`.
const SAMPLE_MODULE: &str = "formal/Xsh/Conformance/Spec/Sample.lean";
/// The command that writes `INDEX`, `MODULE_DIR` and `SAMPLE_MODULE`.
const COMMAND: &str =
    "cargo test -p xsh --lib syntax::spec_trees::write_spec_trees -- --ignored --exact";

/// Marks a name in rendered text until the sorted name table gives its index.
/// No XSH name holds these control characters.
const NAME_OPEN: char = '\u{1}';
const NAME_CLOSE: char = '\u{2}';

fn path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

/// The Lean module name of a case file stem: `foo_bar` is `FooBar`. Stems are
/// lower-case words joined by `_`, so distinct stems give distinct modules.
fn module_name(stem: &str) -> String {
    assert!(
        !stem.is_empty()
            && stem.starts_with(|c: char| c.is_ascii_lowercase())
            && stem
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && !stem.contains("__")
            && !stem.ends_with('_'),
        "{CASE_DIR}/{stem}.xsh: a case file stem is lower-case words joined by `_`"
    );
    stem.split('_')
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().expect("nonempty word").to_ascii_uppercase();
            std::iter::once(first).chain(chars).collect::<String>()
        })
        .collect()
}

/// Every generated file, relative to the repository root, with its text, from
/// the case files as they are now: the index first, then one module per case
/// file in stem order, then the sample's module.
fn spec_trees_modules() -> Vec<(String, String)> {
    let mut cases = std::fs::read_dir(path(CASE_DIR))
        .unwrap_or_else(|error| panic!("cannot read {CASE_DIR}: {error}"))
        .map(|entry| entry.expect("case directory entry").path())
        .filter(|file| file.extension().is_some_and(|extension| extension == "xsh"))
        .collect::<Vec<_>>();
    cases.sort();
    let mut modules = Vec::new();
    let mut stems = Vec::new();
    for case in &cases {
        let stem = case
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("case file stem is UTF-8")
            .to_owned();
        let source = std::fs::read_to_string(case)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", case.display()));
        let relative = format!("{CASE_DIR}/{stem}.xsh");
        let mut names = Names::default();
        let entries = export_file(&relative, &source, &mut names);
        let module = module_name(&stem);
        modules.push((
            format!("{MODULE_DIR}/{module}.lean"),
            render_file(
                &relative,
                &stem,
                &format!("Xsh.Conformance.Spec.Trees.{module}"),
                &names,
                &entries,
            ),
        ));
        stems.push((stem, module));
    }
    let mut out = vec![(INDEX.to_owned(), render_index(&stems))];
    out.extend(modules);
    let source = std::fs::read_to_string(path(SAMPLE))
        .unwrap_or_else(|error| panic!("cannot read {SAMPLE}: {error}"));
    let mut names = Names::default();
    let entries = export_file(SAMPLE, &source, &mut names);
    out.push((
        SAMPLE_MODULE.to_owned(),
        render_file(
            SAMPLE,
            "sample",
            "Xsh.Conformance.Spec.Sample",
            &names,
            &entries,
        ),
    ));
    out
}

/// The rendered entries of one case file: each top-level statement's source
/// text and its tree, with names still marked.
fn export_file(file: &str, source: &str, names: &mut Names) -> Vec<(String, String)> {
    // The front end parses a script file into a fresh builder, as
    // `loader.rs` does for the entry source.
    let source_id = SourceId::new(0);
    let mut builder = ArenaProgramBuilder::with_token_capacity(source.len() / 4 + 1);
    let parsed = Parser::parse_source_into_arena_builder(source_id, source, &mut builder);
    assert!(
        parsed.diagnostics.is_empty(),
        "{file} does not parse: {:?}",
        parsed.diagnostics
    );
    let symbols = builder.symbol_owner().clone();
    let program = builder.finish_with_statements(parsed.statements);
    // Dynamic names are spelled through the symbol owner that interned them.
    symbols.with_current(|| {
        let mut exporter = Exporter {
            arena: &program.arena,
            source,
            file,
            names,
            rendered: FxHashSet::default(),
            hole: None,
        };
        program
            .arena
            .stmt_ids(program.statements)
            .map(|id| {
                let span = program.arena.stmt_span(id);
                // A statement's span takes in the newline that ends it.
                let text = source[span.start()..span.end()].trim_end().to_owned();
                (text, exporter.statement(id).text)
            })
            .collect()
    })
}

/// The module `namespace` of the case file `file`: its name table and its
/// statements in order.
fn render_file(
    file: &str,
    stem: &str,
    namespace: &str,
    names: &Names,
    entries: &[(String, String)],
) -> String {
    let mut sorted = names.spellings.clone();
    sorted.sort();
    let index = sorted
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index))
        .collect::<FxHashMap<_, _>>();
    let mut out = String::new();
    let _ = writeln!(out, "-- Generated from {file} by");
    let _ = writeln!(out, "-- `{COMMAND}`; do not edit.");
    let _ = write!(
        out,
        "import Xsh.Conformance.Spec.Case\n\nnamespace {namespace}\n\n\
         open Xsh.Syntax\nopen Xsh.Conformance.Spec.Case\n\n"
    );
    out.push_str("/-- The spelling of name `i` is `names[i]!`. -/\ndef names : Array String := #[");
    for (position, name) in sorted.iter().enumerate() {
        if position > 0 {
            out.push_str(", ");
        }
        out.push_str(&lean_string(name));
    }
    out.push_str("]\n\n");
    // Long lists and deep trees exceed the default recursion depth.
    out.push_str("set_option maxRecDepth 100000 in\n");
    out.push_str("/-- The top-level statements of the case file, in order. -/\n");
    out.push_str("def entries : List Entry := [");
    for (entry_index, (text, tree)) in entries.iter().enumerate() {
        out.push_str(if entry_index > 0 { ",\n" } else { "\n" });
        let tree = resolve_names(tree, &names.spellings, &index);
        let _ = write!(out, "  ⟨{}, {tree}⟩", lean_string(text));
    }
    out.push_str("]\n\n");
    let _ = writeln!(
        out,
        "def file : CaseFile := ⟨{}, names, entries⟩\n",
        lean_string(stem)
    );
    let _ = writeln!(out, "end {namespace}");
    out
}

/// The index module: every case file's module, in stem order.
fn render_index(stems: &[(String, String)]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "-- Generated from {CASE_DIR}/*.xsh by");
    let _ = writeln!(out, "-- `{COMMAND}`; do not edit.");
    out.push_str("import Xsh.Conformance.Spec.Case\n");
    for (_, module) in stems {
        let _ = writeln!(out, "import Xsh.Conformance.Spec.Trees.{module}");
    }
    out.push_str("\nnamespace Xsh.Conformance.Spec.Trees\n\nopen Xsh.Conformance.Spec.Case\n\n");
    out.push_str("/-- Each case file, in stem order. -/\ndef files : List CaseFile := [");
    for (position, (_, module)) in stems.iter().enumerate() {
        out.push_str(if position > 0 { ",\n" } else { "\n" });
        let _ = write!(out, "  Trees.{module}.file");
    }
    out.push_str("]\n\nend Xsh.Conformance.Spec.Trees\n");
    out
}

/// Replaces each name marker with the name's index in the sorted table.
fn resolve_names(text: &str, spellings: &[String], index: &FxHashMap<&str, usize>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(NAME_OPEN) {
        out.push_str(&rest[..open]);
        let after = &rest[open + NAME_OPEN.len_utf8()..];
        let close = after.find(NAME_CLOSE).expect("name marker is closed");
        let pending: usize = after[..close].parse().expect("name marker holds a number");
        let _ = write!(out, "{}", index[spellings[pending].as_str()]);
        rest = &after[close + NAME_CLOSE.len_utf8()..];
    }
    out.push_str(rest);
    out
}

/// A Lean string literal with exactly the characters of `text`.
fn lean_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            // Lean reads `\uHHHH` as the character with that code; other
            // control characters would not survive the source file.
            character if character.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(character));
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

/// Every name the trees use, in first-use order.
#[derive(Default)]
struct Names {
    spellings: Vec<String>,
    pending: FxHashMap<String, usize>,
}

impl Names {
    fn marker(&mut self, spelling: &str) -> String {
        let next = self.spellings.len();
        let pending = *self.pending.entry(spelling.to_owned()).or_insert(next);
        if pending == next {
            self.spellings.push(spelling.to_owned());
        }
        format!("{NAME_OPEN}{pending}{NAME_CLOSE}")
    }
}

/// A rendered Lean term. An atomic term needs no parentheses as an argument.
#[derive(Clone)]
struct Term {
    text: String,
    atomic: bool,
}

impl Term {
    fn argument(&self) -> String {
        if self.atomic {
            self.text.clone()
        } else {
            format!("({})", self.text)
        }
    }
}

fn atom(text: impl Into<String>) -> Term {
    Term {
        text: text.into(),
        atomic: true,
    }
}

fn app(head: &str, arguments: impl IntoIterator<Item = Term>) -> Term {
    let mut text = head.to_owned();
    let mut atomic = true;
    for argument in arguments {
        text.push(' ');
        text.push_str(&argument.argument());
        atomic = false;
    }
    Term { text, atomic }
}

fn list(items: impl IntoIterator<Item = Term>) -> Term {
    let items = items.into_iter().map(|item| item.text).collect::<Vec<_>>();
    atom(format!("[{}]", items.join(", ")))
}

fn tuple(items: impl IntoIterator<Item = Term>) -> Term {
    let items = items.into_iter().map(|item| item.text).collect::<Vec<_>>();
    atom(format!("({})", items.join(", ")))
}

fn option(value: Option<Term>) -> Term {
    match value {
        Some(value) => app("some", [value]),
        None => atom("none"),
    }
}

fn boolean(value: bool) -> Term {
    atom(if value { "true" } else { "false" })
}

fn string(text: &str) -> Term {
    atom(lean_string(text))
}

struct Exporter<'a> {
    arena: &'a AstArena,
    source: &'a str,
    /// The case file, relative to the repository root.
    file: &'a str,
    names: &'a mut Names,
    /// The expressions already rendered. The arena shares an operand between
    /// two parents in a comparison chain; Core has no shared operand, and
    /// writing it twice would evaluate it twice.
    rendered: FxHashSet<ExprId>,
    /// The hole of the value pipeline call being rendered.
    hole: Option<ExprId>,
}

impl Exporter<'_> {
    fn unsupported(&self, span: Span, form: &str) -> ! {
        let line = self.source[..span.start().min(self.source.len())]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1;
        panic!(
            "{}:{line}: Xsh.Syntax.Core cannot represent {form}",
            self.file
        );
    }

    fn name(&mut self, name: Name) -> Term {
        let spelling = name.as_str();
        app("n", [atom(self.names.marker(spelling.as_str()))])
    }

    /// A name that `_` discards: Core writes the discard as `none`.
    fn optional_name(&mut self, name: Name) -> Term {
        if name.as_str() == "_" {
            atom("none")
        } else {
            option(Some(self.name(name)))
        }
    }

    fn names(&mut self, range: ArenaRange) -> Term {
        let names = self.arena.names(range).collect::<Vec<_>>();
        list(names.into_iter().map(|name| self.name(name)))
    }

    fn effects(&self, range: ArenaRange) -> Term {
        list(self.arena.effects(range).map(|effect| {
            atom(match effect {
                Effect::Fs => ".fs",
                Effect::Net => ".net",
                Effect::Process => ".process",
                Effect::Env => ".env",
                Effect::Time => ".time",
                Effect::Error => ".error",
                Effect::Io => ".io",
            })
        }))
    }

    // Statements.

    fn statement(&mut self, id: StmtId) -> Term {
        let span = self.arena.stmt_span(id);
        match self.arena.stmt_kind(id) {
            ArenaStmtKind::Use(use_id) => {
                let use_stmt = self.arena.use_stmt(use_id).clone();
                let path = self.names(use_stmt.path);
                let alias = use_stmt.alias.map(|alias| self.name(alias));
                app(".use", [path, option(alias)])
            }
            ArenaStmtKind::Export(inner) => app(".export", [self.statement(inner)]),
            ArenaStmtKind::TypeDef(def) => self.type_def(self.arena.type_def(def).clone()),
            ArenaStmtKind::ErrorDef(def) => {
                let def = self.arena.error_def(def).clone();
                let name = self.name(def.name);
                let variants = self.arena.error_variants(def.variants).to_vec();
                let variants = variants
                    .into_iter()
                    .map(|variant| {
                        let variant_name = self.name(variant.name);
                        let fields = self.arena.error_fields(variant.fields).to_vec();
                        let fields = fields
                            .into_iter()
                            .map(|field| tuple([self.name(field.name), self.type_expr(field.ty)]))
                            .collect::<Vec<_>>();
                        let facets = self.names(variant.facets);
                        app(".mk", [variant_name, list(fields), facets])
                    })
                    .collect::<Vec<_>>();
                app(".errorDef", [name, list(variants)])
            }
            ArenaStmtKind::Const {
                target,
                ty,
                initializer,
            } => self.binding(".const", target, ty, initializer, span),
            ArenaStmtKind::Let {
                target,
                ty,
                initializer,
            } => self.binding(".letBinding", target, ty, initializer, span),
            ArenaStmtKind::Var {
                target,
                ty,
                initializer,
            } => self.binding(".var", target, ty, initializer, span),
            ArenaStmtKind::Assign { target, op, value } => {
                let target = self.assign_target(target);
                let op = atom(match op {
                    AssignOp::Set => ".set",
                    AssignOp::Add => ".add",
                    AssignOp::Sub => ".sub",
                    AssignOp::Mul => ".mul",
                    AssignOp::Div => ".div",
                    AssignOp::Rem => ".rem",
                });
                let value = self.expr_or_run(value, span);
                app(".assign", [target, op, value])
            }
            ArenaStmtKind::ProcDef(def) => self.function_def(".proc", def),
            ArenaStmtKind::CliMain(def) => self.function_def(".cliMain", def),
            ArenaStmtKind::PureDef(def) => self.function_def(".pure", def),
            ArenaStmtKind::StreamDef(def) => self.function_def(".stream", def),
            ArenaStmtKind::SignalHook(hook) => {
                let hook = self.arena.signal_hook(hook).clone();
                let signal = self.name(hook.signal);
                let pre_cancel = option(hook.options.pre_cancel.as_deref().map(string));
                let effects = self.effects(hook.effects);
                let body = self.block(hook.body);
                app(".signalHook", [signal, pre_cancel, effects, body])
            }
            ArenaStmtKind::Return(value) => {
                let value = value.map(|value| self.expr_or_run(value, span));
                app(".returnValue", [option(value)])
            }
            ArenaStmtKind::Yield(value) => app(".yield", [self.expr_or_run(value, span)]),
            ArenaStmtKind::YieldDelegate(value) => app(".yieldDelegate", [self.expr(value)]),
            ArenaStmtKind::Defer(action, trigger) => {
                let kind = atom(match trigger {
                    DeferTrigger::Exit => ".exit",
                    DeferTrigger::Error => ".error",
                });
                app(".defer", [kind, self.expr_or_run(action, span)])
            }
            ArenaStmtKind::If {
                branches,
                else_block,
            } => {
                let branches = self.arena.if_branches(branches).to_vec();
                let branches = branches
                    .into_iter()
                    .map(|branch| tuple([self.expr(branch.condition), self.block(branch.block)]))
                    .collect::<Vec<_>>();
                let otherwise = else_block.map(|block| self.block(block));
                app(".ifStmt", [list(branches), option(otherwise)])
            }
            ArenaStmtKind::While { condition, block } => {
                app(".whileStmt", [self.expr(condition), self.block(block)])
            }
            ArenaStmtKind::For {
                target,
                iter,
                block,
            } => {
                let target = self.binding_target(target);
                app(".forStmt", [target, self.expr(iter), self.block(block)])
            }
            ArenaStmtKind::Loop { block } => app(".loopStmt", [self.block(block)]),
            ArenaStmtKind::Guard {
                target,
                ty,
                initializer,
                else_block,
            } => {
                let target = self.binding_target(target);
                let annotation = option(ty.map(|ty| self.type_expr(ty)));
                let initializer = self.expr_or_run(initializer, span);
                let params = self
                    .arena
                    .block_params(self.arena.block(else_block).params)
                    .to_vec();
                let otherwise = self.block_statements(else_block);
                match params.as_slice() {
                    [] => app(".guardStmt", [target, annotation, initializer, otherwise]),
                    // The `Result` form names the error in its else block.
                    [failure] => {
                        let failure = self.name(failure.name);
                        app(
                            ".guardHandled",
                            [target, annotation, initializer, failure, otherwise],
                        )
                    }
                    _ => self.unsupported(span, "a guard else block with several parameters"),
                }
            }
            ArenaStmtKind::Sugar {
                form, expansion, ..
            } => {
                let form = atom(match form {
                    SugarForm::When => ".whenForm",
                    SugarForm::Unless => ".unlessForm",
                    SugarForm::Guard => ".guardForm",
                    SugarForm::Fail => ".failForm",
                    SugarForm::Atomically => ".atomically",
                    SugarForm::ForIndex => ".forIndex",
                    SugarForm::WaitUntil => ".waitUntil",
                });
                // Core keeps only the expansion, which is all that checking,
                // lowering and execution read.
                app(".sugar", [form, self.statement(expansion)])
            }
            ArenaStmtKind::Assert { condition, message } => {
                let condition = self.expr(condition);
                let message = message.map(|message| self.expr(message));
                app(".assert", [condition, option(message)])
            }
            ArenaStmtKind::Break { value } => {
                let value = value.map(|value| self.expr(value));
                app(".breakStmt", [option(value)])
            }
            ArenaStmtKind::Continue => atom(".continueStmt"),
            ArenaStmtKind::Exit(status) => app(".exit", [self.expr(status)]),
            ArenaStmtKind::Match { value, arms } => {
                let subject = self.expr(value);
                let arms = self.arena.match_arms(arms).to_vec();
                let arms = arms
                    .into_iter()
                    .map(|arm| {
                        // An `else` arm is a wildcard with no guard; its
                        // spelling matters only to tools that print source.
                        let pattern = self.pattern(arm.pattern);
                        let guard = arm.guard.map(|guard| self.expr(guard));
                        let body = self.block(arm.block);
                        tuple([pattern, option(guard), body])
                    })
                    .collect::<Vec<_>>();
                app(".matchStmt", [subject, list(arms)])
            }
            ArenaStmtKind::Command(command) => {
                let command = self.arena.command_stmt(command).clone();
                let rendered = match &command.command {
                    ArenaCommand::Proc { name, args } => {
                        let name = self.name(*name);
                        app(".proc", [name, self.command_args(*args)])
                    }
                    ArenaCommand::Core { name, args } => {
                        let name = atom(match name {
                            CoreCommand::Print => ".print",
                            CoreCommand::Eprint => ".eprint",
                        });
                        app(".core", [name, self.command_args(*args)])
                    }
                    ArenaCommand::Run(run) => app(".run", [self.run_form(*run)]),
                };
                app(".command", [rendered, boolean(command.propagate)])
            }
            ArenaStmtKind::TailBareIdent(name) => app(".tailName", [self.name(name)]),
            ArenaStmtKind::Expr(value) => app(".expression", [self.expr(value)]),
        }
    }

    fn binding(
        &mut self,
        kind: &str,
        target: BindingTargetId,
        ty: Option<TypeExprId>,
        initializer: ArenaExprOrRun,
        span: Span,
    ) -> Term {
        let target = self.binding_target(target);
        let annotation = option(ty.map(|ty| self.type_expr(ty)));
        let initializer = self.expr_or_run(initializer, span);
        app(".binding", [atom(kind), target, annotation, initializer])
    }

    fn expr_or_run(&mut self, value: ArenaExprOrRun, span: Span) -> Term {
        match value {
            ArenaExprOrRun::Expr(expr) => self.expr(expr),
            // Core holds a run form only as a command statement.
            ArenaExprOrRun::Run(_) => self.unsupported(span, "a run form in a value position"),
        }
    }

    fn function_def(&mut self, kind: &str, def: crate::syntax::arena::FunctionDefId) -> Term {
        let def = self.arena.function_def(def).clone();
        let name = self.name(def.name);
        let params = self.params(def.params);
        let effects = option(def.effects.map(|effects| self.effects(effects)));
        // A defaulted return type is one the source omits.
        let result = if def.return_ty_defaulted {
            atom("none")
        } else {
            option(Some(self.type_expr(def.return_ty)))
        };
        let body = self.block(def.body);
        let metadata = option(def.cli_metadata.map(|metadata| self.expr(metadata)));
        app(
            ".functionDef",
            [
                atom(kind),
                name,
                params,
                effects,
                result,
                body,
                metadata,
                boolean(def.test_declaration),
            ],
        )
    }

    fn params(&mut self, range: ArenaRange) -> Term {
        let params = self.arena.params(range).to_vec();
        list(params.into_iter().map(|param| self.param(&param)))
    }

    fn param(&mut self, param: &ArenaParam) -> Term {
        let name = self.name(param.name);
        let annotation = option(param.annotation.map(|ty| self.type_expr(ty)));
        let default = option(param.default.map(|default| self.expr(default)));
        app(".mk", [name, annotation, default, boolean(param.rest)])
    }

    fn type_def(&mut self, def: crate::syntax::arena::ArenaTypeDef) -> Term {
        let name = self.name(def.name);
        let parameters = self.names(def.type_parameters);
        let body = match def.body {
            ArenaTypeDefBody::Alias(ty) => app(".alias", [self.type_expr(ty)]),
            ArenaTypeDefBody::RecordSchema(fields) => {
                let fields = self.arena.schema_fields(fields).to_vec();
                let fields = fields
                    .into_iter()
                    .map(|field| {
                        let name = self.name(field.name);
                        let ty = self.type_expr(field.ty);
                        let default = option(field.default.map(|default| self.expr(default)));
                        app(".mk", [name, ty, default])
                    })
                    .collect::<Vec<_>>();
                app(".recordSchema", [list(fields)])
            }
            ArenaTypeDefBody::ModuleContract { entries, exact } => {
                let entries = self.arena.module_contract_entries(entries).to_vec();
                let entries = entries
                    .into_iter()
                    .map(|entry| {
                        let name = self.name(entry.name);
                        let optional = boolean(entry.optional);
                        match entry.kind {
                            ArenaModuleContractEntryKind::Value(ty) => {
                                app(".value", [name, optional, self.type_expr(ty)])
                            }
                            ArenaModuleContractEntryKind::Proc {
                                params,
                                effects,
                                return_ty,
                            } => {
                                let params = self.params(params);
                                let effects = option(effects.map(|effects| self.effects(effects)));
                                let result = self.type_expr(return_ty);
                                app(".procEntry", [name, optional, params, effects, result])
                            }
                            ArenaModuleContractEntryKind::Pure { params, return_ty } => {
                                let params = self.params(params);
                                let result = self.type_expr(return_ty);
                                app(".pureEntry", [name, optional, params, result])
                            }
                        }
                    })
                    .collect::<Vec<_>>();
                app(".moduleContract", [list(entries), boolean(exact)])
            }
            ArenaTypeDefBody::TagUnion(variants) => {
                let variants = self.arena.tag_variants(variants).to_vec();
                let variants = variants
                    .into_iter()
                    .map(|variant| {
                        let name = self.name(variant.name);
                        let fields = self
                            .arena
                            .extra_range(variant.fields)
                            .iter()
                            .map(|raw| TypeExprId::from_index(*raw as usize))
                            .collect::<Vec<_>>();
                        let fields = list(fields.into_iter().map(|ty| self.type_expr(ty)));
                        let wire = option(variant.wire_value.map(|wire| self.expr(wire)));
                        app(".mk", [name, fields, wire])
                    })
                    .collect::<Vec<_>>();
                app(".tagUnion", [list(variants)])
            }
        };
        let bounds = def.bounds.map(|bounds| {
            let low = self.int_bound(bounds.low);
            let high = self.int_bound(bounds.high);
            atom(format!(
                "{{ low := {}, high := {}, inclusive := {} }}",
                low.text,
                high.text,
                boolean(bounds.inclusive).text
            ))
        });
        app(
            ".typeDef",
            [name, parameters, body, boolean(def.nominal), option(bounds)],
        )
    }

    fn int_bound(&self, bound: ArenaIntBound) -> Term {
        let lexeme = self.arena.int_literal(bound.literal).to_text();
        atom(format!(
            "{{ lexeme := {}, negative := {} }}",
            lean_string(&lexeme),
            boolean(bound.negative).text
        ))
    }

    /// A block whose statements Core writes as a list: it takes no
    /// parameters and no `without` bound.
    fn block(&mut self, id: BlockId) -> Term {
        let block = self.arena.block(id);
        if block.params.len > 0 {
            self.unsupported(self.arena.span(block.span), "block parameters here");
        }
        self.block_statements(id)
    }

    fn block_statements(&mut self, id: BlockId) -> Term {
        let block = self.arena.block(id).clone();
        if self.arena.block_effect_bound(id).is_some() {
            self.unsupported(self.arena.span(block.span), "a `without` effect bound");
        }
        let statements = self.arena.stmt_ids(block.statements).collect::<Vec<_>>();
        list(statements.into_iter().map(|id| self.statement(id)))
    }

    /// The parameter names of a block, in order.
    fn block_param_names(&mut self, id: BlockId) -> Vec<Name> {
        self.arena
            .block_params(self.arena.block(id).params)
            .iter()
            .map(|param| param.name)
            .collect()
    }

    // Targets.

    fn binding_target(&mut self, id: BindingTargetId) -> Term {
        match self.arena.binding_target(id).kind.clone() {
            ArenaBindingTargetKind::Name(name) if name.as_str() == "_" => atom(".discard"),
            ArenaBindingTargetKind::Name(name) => app(".name", [self.name(name)]),
            ArenaBindingTargetKind::Record { fields, rest } => {
                let fields = self.arena.destructure_fields(fields).to_vec();
                let fields = fields
                    .into_iter()
                    .map(|field| tuple([self.name(field.name), self.binding_target(field.target)]))
                    .collect::<Vec<_>>();
                app(".record", [list(fields), boolean(rest)])
            }
        }
    }

    fn assign_target(&mut self, id: AssignTargetId) -> Term {
        match self.arena.assign_target(id).kind.clone() {
            crate::syntax::arena::ArenaAssignTargetKind::Name(name) => {
                app(".name", [self.name(name)])
            }
            crate::syntax::arena::ArenaAssignTargetKind::Field { base, name } => {
                let base = self.assign_target(base);
                app(".field", [base, self.name(name)])
            }
            crate::syntax::arena::ArenaAssignTargetKind::Index { base, index } => {
                let base = self.assign_target(base);
                app(".index", [base, self.expr(index)])
            }
            crate::syntax::arena::ArenaAssignTargetKind::Env(key) => app(".env", [self.name(key)]),
        }
    }

    // Types.

    fn type_expr(&mut self, id: TypeExprId) -> Term {
        let span = self.arena.type_expr_span(id);
        let data = self.arena.type_expr_data[id.index()];
        let child = |raw: u32| TypeExprId::from_index(raw as usize);
        match self.arena.type_expr_tags[id.index()] {
            ArenaTypeExprTag::Named => app(".named", [self.raw_name(data.lhs)]),
            ArenaTypeExprTag::Qualified => {
                let namespace = self.raw_name(data.lhs);
                let member = self.raw_name(data.rhs);
                app(".qualified", [list([namespace, member])])
            }
            ArenaTypeExprTag::Applied => {
                let constructor = self.type_expr(child(data.lhs));
                let arguments = self.arena.applied_type_arguments(id).collect::<Vec<_>>();
                let arguments = list(arguments.into_iter().map(|ty| self.type_expr(ty)));
                app(".applied", [constructor, arguments])
            }
            ArenaTypeExprTag::List => app(".list", [self.type_expr(child(data.lhs))]),
            ArenaTypeExprTag::Map => {
                // `Map[V]` is `Map[Str, V]`, as the checker reads it
                // (`sema::types`); Core writes the key type.
                let key = match TypeExprId::from_optional_raw(data.rhs) {
                    Some(key) => self.type_expr(key),
                    None => app(".named", [self.name(Name::intern("Str"))]),
                };
                app(".map", [key, self.type_expr(child(data.lhs))])
            }
            ArenaTypeExprTag::Stream => app(".stream", [self.type_expr(child(data.lhs))]),
            ArenaTypeExprTag::Module => app(".module", [self.type_expr(child(data.lhs))]),
            ArenaTypeExprTag::Result => {
                let value = self.type_expr(child(data.lhs));
                match TypeExprId::from_optional_raw(data.rhs) {
                    Some(error) => app(".resultWith", [value, self.type_expr(error)]),
                    None => app(".result", [value]),
                }
            }
            ArenaTypeExprTag::Optional => app(".optional", [self.type_expr(child(data.lhs))]),
            ArenaTypeExprTag::Union => {
                let members = self.arena.union_type_members(id).collect::<Vec<_>>();
                app(
                    ".union",
                    [list(members.into_iter().map(|ty| self.type_expr(ty)))],
                )
            }
            ArenaTypeExprTag::Callable => {
                let callable = self.arena.callable_type_expr(id);
                let params = self.arena.params(callable.params).to_vec();
                let parameters = params
                    .into_iter()
                    .map(
                        |param| match (param.annotation, param.default, param.rest) {
                            (Some(ty), None, false) => self.type_expr(ty),
                            _ => self.unsupported(
                                span,
                                "a callable type parameter without a plain annotation",
                            ),
                        },
                    )
                    .collect::<Vec<_>>();
                let effects = option(callable.effects.map(|effects| self.effects(effects)));
                let result = self.type_expr(callable.return_ty);
                app(
                    ".callable",
                    [boolean(callable.pure), list(parameters), effects, result],
                )
            }
            ArenaTypeExprTag::NonEmpty => app(".nonEmpty", [self.type_expr(child(data.lhs))]),
            ArenaTypeExprTag::Set => app(".set", [self.type_expr(child(data.lhs))]),
        }
    }

    fn raw_name(&mut self, raw: u32) -> Term {
        self.name(Name::from_symbol(crate::symbol::Symbol::from_raw(raw)))
    }

    // Expressions.

    fn expr(&mut self, id: ExprId) -> Term {
        let span = self.arena.expr_span(id);
        if self.hole == Some(id) {
            self.hole = None;
            return atom(".valuePipelineHole");
        }
        if !self.rendered.insert(id) {
            self.unsupported(
                span,
                "an operand shared by two operators (a comparison chain)",
            );
        }
        match self.arena.expr_kind(id) {
            ArenaExprKind::Null
            | ArenaExprKind::Bool(_)
            | ArenaExprKind::Int(_)
            | ArenaExprKind::Float(_)
            | ArenaExprKind::Duration(_)
            | ArenaExprKind::Str(_)
            | ArenaExprKind::PathStr(_)
            | ArenaExprKind::Bytes(_)
            | ArenaExprKind::Regex(_) => app(".literal", [self.literal(id)]),
            ArenaExprKind::GlobStr(_) => self.unsupported(span, "a glob literal `g\"...\"`"),
            ArenaExprKind::FmtString(_) => self.unsupported(span, "a formatted string `f\"...\"`"),
            ArenaExprKind::PathFmtString(_) => {
                self.unsupported(span, "a formatted path string `pf\"...\"`")
            }
            ArenaExprKind::Ident(name) => app(".ident", [self.name(name)]),
            ArenaExprKind::Item => atom(".item"),
            ArenaExprKind::List(items) => {
                let items = self.arena.list_elements(items).collect::<Vec<_>>();
                let items = items
                    .into_iter()
                    .map(|item| {
                        if item.splice_span.is_some() {
                            self.unsupported(span, "a list splice `...`");
                        }
                        self.expr(item.value)
                    })
                    .collect::<Vec<_>>();
                app(".list", [list(items)])
            }
            ArenaExprKind::ListComp { expr, qualifiers } => {
                let qualifiers = self.qualifiers(qualifiers);
                let value = self.expr(expr);
                app(".listComp", [value, qualifiers])
            }
            ArenaExprKind::MapComp {
                key,
                value,
                qualifiers,
            } => {
                let qualifiers = self.qualifiers(qualifiers);
                let key = self.expr(key);
                let value = self.expr(value);
                app(".mapComp", [key, value, qualifiers])
            }
            ArenaExprKind::Record(fields) => {
                let fields = self.arena.record_fields(fields).to_vec();
                let fields = fields
                    .into_iter()
                    .map(|field| match field.kind {
                        ArenaRecordFieldKind::Computed { key, value, .. } => {
                            let key = self.expr(key);
                            app(".computed", [key, self.expr(value)])
                        }
                        ArenaRecordFieldKind::Path { path, value, .. } => {
                            let path = self.names(path);
                            app(".path", [path, self.expr(value)])
                        }
                        ArenaRecordFieldKind::Named { name, value, .. } => {
                            let name = self.name(name);
                            app(".named", [name, self.expr(value)])
                        }
                        ArenaRecordFieldKind::Shorthand { name, .. } => {
                            app(".shorthand", [self.name(name)])
                        }
                        ArenaRecordFieldKind::Spread { expr, .. } => {
                            app(".spread", [self.expr(expr)])
                        }
                    })
                    .collect::<Vec<_>>();
                app(".record", [list(fields)])
            }
            ArenaExprKind::If {
                branches,
                else_value,
            } => {
                let branches = self.arena.if_expr_branches(branches).to_vec();
                let branches = branches
                    .into_iter()
                    .map(|branch| {
                        let condition = self.expr(branch.condition);
                        tuple([condition, self.expr(branch.value)])
                    })
                    .collect::<Vec<_>>();
                app(".ifExpr", [list(branches), self.expr(else_value)])
            }
            // `value is PATTERN` is a match with a true arm and a false
            // wildcard arm, which Core writes as that match.
            ArenaExprKind::Match { value, arms } | ArenaExprKind::PatternTest { value, arms } => {
                let subject = self.expr(value);
                app(".matchExpr", [subject, self.expr_arms(arms)])
            }
            ArenaExprKind::PatternCondition { value, arms } => {
                // The arena keeps the condition as its true and false arms;
                // Core keeps the pattern of the true arm.
                let arms = self.arena.match_expr_arms(arms).to_vec();
                let [first, second] = arms.as_slice() else {
                    self.unsupported(span, "a pattern condition without two arms");
                };
                if first.guard.is_some()
                    || !matches!(self.arena.expr_kind(first.value), ArenaExprKind::Bool(true))
                    || !matches!(
                        self.arena.pattern(second.pattern).kind,
                        ArenaPatternKind::Wildcard
                    )
                    || !matches!(
                        self.arena.expr_kind(second.value),
                        ArenaExprKind::Bool(false)
                    )
                {
                    self.unsupported(span, "a pattern condition of another shape");
                }
                let subject = self.expr(value);
                app(".patternCondition", [subject, self.pattern(first.pattern)])
            }
            ArenaExprKind::Unary { op, expr } => {
                let op = atom(match op {
                    UnaryOp::Not => ".not",
                    UnaryOp::Neg => ".neg",
                });
                app(".unary", [op, self.expr(expr)])
            }
            ArenaExprKind::Binary { op, left, right } => {
                let op = atom(binary_op(op));
                let left = self.expr(left);
                let right = self.expr(right);
                app(".binary", [op, left, right])
            }
            ArenaExprKind::Call { callee, args } => {
                let callee = self.expr(callee);
                app(".call", [callee, self.call_args(args)])
            }
            ArenaExprKind::ValuePipelineCall { input, call, hole } => {
                let input = self.expr(input);
                let outer = self.hole.replace(hole);
                let call = self.expr(call);
                if self.hole.is_some() {
                    self.unsupported(span, "a value pipeline call whose hole is not in its call");
                }
                self.hole = outer;
                app(".valuePipelineCall", [input, call])
            }
            ArenaExprKind::Field { base, name } => {
                let base = self.expr(base);
                app(".field", [base, self.name(name)])
            }
            ArenaExprKind::NullSafeField { base, name } => {
                let base = self.expr(base);
                app(".nullSafeField", [base, self.name(name)])
            }
            ArenaExprKind::Index {
                base,
                index,
                guarded,
            } => {
                let base = self.expr(base);
                let index = self.expr(index);
                app(".index", [base, index, boolean(guarded)])
            }
            ArenaExprKind::Slice {
                base,
                start,
                end,
                guarded,
            } => {
                let base = self.expr(base);
                let start = option(start.map(|start| self.expr(start)));
                let end = option(end.map(|end| self.expr(end)));
                app(".slice", [base, start, end, boolean(guarded)])
            }
            ArenaExprKind::EnvString(key) => app(".envString", [self.name(key)]),
            ArenaExprKind::EnvPathList => atom(".envPathList"),
            // A pipeline of value and stream stages is Core's structured
            // pipeline; its value stages are `PipeStage.value`.
            ArenaExprKind::Pipeline { input, stages } => {
                let input = self.expr(input);
                let stages = self.arena.pipe_stages(stages).to_vec();
                let stages = stages
                    .into_iter()
                    .map(|stage| match stage.kind {
                        ArenaPipeStageKind::Expr(call) => app(".value", [self.expr(call)]),
                        ArenaPipeStageKind::Stream(stage) => self.stream_stage(&stage),
                    })
                    .collect::<Vec<_>>();
                app(".structuredPipeline", [input, list(stages)])
            }
            ArenaExprKind::StructuredPipeline { input, stages } => {
                let input = self.expr(input);
                let stages = self.arena.stream_stages(stages).to_vec();
                let stages = stages
                    .iter()
                    .map(|stage| self.stream_stage(stage))
                    .collect::<Vec<_>>();
                app(".structuredPipeline", [input, list(stages)])
            }
            ArenaExprKind::Run(_) => self.unsupported(span, "a run form in a value position"),
            ArenaExprKind::Spawn(form) => match form.target {
                ArenaSpawnTarget::Command(command) => app(".spawn", [self.expr(command)]),
                ArenaSpawnTarget::Run(_) => self.unsupported(span, "`spawn` of a run form"),
            },
            ArenaExprKind::Wait(form) => app(".wait", [self.expr(form.target)]),
            ArenaExprKind::Try(value) => app(".tryExpr", [self.expr(value)]),
            ArenaExprKind::Capture(block) => app(".capture", [self.block(block)]),
            ArenaExprKind::CodecSchema { .. } => self.unsupported(span, "a codec schema call"),
            ArenaExprKind::JsonSchema(_) => self.unsupported(span, "a JSON Schema call"),
            ArenaExprKind::Require {
                value,
                schema,
                unknown_fields,
            } => {
                // Core's `require` keeps unknown fields; the exact and
                // stripping forms have no Core spelling.
                if unknown_fields != UnknownFields::Preserve {
                    self.unsupported(span, &format!("`{}`", unknown_fields.method()));
                }
                let value = self.expr(value);
                let schema = option(schema.map(|schema| self.type_expr(schema)));
                app(".require", [value, schema])
            }
            ArenaExprKind::Convert { value, target } => {
                let value = self.expr(value);
                app(".convert", [value, self.type_expr(target)])
            }
            ArenaExprKind::Collect { block } => app(".collect", [self.block(block)]),
            ArenaExprKind::Loop { block } => app(".loopExpr", [self.block(block)]),
            ArenaExprKind::Retry {
                schedule,
                delays,
                pattern,
                block,
            } => {
                let schedule = atom(match schedule {
                    RetrySchedule::Delays => ".delays",
                    RetrySchedule::Backoff => ".backoff",
                });
                let delays = self.arena.expr_ids(delays).collect::<Vec<_>>();
                let delays = list(delays.into_iter().map(|delay| self.expr(delay)));
                let pattern = option(pattern.map(|pattern| self.pattern(pattern)));
                let body = self.block(block);
                app(".retry", [schedule, delays, pattern, body])
            }
            ArenaExprKind::ValueBlock(block) => {
                // `{ |name| ... }` after `??` is a handler block; a plain
                // block is a value block.
                match self.block_param_names(block).as_slice() {
                    [] => app(".valueBlock", [self.block_statements(block)]),
                    [parameter] => {
                        let parameter = self.optional_name(*parameter);
                        app(".handlerBlock", [parameter, self.block_statements(block)])
                    }
                    _ => self.unsupported(span, "a handler block with several parameters"),
                }
            }
            ArenaExprKind::ErrorContext { message, block } => {
                let message = self.expr(message);
                app(".errorContext", [message, self.block(block)])
            }
            // Whether the body is a value is the checker's reading of the
            // position; Core reads it from where the scope stands.
            ArenaExprKind::ContextScope {
                kind, input, block, ..
            } => {
                let kind = atom(match kind {
                    ContextScopeKind::Cwd => ".cwd",
                    ContextScopeKind::Env => ".env",
                    ContextScopeKind::Within => ".within",
                });
                let input = self.expr(input);
                app(".contextScope", [kind, input, self.block(block)])
            }
            ArenaExprKind::TempDirScope { path, block, .. } => {
                let path = option(path.map(|path| self.expr(path)));
                let parameter = match self.block_param_names(block).as_slice() {
                    [] => atom("none"),
                    [parameter] => self.optional_name(*parameter),
                    _ => self.unsupported(span, "a tempdir block with several parameters"),
                };
                app(
                    ".tempDirScope",
                    [path, parameter, self.block_statements(block)],
                )
            }
            ArenaExprKind::ResourceScope {
                bindings, block, ..
            } => {
                let bindings = self.arena.with_bindings(bindings).to_vec();
                let bindings = bindings
                    .into_iter()
                    .map(|binding| {
                        let name = self.optional_name(binding.name);
                        tuple([name, self.expr(binding.initializer)])
                    })
                    .collect::<Vec<_>>();
                app(".resourceScope", [list(bindings), self.block(block)])
            }
        }
    }

    /// The literal an expression spells. Integer, float and duration
    /// literals keep their lexeme as written; strings and bytes are their
    /// decoded values; a path keeps its text between the quotes with its
    /// escapes, which Core decodes; a regex keeps its pattern.
    fn literal(&mut self, id: ExprId) -> Term {
        let span = self.arena.expr_span(id);
        let synthetic = self.arena.expr_is_synthetic(id);
        // A synthetic literal has no source text of its own.
        let written = self
            .source
            .get(span.start()..span.end())
            .unwrap_or_default();
        match self.arena.expr_kind(id) {
            ArenaExprKind::Null => atom(".null"),
            ArenaExprKind::Bool(value) => app(".bool", [boolean(value)]),
            ArenaExprKind::Int(literal) => {
                let lexeme = if synthetic {
                    self.arena.int_literal(literal).to_text()
                } else {
                    written.to_owned()
                };
                app(".integer", [string(&lexeme)])
            }
            ArenaExprKind::Float(literal) => {
                let lexeme = if synthetic {
                    let mut text = String::new();
                    self.arena.float_literal(literal).write(&mut text);
                    text
                } else {
                    written.to_owned()
                };
                app(".float", [string(&lexeme)])
            }
            ArenaExprKind::Duration(literal) => {
                let lexeme = if synthetic {
                    let mut text = String::new();
                    self.arena.duration_literal(literal).write(&mut text);
                    text
                } else {
                    written.to_owned()
                };
                app(".duration", [string(&lexeme)])
            }
            ArenaExprKind::Str(literal) => {
                app(".string", [string(self.arena.string_literal(literal))])
            }
            ArenaExprKind::Bytes(literal) => {
                let bytes = self.arena.bytes_literal(literal);
                let bytes = bytes.iter().map(u8::to_string).collect::<Vec<_>>();
                app(".bytes", [atom(format!("[{}]", bytes.join(", ")))])
            }
            ArenaExprKind::PathStr(_) => {
                // Core decodes the escapes of the text between the quotes.
                let Some(inner) = written
                    .strip_prefix("p\"")
                    .and_then(|rest| rest.strip_suffix('"'))
                else {
                    self.unsupported(span, "a path literal not written `p\"...\"`");
                };
                if inner.starts_with("\"\"") {
                    self.unsupported(span, "a triple-quoted path literal");
                }
                app(".path", [string(inner)])
            }
            ArenaExprKind::Regex(literal) => {
                let pattern = self.arena.regex_literal(literal).pattern.clone();
                app(".regex", [string(&pattern)])
            }
            ArenaExprKind::Unary {
                op: UnaryOp::Neg, ..
            } => self.unsupported(span, "a negative literal pattern"),
            _ => self.unsupported(span, "a literal pattern that is not a literal"),
        }
    }

    fn expr_arms(&mut self, arms: ArenaRange) -> Term {
        let arms = self.arena.match_expr_arms(arms).to_vec();
        list(arms.into_iter().map(|arm| {
            let pattern = self.pattern(arm.pattern);
            let guard = arm.guard.map(|guard| self.expr(guard));
            let value = self.expr(arm.value);
            tuple([pattern, option(guard), value])
        }))
    }

    fn qualifiers(&mut self, range: ArenaRange) -> Term {
        let qualifiers = self.arena.comp_qualifiers(range).to_vec();
        list(qualifiers.into_iter().map(|qualifier| match qualifier {
            ArenaCompQualifier::For { target, iter, .. } => {
                let target = self.binding_target(target);
                app(".each", [target, self.expr(iter)])
            }
            ArenaCompQualifier::If { condition, .. } => app(".when", [self.expr(condition)]),
        }))
    }

    fn call_args(&mut self, range: ArenaRange) -> Term {
        let args = self.arena.call_args(range).to_vec();
        list(args.into_iter().map(|arg| match arg.kind {
            ArenaCallArgKind::Positional(value) => app(".positional", [self.expr(value)]),
            ArenaCallArgKind::NamedSpread { value, .. } => app(".namedSpread", [self.expr(value)]),
            ArenaCallArgKind::Splice { value, .. } => app(".splice", [self.expr(value)]),
            ArenaCallArgKind::Named { name, value, .. } => {
                let name = self.name(name);
                app(".named", [name, self.expr(value)])
            }
        }))
    }

    fn stream_stage(&mut self, stage: &ArenaStreamStage) -> Term {
        let kind = atom(stream_stage_kind(stage.kind));
        let arguments = self.call_args(stage.args);
        let block = self.arena.written_callback(stage).map(|callback| {
            let parameters = self
                .arena
                .block_params(callback.params)
                .iter()
                .map(|param| param.name)
                .collect::<Vec<_>>();
            let parameters = list(parameters.into_iter().map(|name| self.name(name)));
            tuple([parameters, self.block_statements(callback.body)])
        });
        app(".stream", [kind, arguments, option(block)])
    }

    // Patterns.

    fn pattern(&mut self, id: PatternId) -> Term {
        let span = self.arena.span(self.arena.pattern(id).span);
        match self.arena.pattern(id).kind.clone() {
            ArenaPatternKind::Group(inner) => app(".group", [self.pattern(inner)]),
            ArenaPatternKind::Alias { pattern, name, .. } => {
                let inner = self.pattern(pattern);
                app(".alias", [inner, self.name(name)])
            }
            ArenaPatternKind::Wildcard => atom(".wildcard"),
            ArenaPatternKind::TestName { name, ty } => {
                let name = self.name(name);
                app(".testName", [name, self.type_expr(ty)])
            }
            ArenaPatternKind::Binding(name) => app(".binding", [self.name(name)]),
            ArenaPatternKind::Type { binding, ty } => {
                let binding = option(binding.map(|name| self.name(name)));
                app(".typeBind", [binding, self.type_expr(ty)])
            }
            ArenaPatternKind::Literal(expr) => {
                if !self.rendered.insert(expr) {
                    self.unsupported(span, "a literal pattern shared with another node");
                }
                app(".literal", [self.literal(expr)])
            }
            ArenaPatternKind::Record { fields, rest } => {
                let fields = self.pattern_fields(fields);
                app(".record", [fields, boolean(rest)])
            }
            ArenaPatternKind::List { elements, rest } => {
                let elements = self.arena.pattern_ids(elements).collect::<Vec<_>>();
                let elements = list(elements.into_iter().map(|element| self.pattern(element)));
                let rest = option(rest.map(|rest| self.pattern(rest)));
                app(".list", [elements, rest])
            }
            ArenaPatternKind::Alternation(members) => {
                let members = self.arena.pattern_ids(members).collect::<Vec<_>>();
                app(
                    ".alternation",
                    [list(members.into_iter().map(|member| self.pattern(member)))],
                )
            }
            ArenaPatternKind::Constructor { name, arg } => {
                let name = self.name(name);
                let argument = option(arg.map(|arg| self.pattern(arg)));
                app(".constructor", [name, argument])
            }
            ArenaPatternKind::ErrorVariant {
                family,
                variant,
                fields,
            } => {
                let family = self.name(family);
                let variant = self.name(variant);
                let fields = self.pattern_fields(fields);
                app(".errorVariant", [family, variant, fields])
            }
            ArenaPatternKind::Facet(name) => app(".facet", [self.name(name)]),
            ArenaPatternKind::Tuple(elements) => {
                let elements = self.arena.pattern_ids(elements).collect::<Vec<_>>();
                app(
                    ".tuple",
                    [list(
                        elements.into_iter().map(|element| self.pattern(element)),
                    )],
                )
            }
            ArenaPatternKind::Text(parts) => {
                let parts = self.arena.pattern_ids(parts).collect::<Vec<_>>();
                let parts = parts
                    .into_iter()
                    .map(|part| match self.arena.pattern(part).kind.clone() {
                        // The text between two holes is a string literal
                        // holding its decoded text.
                        ArenaPatternKind::Literal(expr) => match self.arena.expr_kind(expr) {
                            ArenaExprKind::Str(literal) => {
                                app(".text", [string(self.arena.string_literal(literal))])
                            }
                            _ => self.unsupported(span, "a text pattern part that is not text"),
                        },
                        ArenaPatternKind::TextHole { binding, spec } => {
                            self.text_hole(".hole", binding, spec)
                        }
                        _ => self.unsupported(span, "a text pattern part of another kind"),
                    })
                    .collect::<Vec<_>>();
                app(".text", [list(parts)])
            }
            ArenaPatternKind::TextHole { binding, spec } => {
                self.text_hole(".textHole", binding, spec)
            }
        }
    }

    fn text_hole(&mut self, head: &str, binding: Option<Name>, spec: Option<Name>) -> Term {
        let binding = option(binding.map(|name| self.name(name)));
        let spec = option(spec.map(|name| self.name(name)));
        app(head, [binding, spec])
    }

    fn pattern_fields(&mut self, range: ArenaRange) -> Term {
        let fields = self.arena.pattern_fields(range).to_vec();
        list(fields.into_iter().map(|field| {
            let name = self.name(field.name);
            tuple([name, self.pattern(field.pattern)])
        }))
    }

    // Commands.

    fn command_args(&mut self, range: ArenaRange) -> Term {
        let args = self.arena.command_args(range).to_vec();
        list(args.iter().map(|arg| self.command_arg(arg)))
    }

    fn command_arg(&mut self, arg: &ArenaCommandArg) -> Term {
        let span = self.arena.span(arg.span);
        match arg.kind {
            ArenaCommandArgKind::Word(parts) => {
                let parts = self.arena.word_parts(parts).collect::<Vec<_>>();
                let parts = parts
                    .into_iter()
                    .map(|part| match part {
                        ArenaWordPart::Bare(text) => {
                            let Some(value) = self.arena.text_value(&text, self.source) else {
                                self.unsupported(span, "word text from another source");
                            };
                            app(".bare", [string(value)])
                        }
                        ArenaWordPart::Quoted(text) => {
                            let Some(value) = self.arena.text_value(&text, self.source) else {
                                self.unsupported(span, "word text from another source");
                            };
                            app(".quoted", [string(value)])
                        }
                        ArenaWordPart::Shorthand(value) => app(".shorthand", [self.expr(value)]),
                        ArenaWordPart::Interpolation(value) => {
                            app(".interpolation", [self.expr(value)])
                        }
                    })
                    .collect::<Vec<_>>();
                app(".word", [list(parts)])
            }
            ArenaCommandArgKind::SpliceName(name) => app(".spliceName", [self.name(name)]),
            ArenaCommandArgKind::SpliceExpr(value) => app(".spliceExpr", [self.expr(value)]),
            ArenaCommandArgKind::Typed(value) => app(".typed", [self.expr(value)]),
        }
    }

    fn run_form(&mut self, id: crate::syntax::arena::RunFormId) -> Term {
        let form = self.arena.run_form(id).clone();
        let segments = self.arena.run_segments(form.segments).to_vec();
        let segments = segments
            .into_iter()
            .map(|segment| {
                let kind = atom(run_kind(segment.kind));
                let options = self.arena.run_options(segment.options).to_vec();
                let options = options
                    .into_iter()
                    .map(|option| {
                        let kind = atom(match option.kind {
                            RunOption::Timeout => ".timeout",
                            RunOption::CpuMax => ".cpuMax",
                            RunOption::Accept => ".accept",
                        });
                        tuple([kind, self.expr(option.value)])
                    })
                    .collect::<Vec<_>>();
                let env = self.arena.env_assignments(segment.env).to_vec();
                let env = env
                    .into_iter()
                    .map(|assignment| {
                        let name = self.name(assignment.name);
                        let value = match &assignment.value {
                            ArenaEnvAssignmentValue::CommandArg(arg) => {
                                app(".argument", [self.command_arg(arg)])
                            }
                            ArenaEnvAssignmentValue::Expr(value) => {
                                app(".expression", [self.expr(*value)])
                            }
                        };
                        tuple([name, value])
                    })
                    .collect::<Vec<_>>();
                let target = self.command_arg(&segment.target);
                let tail = self.arena.run_tail_operands(segment.tail).to_vec();
                let tail = tail
                    .into_iter()
                    .map(|operand| match operand {
                        ArenaRunTailOperand::Argument(id) => {
                            let arg = self.arena.command_arg(id).clone();
                            app(".argument", [self.command_arg(&arg)])
                        }
                        ArenaRunTailOperand::Redirection(id) => {
                            let redirection = self.arena.redirection(id).clone();
                            let kind = atom(redirection_kind(redirection.kind));
                            let rendered = match &redirection.target {
                                ArenaRedirectionTarget::Path(arg) => {
                                    app(".path", [kind, self.command_arg(arg)])
                                }
                                ArenaRedirectionTarget::Fd(arg) => {
                                    app(".fd", [kind, self.command_arg(arg)])
                                }
                            };
                            app(".redirection", [rendered])
                        }
                    })
                    .collect::<Vec<_>>();
                app(
                    ".mk",
                    [
                        kind,
                        list(options),
                        list(env),
                        boolean(segment.grouped),
                        target,
                        list(tail),
                    ],
                )
            })
            .collect::<Vec<_>>();
        app(
            ".mk",
            [
                list(segments),
                boolean(form.propagate),
                boolean(form.captured),
            ],
        )
    }
}

fn binary_op(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::ResultFallback => ".resultFallback",
        BinaryOp::Or => ".or",
        BinaryOp::And => ".and",
        BinaryOp::Eq => ".eq",
        BinaryOp::Ne => ".ne",
        BinaryOp::Lt => ".lt",
        BinaryOp::Le => ".le",
        BinaryOp::Gt => ".gt",
        BinaryOp::Ge => ".ge",
        BinaryOp::In => ".member",
        BinaryOp::NotIn => ".notMember",
        BinaryOp::Add => ".add",
        BinaryOp::Sub => ".sub",
        BinaryOp::Mul => ".mul",
        BinaryOp::Div => ".div",
        BinaryOp::Rem => ".rem",
        BinaryOp::Union => ".union",
        BinaryOp::Intersect => ".intersect",
    }
}

fn stream_stage_kind(kind: StreamStageKind) -> &'static str {
    match kind {
        StreamStageKind::Where => ".whereStage",
        StreamStageKind::Map => ".map",
        StreamStageKind::ParMap => ".parMap",
        StreamStageKind::Each => ".each",
        StreamStageKind::Batch => ".batch",
        StreamStageKind::Sort => ".sort",
        StreamStageKind::SortBy => ".sortBy",
        StreamStageKind::Take => ".take",
        StreamStageKind::Drop => ".drop",
        StreamStageKind::First => ".first",
        StreamStageKind::Last => ".last",
        StreamStageKind::UniqueBy => ".uniqueBy",
        StreamStageKind::Enumerate => ".enumerate",
        StreamStageKind::Zip => ".zip",
        StreamStageKind::Range => ".range",
        StreamStageKind::Repeat => ".repeatStage",
        StreamStageKind::Tee => ".tee",
        StreamStageKind::Sum => ".sum",
        StreamStageKind::Min => ".min",
        StreamStageKind::Max => ".max",
        StreamStageKind::GroupBy => ".groupBy",
        StreamStageKind::Fold => ".fold",
        StreamStageKind::Reduce => ".reduce",
        StreamStageKind::FlatMap => ".flatMap",
        StreamStageKind::Any => ".any",
        StreamStageKind::All => ".all",
        StreamStageKind::Shuffle => ".shuffle",
        StreamStageKind::TablePrint => ".tablePrint",
        StreamStageKind::TextStreamLines => ".textStreamLines",
        StreamStageKind::BytesChunks => ".bytesChunks",
        StreamStageKind::JsonLines => ".jsonLines",
        StreamStageKind::JsonStream => ".jsonStream",
        StreamStageKind::Count => ".count",
        StreamStageKind::Collect => ".collect",
        StreamStageKind::ReduceBy => ".reduceBy",
    }
}

fn run_kind(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Plain => ".plain",
        RunKind::Status => ".status",
        RunKind::CaptureText => ".captureText",
        RunKind::CaptureBytes => ".captureBytes",
        RunKind::CaptureTextRecord => ".captureTextRecord",
        RunKind::CaptureBytesRecord => ".captureBytesRecord",
        RunKind::StreamText => ".streamText",
        RunKind::StreamBytes => ".streamBytes",
    }
}

fn redirection_kind(kind: RedirectionKind) -> &'static str {
    match kind {
        RedirectionKind::StdoutWrite => ".stdoutWrite",
        RedirectionKind::StdoutAppend => ".stdoutAppend",
        RedirectionKind::StdinRead => ".stdinRead",
        RedirectionKind::StderrWrite => ".stderrWrite",
        RedirectionKind::StderrAppend => ".stderrAppend",
        RedirectionKind::StdoutDup => ".stdoutDup",
        RedirectionKind::StdinDup => ".stdinDup",
    }
}

#[test]
#[ignore = "writes formal/Xsh/Conformance/Spec/Trees.lean, Trees/ and Sample.lean from the case files"]
fn write_spec_trees() {
    let directory = path(MODULE_DIR);
    if directory.exists() {
        // Modules of case files that no longer exist go with them.
        for entry in std::fs::read_dir(&directory).expect("read the module directory") {
            let file = entry.expect("module directory entry").path();
            if file
                .extension()
                .is_some_and(|extension| extension == "lean")
            {
                std::fs::remove_file(&file).expect("remove a stale module");
            }
        }
    }
    std::fs::create_dir_all(&directory).expect("create the module directory");
    for (relative, text) in spec_trees_modules() {
        std::fs::write(path(&relative), text)
            .unwrap_or_else(|error| panic!("cannot write {relative}: {error}"));
    }
}

#[test]
fn spec_trees_are_generated_from_the_case_files() {
    let expected = spec_trees_modules();
    for (relative, text) in &expected {
        let current = std::fs::read_to_string(path(relative)).unwrap_or_default();
        assert!(
            &current == text,
            "{relative} differs from the trees of {CASE_DIR}/*.xsh; run `{COMMAND}`"
        );
    }
    let mut present = std::fs::read_dir(path(MODULE_DIR))
        .map(|entries| {
            entries
                .map(|entry| entry.expect("module directory entry").path())
                .filter(|file| {
                    file.extension()
                        .is_some_and(|extension| extension == "lean")
                })
                .map(|file| {
                    format!(
                        "{MODULE_DIR}/{}",
                        file.file_name()
                            .and_then(|name| name.to_str())
                            .expect("UTF-8 name")
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    present.sort();
    let mut wanted = expected
        .iter()
        .map(|(relative, _)| relative.clone())
        .filter(|relative| relative.starts_with(&format!("{MODULE_DIR}/")))
        .collect::<Vec<_>>();
    wanted.sort();
    assert_eq!(
        present, wanted,
        "{MODULE_DIR} has stale modules; run `{COMMAND}`"
    );
}

#[test]
fn case_file_stems_name_lean_modules() {
    assert_eq!(module_name("sample"), "Sample");
    assert_eq!(module_name("type_tests2"), "TypeTests2");
}

#[test]
fn lean_strings_escape_quotes_and_control_characters() {
    assert_eq!(lean_string("a\"b\\c\n\u{1}é"), "\"a\\\"b\\\\c\\n\\u0001é\"");
}
