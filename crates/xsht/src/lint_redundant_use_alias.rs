use xsh::diagnostic::{Diagnostic, DiagnosticCode, FixHint, Label};
use xsh::frontend::check::CheckBundleView;
use xsh::frontend::source::Span;
use xsh::frontend::syntax::arena::ArenaStmtKind;
use xsh::execution::{
    evaluator::PreparedPureToolPolicy,
    value::{RecordMap, Value},
};

static POLICY: std::sync::OnceLock<Result<PreparedPureToolPolicy, String>> = std::sync::OnceLock::new();

pub(super) fn lint_redundant_use_aliases(view: &CheckBundleView<'_>, source: &str) -> Vec<Diagnostic> {
    match script_findings(view, source) {
        Ok(diagnostics) => diagnostics,
        Err(error) => vec![Diagnostic::error(format!("XSHT import policy failed: {error}"))
            .with_code(DiagnosticCode::LintRedundantUseAlias)],
    }
}

static ORDER: std::sync::OnceLock<Result<PreparedPureToolPolicy, String>> = std::sync::OnceLock::new();
const IMPORT_POLICY: &str = include_str!("../../../dev/tooling/lint_imports.xsh");

fn field<'a>(record: &'a RecordMap, key: &str) -> Option<&'a Value> {
    record.iter().find_map(|(spelling, value)| (spelling == key).then_some(value))
}

pub(super) fn import_order(source: &str, rows: Vec<Value>) -> Result<Option<(bool, String)>, String> {
    let policy = ORDER.get_or_init(|| PreparedPureToolPolicy::prepare("<xsht:lint-imports>", IMPORT_POLICY, "import_order"))
        .as_ref().map_err(Clone::clone)?;
    match policy.evaluate(&[Value::Str(source.into()), Value::List(rows)])? {
        Value::Null => Ok(None),
        Value::Record(advice) => {
            match (field(&advice, "manual"), field(&advice, "replacement")) {
                (Some(Value::Bool(manual)), Some(Value::Str(replacement))) => Ok(Some((*manual, replacement.to_string()))),
                _ => Err("invalid import ordering advice".into()),
            }
        }
        _ => Err("expected import-order advice".into()),
    }
}

fn script_findings(view: &CheckBundleView<'_>, source: &str) -> Result<Vec<Diagnostic>, String> {
    let arena = &view.program().arena;
    let mut source_id = None;
    let mut imports = Vec::new();
    for id in view.statement_ids() {
        let statement = arena.stmt(id);
        let ArenaStmtKind::Use(id) = statement.kind else { continue };
        let import = arena.use_stmt(id);
        let name = |name: Option<xsh::frontend::symbols::Name>| name.map_or(Value::Null, |name| Value::Str(name.to_string().into()));
        let span = statement.span;
        if source_id.is_some_and(|id| id != span.source_id) {
            return Err("imports crossed source snapshots".into());
        }
        source_id = Some(span.source_id);
        imports.push(Value::Record(RecordMap::Dynamic(std::collections::BTreeMap::from([
            ("kind".into(), Value::Str("use".into())),
            ("name".into(), name(import.alias)),
            ("import_binding".into(), name(arena.names(import.path).last())),
            ("start".into(), Value::Int(i64::try_from(span.start()).expect("source offsets fit i64"))),
            ("end".into(), Value::Int(i64::try_from(span.end()).expect("source offsets fit i64"))),
        ]))));
    }
    let Some(source_id) = source_id else { return Ok(Vec::new()) };
    let policy = POLICY.get_or_init(|| {
        PreparedPureToolPolicy::prepare(
            "<xsht:lint-imports>",
            IMPORT_POLICY,
            "alias_findings",
        )
    }).as_ref().map_err(Clone::clone)?;
    let result = policy.evaluate(&[Value::Str(source.into()), Value::List(imports)])?;
    let Value::List(findings) = result else { return Err("expected a list of findings".into()) };
    let text = |record: &RecordMap, key: &str| match field(record, key) {
        Some(Value::Str(text)) => Ok(text.to_string()),
        _ => Err(format!("invalid policy text field {key}")),
    };
    let checked_span = |record: &RecordMap| -> Result<Span, String> {
        let offset = |key: &str| match field(record, key) {
            Some(Value::Int(value)) => usize::try_from(*value).map_err(|_| format!("invalid policy offset {key}")),
            _ => Err(format!("invalid policy field {key}")),
        };
        let start = offset("start")?;
        let end = offset("end")?;
        if source.get(start..end).is_none() {
            return Err("policy span is outside the original source".into());
        }
        Ok(Span::new(source_id, start, end))
    };
    findings.into_iter().map(|finding| {
        let Value::Record(finding) = finding else { return Err("expected a finding record".into()) };
        if text(&finding, "code")? != DiagnosticCode::LintRedundantUseAlias.name()
            || text(&finding, "severity")? != "warning"
        {
            return Err("import policy returned an unknown diagnostic".into());
        }
        let span = checked_span(&finding)?;
        let mut diagnostic = Diagnostic::warning(text(&finding, "message")?)
            .with_code(DiagnosticCode::LintRedundantUseAlias)
            .with_label(Label::primary(span, text(&finding, "label")?));
        match field(&finding, "deletion") {
            Some(Value::Null) => {}
            Some(Value::Record(edit)) => {
                let edit = checked_span(edit)?;
                if edit.start() < span.start() || edit.end() > span.end() || edit.is_empty() {
                    return Err("policy deletion lies outside its diagnostic".into());
                }
                diagnostic = diagnostic.with_fix_hint(FixHint::deletion(edit, "drop the redundant alias"));
            }
            _ => return Err("invalid policy deletion".into()),
        }
        Ok(diagnostic)
    }).collect()
}

/// `use a.b` already binds `b`, so `use a.b as b` says the same thing twice.
/// Dropping the alias leaves the binding, and so the program, unchanged.
#[cfg(test)]
fn legacy_findings(view: &CheckBundleView<'_>, source: &str) -> Vec<Diagnostic> {
    let program = view.program();
    let mut diagnostics = Vec::new();
    for statement in view.statement_ids() {
        let stmt = program.arena.stmt(statement);
        let ArenaStmtKind::Use(id) = stmt.kind else {
            continue;
        };
        let import = program.arena.use_stmt(id);
        let (Some(alias), Some(bound)) = (import.alias, program.arena.names(import.path).last())
        else {
            continue;
        };
        if alias != bound {
            continue;
        }
        let span = stmt.span;
        let mut diagnostic = Diagnostic::warning(format!(
            "`as {alias}` repeats the name this `use` already binds"
        ))
        .with_code(DiagnosticCode::LintRedundantUseAlias)
        .with_label(Label::primary(span, "the last path segment is the binding"));
        if let Some(alias_clause) = alias_clause_span(source, span, &alias.as_str()) {
            diagnostic = diagnostic
                .with_fix_hint(FixHint::deletion(alias_clause, "drop the redundant alias"));
        }
        diagnostics.push(diagnostic);
    }
    diagnostics
}

/// The ` as ALIAS` clause of a `use PATH as ALIAS` statement written on one
/// line with nothing between its words but blanks. Any other layout (a
/// comment or a line break inside the statement) gets the warning without a
/// fix, because deleting text there could drop the comment.
#[cfg(test)]
fn alias_clause_span(source: &str, statement: Span, alias: &str) -> Option<Span> {
    let text = source.get(statement.start()..statement.end())?;
    let rest = text.strip_prefix("use")?;
    let path = rest.trim_start_matches([' ', '\t']);
    if path.len() == rest.len() {
        return None;
    }
    let path_len = path.find([' ', '\t'])?;
    let clause = &path[path_len..];
    let after_as = clause.trim_start_matches([' ', '\t']).strip_prefix("as")?;
    let written_alias = after_as.trim_start_matches([' ', '\t']);
    if written_alias.len() == after_as.len() || written_alias.trim_end() != alias {
        return None;
    }
    let clause_start = statement.start() + (text.len() - clause.len());
    let clause_end = statement.start() + (text.len() - written_alias.len()) + alias.len();
    Some(Span::new(statement.source_id, clause_start, clause_end))
}

#[cfg(test)]
mod tests {
    use super::{alias_clause_span, legacy_findings, lint_redundant_use_aliases};
    use xsh::diagnostic::{Diagnostic, DiagnosticCode};
    use xsh::frontend::check::CheckBundleView;
    use xsh::frontend::source::{SourceId, Span};
    use xsh::frontend::syntax::parser::Parser;

    fn lint(source: &str) -> Vec<Diagnostic> {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let view = CheckBundleView::for_root(
            &parsed.arena,
            parsed.arena.statements,
            None,
            Some(SourceId::new(0)),
        );
        parsed.arena.symbol_owner().with_current(|| {
            let migrated = lint_redundant_use_aliases(&view, source);
            assert_eq!(migrated, legacy_findings(&view, source));
            migrated
        })
    }

    fn apply(diagnostics: &[Diagnostic], source: &str) -> String {
        let mut fixes = diagnostics
            .iter()
            .flat_map(|diagnostic| &diagnostic.fix_hints)
            .collect::<Vec<_>>();
        fixes.sort_by_key(|fix| std::cmp::Reverse(fix.span.unwrap().start()));
        let mut fixed = source.to_owned();
        for fix in fixes {
            fixed.replace_range(
                fix.span.unwrap().range(),
                fix.replacement.as_deref().unwrap_or(""),
            );
        }
        fixed
    }

    #[test]
    fn an_alias_equal_to_the_last_path_segment_is_dropped() {
        let source = "use checks.disk as disk\nuse sshd as sshd\nuse a.b.c  as  c # keep\n\nprint ${disk.usage()}\n";
        let diagnostics = lint(source);
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code == Some(DiagnosticCode::LintRedundantUseAlias))
        );
        let fixed = apply(&diagnostics, source);
        assert_eq!(
            fixed,
            "use checks.disk\nuse sshd\nuse a.b.c # keep\n\nprint ${disk.usage()}\n"
        );
        assert!(lint(&fixed).is_empty());
    }

    #[test]
    fn a_renaming_alias_and_a_bare_use_are_left_alone() {
        let source =
            "use checks.disk as usage\nuse checks.disk\nuse disk as checks\nuse a.disk as a\n";
        assert!(lint(source).is_empty());
    }

    #[test]
    fn the_fix_is_withheld_unless_only_blanks_separate_the_words() {
        let clause = |text: &str| {
            let span = Span::new(SourceId::new(0), 0, text.len());
            alias_clause_span(text, span, "disk").map(|span| text[span.range()].to_string())
        };
        assert_eq!(
            clause("use checks.disk as disk").as_deref(),
            Some(" as disk")
        );
        assert_eq!(
            clause("use checks.disk\tas\tdisk").as_deref(),
            Some("\tas\tdisk")
        );
        assert_eq!(clause("use checks.disk \\\n  as disk"), None);
        assert_eq!(clause("use checks.disk as\n  disk"), None);
        assert_eq!(clause("use checks.disk as disks"), None);
    }
}
