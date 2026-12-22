//! Supported diagnostic values and renderers for `libxsh` consumers.
//!
//! Diagnostics are part of the supported library tier; their labels and source
//! spans are intended to remain usable across the frontend and tooling.

use crate::source::{SourceMap, Span};
use std::borrow::Cow;
use unicode_width::UnicodeWidthChar;

mod code;

pub use code::{DiagnosticCode, DiagnosticFamily};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Note,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Note => "note",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LabelStyle {
    Primary,
    Secondary,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Label {
    pub style: LabelStyle,
    pub span: Span,
    pub message: Option<String>,
}

impl Label {
    pub fn primary(span: Span, message: impl Into<String>) -> Self {
        Self {
            style: LabelStyle::Primary,
            span,
            message: non_empty(message.into()),
        }
    }

    pub fn secondary(span: Span, message: impl Into<String>) -> Self {
        Self {
            style: LabelStyle::Secondary,
            span,
            message: non_empty(message.into()),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FixHint {
    pub span: Option<Span>,
    pub message: String,
    pub replacement: Option<String>,
    pub dangerous: bool,
}

impl FixHint {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            span: None,
            message: message.into(),
            replacement: None,
            dangerous: false,
        }
    }

    pub fn replacement(
        span: Span,
        message: impl Into<String>,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            span: Some(span),
            message: message.into(),
            replacement: Some(replacement.into()),
            dangerous: false,
        }
    }

    pub fn deletion(span: Span, message: impl Into<String>) -> Self {
        Self {
            span: Some(span),
            message: message.into(),
            replacement: Some(String::new()),
            dangerous: false,
        }
    }

    pub fn dangerous(mut self) -> Self {
        self.dangerous = true;
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Option<DiagnosticCode>,
    pub message: String,
    pub span: Option<Span>,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub fix_hints: Vec<FixHint>,
}

impl Diagnostic {
    pub fn new(severity: Severity, message: impl Into<String>) -> Self {
        crate::sema::inference_work::record_diagnostic_work();
        Self {
            severity,
            code: None,
            message: message.into(),
            span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            fix_hints: Vec::new(),
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self::new(Severity::Error, message)
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, message)
    }

    /// Advice that has no safe automatic rewrite. `xsht lint` prints it
    /// without failing the run.
    pub fn note(message: impl Into<String>) -> Self {
        Self::new(Severity::Note, message)
    }

    /// Attaches `code`, which must agree with this diagnostic's severity
    /// when the code declares a default one.
    pub fn with_code(mut self, code: DiagnosticCode) -> Self {
        debug_assert!(
            code.severity()
                .is_none_or(|severity| severity == self.severity),
            "{code} is declared {:?} but emitted as {:?}",
            code.severity(),
            self.severity
        );
        self.code = Some(code);
        self
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_fix_hint(mut self, fix_hint: FixHint) -> Self {
        self.fix_hints.push(fix_hint);
        self
    }

    pub fn to_machine(&self, sources: &SourceMap) -> MachineDiagnostic {
        MachineDiagnostic {
            severity: self.severity.as_str().to_string(),
            code: self.code.map(|code| code.name().to_owned()),
            message: self.message.clone(),
            span: self
                .span
                .and_then(|span| MachineSpan::from_span(sources, span)),
            labels: self
                .labels
                .iter()
                .filter_map(|label| MachineLabel::from_label(sources, label))
                .collect(),
            notes: self.notes.clone(),
            fix_hints: self
                .fix_hints
                .iter()
                .map(|hint| MachineFixHint {
                    message: hint.message.clone(),
                    replacement: hint.replacement.clone(),
                    span: hint
                        .span
                        .and_then(|span| MachineSpan::from_span(sources, span)),
                })
                .collect(),
        }
    }
}

impl Diagnostic {
    /// Adds the edit `fix` and, when the edited line still fits on one line,
    /// a help that shows that line, so the reader sees the result.
    pub fn with_edit(mut self, source: &str, fix: FixHint) -> Self {
        let at = self.fix_hints.len();
        self.insert_edit(at, source, fix);
        self
    }

    /// Inserts the edit `fix`, and the help that shows its edited line, at
    /// `index` among the fix hints.
    pub fn insert_edit(&mut self, index: usize, source: &str, fix: FixHint) {
        let line = fix
            .span
            .zip(fix.replacement.as_deref())
            .and_then(|(span, replacement)| edited_source_line(source, span, replacement));
        self.fix_hints.insert(index, fix);
        if let Some(line) = line {
            self.fix_hints.insert(index + 1, FixHint::new(format!("the line becomes: `{line}`")));
        }
    }

    /// This diagnostic as one line of JSON (JSON Lines), the record
    /// `xsht check --format json` writes: `code`, `severity`, `message`,
    /// the primary location (`file`, `start_line`, `start_column`,
    /// `end_line`, `end_column`), `labels`, `notes`, `helps` (every help
    /// message) and `fixes` (each help that is an explicit edit: the span it
    /// replaces and the `replacement` text). Lines and columns are 1-based;
    /// a missing value is `null`.
    pub fn to_json_line(&self, sources: &SourceMap) -> String {
        let machine = self.to_machine(sources);
        let primary = self
            .labels
            .iter()
            .find(|label| label.style == LabelStyle::Primary)
            .or_else(|| self.labels.first())
            .map(|label| label.span)
            .or(self.span)
            .and_then(|span| MachineSpan::from_span(sources, span));
        let mut json = JsonObject::default();
        json.field("code", &machine.code.as_deref().map_or_else(|| "null".to_owned(), json_string));
        json.field("severity", &json_string(&machine.severity));
        json.field("message", &json_string(&machine.message));
        json.span_fields(primary.as_ref());
        let labels = machine.labels.iter().map(|label| {
            let mut object = JsonObject::default();
            object.field("style", &json_string(&label.style));
            object.span_fields(Some(&label.span));
            object.field("text", &label.message.as_deref().map_or_else(|| "null".to_owned(), json_string));
            object.finish()
        });
        json.field("labels", &json_array(labels));
        json.field("notes", &json_array(machine.notes.iter().map(|note| json_string(note))));
        json.field("helps", &json_array(machine.fix_hints.iter().map(|hint| json_string(&hint.message))));
        let fixes = machine.fix_hints.iter().filter_map(|hint| {
            let (span, replacement) = (hint.span.as_ref()?, hint.replacement.as_deref()?);
            let mut object = JsonObject::default();
            object.field("message", &json_string(&hint.message));
            object.span_fields(Some(span));
            object.field("start_offset", &span.start_offset.to_string());
            object.field("end_offset", &span.end_offset.to_string());
            object.field("replacement", &json_string(replacement));
            Some(object.finish())
        });
        json.field("fixes", &json_array(fixes));
        json.finish()
    }
}

#[derive(Default)]
struct JsonObject {
    text: String,
}

impl JsonObject {
    fn field(&mut self, name: &str, value: &str) {
        self.text.push(if self.text.is_empty() { '{' } else { ',' });
        self.text.push_str(&json_string(name));
        self.text.push(':');
        self.text.push_str(value);
    }

    fn span_fields(&mut self, span: Option<&MachineSpan>) {
        let number = |value: Option<usize>| value.map_or_else(|| "null".to_owned(), |value| value.to_string());
        self.field("file", &span.map_or_else(|| "null".to_owned(), |span| json_string(&span.file)));
        self.field("start_line", &number(span.map(|span| span.start_line)));
        self.field("start_column", &number(span.map(|span| span.start_column)));
        self.field("end_line", &number(span.map(|span| span.end_line)));
        self.field("end_column", &number(span.map(|span| span.end_column)));
    }

    fn finish(mut self) -> String {
        if self.text.is_empty() {
            self.text.push('{');
        }
        self.text.push('}');
        self.text
    }
}

fn json_array(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.collect();
    format!("[{}]", items.join(","))
}

fn json_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            control if u32::from(control) < 0x20 => quoted.push_str(&format!("\\u{:04x}", u32::from(control))),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// The source line that `span` starts on through the line it ends on, with
/// `replacement` in place of the span's text and outer whitespace trimmed.
/// A fix's help shows this so the reader sees the corrected line. `None`
/// when the span is outside `source` or the edited text still spans lines.
pub fn edited_source_line(source: &str, span: Span, replacement: &str) -> Option<String> {
    let (start, end) = (span.start(), span.end());
    if start > end || source.get(start..end).is_none() {
        return None;
    }
    let line_start = source[..start].rfind('\n').map_or(0, |newline| newline + 1);
    let line_end = source[end..].find('\n').map_or(source.len(), |newline| end + newline);
    let edited = format!("{}{replacement}{}", &source[line_start..start], &source[end..line_end]);
    let edited = edited.trim();
    (!edited.is_empty() && !edited.contains('\n')).then(|| edited.to_owned())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineDiagnostic {
    pub severity: String,
    pub code: Option<String>,
    pub message: String,
    pub span: Option<MachineSpan>,
    pub labels: Vec<MachineLabel>,
    pub notes: Vec<String>,
    pub fix_hints: Vec<MachineFixHint>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineLabel {
    pub style: String,
    pub span: MachineSpan,
    pub message: Option<String>,
}

impl MachineLabel {
    #[allow(clippy::single_call_fn)]
    fn from_label(sources: &SourceMap, label: &Label) -> Option<Self> {
        Some(Self {
            style: match label.style {
                LabelStyle::Primary => "primary",
                LabelStyle::Secondary => "secondary",
            }
            .to_string(),
            span: MachineSpan::from_span(sources, label.span)?,
            message: label.message.clone(),
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineFixHint {
    pub message: String,
    pub replacement: Option<String>,
    pub span: Option<MachineSpan>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineSpan {
    pub file: String,
    pub start_offset: usize,
    pub end_offset: usize,
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl MachineSpan {
    fn from_span(sources: &SourceMap, span: Span) -> Option<Self> {
        let start = sources.location(span.source_id, span.start())?;
        let end = sources.location(span.source_id, span.end())?;
        Some(Self {
            file: start.file,
            start_offset: span.start(),
            end_offset: span.end(),
            start_line: start.line,
            start_column: start.column,
            end_line: end.line,
            end_column: end.column,
        })
    }
}

const SGR_RESET: &str = "\x1b[0m";
const SGR_BOLD_RED: &str = "\x1b[1;31m";
const SGR_BOLD_YELLOW: &str = "\x1b[1;33m";
const SGR_BOLD_BLUE: &str = "\x1b[1;34m";
const SGR_BOLD_CYAN: &str = "\x1b[1;36m";
const SGR_DIM: &str = "\x1b[2m";
const SGR_CYAN: &str = "\x1b[36m";
const SGR_GREEN: &str = "\x1b[32m";
const SGR_MAGENTA: &str = "\x1b[35m";

const XSH_KEYWORDS: &[&str] = &[
    "and", "as", "break", "catch", "const", "continue", "do", "elif", "else", "export", "false",
    "fn", "for", "if", "import", "in", "is", "let", "loop", "match", "mod", "mut", "not", "null",
    "or", "proc", "pub", "return", "throw", "true", "try", "use", "var", "while",
];

#[derive(Clone, Debug)]
pub struct DiagnosticRenderer {
    color: bool,
}

impl Default for DiagnosticRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagnosticRenderer {
    pub fn new() -> Self {
        Self {
            color: rustix::termios::isatty(rustix::stdio::stderr())
                && std::env::var_os("NO_COLOR").is_none(),
        }
    }

    pub fn with_color(mut self, color: bool) -> Self {
        self.color = color;
        self
    }

    pub fn render(&self, diagnostics: &[Diagnostic], sources: &SourceMap) -> String {
        let mut output = String::new();
        for (index, diagnostic) in diagnostics.iter().enumerate() {
            if index > 0 {
                output.push('\n');
            }
            self.render_one(diagnostic, sources, &mut output);
        }
        output
    }

    fn render_one(&self, diagnostic: &Diagnostic, sources: &SourceMap, output: &mut String) {
        let sev_str = match diagnostic.severity {
            Severity::Error => "err",
            Severity::Warning => "warn",
            Severity::Info => "info",
            Severity::Note => "note",
        };

        if self.color {
            output.push_str(severity_sgr(diagnostic.severity));
        }
        output.push_str(sev_str);
        if let Some(code) = &diagnostic.code {
            if self.color {
                output.push_str(SGR_DIM);
            }
            output.push('[');
            output.push_str(code.name());
            output.push(']');
            if self.color {
                output.push_str(SGR_RESET);
                output.push_str(severity_sgr(diagnostic.severity));
            }
        }
        output.push_str(": ");
        if self.color {
            output.push_str(SGR_RESET);
        }
        output.push_str(&diagnostic.message);
        output.push('\n');

        let primary_span = diagnostic
            .labels
            .iter()
            .find(|label| label.style == LabelStyle::Primary)
            .map(|label| label.span)
            .or_else(|| diagnostic.labels.first().map(|label| label.span))
            .or(diagnostic.span);

        if let Some(span) = primary_span
            && let Some(location) = sources.location(span.source_id, span.start())
        {
            output.push_str("  ");
            if self.color {
                output.push_str(SGR_CYAN);
            }
            output.push_str(&location.file);
            if self.color {
                output.push_str(SGR_DIM);
            }
            output.push(':');
            output.push_str(&location.line.to_string());
            output.push(':');
            output.push_str(&location.column.to_string());
            if self.color {
                output.push_str(SGR_RESET);
            }
            output.push('\n');
        }

        let mut labels = diagnostic.labels.clone();
        labels.sort_unstable_by_key(|label| {
            (
                label.span.source_id,
                label.span.start(),
                label.span.end(),
                match label.style {
                    LabelStyle::Primary => 0,
                    LabelStyle::Secondary => 1,
                },
            )
        });

        for label in &labels {
            self.render_label(label, diagnostic.severity, sources, output);
        }

        for note in &diagnostic.notes {
            if self.color {
                output.push_str(SGR_DIM);
            }
            output.push_str("note: ");
            if self.color {
                output.push_str(SGR_RESET);
            }
            output.push_str(note);
            output.push('\n');
        }

        for hint in &diagnostic.fix_hints {
            if self.color {
                output.push_str(SGR_DIM);
            }
            output.push_str("help: ");
            if self.color {
                output.push_str(SGR_RESET);
            }
            output.push_str(&hint.message);
            if let Some(replacement) = &hint.replacement
                && !replacement.is_empty()
            {
                output.push_str(" -> ");
                output.push_str(replacement);
            }
            output.push('\n');
        }
    }

    fn render_label(
        &self,
        label: &Label,
        severity: Severity,
        sources: &SourceMap,
        output: &mut String,
    ) {
        let Some(file) = sources.get(label.span.source_id) else {
            return;
        };
        let Some(start) = file.location(label.span.start()) else {
            return;
        };
        let Some(line_text) = file.line_text(start.line) else {
            return;
        };
        let excerpt = source_excerpt(
            line_text,
            start.column,
            underline_width(file, label.span, start.line, start.column),
        );

        output.push_str("  ");
        if excerpt.leading {
            output.push('…');
        }
        if self.color {
            highlight_xsh_line(&excerpt.text, output);
        } else {
            output.push_str(&excerpt.text);
        }
        if excerpt.trailing {
            output.push('…');
        }
        output.push('\n');

        output.push_str("  ");
        output.push_str(&" ".repeat(excerpt.marker_indent));
        let marker = match label.style {
            LabelStyle::Primary => '^',
            LabelStyle::Secondary => '-',
        };

        if self.color {
            output.push_str(severity_sgr(severity));
        }
        output.push_str(&marker.to_string().repeat(excerpt.marker_width));
        if excerpt.marker_clipped {
            output.push('…');
        }
        if let Some(message) = &label.message {
            output.push(' ');
            output.push_str(message);
        }
        if self.color {
            output.push_str(SGR_RESET);
        }
        output.push('\n');
    }
}

struct SourceExcerpt<'a> {
    text: Cow<'a, str>,
    leading: bool,
    trailing: bool,
    marker_indent: usize,
    marker_width: usize,
    marker_clipped: bool,
}

#[derive(Clone, Copy, Default)]
struct DisplayPosition {
    cells: usize,
    // Charge at least one unit per scalar, so even a line of zero-width
    // combining marks cannot make a diagnostic excerpt unbounded.
    units: usize,
}

impl DisplayPosition {
    fn advanced(self, ch: char) -> Self {
        let width = source_char_cells(ch, self.cells);
        Self {
            cells: self.cells + width,
            units: self.units + width.max(1),
        }
    }

    fn past_line_end(self, scalars: usize) -> Self {
        Self {
            cells: self.cells + scalars,
            units: self.units + scalars,
        }
    }
}

fn source_char_cells(ch: char, column: usize) -> usize {
    const TAB_STOP: usize = 8;
    if ch == '\t' {
        TAB_STOP - column % TAB_STOP
    } else {
        ch.width().unwrap_or(1)
    }
}

// Translate the scalar columns into display cells only for human output.
// Include the margin and ellipses in the bounded window, and reserve a cell
// for an empty span. Locations can extend past CRs trimmed from line text.
fn source_excerpt(line: &str, column: usize, underline_width: usize) -> SourceExcerpt<'_> {
    const WIDTH: usize = 160 - 2;
    let start_scalar = column.saturating_sub(1);
    let end_scalar = start_scalar + underline_width;
    let mut position = DisplayPosition::default();
    let mut label_start = None;
    let mut label_end = None;
    let mut scalars = 0;
    for ch in line.chars() {
        if scalars == start_scalar {
            label_start = Some(position);
        }
        if scalars == end_scalar {
            label_end = Some(position);
        }
        position = position.advanced(ch);
        scalars += 1;
    }
    let label_start = label_start
        .unwrap_or_else(|| position.past_line_end(start_scalar.saturating_sub(scalars)));
    let label_end = label_end
        .unwrap_or_else(|| position.past_line_end(end_scalar.saturating_sub(scalars)));
    let marker_cells = (label_end.cells - label_start.cells).max(1);
    let label_units = (label_end.units - label_start.units).max(marker_cells);
    let virtual_width = position.units.max(label_start.units + label_units);
    let (first, last) = if virtual_width <= WIDTH {
        (0, position.units)
    } else {
        let content_width = WIDTH - 2;
        let before = (content_width - label_units.min(content_width)) / 2;
        let first = label_start
            .units
            .saturating_sub(before)
            .min(virtual_width.saturating_sub(content_width));
        (first, (first + content_width).min(position.units))
    };

    // Clip at whole scalars: a wide character or tab can straddle a window
    // edge, but must not be counted or displayed only in part.
    let (start_byte, start_cells, end_byte, end_cells) = if first == 0 && last == position.units {
        (0, 0, line.len(), position.cells)
    } else {
        let mut cursor = DisplayPosition::default();
        let mut start = None;
        let mut end = (line.len(), position.cells);
        for (byte, ch) in line.char_indices() {
            if start.is_none() && cursor.units >= first {
                start = Some((byte, cursor.cells));
            }
            let next = cursor.advanced(ch);
            if next.units > last {
                end = (byte, cursor.cells);
                break;
            }
            cursor = next;
        }
        let (start_byte, start_cells) = start.unwrap_or_else(|| {
            let beyond = first.saturating_sub(position.units);
            (line.len(), position.past_line_end(beyond).cells)
        });
        (start_byte, start_cells, end.0, end.1)
    };
    let leading = first > 0;
    let trailing = end_byte < line.len();
    let marker_indent = usize::from(leading) + label_start.cells.saturating_sub(start_cells);
    let visible_width = if trailing {
        end_cells.saturating_sub(label_start.cells).max(1)
    } else {
        WIDTH - marker_indent
    };
    let marker_clipped = marker_cells > visible_width;
    let marker_width = marker_cells.min(visible_width - usize::from(marker_clipped && !trailing));
    let text = &line[start_byte..end_byte];
    let text = if text.contains('\t') {
        let mut expanded = String::with_capacity(text.len());
        let mut cells = start_cells;
        for ch in text.chars() {
            let width = source_char_cells(ch, cells);
            if ch == '\t' {
                expanded.extend(std::iter::repeat_n(' ', width));
            } else {
                expanded.push(ch);
            }
            cells += width;
        }
        Cow::Owned(expanded)
    } else {
        Cow::Borrowed(text)
    };
    SourceExcerpt {
        text,
        leading,
        trailing,
        marker_indent,
        marker_width,
        marker_clipped,
    }
}

fn severity_sgr(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => SGR_BOLD_RED,
        Severity::Warning => SGR_BOLD_YELLOW,
        Severity::Info => SGR_BOLD_BLUE,
        Severity::Note => SGR_BOLD_CYAN,
    }
}

fn highlight_xsh_line(line: &str, output: &mut String) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if c == '#' {
            output.push_str(SGR_DIM);
            while i < chars.len() {
                output.push(chars[i]);
                i += 1;
            }
            output.push_str(SGR_RESET);
            break;
        }

        if c == '"' || c == '\'' {
            output.push_str(SGR_GREEN);
            let quote = c;
            output.push(c);
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                output.push(ch);
                if ch == '\\' && i + 1 < chars.len() {
                    i += 1;
                    output.push(chars[i]);
                } else if ch == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            output.push_str(SGR_RESET);
            continue;
        }

        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if XSH_KEYWORDS.contains(&word.as_str()) {
                output.push_str(SGR_MAGENTA);
                output.push_str(&word);
                output.push_str(SGR_RESET);
            } else {
                output.push_str(&word);
            }
            continue;
        }

        output.push(c);
        i += 1;
    }
}

#[allow(clippy::single_call_fn)]
fn underline_width(
    file: &crate::source::SourceFile,
    span: Span,
    line: usize,
    column: usize,
) -> usize {
    if span.is_empty() {
        return 1;
    }

    let Some(end) = file.location(span.end()) else {
        return 1;
    };
    if end.line == line {
        return end.column.saturating_sub(column).max(1);
    }

    let Some(line_text) = file.line_text(line) else {
        return 1;
    };
    line_text.chars().count().saturating_sub(column - 1).max(1)
}

fn non_empty(value: String) -> Option<String> {
    if value.is_empty() { None } else { Some(value) }
}

#[cfg(test)]
mod tests {
    use super::{Diagnostic, DiagnosticCode, DiagnosticRenderer, FixHint, Label, Severity};
    use crate::source::{SourceMap, Span};

    #[test]
    fn edited_source_line_shows_the_lines_the_edit_touches() {
        let source = "if x {\n  a\n}\nelse {\n  b\n}\n";
        let id = crate::source::SourceId::new(0);
        let gap = Span::new(id, 12, 13);
        assert_eq!(super::edited_source_line(source, gap, " ").as_deref(), Some("} else {"));
        assert_eq!(super::edited_source_line(source, Span::new(id, 9, 10), "b").as_deref(), Some("b"));
        assert_eq!(super::edited_source_line(source, Span::new(id, 40, 41), ""), None);
    }

    #[test]
    fn json_line_holds_location_labels_notes_helps_and_fixes() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("a\"b.xsh", "let m = n ?? 0\n");
        let fallback = Span::new(id, 9, 14);
        let diagnostic = Diagnostic::error("`??` requires a Result or Optional value")
            .with_code(DiagnosticCode::CheckResultFallback)
            .with_label(Label::primary(Span::new(id, 8, 9), "`n` has type Int"))
            .with_label(Label::secondary(Span::new(id, 0, 3), ""))
            .with_note("line one\nline two\t\u{1}")
            .with_fix_hint(FixHint::new("advice only"))
            .with_fix_hint(FixHint::deletion(fallback, "drop the `?? 0`"));
        assert_eq!(
            diagnostic.to_json_line(&sources),
            concat!(
                r#"{"code":"check.result-fallback","severity":"error","message":"`??` requires a Result or Optional value","#,
                r#""file":"a\"b.xsh","start_line":1,"start_column":9,"end_line":1,"end_column":10,"#,
                r#""labels":[{"style":"primary","file":"a\"b.xsh","start_line":1,"start_column":9,"end_line":1,"end_column":10,"text":"`n` has type Int"},"#,
                r#"{"style":"secondary","file":"a\"b.xsh","start_line":1,"start_column":1,"end_line":1,"end_column":4,"text":null}],"#,
                r#""notes":["line one\nline two\t\u0001"],"helps":["advice only","drop the `?? 0`"],"#,
                r#""fixes":[{"message":"drop the `?? 0`","file":"a\"b.xsh","start_line":1,"start_column":10,"end_line":1,"end_column":15,"start_offset":9,"end_offset":14,"replacement":""}]}"#,
            )
        );
    }

    #[test]
    fn renders_source_context_without_terminal_color() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", "let answer =\n");
        let span = Span::new(id, 11, 12);
        let diagnostic = Diagnostic::error("expected expression")
            .with_code(DiagnosticCode::ParseExpectedExpression)
            .with_label(Label::primary(span, "expected expression after `=`"))
            .with_note("bindings require an initializer");

        let rendered = DiagnosticRenderer::new()
            .with_color(false)
            .render(&[diagnostic], &sources);

        assert_eq!(
            rendered,
            "err[parse.expected-expression]: expected expression\n  example.xsh:1:12\n  let answer =\n             ^ expected expression after `=`\nnote: bindings require an initializer\n"
        );
    }

    #[test]
    fn renders_multiple_diagnostics_deterministically() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", "let x = 1\nvar y = 2\n");
        let first = Diagnostic::new(Severity::Warning, "unused binding")
            .with_label(Label::secondary(Span::new(id, 4, 5), "unused binding"));
        let second = Diagnostic::error("assignment to immutable binding")
            .with_label(Label::primary(Span::new(id, 10, 13), "`let` binding"));

        let rendered = DiagnosticRenderer::new()
            .with_color(false)
            .render(&[first, second], &sources);

        assert!(rendered.contains("warn: unused binding\n  example.xsh:1:5"));
        assert!(rendered.contains("\n\nerr: assignment to immutable binding\n  example.xsh:2:1"));
    }

    #[test]
    fn exposes_machine_readable_diagnostics() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", "print x\n");
        let span = Span::new(id, 0, 7);
        let diagnostic = Diagnostic::error("invalid core")
            .with_span(span)
            .with_label(Label::primary(span, "core command starts here"))
            .with_fix_hint(FixHint::new("use one of the core commands"));

        let machine = diagnostic.to_machine(&sources);

        assert_eq!(machine.severity, "error");
        assert_eq!(machine.span.unwrap().start_column, 1);
        assert_eq!(machine.labels[0].span.end_column, 8);
        assert_eq!(machine.fix_hints[0].message, "use one of the core commands");
    }

    fn without_color(text: &str) -> String {
        let mut in_escape = false;
        text.chars()
            .filter(|&ch| {
                if ch == '\x1b' {
                    in_escape = true;
                    false
                } else if in_escape {
                    in_escape = ch != 'm';
                    false
                } else {
                    true
                }
            })
            .collect()
    }

    #[test]
    fn clipped_unicode_context_keeps_markers_and_machine_spans_aligned() {
        let source = format!("{}NEEDLE{}", "α".repeat(1000), "β".repeat(1000));
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", source);
        let span = Span::new(id, 2000, 2006);
        let diagnostic = Diagnostic::error("invalid value")
            .with_span(span)
            .with_label(Label::primary(span, ""))
            .with_fix_hint(FixHint::replacement(span, "replace value", "0"));
        let before = diagnostic.to_machine(&sources);
        let plain = DiagnosticRenderer::new().with_color(false)
            .render(std::slice::from_ref(&diagnostic), &sources);
        let color = DiagnosticRenderer::new().with_color(true)
            .render(std::slice::from_ref(&diagnostic), &sources);

        assert_eq!(without_color(&color), plain);
        let lines = plain.lines().collect::<Vec<_>>();
        assert!(lines[1].ends_with(":1:1001"));
        assert!(lines[2].starts_with("  …") && lines[2].ends_with('…'));
        assert!(lines[2].chars().count() <= 160);
        assert!(lines[3].chars().count() <= 160);
        assert_eq!(lines[2].chars().position(|ch| ch == 'N'), lines[3].find('^'));
        assert!(lines[3].ends_with("^^^^^^"));
        assert_eq!(diagnostic.to_machine(&sources), before);
        let machine_span = before.span.unwrap();
        assert_eq!((machine_span.start_offset, machine_span.end_offset), (2000, 2006));
        assert_eq!((machine_span.start_column, machine_span.end_column), (1001, 1007));
        assert_eq!(before.labels[0].span, machine_span);
        assert_eq!(before.fix_hints[0].span.as_ref(), Some(&machine_span));
    }

    #[test]
    fn displays_wide_labels_in_cells_without_changing_scalar_spans() {
        let source = "a\t界e\u{301}z\n";
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", source);
        let span = Span::new(id, 2, 5);
        let diagnostic = Diagnostic::error("invalid value")
            .with_label(Label::primary(span, ""));
        let machine = diagnostic.to_machine(&sources);
        let plain = DiagnosticRenderer::new().with_color(false)
            .render(std::slice::from_ref(&diagnostic), &sources);
        let color = DiagnosticRenderer::new().with_color(true)
            .render(std::slice::from_ref(&diagnostic), &sources);
        assert_eq!(without_color(&color), plain);
        assert_eq!(plain, "err: invalid value\n  example.xsh:1:3\n  a       界e\u{301}z\n          ^^\n");
        let machine_span = machine.labels[0].span.clone();
        assert_eq!((machine_span.start_column, machine_span.end_column), (3, 4));
        assert_eq!((machine_span.start_offset, machine_span.end_offset), (2, 5));
        assert_eq!(diagnostic.to_machine(&sources), machine);
    }

    #[test]
    fn bounds_columns_and_scalars_around_a_mixed_width_excerpt() {
        use unicode_width::UnicodeWidthStr;

        let prefix = "界e\u{301}\t".repeat(400);
        let source = format!("{prefix}NEEDLE{}", "\u{301}".repeat(1200));
        let start = prefix.chars().count() + 1;
        let excerpt = super::source_excerpt(&source, start, 6);
        assert!(excerpt.leading && excerpt.trailing);
        assert!(!excerpt.text.contains('\t'));
        assert!(excerpt.text.chars().count() <= 156);
        assert!(excerpt.text.width() <= 156);
        let (before, _) = excerpt.text.split_once("NEEDLE").unwrap();
        assert_eq!(excerpt.marker_indent, 1 + before.width());
        assert_eq!(excerpt.marker_width, 6);
        assert!(!excerpt.marker_clipped);
    }

    #[test]
    fn clips_long_empty_end_and_multiline_labels_in_plain_and_color() {
        let line = "α".repeat(2000);
        let source = format!("{line}\ntail\n");
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", source);
        let cases = [
            (Span::new(id, 0, 4000), 1, true),
            (Span::new(id, 3800, 3802), 1901, false),
            (Span::new(id, 4000, 4000), 2001, false),
            (Span::new(id, 2000, 4005), 1001, true),
        ];
        for (span, column, clipped_marker) in cases {
            let diagnostic = Diagnostic::error("invalid value")
                .with_label(Label::secondary(span, ""));
            let plain = DiagnosticRenderer::new().with_color(false)
                .render(std::slice::from_ref(&diagnostic), &sources);
            let color = DiagnosticRenderer::new().with_color(true)
                .render(std::slice::from_ref(&diagnostic), &sources);
            assert_eq!(without_color(&color), plain);
            let lines = plain.lines().collect::<Vec<_>>();
            assert!(lines[1].ends_with(&format!(":1:{column}")));
            assert!(lines[2].chars().count() <= 160);
            assert!(lines[3].chars().count() <= 160);
            assert!(lines[2].contains('…'));
            assert!(lines[3].contains('-'));
            assert_eq!(lines[3].ends_with('…'), clipped_marker);
            if span.is_empty() {
                assert_eq!(lines[2].chars().count(), lines[3].chars().count() - 1);
                assert!(lines[3].ends_with('-'));
            }
        }
    }

    #[test]
    fn short_unicode_crlf_context_preserves_its_existing_marker_width() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", "α\r\n");
        let diagnostic = Diagnostic::error("invalid value")
            .with_label(Label::primary(Span::new(id, 0, 3), ""));
        let plain = DiagnosticRenderer::new().with_color(false).render(&[diagnostic], &sources);
        assert_eq!(plain, "err: invalid value\n  example.xsh:1:1\n  α\n  ^^\n");
    }

    #[test]
    fn bounds_markers_when_locations_extend_past_trimmed_carriage_returns() {
        let source = format!("α{}", "\r".repeat(2000));
        let end = source.len();
        let mut sources = SourceMap::new();
        let id = sources.add_file("example.xsh", source);
        for span in [Span::new(id, end, end), Span::new(id, 0, end)] {
            let diagnostic = Diagnostic::error("invalid value")
                .with_label(Label::primary(span, ""));
            let rendered = DiagnosticRenderer::new().with_color(false)
                .render(std::slice::from_ref(&diagnostic), &sources);
            let lines = rendered.lines().collect::<Vec<_>>();
            assert!(lines[2].chars().count() <= 160);
            assert!(lines[3].chars().count() <= 160);
            assert!(lines[3].contains('^'));
            if span.is_empty() {
                assert!(lines[1].ends_with(":1:2002"));
            } else {
                assert!(lines[3].ends_with('…'));
            }
        }
    }
}
