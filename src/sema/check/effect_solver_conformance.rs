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
        let mut source = format!("proc callee() {} {{}}\n", Self::clause_text(self.callee));
        let clause = self.clause.map(|bits| format!(" {}", Self::clause_text(bits))).unwrap_or_default();
        source.push_str(&format!("proc caller(){clause} {{\n"));
        for group in &self.path {
            let names: Vec<&str> = group.iter().map(Effect::as_str).collect();
            source.push_str(&format!("without {} {{\n", names.join(", ")));
        }
        source.push_str("callee()\n");
        source.push_str(&"}\n".repeat(self.path.len() + 1));
        source
    }

    fn rust_accepts(&self) -> bool {
        let source = self.source();
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let errors: Vec<_> = checked.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(
            errors.iter().all(|d| matches!(d.code, Some(DiagnosticCode::CheckEffectViolation | DiagnosticCode::CheckWithoutEffect))),
            "{source}\nunexpected diagnostics: {errors:?}"
        );
        errors.is_empty()
    }
}

fn effect_named(name: &str) -> Effect {
    Effect::ALL.into_iter().find(|effect| effect.as_str() == name).unwrap_or_else(|| panic!("unknown effect `{name}`"))
}

fn current(graphs: &mut [GraphCase]) -> &mut GraphCase {
    graphs.last_mut().expect("row before the first graph")
}

fn corpus() -> (Vec<GraphCase>, Vec<BoundsCase>) {
    let mut lines = CORPUS.lines();
    assert_eq!(lines.next(), Some("effect-solver-v1"), "missing corpus header");
    let mut graphs: Vec<GraphCase> = Vec::new();
    let mut bounds = Vec::new();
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
                let path = if *path == "-" {
                    Vec::new()
                } else {
                    path.split('/').map(|group| group.split(',').map(effect_named).collect()).collect()
                };
                bounds.push(BoundsCase {
                    clause: (*clause != "-").then(|| number(clause)),
                    path,
                    callee: number(callee),
                    accepted: match *verdict {
                        "ok" => true,
                        "reject" => false,
                        other => panic!("unknown verdict `{other}`"),
                    },
                });
            }
            _ => panic!("malformed corpus row `{line}`"),
        }
    }
    (graphs, bounds)
}

#[test]
fn rust_effect_solver_matches_the_lean_joint_solver() {
    let (graphs, _) = corpus();
    assert_eq!(graphs.len(), 400, "incomplete corpus");
    for graph in &graphs {
        assert_eq!(graph.solved.len(), graph.nodes.len(), "graph {}: incomplete solution", graph.index);
        assert_eq!(graph.solve(), graph.solved, "graph {}: Rust and Lean disagree", graph.index);
    }
}

#[test]
fn rust_effect_bounds_match_the_lean_scoped_check() {
    let (_, bounds) = corpus();
    assert_eq!(bounds.len(), 7 * 9 * 64, "incomplete corpus");
    for case in &bounds {
        assert_eq!(case.rust_accepts(), case.accepted, "Rust and Lean disagree on\n{}", case.source());
    }
}
