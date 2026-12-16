use xsh::diagnostic::{Diagnostic, DiagnosticCode, Label, Severity};
use xsh::execution::{evaluator::PreparedPureToolPolicy, value::{RecordMap, Value}};
use xsh::frontend::check::Type;
use xsh::frontend::source::Span;
use xsh::frontend::syntax::arena::{
    ArenaBindingTargetKind, ArenaCallArgKind, ArenaExprKind, ArenaExprOrRun, ArenaStmtKind, StmtId,
};
use xsh::frontend::syntax::token::TokenTag;

use std::{cell::Cell, time::Instant};
thread_local! { static RELEX_NS: Cell<u128> = const { Cell::new(0) }; }
static ATTRIBUTION: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();

static POLICY: std::sync::OnceLock<Result<PreparedPureToolPolicy, String>> = std::sync::OnceLock::new();

fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(RecordMap::Dynamic(fields.into_iter().map(|(name, value)| (name.into(), value)).collect()))
}

fn offset(n: usize) -> Value {
    Value::Int(i64::try_from(n).expect("source offsets fit i64"))
}

// Keep the exact per-statement lexer boundary: a nested statement is seen
// separately by the linter's block hook, and its range is not a parser API.
fn tokens(source: &str, span: Span, origin: usize) -> Value {
    let Some(text) = source.get(span.range()) else { return Value::List(Vec::new()) };
    let start = ATTRIBUTION.get().is_some_and(Option::is_some).then(Instant::now);
    let table = xsh::frontend::syntax::lexer::Lexer::new(span.source_id, text).lex_compact().token_table;
    if let Some(start) = start { RELEX_NS.with(|n| n.set(n.get() + start.elapsed().as_nanos())); }
    let base = span.start() - origin;
    Value::List((0..table.len()).filter_map(|index| {
        let tag = match table.tag_at(index)? {
            TokenTag::Eof => return None,
            TokenTag::Ident => "Ident",
            TokenTag::LBracket => "LBracket",
            TokenTag::RBracket => "RBracket",
            TokenTag::LBrace => "LBrace",
            TokenTag::DollarLBrace => "DollarLBrace",
            TokenTag::RBrace => "RBrace",
            TokenTag::Dot => "Dot",
            TokenTag::LParen => "LParen",
            TokenTag::RParen => "RParen",
            TokenTag::Int => "Int",
            TokenTag::String => "String",
            _ => "Other",
        };
        let start = table.start_at(index)?;
        let end = table.end_at(index, text)?;
        text.get(start..end)?;
        Some(record([("tag", Value::Str(tag.into())), ("start", offset(base + start)), ("end", offset(base + end))]))
    }).collect())
}

fn split_binding(linter: &super::Linter<'_>, statement: StmtId, origin: usize) -> Option<Value> {
    let arena = linter.arena;
    let ArenaStmtKind::Let { target, initializer: ArenaExprOrRun::Expr(initializer), .. } = arena.stmt(statement).kind else { return None };
    let ArenaBindingTargetKind::Name(name) = arena.binding_target(target).kind else { return None };
    let ArenaExprKind::Call { callee, args } = arena.expr(initializer).kind else { return None };
    let ArenaExprKind::Field { base, name: method } = arena.expr(callee).kind else { return None };
    if method.as_str().as_str() != "split" || linter.expr_types.get(&arena.expr(base).span) != Some(&Type::Str) { return None }
    let [separator] = arena.call_args(args) else { return None };
    let ArenaCallArgKind::Positional(separator) = separator.kind else { return None };
    Some(record([
        ("name", Value::Str(name.to_string().into())),
        ("separator", tokens(linter.source, arena.expr(separator).span, origin)),
    ]))
}

pub(super) fn lint_positional_text(linter: &mut super::Linter<'_>, statements: &[StmtId]) {
    match policy_findings(linter, statements) {
        Ok(findings) => linter.diagnostics.extend(findings),
        Err(error) => linter.diagnostics.push(Diagnostic::error(format!("XSHT positional text policy failed: {error}"))
            .with_code(DiagnosticCode::LintPreferTextPattern)),
    }
}

fn policy_findings(linter: &super::Linter<'_>, statements: &[StmtId]) -> Result<Vec<Diagnostic>, String> {
    let Some((first, rest)) = statements.split_first() else { return Ok(Vec::new()) };
    let first = linter.arena.stmt(*first).span;
    let last = rest.last().map_or(first, |last| linter.arena.stmt(*last).span);
    let Some(source) = linter.source.get(first.start()..last.end()) else { return Ok(Vec::new()) };
    if !source.contains("split") && !source.contains("starts_with") { return Ok(Vec::new()) }
    let mode = *ATTRIBUTION.get_or_init(|| match std::env::var("XSH488_ATTRIBUTION").as_deref() {
        Ok("full") => Some(false),
        Ok("stub") => Some(true),
        _ => None,
    });
    if mode.is_some() { RELEX_NS.with(|n| n.set(0)); }
    let project = mode.map(|_| Instant::now());
    let rows = statements.iter().map(|&statement| {
        let span = linter.arena.stmt(statement).span;
        record([
            ("start", offset(span.start() - first.start())),
            ("end", offset(span.end() - first.start())),
            ("tokens", tokens(linter.source, span, first.start())),
            ("split", split_binding(linter, statement, first.start()).unwrap_or(Value::Null)),
        ])
    }).collect();
    let args = [Value::Str(source.into()), Value::List(rows)];
    let project_ns = project.map(|time| time.elapsed().as_nanos());
    let policy = POLICY.get_or_init(|| PreparedPureToolPolicy::prepare(
        "<xsht:positional-text>", include_str!("../../../dev/tooling/lint_text_pattern.xsh"), &["positional_text", "attribution_stub"],
    )).as_ref().map_err(Clone::clone)?;
    let eval = mode.map(|_| Instant::now());
    let entry = if mode == Some(true) { "attribution_stub" } else { "positional_text" };
    let result = policy.evaluate(entry, &args)?;
    let eval_ns = eval.map(|time| time.elapsed().as_nanos());
    let Value::List(advice) = result else {
        return Err("expected a list of notes".into());
    };
    if let (Some(project_ns), Some(eval_ns)) = (project_ns, eval_ns) {
        let relex_ns = RELEX_NS.with(Cell::get);
        eprintln!("XSH488_ATTR {} {} {} {} {} {}", statements.len(), source.len(), relex_ns, project_ns, eval_ns, advice.len());
    }
    advice.into_iter().map(|row| {
        let Value::Record(row) = row else { return Err("expected a note record".into()) };
        let field = |key: &str| row.iter().find_map(|(name, value)| (name == key).then_some(value));
        let (Some(Value::Bool(split)), Some(Value::Int(start)), Some(Value::Int(end)), Some(Value::Str(detail))) =
            (field("split"), field("start"), field("end"), field("detail")) else { return Err("invalid note fields".into()) };
        let start = usize::try_from(*start).map_err(|_| "invalid note start")?;
        let end = usize::try_from(*end).map_err(|_| "invalid note end")?;
        if source.get(start..end).is_none() { return Err("note span is outside the block".into()) }
        let message = if *split {
            "pieces of a split are read by position; a text pattern names them"
        } else {
            "a prefix test and a slice at its length say one thing twice; a text pattern says it once"
        };
        let diagnostic = Diagnostic::new(Severity::Note, message)
            .with_code(DiagnosticCode::LintPreferTextPattern)
            .with_label(Label::secondary(Span::new(first.source_id, first.start() + start, first.start() + end), detail.to_string()));
        Ok(if *split {
            diagnostic.with_note("the pattern must match the whole text, and its last hole takes the rest, including any further separator")
        } else { diagnostic })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{LintOptions, Linter};
    use xsh::diagnostic::{Diagnostic, DiagnosticCode};
    use xsh::frontend::check::Checker;
    use xsh::frontend::source::SourceId;
    use xsh::frontend::syntax::parser::Parser;

    fn notes(source: &str, enabled: bool) -> Vec<Diagnostic> {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        Linter::lint(
            &parsed.arena,
            source,
            LintOptions {
                checked_output: Some(std::sync::Arc::new(checked.clone())),
                expr_types: checked.expr_types,
                prefer_text_pattern: enabled,
                ..LintOptions::default()
            },
        )
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.code == Some(DiagnosticCode::LintPreferTextPattern))
        .collect()
    }

    const SHAPES: &str = "pure probe(line: Str) -> Str {\n  let parts = line.split(\"=\")\n  let key = parts[0]\n  let value = parts[1]\n  if line.starts_with(\"#define \") {\n    return line.byte_slice(8, line.byte_len() - 8)\n  }\n\n  key + value\n}\n";

    #[test]
    fn positional_text_shapes_are_noted_without_a_fix() {
        let diagnostics = notes(SHAPES, true);
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.fix_hints.is_empty())
        );
        let labels: Vec<_> = diagnostics
            .iter()
            .filter_map(|diagnostic| diagnostic.labels[0].message.clone())
            .collect();
        assert!(
            labels.iter().any(|label| label.contains("f\"{a}={b}\"")),
            "{labels:?}"
        );
        assert!(
            labels
                .iter()
                .any(|label| label.contains("f\"#define {rest}\" = line")),
            "{labels:?}"
        );
    }

    #[test]
    fn the_rule_is_opt_in() {
        assert!(notes(SHAPES, false).is_empty());
    }

    /// One piece read, a computed position, a separator with an escape, a
    /// list that is not a split, and a slice at another offset are left
    /// alone.
    #[test]
    fn other_shapes_are_left_alone() {
        let source = "pure probe(line: Str, at: Int, items: List[Str]) -> Str {\n  let first = line.split(\",\")\n  let head = first[0]\n  let second = line.split(\":\")\n  let pick = second[at] + second[at + 1]\n  let third = line.split(\"\\t\")\n  let tabbed = third[0] + third[1]\n  let pair = items[0] + items[1]\n  if line.starts_with(\"ab\") {\n    return line.byte_slice(3, 1)\n  }\n\n  head + pick + tabbed + pair\n}\n";
        assert!(notes(source, true).is_empty(), "{:?}", notes(source, true));
    }
}
