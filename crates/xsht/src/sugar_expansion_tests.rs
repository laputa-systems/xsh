//! Every sugar form is defined by its expansion. These tests hold each form's
//! expansion to the rules that make that safe, and to the hand-written
//! expansion the language specification states.

use super::super::Formatter;
use super::expanded_walk;
use std::collections::BTreeMap;
use xsh::frontend::source::{SourceId, Span};
use xsh::frontend::syntax::arena::{
    ArenaBindingTargetKind, ArenaProgram, ArenaRange, ArenaStmtKind, ArenaSugarOperand, BlockId,
    ExprId, StmtId, SugarForm,
};
use xsh::frontend::syntax::parser::Parser;

struct Case {
    sugar: &'static str,
    core: Core,
}

/// The program a sugar program must expand to.
enum Core {
    /// Hand-written with the core forms the sugar stands for. This is the
    /// independent statement of a form's meaning.
    Written(&'static str),
    /// What `xsht desugar` prints for the sugar program.
    Desugared,
}

/// The programs each form is tested on. The match is exhaustive, so a new
/// form cannot be added without cases. The first case of a form is the
/// example the specification showed for it beside its desugared form, before
/// `formal/Xsh/Syntax/Sugar.lean` became the definition; at least one other
/// case states the expansion by hand.
fn cases(form: SugarForm) -> &'static [Case] {
    match form {
        SugarForm::When => &[
            Case {
                sugar: "pure first_cached(cached: Str?) -> Str {\n  # begin example\n  return cached when cached != null\n  # end example\n  \"miss\"\n}\n\nprint first_cached(\"hit\")\n",
                core: Core::Desugared,
            },
            Case {
                sugar: "stream picked(rows: List[Int]) -> Stream[Int] {\n  for row in rows {\n    break when row < 0\n    yield row when row > 0\n    yield @[row, row] when row == 0\n  }\n}\n",
                core: Core::Written(
                    "stream picked(rows: List[Int]) -> Stream[Int] {\n  for row in rows {\n    if row < 0 {\n      break\n    }\n    if row > 0 {\n      yield row\n    }\n    if row == 0 {\n      yield @[row, row]\n    }\n  }\n}\n",
                ),
            },
            Case {
                sugar: "proc built(ready: Bool) [process] -> Status {\n  return (run.status make) when ready\n  return when (run.status true)\n  run.status false\n}\n",
                core: Core::Written(
                    "proc built(ready: Bool) [process] -> Status {\n  if ready {\n    return (run.status make)\n  }\n  if (run.status true) {\n    return\n  }\n  run.status false\n}\n",
                ),
            },
            Case {
                sugar: "proc stage(src: Path, tmp: Path, verbose: Bool) -> Result[Int] {\n  var copied = 0\n  # begin example\n  print f\"copying {src}\" when verbose\n  tmp.remove() when tmp.exists()\n  copied = 1 unless src == tmp\n  # end example\n  Ok(copied)\n}\n\nprint ${stage(p\"/tmp/guarded-src\", p\"/tmp/guarded-tmp\", true)?}\n",
                core: Core::Desugared,
            },
            // An expression statement, each assignment, and both printing
            // commands; a quoted `when` is a word to print.
            Case {
                sugar: "proc tally(rows: List[Int], verbose: Bool) -> Result[Int] {\n  var total = 0\n  for row in rows {\n    total += row when row > 0\n    total = 0 unless row > -10\n    print \"when\" $row unless verbose\n    eprint row $row when verbose\n    print when verbose\n    rows.len() unless verbose\n    p\"/tmp/x\".remove() when verbose\n  }\n  Ok(total)\n}\n",
                core: Core::Written(
                    "proc tally(rows: List[Int], verbose: Bool) -> Result[Int] {\n  var total = 0\n  for row in rows {\n    if row > 0 {\n      total += row\n    }\n    if row > -10 {\n    } else {\n      total = 0\n    }\n    if verbose {\n    } else {\n      print \"when\" $row\n    }\n    if verbose {\n      eprint row $row\n    }\n    if verbose {\n      print\n    }\n    if verbose {\n    } else {\n      rows.len()\n    }\n    if verbose {\n      p\"/tmp/x\".remove()\n    }\n  }\n  Ok(total)\n}\n",
                ),
            },
        ],
        SugarForm::Unless => &[
            Case {
                sugar: "type Entry = {kind: Str, size: Int}\n\npure files(entries: List[Entry]) -> Int {\n  var count = 0\n  for entry in entries {\n    # begin example\n    continue unless entry.kind == \"file\"\n    # end example\n    count += 1\n  }\n\n  count\n}\n\nprint files([Entry(kind: \"file\", size: 1), Entry(kind: \"dir\", size: 0)])\n",
                core: Core::Desugared,
            },
            Case {
                sugar: "pure read(raw: Str?) -> Str {\n  let present = raw != null\n  return \"missing\" unless present\n  raw.trim()\n}\n",
                core: Core::Written(
                    "pure read(raw: Str?) -> Str {\n  let present = raw != null\n  if present {\n  } else {\n    return \"missing\"\n  }\n  raw.trim()\n}\n",
                ),
            },
        ],
        SugarForm::Guard => &[
            Case {
                sugar: "pure label(name: Str?) -> Str {\n  # begin example\n  guard name != null else {\n    return \"anonymous\"\n  }\n  # end example\n\n  name.trim()\n}\n\nprint label(\" ada \")\n",
                core: Core::Desugared,
            },
            Case {
                sugar: "pure port(raw: Int) -> Result[Int] {\n  # begin example\n  guard raw > 0 else { fail f\"port {raw} is not positive\" }\n  # end example\n  Ok(raw)\n}\n\nprint ${port(8080)?}\n",
                core: Core::Desugared,
            },
            Case {
                sugar: "for raw in [1, 2] {\n  guard raw > 0 else {\n    guard raw < 0 else { continue }\n    break unless raw == 0\n    continue\n  }\n  print $raw\n}\n",
                core: Core::Written(
                    "for raw in [1, 2] {\n  if raw > 0 {\n  } else {\n    if raw < 0 {\n    } else {\n      continue\n    }\n    if raw == 0 {\n    } else {\n      break\n    }\n    continue\n  }\n  print $raw\n}\n",
                ),
            },
            // A variant with a cause, as a match arm's statement, and where
            // `fail` and `error` are locals.
            Case {
                sugar: "error LoadError = Missing(path: Path) | Busy\n\nproc load(target: Path) -> Result[Int, LoadError] {\n  guard target != p\"/\" else { fail .Busy() }\n  guard target.is_absolute() else { fail .Missing(path: target) }\n  Ok(1)\n}\n\nproc check(fail: Int, error: Str) -> Result[Int] {\n  guard fail < 100 else { fail error }\n  match fail {\n    0 => guard error == \"\" else { fail \"zero\" }\n    else => {}\n  }\n  Ok(fail)\n}\n",
                core: Core::Written(
                    "error LoadError = Missing(path: Path) | Busy\n\nproc load(target: Path) -> Result[Int, LoadError] {\n  if target != p\"/\" {\n  } else {\n    return Err(.Busy())\n  }\n  if target.is_absolute() {\n  } else {\n    return Err(.Missing(path: target))\n  }\n  Ok(1)\n}\n\nproc check(fail: Int, error: Str) -> Result[Int] {\n  if fail < 100 {\n  } else {\n    return Err(error.failure(error))\n  }\n  match fail {\n    0 => {\n      if error == \"\" {\n      } else {\n        return Err(error.failure(\"zero\"))\n      }\n    }\n    else => {}\n  }\n  Ok(fail)\n}\n",
                ),
            },
        ],
        SugarForm::Fail => &[
            Case {
                sugar: "pure port(value: Int) -> Result[Int] {\n  if value < 1 or value > 65535 {\n    # begin example\n    fail f\"port {value} is out of range\"\n    # end example\n  }\n\n  Ok(value)\n}\n\nmatch port(70000) {\n  Ok(value) => print $value\n  Err(problem) => print $problem.message\n}\n",
                core: Core::Desugared,
            },
            // Under each postfix guard, as a match arm's statement, as the
            // block of a `guard`, and where `error` and `fail` are locals.
            Case {
                sugar: "proc check(fail: Int, error: Str) -> Result[Int] {\n  fail \"negative\" when fail < 0\n  fail f\"odd: {error}\" unless fail % 2 == 0\n  guard fail < 100 else { fail error }\n  match fail {\n    0 => fail \"zero\"\n    else => Ok(fail)\n  }\n}\n",
                core: Core::Written(
                    "proc check(fail: Int, error: Str) -> Result[Int] {\n  if fail < 0 {\n    return Err(error.failure(\"negative\"))\n  }\n  if fail % 2 == 0 {\n  } else {\n    return Err(error.failure(f\"odd: {error}\"))\n  }\n  if fail < 100 {\n  } else { return Err(error.failure(error)) }\n  match fail {\n    0 => return Err(error.failure(\"zero\"))\n    else => Ok(fail)\n  }\n}\n",
                ),
            },
        ],
        SugarForm::Atomically => &[
            Case {
                sugar: "proc save_image(tag: Str, image: Path) [fs, process, error] {\n  # begin example\n  atomically replace image as partial {\n    run docker save --output $partial $tag\n    fs.fsync(partial)\n  }\n  # end example\n}\n\nlet root = fs.tempdir()?\nlet image = fp\"{root.host_path()?}/image.tar\"\nprint f\"{image.exists()?}\"\n",
                core: Core::Desugared,
            },
            // At the top level, nested, with a body that defers and leaves
            // early, and with a destination that is a block of its own. The
            // local that holds a destination is written under the name
            // `xsht desugar` gives it.
            Case {
                sugar: "let root = p\"/tmp\"\natomically replace fp\"{root}/out\" as partial {\n  defer { print \"outer\" }\n  for _ in range(2) {\n    atomically replace { fp\"{partial}.d/inner\" } as inner {\n      break when inner.exists()?\n    }\n  }\n}\n",
                core: Core::Written(
                    "let root = p\"/tmp\"\n{\n  let dest_1: Path = fp\"{root}/out\"\n  let partial: Path = fs.temp_sibling(dest_1)?\n  defer partial.remove(missing_ok: true)\n  {\n    defer { print \"outer\" }\n    for _ in range(2) {\n      {\n        let dest_1: Path = { fp\"{partial}.d/inner\" }\n        let inner: Path = fs.temp_sibling(dest_1)?\n        defer inner.remove(missing_ok: true)\n        {\n          if inner.exists()? {\n            break\n          }\n        }\n        inner.rename(to: dest_1, overwrite: true)?\n      }\n    }\n  }\n  partial.rename(to: dest_1, overwrite: true)?\n}\n",
                ),
            },
            // The words stay names: `replace` and `as` as the destination, the
            // bound name, and a match arm's statement.
            Case {
                sugar: "proc publish(target: Path, replace: Int) {\n  match replace {\n    0 => atomically replace target as as { print $as }\n    else => {\n      atomically replace target as replace {\n        print $replace\n      }\n    }\n  }\n}\n",
                core: Core::Written(
                    "proc publish(target: Path, replace: Int) {\n  match replace {\n    0 => {\n      {\n        let dest_1: Path = target\n        let as: Path = fs.temp_sibling(dest_1)?\n        defer as.remove(missing_ok: true)\n        { print $as }\n        as.rename(to: dest_1, overwrite: true)?\n      }\n    }\n    else => {\n      {\n        let dest_1: Path = target\n        let replace: Path = fs.temp_sibling(dest_1)?\n        defer replace.remove(missing_ok: true)\n        {\n          print $replace\n        }\n        replace.rename(to: dest_1, overwrite: true)?\n      }\n    }\n  }\n}\n",
                ),
            },
        ],
        SugarForm::ForIndex => &[
            Case {
                sugar: "proc number(names: List[Str]) [io] {\n  # begin example\n  for i, name in names {\n    print f\"{i + 1}. {name}\"\n  }\n  # end example\n}\n\nnumber([\"build\", \"test\"])\n",
                core: Core::Desugared,
            },
            // Nested, with a destructured item, a pipeline as the source, an
            // index named `index`, and a body that leaves early.
            Case {
                sugar: "type Entry = {name: Str, size: Int}\n\nstream sizes(entries: List[Entry]) -> Stream[Int] {\n  for row, {name, size} in entries {\n    continue when name == \"\"\n    for index, part in name.split(\"/\") |> where { . != \"\" } {\n      break when index > row\n      yield size + part.len()\n    }\n  }\n}\n",
                core: Core::Written(
                    "type Entry = {name: Str, size: Int}\n\nstream sizes(entries: List[Entry]) -> Stream[Int] {\n  for {index: row, value: {name, size}} in entries |> enumerate() {\n    if name == \"\" {\n      continue\n    }\n    for {index, value: part} in (name.split(\"/\") |> where { . != \"\" }) |> enumerate() {\n      if index > row {\n        break\n      }\n      yield size + part.len()\n    }\n  }\n}\n",
                ),
            },
        ],
        SugarForm::WaitUntil => &[
            Case {
                sugar: "proc await_socket(socket: Path) [fs, time, error] {\n  # begin example\n  wait until socket.exists() within 30s every 250ms\n  # end example\n}\n\nproc await_lease(lease: Path, patience: Duration) [fs, time, error] {\n  wait until ! lease.exists() within patience backoff 100ms..5s\n}\n\nlet root = fs.tempdir()?\nlet marker = fp\"{root.host_path()?}/ready\"\nmarker.write(\"\")\nawait_socket(marker)\nlet late = try { await_lease(marker, 20ms)? }\nprint f\"{late is Err(is Timeout)}\"\n",
                core: Core::Desugared,
            },
            // With the default interval, a fixed one, and a backoff; nested
            // in a loop and a match arm; with durations that are names. The
            // locals are written under the names `xsht desugar` gives them.
            Case {
                sugar: "let limits = {patience: 5s, step: 10ms}\nvar n = 0\nfor _ in range(2) {\n  wait until n > 3 within limits.patience\n  match n {\n    0 => wait until { n += 1\n    n > 1 } within 5s every limits.step\n    else => {\n      wait until n is Int within limits.patience backoff limits.step..limits.patience\n    }\n  }\n}\n",
                core: Core::Written(
                    "let limits = {patience: 5s, step: 10ms}\nvar n = 0\nfor _ in range(2) {\n  {\n    let delay_1: Duration = 100ms\n    (within limits.patience {\n      loop {\n        if n > 3 { break }\n        time.sleep(delay_1)\n      }\n    })?\n  }\n  match n {\n    0 => {\n      {\n        let delay_1: Duration = limits.step\n        (within 5s {\n          loop {\n            if { n += 1\n            n > 1 } { break }\n            time.sleep(delay_1)\n          }\n        })?\n      }\n    }\n    else => {\n      {\n        var delay_1: Duration = limits.step\n        let cap_1: Duration = limits.patience\n        (within limits.patience {\n          loop {\n            if n is Int { break }\n            time.sleep(delay_1)\n            delay_1 = if delay_1 > cap_1 / 2 { (cap_1) } else { delay_1 * 2 }\n          }\n        })?\n      }\n    }\n  }\n}\n",
                ),
            },
        ],
    }
}

fn parse(source: &str) -> ArenaProgram {
    let output = Parser::parse_source_arena_only(SourceId::new(0), source);
    assert!(
        output.diagnostics.is_empty(),
        "{source}\n{:?}",
        output.diagnostics
    );
    output.arena
}

struct Sugar {
    form: SugarForm,
    operands: ArenaRange,
    expansion: StmtId,
    span: Span,
}

/// Every sugar statement of a program, in the order the parser built them,
/// which is the order of `AstArena::sugar_expansions`.
fn sugar_statements(program: &ArenaProgram) -> Vec<Sugar> {
    (0..program.arena.stmt_tags.len())
        .filter_map(|index| {
            let stmt = program.arena.stmt(StmtId::from_index(index));
            let ArenaStmtKind::Sugar {
                form,
                operands,
                expansion,
            } = stmt.kind
            else {
                return None;
            };
            Some(Sugar {
                form,
                operands,
                expansion,
                span: stmt.span,
            })
        })
        .collect()
}

fn rows(range: ArenaRange) -> std::ops::Range<usize> {
    range.start as usize..range.start as usize + range.len as usize
}

fn span_counts(spans: impl Iterator<Item = Span>) -> BTreeMap<(usize, usize), usize> {
    let mut counts = BTreeMap::new();
    for span in spans {
        *counts.entry((span.start(), span.end())).or_default() += 1;
    }
    counts
}

fn within(inner: Span, outer: Span) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

#[test]
fn every_form_keeps_the_expansion_rules() {
    for form in SugarForm::ALL {
        let mut seen = false;
        for case in cases(form) {
            let program = parse(case.sugar);
            let arena = &program.arena;
            let source = case.sugar;
            let expr_spans = span_counts(
                (0..arena.expr_tags.len()).map(|index| arena.expr(ExprId::from_index(index)).span),
            );
            let stmt_spans = span_counts(
                (0..arena.stmt_tags.len()).map(|index| arena.stmt(StmtId::from_index(index)).span),
            );
            let block_spans = span_counts(arena.blocks.iter().map(|block| arena.span(block.span)));
            let count = |counts: &BTreeMap<(usize, usize), usize>, span: Span| {
                counts[&(span.start(), span.end())]
            };
            let sugars = sugar_statements(&program);
            assert_eq!(sugars.len(), arena.sugar_expansions.len(), "{source}");
            for (sugar, added) in sugars.iter().zip(arena.sugar_expansions.iter()) {
                seen |= sugar.form == form;
                let text = &source[sugar.span.range()];

                // Each operand is referenced once, and the expansion reaches
                // the operands in the order the user wrote them.
                let operands = arena
                    .sugar_operands(sugar.operands)
                    .iter()
                    .copied()
                    .filter(|operand| !matches!(operand, ArenaSugarOperand::Name(_)))
                    .collect::<Vec<_>>();
                let reached = expanded_walk(arena, source, &[sugar.expansion])
                    .visited
                    .into_iter()
                    .filter(|node| operands.contains(node))
                    .collect::<Vec<_>>();
                assert_eq!(reached, operands, "operands of `{text}`");

                // The root is the surface statement for every observer, and
                // it is not something a scan of a statement list collects.
                let root = arena.stmt(sugar.expansion);
                assert_eq!(root.span, sugar.span, "root span of `{text}`");
                assert!(
                    !matches!(
                        root.kind,
                        ArenaStmtKind::Use(_)
                            | ArenaStmtKind::Export(_)
                            | ArenaStmtKind::TypeDef(_)
                            | ArenaStmtKind::ErrorDef(_)
                            | ArenaStmtKind::Const { .. }
                            | ArenaStmtKind::Let { .. }
                            | ArenaStmtKind::Var { .. }
                            | ArenaStmtKind::ProcDef(_)
                            | ArenaStmtKind::CliMain(_)
                            | ArenaStmtKind::PureDef(_)
                            | ArenaStmtKind::StreamDef(_)
                            | ArenaStmtKind::SignalHook(_)
                    ),
                    "`{text}` expands to a declaration or binding: {:?}",
                    root.kind
                );
                assert!(
                    rows(added.stmts).contains(&sugar.expansion.index()),
                    "root of `{text}` was not built by its expansion"
                );

                // Every other added node has a span of its own inside the
                // surface statement. Checker facts are keyed by span.
                for index in rows(added.exprs) {
                    let id = ExprId::from_index(index);
                    assert!(arena.expr_is_synthetic(id));
                    let span = arena.expr(id).span;
                    assert!(within(span, sugar.span), "expression span in `{text}`");
                    assert_eq!(
                        count(&expr_spans, span),
                        1,
                        "expression span `{}` in `{text}` is shared",
                        &source[span.range()]
                    );
                }
                for index in rows(added.stmts) {
                    let id = StmtId::from_index(index);
                    assert!(arena.stmt_is_synthetic(id));
                    let span = arena.stmt(id).span;
                    assert!(within(span, sugar.span), "statement span in `{text}`");
                    // The root and the surface statement are the one pair
                    // that shares a span.
                    // A binding the expansion adds either binds a name the
                    // user wrote as an operand or a name no identifier can
                    // spell, so it never captures a name the body uses.
                    if let ArenaStmtKind::Let { target, .. }
                    | ArenaStmtKind::Var { target, .. }
                    | ArenaStmtKind::Const { target, .. } = arena.stmt(id).kind
                    {
                        let written = arena
                            .sugar_operands(sugar.operands)
                            .contains(&ArenaSugarOperand::BindingTarget(target));
                        let spellable = match &arena.binding_target(target).kind {
                            ArenaBindingTargetKind::Name(name) => name
                                .as_str()
                                .chars()
                                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_'),
                            ArenaBindingTargetKind::Record { .. } => true,
                        };
                        assert!(
                            written || !spellable,
                            "`{text}` binds a name of its own that the body could use"
                        );
                    }
                    let expected = if id == sugar.expansion { 2 } else { 1 };
                    assert_eq!(
                        count(&stmt_spans, span),
                        expected,
                        "statement span `{}` in `{text}` is shared",
                        &source[span.range()]
                    );
                }
                for index in rows(added.blocks) {
                    let id = BlockId::from_index(index);
                    assert!(arena.block_is_synthetic(id));
                    let span = arena.span(arena.block(id).span);
                    assert!(within(span, sugar.span), "block span in `{text}`");
                    assert_eq!(
                        count(&block_spans, span),
                        1,
                        "block span `{}` in `{text}` is shared",
                        &source[span.range()]
                    );
                }
            }
            // What the user wrote is never synthetic.
            for operand in sugars
                .iter()
                .flat_map(|sugar| arena.sugar_operands(sugar.operands))
            {
                match *operand {
                    ArenaSugarOperand::Expr(id) => assert!(!arena.expr_is_synthetic(id)),
                    ArenaSugarOperand::Block(id) => assert!(!arena.block_is_synthetic(id)),
                    ArenaSugarOperand::Stmt(id) => assert!(!arena.stmt_is_synthetic(id)),
                    ArenaSugarOperand::BindingTarget(_)
                    | ArenaSugarOperand::TypeExpr(_)
                    | ArenaSugarOperand::Name(_) => {}
                }
            }
        }
        assert!(seen, "no case uses {form:?}");
    }
}

/// A `guard` adds one rule to its `if`: the failure block must leave. The
/// expansion records that on the block the user wrote and on no other.
#[test]
fn a_guard_requires_only_its_failure_block_to_exit() {
    let source = "for raw in [1, 2] {\n  continue unless raw > 0\n  guard raw > 1 else {\n    if raw == 0 { break } else { continue }\n  }\n  if raw > 2 {} else { continue }\n}\n";
    let program = parse(source);
    let arena = &program.arena;
    let required = (0..arena.blocks.len())
        .map(BlockId::from_index)
        .filter(|id| arena.block_must_exit(*id))
        .map(|id| &source[arena.span(arena.block(id).span).range()])
        .collect::<Vec<_>>();
    assert_eq!(
        required,
        ["{\n    if raw == 0 { break } else { continue }\n  }"]
    );
}

/// Reading each sugar statement as its expansion gives the same program as
/// the hand-written core source, node for node.
#[test]
fn every_form_expands_to_its_stated_core_program() {
    for form in SugarForm::ALL {
        assert!(
            cases(form)
                .iter()
                .any(|case| matches!(case.core, Core::Written(_))),
            "no case states the expansion of {form:?} by hand"
        );
        for case in cases(form) {
            let sugar = parse(case.sugar);
            let desugared;
            let core_source = match case.core {
                Core::Written(core) => core,
                Core::Desugared => {
                    let output = Formatter::new().desugar_source(SourceId::new(0), case.sugar);
                    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                    desugared = output.formatted;
                    &desugared
                }
            };
            let core = parse(core_source);
            assert!(
                sugar_statements(&core).is_empty(),
                "the core program still uses sugar:\n{core_source}"
            );
            let sugar_roots = sugar.statement_ids().collect::<Vec<_>>();
            let core_roots = core.statement_ids().collect::<Vec<_>>();
            // A local an expansion binds under a name no identifier can spell
            // reads as the name `xsht desugar` prints for it, which is the
            // one a core program can write.
            let mut expanded = expanded_walk(&sugar.arena, case.sugar, &sugar_roots).text;
            for (hidden, printed) in super::super::hidden_names(&sugar.arena, case.sugar) {
                expanded = expanded.replace(
                    &format!("{:?}", hidden.as_str().as_str()),
                    &format!("{printed:?}"),
                );
            }
            assert_eq!(
                expanded,
                expanded_walk(&core.arena, core_source, &core_roots).text,
                "{form:?}:\n{}",
                case.sugar
            );
        }
    }
}

/// One golden case of `formal/Xsh/Syntax/Sugar.lean`.
struct LeanCase {
    name: String,
    source: String,
    text: String,
}

/// The value of a one-line Lean string literal.
fn lean_string(literal: &str) -> String {
    let inner = literal
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| panic!("not a one-line Lean string: {literal}"));
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            other => panic!("unsupported Lean escape \\{other:?} in {literal}"),
        }
    }
    out
}

/// The golden cases of `Sugar.lean`: each `def NAME : Golden where` with its
/// `source :=` and `text :=` lines, each proved by `theorem NAME_renders`.
fn lean_cases() -> Vec<LeanCase> {
    let lean = include_str!("../../../formal/Xsh/Syntax/Sugar.lean");
    let mut cases = Vec::new();
    let mut lines = lean.lines();
    while let Some(line) = lines.next() {
        let Some(name) = line
            .strip_prefix("def ")
            .and_then(|rest| rest.strip_suffix(" : Golden where"))
        else {
            continue;
        };
        let mut field = |key: &str| {
            let line = lines.next().unwrap_or_default();
            let value = line
                .strip_prefix(&format!("  {key} := "))
                .unwrap_or_else(|| panic!("case {name} has no `{key} :=` line where expected"));
            lean_string(value)
        };
        let source = field("source");
        let _surface = lines.next();
        let mut text_line = lines.next().unwrap_or_default();
        // A surface tree may take more than one line.
        while !text_line.starts_with("  text := ") {
            text_line = lines
                .next()
                .unwrap_or_else(|| panic!("case {name} has no `text :=` line"));
        }
        let text = lean_string(text_line.strip_prefix("  text := ").unwrap_or_default());
        assert!(
            lean.contains(&format!(
                "theorem {name}_renders : {name}.rendered = {name}.text := by"
            )),
            "case {name} has no theorem {name}_renders"
        );
        cases.push(LeanCase {
            name: name.to_string(),
            source,
            text,
        });
    }
    cases
}

/// `Sugar.lean` defines every sugar form by its expansion and proves what
/// `xsht desugar` prints for each of its golden cases. The formatter must
/// print exactly that text for each case's source.
#[test]
fn lean_sugar_cases_are_what_xsht_desugar_prints() {
    let cases = lean_cases();
    assert!(cases.len() >= SugarForm::ALL.len(), "too few Lean cases");
    for case in cases {
        let output = Formatter::new().desugar_source(SourceId::new(0), &case.source);
        assert!(
            output.diagnostics.is_empty(),
            "{}: {:?}",
            case.name,
            output.diagnostics
        );
        assert_eq!(
            output.formatted, case.text,
            "`xsht desugar` of Lean case {} differs from the text Sugar.lean proves",
            case.name
        );
    }
}
