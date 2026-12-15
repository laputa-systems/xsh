use crate::xsht::cli::{CliOutput, text_bytes};
use std::fmt::Write as _;
use xsh::diagnostic::DiagnosticRenderer;
use xsh::frontend::{
    source::{SourceMap, Span},
    syntax::{
        arena::{ArenaProgram, ArenaStmtKind},
        cst::{SyntaxGroupKind, SyntaxKind},
        parser::Parser,
    },
};

#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
struct SyntaxFinding {
    kind: &'static str,
    name: Option<String>,
    start: usize,
    end: usize,
}

impl SyntaxFinding {
    fn new(kind: &'static str, name: Option<String>, span: Span) -> Self {
        Self { kind, name, start: span.start(), end: span.end() }
    }

    fn encloses(&self, offset: usize) -> bool {
        self.start <= offset && offset < self.end
    }
}

fn declarations(program: &ArenaProgram) -> Vec<SyntaxFinding> {
    let arena = &program.arena;
    program.symbol_owner().with_current(|| {
        program.statement_ids().filter_map(|outer| {
            let inner = match arena.stmt_kind(outer) {
                ArenaStmtKind::Export(inner) => inner,
                _ => outer,
            };
            let (kind, name) = match arena.stmt_kind(inner) {
                ArenaStmtKind::TypeDef(id) => ("type", arena.type_def(id).name),
                ArenaStmtKind::ErrorDef(id) => ("error", arena.error_def(id).name),
                ArenaStmtKind::ProcDef(id) => ("proc", arena.function_def(id).name),
                ArenaStmtKind::PureDef(id) => ("pure", arena.function_def(id).name),
                ArenaStmtKind::StreamDef(id) => ("stream", arena.function_def(id).name),
                ArenaStmtKind::CliMain(id) => ("cli", arena.function_def(id).name),
                _ => return None,
            };
            Some(SyntaxFinding::new(kind, Some(name.to_string()), arena.stmt_span(outer)))
        }).collect()
    })
}

fn output(status: u8, stdout: String, stderr: String) -> CliOutput {
    CliOutput { status, stdout: text_bytes(stdout), stderr: text_bytes(stderr), trace_text: String::new(), syscall_summary: None }
}

pub fn ast_script(script: &str) -> CliOutput {
    query_syntax(script, None, None, false)
}

pub(crate) fn query_syntax(script: &str, at: Option<usize>, kind: Option<&str>, json: bool) -> CliOutput {
    let source = match std::fs::read_to_string(script) {
        Ok(source) => source,
        Err(error) => return output(2, String::new(), format!("xsht: failed to read '{script}': {error}\n")),
    };
    let mut sources = SourceMap::new();
    let id = sources.add_file(script, source.clone());
    let parsed = Parser::parse_source_arena_only(id, &source);
    if !parsed.diagnostics.is_empty() {
        return output(2, String::new(), DiagnosticRenderer::new().render(&parsed.diagnostics, &sources));
    }
    let mut findings = declarations(&parsed.arena);
    if let Some(offset) = at {
        if offset >= source.len() || !source.is_char_boundary(offset) {
            return output(2, String::new(), format!("xsht ast: byte offset {offset} is not a character boundary within the source\n"));
        }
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
        findings.retain(|finding| finding.encloses(offset));
        findings.sort_by_key(|finding| (finding.end - finding.start, finding.start));
    }
    if let Some(kind) = kind {
        findings.retain(|finding| finding.kind == kind);
    }
    if json {
        return match deser_json::to_string(&findings) {
            Ok(encoded) => output(0, format!("{encoded}\n"), String::new()),
            Err(error) => output(2, String::new(), format!("xsht ast: cannot encode findings: {error}\n")),
        };
    }
    let mut text = String::new();
    for finding in findings {
        let line = sources.location(id, finding.start).map_or(0, |location| location.line);
        let name = finding.name.as_deref().unwrap_or("");
        let excerpt = source.get(finding.start..finding.end).and_then(|text| text.lines().next()).unwrap_or("").trim();
        let excerpt: String = excerpt.chars().take(120).collect();
        writeln!(text, "{script}:{line}\t{}..{}\t{}\t{name}\t{excerpt}", finding.start, finding.end, finding.kind)
            .expect("writing to String cannot fail");
    }
    output(0, text, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_use_source_spans_and_do_not_read_imports() {
        let source = "use missing.file\nexport pure first() -> Int { 1 }\ntype Row = { value: Int }\n";
        let mut sources = SourceMap::new();
        let id = sources.add_file("outline.xsh", source);
        let parsed = Parser::parse_source_arena_only(id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let rows = declarations(&parsed.arena);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name.as_deref(), Some("first"));
        assert!(source[rows[0].start..rows[0].end].starts_with("export pure first"));
        assert_eq!(rows[1].kind, "type");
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
