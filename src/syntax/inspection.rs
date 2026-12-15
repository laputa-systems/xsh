//! Source-side observations shared by tooling entry points; these are not arena IDs.
use crate::diagnostic::{Diagnostic, LabelStyle};
use crate::source::{SourceId, Span};
use crate::syntax::{
    arena::{ArenaProgram, ArenaStmtKind},
    cst::{SyntaxGroupKind, SyntaxKind},
    parser::Parser,
};

#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
pub struct SyntaxFinding {
    pub kind: &'static str,
    pub name: Option<String>,
    pub import_binding: Option<String>,
    pub start: usize,
    pub end: usize,
}

impl SyntaxFinding {
    fn new(kind: &'static str, name: Option<String>, span: Span) -> Self {
        Self { kind, name, import_binding: None, start: span.start(), end: span.end() }
    }

    pub fn encloses(&self, offset: usize) -> bool {
        self.start <= offset && offset < self.end
    }
}

#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
pub struct SyntaxDiagnostic {
    pub severity: &'static str,
    pub code: Option<&'static str>,
    pub message: String,
    pub start: Option<usize>,
    pub end: Option<usize>,
}

impl From<Diagnostic> for SyntaxDiagnostic {
    fn from(diagnostic: Diagnostic) -> Self {
        let span = diagnostic.span.or_else(|| {
            diagnostic.labels.iter().find(|label| label.style == LabelStyle::Primary).map(|label| label.span)
        });
        Self {
            severity: diagnostic.severity.as_str(),
            code: diagnostic.code.map(|code| code.name()),
            message: diagnostic.message,
            start: span.map(Span::start),
            end: span.map(Span::end),
        }
    }
}

fn declarations(program: &ArenaProgram, source: &str) -> Vec<SyntaxFinding> {
    let arena = &program.arena;
    program.symbol_owner().with_current(|| {
        program.statement_ids().filter_map(|outer| {
            let inner = match arena.stmt_kind(outer) {
                ArenaStmtKind::Export(inner) => inner,
                _ => outer,
            };
            // Statement spans can include the consumed newline or separator
            // trivia. Query spans select only their source text.
            let span = arena.stmt_span(outer);
            let span = source.get(span.range()).map_or(span, |text| {
                Span::new(span.source_id, span.start(), span.start() + text.trim_end().len())
            });
            let (kind, name) = match arena.stmt_kind(inner) {
                ArenaStmtKind::Use(id) => {
                    let import = arena.use_stmt(id);
                    let mut row = SyntaxFinding::new("use", import.alias.map(|name| name.to_string()), span);
                    row.import_binding = arena.names(import.path).last().map(|name| name.to_string());
                    return Some(row);
                }
                ArenaStmtKind::TypeDef(id) => ("type", arena.type_def(id).name),
                ArenaStmtKind::ErrorDef(id) => ("error", arena.error_def(id).name),
                ArenaStmtKind::ProcDef(id) => ("proc", arena.function_def(id).name),
                ArenaStmtKind::PureDef(id) => ("pure", arena.function_def(id).name),
                ArenaStmtKind::StreamDef(id) => ("stream", arena.function_def(id).name),
                ArenaStmtKind::CliMain(id) => ("cli", arena.function_def(id).name),
                _ => return None,
            };
            Some(SyntaxFinding::new(kind, Some(name.to_string()), span))
        }).collect()
    })
}

/// Parse one immutable source snapshot without resolving imports.
pub fn inspect(source: &str, id: SourceId, include_groups: bool) -> Result<Vec<SyntaxFinding>, Vec<Diagnostic>> {
    let parsed = Parser::parse_source_arena_only(id, source);
    if !parsed.diagnostics.is_empty() {
        return Err(parsed.diagnostics);
    }
    let mut findings = declarations(&parsed.arena, source);
    if include_groups {
        for node in parsed.cst.get().nodes() {
            let kind = match node.kind {
                SyntaxKind::Root => continue,
                SyntaxKind::Group(group) => match group {
                    SyntaxGroupKind::Paren => "paren",
                    SyntaxGroupKind::Brace => "brace",
                    SyntaxGroupKind::Bracket => "bracket",
                    SyntaxGroupKind::Interpolation => "interpolation",
                },
            };
            findings.push(SyntaxFinding::new(kind, None, node.span));
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceMap;

    #[test]
    fn declarations_use_source_spans_and_do_not_read_imports() {
        let source = "use missing.file\nexport pure first() -> Int { 1 }\ntype Row = { value: Int }\n";
        let mut sources = SourceMap::new();
        let id = sources.add_file("outline.xsh", source);
        let parsed = Parser::parse_source_arena_only(id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let rows = declarations(&parsed.arena, source);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, "use");
        assert_eq!(rows[1].name.as_deref(), Some("first"));
        assert!(source[rows[1].start..rows[1].end].starts_with("export pure first"));
        assert_eq!(rows[2].kind, "type");
    }

    #[test]
    fn enclosure_is_half_open() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("test.xsh", "abc");
        let row = SyntaxFinding::new("test", None, Span::new(id, 1, 3));
        assert!(!row.encloses(0));
        assert!(row.encloses(1));
        assert!(row.encloses(2));
        assert!(!row.encloses(3));
    }
}
