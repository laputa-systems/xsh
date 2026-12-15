use crate::xsht::cli::{CliOutput, text_bytes};
use std::fmt::Write as _;
use xsh::diagnostic::DiagnosticRenderer;
use xsh::frontend::{source::SourceMap, syntax::inspection::{SyntaxDiagnostic, SyntaxFinding, inspect}};

fn output(status: u8, stdout: String, stderr: String) -> CliOutput {
    CliOutput { status, stdout: text_bytes(stdout), stderr: text_bytes(stderr), trace_text: String::new(), syscall_summary: None }
}

#[derive(deser::Serialize)]
struct JsonSnapshot {
    findings: Vec<SyntaxFinding>,
    diagnostics: Vec<SyntaxDiagnostic>,
}

fn json_snapshot(status: u8, snapshot: JsonSnapshot) -> CliOutput {
    match deser_json::to_string(&snapshot) {
        Ok(encoded) => output(status, format!("{encoded}\n"), String::new()),
        Err(error) => output(2, String::new(), format!("xsht ast: cannot encode findings: {error}\n")),
    }
}

pub fn ast_script(script: &str) -> CliOutput {
    query_syntax(script, None, None, None, false)
}

pub(crate) fn query_syntax(script: &str, at: Option<usize>, kind: Option<&str>, name: Option<&str>, json: bool) -> CliOutput {
    let source = match std::fs::read_to_string(script) {
        Ok(source) => source,
        Err(error) => return output(2, String::new(), format!("xsht: failed to read '{script}': {error}\n")),
    };
    let mut sources = SourceMap::new();
    let id = sources.add_file(script, source.clone());
    let mut findings = match inspect(&source, id, at.is_some()) {
        Ok(findings) => findings,
        Err(diagnostics) if json => {
            return json_snapshot(2, JsonSnapshot {
                findings: Vec::new(),
                diagnostics: diagnostics.into_iter().map(SyntaxDiagnostic::from).collect(),
            });
        }
        Err(diagnostics) => return output(2, String::new(), DiagnosticRenderer::new().render(&diagnostics, &sources)),
    };
    if let Some(offset) = at {
        if offset >= source.len() || !source.is_char_boundary(offset) {
            return output(2, String::new(), format!("xsht ast: byte offset {offset} is not a character boundary within the source\n"));
        }
        findings.retain(|finding| finding.encloses(offset));
        findings.sort_by_key(|finding| (finding.end - finding.start, finding.start));
    }
    if let Some(kind) = kind {
        findings.retain(|finding| finding.kind == kind);
    }
    if let Some(name) = name {
        findings.retain(|finding| finding.name.as_deref() == Some(name));
    }
    if json {
        return json_snapshot(0, JsonSnapshot { findings, diagnostics: Vec::new() });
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
    fn groups_and_declarations_share_source_byte_spans() {
        let source = "# café\npure first() -> Int { (1) }\n";
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), source).unwrap();
        let path = file.path().to_str().unwrap();
        let offset = source.find('1').unwrap();
        let json = query_syntax(path, Some(offset), None, None, true);
        assert_eq!(json.status, 0);
        let json = String::from_utf8(json.stdout).unwrap();
        assert!(json.find("\"kind\":\"paren\"").unwrap() < json.find("\"kind\":\"pure\"").unwrap());
        let invalid = query_syntax(path, Some(source.find('é').unwrap() + 1), None, None, false);
        assert_eq!(invalid.status, 2);
        assert!(invalid.stdout.is_empty());
        let selected = query_syntax(path, None, Some("pure"), Some("first"), false);
        assert_eq!(selected.status, 0);
        assert!(String::from_utf8(selected.stdout).unwrap().contains("\tpure\tfirst\t"));
        let missing = query_syntax(path, None, None, Some("missing"), true);
        assert!(String::from_utf8(missing.stdout).unwrap().contains("\"findings\":[]"));
        std::fs::write(file.path(), "pure incomplete(").unwrap();
        let invalid = query_syntax(path, None, None, None, true);
        assert_eq!(invalid.status, 2);
        assert!(invalid.stderr.is_empty());
        assert!(String::from_utf8(invalid.stdout).unwrap().contains("\"severity\":\"error\""));
    }
}
