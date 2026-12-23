//! Replays `formal/corpora/EffectSolverCases.txt`, which
//! `formal/scripts/EffectSolverCases.lean` writes from the Lean effect solver
//! (`Effects/JointSolver.lean`) and the lexical bounds (`Effects/Bounds.lean`).
//! CI regenerates the corpus and compares it with the committed file, so these
//! tests check the Rust solver and checker against the Lean definitions.
//!
//! * A `graph` block builds an [`EffectGraph`] with the same declarations,
//!   direct requirements, unknown dependencies and calls, solves it with
//!   `solve_with_external`, and compares each declaration's known effects and
//!   unknown chain with the Lean solution.
//! * A `bounds` row checks a callee with a declared clause, called from a caller
//!   with an optional clause inside nested `without` blocks, and compares
//!   whether the checker reports an effect error with `Bounds.scopedCheck`.
//! * A `form` row checks a concrete ordinary language form instead of a callee,
//!   with its direct requirements classified by Lean.

use super::infer_effects::{EffectDeclarationId, EffectGraph, EffectSummary};
use super::Checker;
use crate::diagnostic::{DiagnosticCode, Severity};
use crate::sema::effects::{EffectExpr, EffectSet};
use crate::source::{SourceId, Span};
use crate::syntax::node::Effect;
use crate::syntax::parser::Parser;
use std::collections::BTreeMap;

const CORPUS: &str = include_str!("../../../formal/corpora/EffectSolverCases.txt");

fn number(text: &str) -> usize {
    let n: usize = text.parse().unwrap_or_else(|_| panic!("invalid number `{text}`"));
    assert_eq!(n.to_string(), text, "noncanonical number `{text}`");
    n
}

fn effects(bits: usize) -> Vec<Effect> {
    assert!(bits < 1 << Effect::ALL.len(), "effect set {bits} is outside the domain");
    Effect::ALL.into_iter().enumerate().filter(|(index, _)| bits >> index & 1 == 1).map(|(_, effect)| effect).collect()
}

fn chain(text: &str) -> Vec<String> {
    if text == "-" { Vec::new() } else { text.split('/').map(str::to_owned).collect() }
}

fn declaration(source: usize, offset: usize) -> EffectDeclarationId {
    EffectDeclarationId { namespace: None, body: Span::new(SourceId::new(source), offset, offset + 1) }
}

struct Node {
    name: String,
    declared: Option<usize>,
    direct: usize,
    unknown: Option<String>,
}

enum Target {
    Local(usize),
    External(usize, Vec<String>),
}

struct GraphCase {
    index: usize,
    nodes: Vec<Node>,
    calls: Vec<(usize, Target, bool)>,
    solved: Vec<(usize, String)>,
}

impl GraphCase {
    fn solve(&self) -> Vec<(usize, String)> {
        let mut graph = EffectGraph::default();
        for (i, node) in self.nodes.iter().enumerate() {
            graph.declare(declaration(0, i), node.name.clone(), true, node.declared.map(effects));
        }
        for (i, node) in self.nodes.iter().enumerate() {
            for effect in effects(node.direct) {
                graph.require(Some(declaration(0, i)), effect, false);
            }
            if let Some(name) = &node.unknown {
                graph.unknown(Some(declaration(0, i)), name.clone());
            }
        }
        let mut external = BTreeMap::new();
        for (site, (owner, target, capture)) in self.calls.iter().enumerate() {
            let target = match target {
                Target::Local(j) => {
                    assert!(*j < self.nodes.len(), "graph {}: call to a missing node", self.index);
                    declaration(0, *j)
                }
                Target::External(bits, unknown_chain) => {
                    let id = declaration(1, site);
                    let mut summary = EffectSummary::default();
                    summary.known = EffectExpr::finite(EffectSet::new(effects(*bits)));
                    summary.unknown_chain = unknown_chain.clone();
                    external.insert(id, summary);
                    id
                }
            };
            graph.call(Some(declaration(0, *owner)), target, *capture, None);
        }
        let summaries = graph.solve_with_external(&external).unwrap_or_else(|failure| panic!("graph {}: {failure:?}", self.index));
        (0..self.nodes.len())
            .map(|i| {
                let summary = &summaries[&declaration(0, i)];
                let chain = if summary.unknown_chain.is_empty() { "-".to_owned() } else { summary.unknown_chain.join("/") };
                (summary.known.direct().bits() as usize, chain)
            })
            .collect()
    }
}

struct BoundsCase {
    clause: Option<usize>,
    path: Vec<Vec<Effect>>,
    callee: usize,
    accepted: bool,
}

impl BoundsCase {
    fn clause_text(effects_bits: usize) -> String {
        let names: Vec<&str> = effects(effects_bits).iter().map(Effect::as_str).collect();
        format!("[{}]", names.join(", "))
    }

    fn source(&self) -> String {
        let callee = format!("proc callee() {} {{}}\n", Self::clause_text(self.callee));
        callee + &caller_source(self.clause, &self.path, "callee()")
    }

    fn rust_accepts(&self) -> bool {
        rust_accepts(&self.source())
    }
}

fn caller_source(clause: Option<usize>, path: &[Vec<Effect>], body: &str) -> String {
    let clause = clause.map(|bits| format!(" {}", BoundsCase::clause_text(bits))).unwrap_or_default();
    let mut source = format!("proc caller(){clause} {{\n");
    for group in path {
        let names: Vec<&str> = group.iter().map(Effect::as_str).collect();
        source.push_str(&format!("without {} {{\n", names.join(", ")));
    }
    source.push_str(body);
    source.push('\n');
    source.push_str(&"}\n".repeat(path.len() + 1));
    source
}

fn rust_accepts(source: &str) -> bool {
    let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
    assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
    let checked = Checker::check_arena(&parsed.arena, source);
    let errors: Vec<_> = checked.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(
        errors.iter().all(|d| matches!(d.code, Some(DiagnosticCode::CheckEffectViolation | DiagnosticCode::CheckWithoutEffect))),
        "{source}\nunexpected diagnostics: {errors:?}"
    );
    errors.is_empty()
}

struct FormCase {
    name: String,
    clause: Option<usize>,
    path: Vec<Vec<Effect>>,
    accepted: bool,
}

impl FormCase {
    fn source(&self) -> String {
        // The operands, discarded results and body below isolate the form's
        // own requirements rather than adding independent host operations.
        let body = match self.name.as_str() {
            "run-status" => "let _ = run.status true",
            "spawn" => "let _ = spawn run true",
            "cd" => r#"let _ = cd (p".") { 42 }"#,
            "wait-until" => "wait until true within 1ms",
            other => panic!("unknown form `{other}`"),
        };
        caller_source(self.clause, &self.path, body)
    }
}

fn parse_path(path: &str) -> Vec<Vec<Effect>> {
    if path == "-" { Vec::new() } else {
        path.split('/').map(|group| group.split(',').map(effect_named).collect()).collect()
    }
}

fn accepted(verdict: &str) -> bool {
    match verdict {
        "ok" => true,
        "reject" => false,
        other => panic!("unknown verdict `{other}`"),
    }
}

fn effect_named(name: &str) -> Effect {
    Effect::ALL.into_iter().find(|effect| effect.as_str() == name).unwrap_or_else(|| panic!("unknown effect `{name}`"))
}

fn current(graphs: &mut [GraphCase]) -> &mut GraphCase {
    graphs.last_mut().expect("row before the first graph")
}

fn corpus() -> (Vec<GraphCase>, Vec<BoundsCase>, Vec<FormCase>) {
    let mut lines = CORPUS.lines();
    assert_eq!(lines.next(), Some("effect-solver-v1"), "missing corpus header");
    let mut graphs: Vec<GraphCase> = Vec::new();
    let mut bounds = Vec::new();
    let mut forms = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            ["graph", index, _] => {
                assert_eq!(number(index), graphs.len(), "graphs are numbered in order");
                graphs.push(GraphCase { index: graphs.len(), nodes: Vec::new(), calls: Vec::new(), solved: Vec::new() });
            }
            ["node", index, name, declared, direct, unknown] => {
                let graph = current(&mut graphs);
                assert_eq!(number(index), graph.nodes.len(), "nodes are numbered in order");
                graph.nodes.push(Node {
                    name: (*name).to_owned(),
                    declared: (*declared != "-").then(|| number(declared)),
                    direct: number(direct),
                    unknown: (*unknown != "-").then(|| (*unknown).to_owned()),
                });
            }
            ["call", owner, "local", target, capture] => {
                current(&mut graphs).calls.push((number(owner), Target::Local(number(target)), number(capture) == 1));
            }
            ["call", owner, "external", bits, unknown_chain, capture] => {
                current(&mut graphs).calls.push((number(owner), Target::External(number(bits), chain(unknown_chain)), number(capture) == 1));
            }
            ["solved", index, bits, unknown_chain] => {
                let graph = current(&mut graphs);
                assert_eq!(number(index), graph.solved.len(), "solutions are numbered in order");
                graph.solved.push((number(bits), (*unknown_chain).to_owned()));
            }
            ["bounds", clause, path, callee, verdict] => {
                bounds.push(BoundsCase {
                    clause: (*clause != "-").then(|| number(clause)),
                    path: parse_path(path),
                    callee: number(callee),
                    accepted: accepted(verdict),
                });
            }
            ["form", name, clause, path, verdict] => {
                forms.push(FormCase {
                    name: (*name).to_owned(),
                    clause: (*clause != "-").then(|| number(clause)),
                    path: parse_path(path),
                    accepted: accepted(verdict),
                });
            }
            _ => panic!("malformed corpus row `{line}`"),
        }
    }
    (graphs, bounds, forms)
}

#[test]
fn rust_effect_solver_matches_the_lean_joint_solver() {
    let (graphs, _, _) = corpus();
    assert_eq!(graphs.len(), 400, "incomplete corpus");
    for graph in &graphs {
        assert_eq!(graph.solved.len(), graph.nodes.len(), "graph {}: incomplete solution", graph.index);
        assert_eq!(graph.solve(), graph.solved, "graph {}: Rust and Lean disagree", graph.index);
    }
}

#[test]
fn rust_effect_bounds_match_the_lean_scoped_check() {
    let (_, bounds, _) = corpus();
    assert_eq!(bounds.len(), 7 * 9 * 64, "incomplete corpus");
    for case in &bounds {
        assert_eq!(case.rust_accepts(), case.accepted, "Rust and Lean disagree on\n{}", case.source());
    }
}


#[test]
fn production_matches_lean_ordinary_form_effects() {
    let (_, _, forms) = corpus();
    assert_eq!(forms.len(), 4 * 10 * 8, "incomplete form corpus");
    for name in ["run-status", "spawn", "cd", "wait-until"] {
        let cases = forms.iter().filter(|case| case.name == name).collect::<Vec<_>>();
        assert_eq!(cases.len(), 10 * 8, "{name}: incomplete corpus");
        assert!(cases.iter().any(|case| case.accepted) && cases.iter().any(|case| !case.accepted),
            "{name}: missing positive or negative controls");
        for case in cases {
            let source = case.source();
            assert_eq!(rust_accepts(&source), case.accepted, "{name}: Rust and Lean disagree on\n{source}");
        }
    }
}
