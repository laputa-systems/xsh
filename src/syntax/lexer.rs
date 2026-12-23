use crate::diagnostic::{Diagnostic, DiagnosticCode, FixHint, Label};
use crate::source::{SourceId, Span};
use crate::symbol::{Name, SymbolOwner};
use crate::syntax::grammar;
use crate::syntax::literal::{self, QuotedLiteralKind, QuotedScan};
use crate::syntax::token::{Keyword, TokenKind, TokenTable, TokenTableBuilder, TokenTag};

const PREPARATION_WINDOW_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Default)]
pub struct CompactLexerOutput {
    pub token_table: TokenTable,
    pub diagnostics: Vec<Diagnostic>,
    pub(crate) quoted: Vec<(usize, literal::QuotedLiteral)>,
    pub(crate) token_ends: Vec<u32>,
    _symbols: SymbolOwner,
}

pub struct Lexer<'a> {
    source_id: SourceId,
    source: &'a str,
    offset: usize,
    token_builder: TokenTableBuilder,
    diagnostics: Vec<Diagnostic>,
    symbols: SymbolOwner,
    // A scanner only walks token boundaries: it records no tokens and interns
    // no names, so it can run without a symbol owner.
    scan_only: bool,
    quoted: Vec<(usize, literal::QuotedLiteral)>,
    token_ends: Vec<u32>,
}

pub(crate) const RAW_QUOTE_NOTE: &str = "a raw literal has no escapes, so it ends at its first `\"`; to put a quote inside it, use three quotes on each side, as in `rx\"\"\"a\"b\"\"\"`";

impl CompactLexerOutput {
    /// Notes on the stray characters after a raw literal that ended at a `\"`
    /// its author meant as a quote. Notes are advice, so this stays outside the
    /// lexing that `Lexer.lean` defines.
    pub(crate) fn note_escaped_raw_quotes(&mut self, source: &str) {
        let mut line = 0..0;
        let mut cut_literal = None;
        for diagnostic in &mut self.diagnostics {
            let Some(label) = diagnostic
                .labels
                .first()
                .filter(|_| diagnostic.code == Some(DiagnosticCode::LexUnexpectedCharacter))
            else {
                continue;
            };
            let start = label.span.start();
            if !line.contains(&start) {
                line = source[..start].rfind('\n').map_or(0, |newline| newline + 1)
                    ..source[start..].find('\n').map_or(source.len(), |newline| start + newline);
                cut_literal = cut_raw_literal(source, &self.quoted, &line);
            }
            if cut_literal.is_some_and(|end| end <= start) {
                diagnostic.notes.push(RAW_QUOTE_NOTE.into());
            }
        }
    }
}

/// The end of the first raw literal on `line` that stopped at a `\"`, when
/// that leaves the quote meant to end it unpaired on the rest of the line.
fn cut_raw_literal(
    source: &str,
    quoted: &[(usize, literal::QuotedLiteral)],
    line: &std::ops::Range<usize>,
) -> Option<usize> {
    let bytes = source.as_bytes();
    let first = quoted.partition_point(|(start, _)| *start < line.start);
    let (_, literal) = quoted[first..]
        .iter()
        .take_while(|(start, _)| *start < line.end)
        .find(|(_, literal)| literal.raw && literal.delimiter_len == 1 && literal::is_escaped(bytes, literal.content_end))?;
    let quotes = (literal.end..line.end)
        .filter(|offset| bytes[*offset] == b'"' && !literal::is_escaped(bytes, *offset))
        .count();
    (quotes % 2 == 1).then_some(literal.end)
}

/// How the tokens after an f-string `{` end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InterpolationEnd {
    /// The offset of the `}` that closes the interpolation.
    Close(usize),
    /// A `#` comment starts at this offset before the closing `}`.
    Comment(usize),
    Unclosed,
}

// The lexer validates a literal it decodes itself, and the parser decodes the
// text of interpolating literals and command words. Both report the same
// condition through these constructors, so one code names it.

pub(crate) fn invalid_escape_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::error("invalid escape sequence")
        .with_code(DiagnosticCode::LexInvalidEscape)
        .with_label(Label::primary(span, "unsupported escape sequence"))
}

pub(crate) fn bytes_unicode_escape_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::error("unicode escapes are not valid in bytes literals")
        .with_code(DiagnosticCode::LexInvalidBytesEscape)
        .with_label(Label::primary(span, "bytes literals use byte escapes only"))
}

pub(crate) fn invalid_utf8_string_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::error("string literal is not valid UTF-8")
        .with_code(DiagnosticCode::LexInvalidString)
        .with_label(Label::primary(span, "invalid string literal"))
}

/// Finds the end of the f-string interpolation whose expression starts at
/// `start`, just after its `{`, by lexing real tokens: the closing `}` is the
/// first one outside every bracket, string, and nested f-string the lexer
/// sees, so the expression parser and this boundary always agree.
pub(crate) fn interpolation_end(source: &str, start: usize) -> InterpolationEnd {
    let Some(_scan) = literal::InterpolationScan::open() else {
        return InterpolationEnd::Unclosed;
    };
    let mut lexer = Lexer {
        source_id: SourceId::new(0),
        source,
        offset: start,
        token_builder: TokenTableBuilder::default(),
        diagnostics: Vec::new(),
        symbols: SymbolOwner::new(),
        scan_only: true,
        quoted: Vec::new(),
        token_ends: Vec::new(),
    };
    let mut depth = 0usize;
    loop {
        lexer.lex_whitespace(None);
        let token_start = lexer.offset;
        match lexer.peek_byte() {
            None => return InterpolationEnd::Unclosed,
            Some(b'#') => return InterpolationEnd::Comment(token_start),
            _ => {}
        }
        lexer.lex_token(None);
        if literal::InterpolationScan::unwinding() {
            return InterpolationEnd::Unclosed;
        }
        if lexer.offset == token_start {
            lexer.offset += 1;
        }
        match &source[token_start..lexer.offset] {
            "(" | "[" | "{" | "${" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "}" if depth == 0 => return InterpolationEnd::Close(token_start),
            "}" => depth -= 1,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StringLiteralKind {
    Str,
    Bytes,
    Regex,
    Path,
    Glob,
    Env,
}

impl<'a> Lexer<'a> {
    pub fn new(source_id: SourceId, source: &'a str) -> Self {
        Self::new_with_symbols(source_id, source, SymbolOwner::new())
    }

    pub fn new_with_symbols(source_id: SourceId, source: &'a str, symbols: SymbolOwner) -> Self {
        // Shell-like source averages ~4 bytes/token across the checked-in corpus;
        // sizing the token table up front avoids repeated doubling reallocations
        // for every file lexed (`TokenTableBuilder::default()` starts at capacity 0).
        let estimated_tokens = source.len() / 3 + 1;
        Self {
            source_id,
            source,
            offset: 0,
            token_builder: TokenTableBuilder::with_capacity(estimated_tokens),
            diagnostics: Vec::new(),
            symbols,
            scan_only: false,
            quoted: Vec::new(),
            token_ends: Vec::with_capacity(estimated_tokens),
        }
    }

    pub fn lex_compact(self) -> CompactLexerOutput {
        self.lex_compact_with_checkpoint(None)
    }

    pub(crate) fn lex_compact_with_checkpoint(
        mut self,
        checkpoint: Option<fn()>,
    ) -> CompactLexerOutput {
        let symbols = self.symbols.clone();
        symbols.with_current(|| self.lex_source(checkpoint));
        CompactLexerOutput {
            token_table: std::mem::take(&mut self.token_builder).finish(),
            diagnostics: self.diagnostics,
            quoted: self.quoted,
            token_ends: self.token_ends,
            _symbols: self.symbols,
        }
    }

    fn lex_source(&mut self, checkpoint: Option<fn()>) {
        literal::InterpolationScan::take_refused();
        let source_end = self.source.len();
        // Only the preparation route uses multiple windows. Tokens still
        // emit indivisibly, so spans and literal scans can cross a window.
        while self.offset < source_end {
            let window_start = self.offset;
            let window_end = if checkpoint.is_some() {
                window_start.saturating_add(PREPARATION_WINDOW_BYTES).min(source_end)
            } else {
                source_end
            };
            while self.offset < window_end {
                let start = self.offset;
                self.lex_token(checkpoint);
                if literal::InterpolationScan::take_refused() {
                    // The token's end was not found, so what follows it cannot be
                    // told apart from its text: lexing stops here, and the parser
                    // reports this diagnostic alone.
                    self.diagnostics.push(
                        Diagnostic::error(format!(
                            "nesting is deeper than {} levels",
                            crate::syntax::arena::MAX_NESTING_DEPTH
                        ))
                        .with_code(DiagnosticCode::ParseNestingDepth)
                        .with_label(Label::primary(
                            self.span(start, self.source.len()),
                            "the interpolations in this string are nested too deeply; bind an inner string with `let`",
                        )),
                    );
                    self.offset = self.source.len();
                }
            }
            if self.offset - window_start >= PREPARATION_WINDOW_BYTES
                && let Some(checkpoint) = checkpoint
            {
                checkpoint();
            }
        }

        self.push(TokenKind::Eof, self.offset, self.offset);
    }

    fn lex_token(&mut self, checkpoint: Option<fn()>) {
        {
            let start = self.offset;
            let quoted = grammar::quoted_literal_at(self.source.as_bytes(), start);
            match self.peek_byte() {
                Some(b' ' | b'\t') => self.lex_whitespace(checkpoint),
                Some(b'\\') => self.lex_line_continuation(),
                Some(b'\r') if self.peek_next_byte() == Some(b'\n') => {
                    self.offset += 2;
                    self.push(TokenKind::Newline, start, self.offset);
                }
                Some(b'\n') => {
                    self.offset += 1;
                    self.push(TokenKind::Newline, start, self.offset);
                }
                Some(b'#') => self.lex_comment(checkpoint),
                Some(_) if let Some(form) = quoted => {
                    self.offset += form.prefix.len();
                    match form.kind {
                        QuotedLiteralKind::Fmt => {
                            self.offset = start;
                            self.lex_fmt_string();
                        }
                        QuotedLiteralKind::PathFmt => {
                            self.offset = start;
                            self.lex_path_fmt_string();
                        }
                        QuotedLiteralKind::Str => {
                            self.lex_string(StringLiteralKind::Str, form.raw, start)
                        }
                        QuotedLiteralKind::Bytes => {
                            self.lex_string(StringLiteralKind::Bytes, form.raw, start)
                        }
                        QuotedLiteralKind::Regex => {
                            self.lex_string(StringLiteralKind::Regex, form.raw, start)
                        }
                        QuotedLiteralKind::Path => {
                            self.lex_string(StringLiteralKind::Path, form.raw, start)
                        }
                        QuotedLiteralKind::Glob => {
                            self.lex_string(StringLiteralKind::Glob, form.raw, start)
                        }
                        QuotedLiteralKind::Env => {
                            self.lex_string(StringLiteralKind::Env, form.raw, start)
                        }
                    }
                }
                Some(b'E')
                    if self.peek_next_byte() == Some(b'>')
                        && self.source.as_bytes().get(self.offset + 2) == Some(&b'>') =>
                {
                    self.offset += 3;
                    self.push(TokenKind::ErrorGtGt, start, self.offset);
                }
                Some(b'E') if self.peek_next_byte() == Some(b'>') => {
                    self.offset += 2;
                    self.push(TokenKind::ErrorGt, start, self.offset);
                }
                Some(byte) if is_ident_start(byte) => self.lex_ident_or_keyword(),
                Some(byte) if byte.is_ascii_digit() => self.lex_number(),
                Some(b'$') if self.peek_next_byte() == Some(b'?') => {
                    self.offset += 2;
                    self.push(TokenKind::LastStatus, start, self.offset);
                }
                Some(b'$') if self.peek_next_byte() == Some(b'{') => {
                    self.offset += 2;
                    self.push(TokenKind::DollarLBrace, start, self.offset);
                }
                Some(b'$') if self.peek_next_byte().is_some_and(is_ident_start) => {
                    self.offset += 2;
                    while matches!(self.peek_byte(), Some(byte) if is_ident_continue(byte)) {
                        self.offset += 1;
                    }
                    if self.scan_only {
                        return;
                    }
                    self.push(
                        TokenKind::DollarIdent(Name::intern(&self.source[start + 1..self.offset])),
                        start,
                        self.offset,
                    );
                }
                Some(b'-') if self.peek_next_byte() == Some(b'>') => {
                    self.offset += 2;
                    self.push(TokenKind::Arrow, start, self.offset);
                }
                Some(b'=') if self.peek_next_byte() == Some(b'>') => {
                    self.offset += 2;
                    self.push(TokenKind::FatArrow, start, self.offset);
                }
                Some(b'=') if self.peek_next_byte() == Some(b'=') => {
                    self.offset += 2;
                    self.push(TokenKind::EqEq, start, self.offset);
                }
                Some(b'!') if self.peek_next_byte() == Some(b'=') => {
                    self.offset += 2;
                    self.push(TokenKind::BangEq, start, self.offset);
                }
                Some(b'<') if self.peek_next_byte() == Some(b'=') => {
                    self.offset += 2;
                    self.push(TokenKind::Le, start, self.offset);
                }
                Some(b'>') if self.peek_next_byte() == Some(b'=') => {
                    self.offset += 2;
                    self.push(TokenKind::Ge, start, self.offset);
                }
                Some(b'>') if self.peek_next_byte() == Some(b'>') => {
                    self.offset += 2;
                    self.push(TokenKind::GtGt, start, self.offset);
                }
                Some(b'?') if self.peek_next_byte() == Some(b'?') => {
                    self.offset += 2;
                    self.push(TokenKind::QuestionQuestion, start, self.offset);
                }
                Some(b'|') if self.peek_next_byte() == Some(b'>') => {
                    self.offset += 2;
                    self.push(TokenKind::PipeGt, start, self.offset);
                }
                Some(byte) => {
                    self.offset += 1;
                    match byte {
                        b'(' => self.push(TokenKind::LParen, start, self.offset),
                        b')' => self.push(TokenKind::RParen, start, self.offset),
                        b'{' => self.push(TokenKind::LBrace, start, self.offset),
                        b'}' => self.push(TokenKind::RBrace, start, self.offset),
                        b'[' => self.push(TokenKind::LBracket, start, self.offset),
                        b']' => self.push(TokenKind::RBracket, start, self.offset),
                        b',' => self.push(TokenKind::Comma, start, self.offset),
                        b':' => self.push(TokenKind::Colon, start, self.offset),
                        b';' => self.push(TokenKind::Semicolon, start, self.offset),
                        b'.' => self.push(TokenKind::Dot, start, self.offset),
                        b'@' => self.push(TokenKind::At, start, self.offset),
                        b'?' => self.push(TokenKind::Question, start, self.offset),
                        b'=' => self.push(TokenKind::Equals, start, self.offset),
                        b'!' => self.push(TokenKind::Bang, start, self.offset),
                        b'<' => self.push(TokenKind::Lt, start, self.offset),
                        b'>' => self.push(TokenKind::Gt, start, self.offset),
                        b'+' => self.push(TokenKind::Plus, start, self.offset),
                        b'-' => self.push(TokenKind::Minus, start, self.offset),
                        b'*' => self.push(TokenKind::Star, start, self.offset),
                        b'/' => self.push(TokenKind::Slash, start, self.offset),
                        b'%' => self.push(TokenKind::Percent, start, self.offset),
                        b'|' => self.push(TokenKind::Pipe, start, self.offset),
                        b'&' => self.push(TokenKind::Amp, start, self.offset),
                        b'\'' if self.report_single_quoted_text(start) => {}
                        b'$' if self.report_command_substitution(start) => {}
                        _ => {
                            // Skip the whole character so the span stays on a
                            // character boundary and a multi-byte character is
                            // reported once.
                            self.offset = start
                                + self
                                    .source
                                    .get(start..)
                                    .and_then(|rest| rest.chars().next())
                                    .map_or(1, char::len_utf8);
                            self.diagnostics.push(
                                Diagnostic::error("unexpected character")
                                    .with_code(DiagnosticCode::LexUnexpectedCharacter)
                                    .with_label(Label::primary(
                                        self.span(start, self.offset),
                                        "not valid in source",
                                    )),
                            );
                        }
                    }
                }
                None => {}
            }
        }
    }

    fn lex_whitespace(&mut self, checkpoint: Option<fn()>) {
        self.skip_trivia_run(checkpoint, |byte| matches!(byte, b' ' | b'\t'));
    }

    // Still find the end of one complete trivia run. Poll at byte offsets
    // without emitting tokens or slicing text midway through a code point.
    #[inline]
    fn skip_trivia_run(&mut self, checkpoint: Option<fn()>, accepts: impl Fn(u8) -> bool) {
        let Some(checkpoint) = checkpoint else {
            while self.peek_byte().is_some_and(&accepts) {
                self.offset += 1;
            }
            return;
        };
        let bytes = self.source.as_bytes();
        while self.offset < bytes.len() {
            let end = self.offset.saturating_add(PREPARATION_WINDOW_BYTES).min(bytes.len());
            while self.offset < end && accepts(bytes[self.offset]) {
                self.offset += 1;
            }
            if self.offset != end || !self.peek_byte().is_some_and(&accepts) {
                return;
            }
            checkpoint();
        }
    }

    /// A `\` that follows whitespace and ends its line joins that line to
    /// the next: the backslash and the line break are whitespace, and the
    /// parser accepts them only between the parts of a command. Any other
    /// backslash outside a string is an error, so a word never silently
    /// absorbs one.
    fn lex_line_continuation(&mut self) {
        let start = self.offset;
        let after_space = start
            .checked_sub(1)
            .and_then(|before| self.source.as_bytes().get(before))
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'));
        let rest = &self.source.as_bytes()[start + 1..];
        let line_break = if rest.starts_with(b"\r\n") {
            2
        } else {
            usize::from(rest.starts_with(b"\n"))
        };
        self.offset += 1;
        if after_space && line_break > 0 {
            self.offset += line_break;
            if !self.scan_only {
                self.token_builder.push_line_continuation(start);
            }
            return;
        }
        self.diagnostics.push(
            Diagnostic::error("unexpected character")
                .with_code(DiagnosticCode::LexUnexpectedCharacter)
                .with_label(Label::primary(
                    self.span(start, self.offset),
                    if line_break > 0 {
                        "write a space before a `\\` that continues a command"
                    } else {
                        "a `\\` continues a command only as the last character of its line"
                    },
                )),
        );
    }

    fn lex_comment(&mut self, checkpoint: Option<fn()>) {
        let start = self.offset;
        self.offset += 1;
        self.skip_trivia_run(checkpoint, |byte| !matches!(byte, b'\n' | b'\r'));
        self.push(TokenKind::Comment, start, self.offset);
    }

    fn lex_ident_or_keyword(&mut self) {
        let start = self.offset;
        self.offset += 1;
        while matches!(self.peek_byte(), Some(byte) if is_ident_continue(byte) || byte == b'-') {
            self.offset += 1;
        }
        let text = &self.source[start..self.offset];
        if self.scan_only {
            return;
        }
        if let Some(keyword) = Keyword::from_ident(text) {
            self.push(TokenKind::Keyword(keyword), start, self.offset);
        } else if text.contains('-') {
            self.push(TokenKind::ProcIdent(Name::intern(text)), start, self.offset);
        } else {
            self.push(TokenKind::Ident(Name::intern(text)), start, self.offset);
        }
    }

    fn lex_number(&mut self) {
        let start = self.offset;
        if self.peek_byte() == Some(b'0') && self.peek_next_byte() == Some(b'o') {
            self.offset += 2;
            let digits_start = self.offset;
            while matches!(self.peek_byte(), Some(b'0'..=b'7')) {
                self.offset += 1;
            }
            if matches!(self.peek_byte(), Some(byte) if byte.is_ascii_alphanumeric() || byte == b'_')
            {
                self.offset += 1;
                while matches!(self.peek_byte(), Some(byte) if byte.is_ascii_alphanumeric() || byte == b'_')
                {
                    self.offset += 1;
                }
                self.diagnostics.push(
                    Diagnostic::error("invalid octal integer literal")
                        .with_code(DiagnosticCode::LexInvalidOctal)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "octal literals use digits 0 through 7",
                        )),
                );
            }
            if self.offset == digits_start {
                self.diagnostics.push(
                    Diagnostic::error("invalid octal integer literal")
                        .with_code(DiagnosticCode::LexInvalidOctal)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "expected octal digits after 0o",
                        )),
                );
            }
            self.push(TokenKind::Int, start, self.offset);
            return;
        }

        while matches!(self.peek_byte(), Some(byte) if byte.is_ascii_digit()) {
            self.offset += 1;
        }
        let mut is_float = false;
        if self.peek_byte() == Some(b'.')
            && matches!(self.peek_next_byte(), Some(byte) if byte.is_ascii_digit())
        {
            is_float = true;
            self.offset += 1;
            while matches!(self.peek_byte(), Some(byte) if byte.is_ascii_digit()) {
                self.offset += 1;
            }
        }
        if matches!(self.peek_byte(), Some(b'e' | b'E')) {
            is_float = true;
            self.offset += 1;
            if matches!(self.peek_byte(), Some(b'+' | b'-')) {
                self.offset += 1;
            }
            let digits_start = self.offset;
            while matches!(self.peek_byte(), Some(byte) if byte.is_ascii_digit()) {
                self.offset += 1;
            }
            if self.offset == digits_start {
                self.diagnostics.push(
                    Diagnostic::error("invalid float literal")
                        .with_code(DiagnosticCode::LexInvalidFloat)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "expected exponent digits",
                        )),
                );
            }
        }
        if is_float {
            self.push(TokenKind::Float, start, self.offset);
            return;
        }
        if let Some(suffix) = grammar::duration_suffix_at(self.source.as_bytes(), self.offset) {
            self.offset += suffix.len();
            self.push(TokenKind::Duration, start, self.offset);
            return;
        }
        // A size literal is an integer literal spelled with a unit.
        if let Some(suffix) = grammar::size_suffix_at(self.source.as_bytes(), self.offset) {
            self.offset += suffix.len();
        }
        self.push(TokenKind::Int, start, self.offset);
    }

    fn lex_fmt_string(&mut self) {
        let start = self.offset;
        match literal::scan_quoted_literal(self.source, start, true) {
            Some(QuotedScan::Terminated(literal)) if literal.kind == QuotedLiteralKind::Fmt => {
                self.offset = literal.end;
                self.record_quoted(start, literal);
                self.push(
                    TokenKind::FmtString {
                        raw_literal: literal.raw,
                    },
                    start,
                    self.offset,
                );
            }
            Some(QuotedScan::Unterminated { end }) => {
                self.offset = end;
                self.diagnostics.push(
                    Diagnostic::error("unterminated fmt string literal")
                        .with_code(DiagnosticCode::LexUnterminatedFmtString)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "fmt string literal starts here",
                        )),
                );
            }
            None => {
                self.diagnostics.push(
                    Diagnostic::error("unterminated fmt string literal")
                        .with_code(DiagnosticCode::LexUnterminatedFmtString)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "fmt string literal starts here",
                        )),
                );
            }
            Some(QuotedScan::Terminated(_)) => {
                self.offset += 1;
                self.diagnostics.push(
                    Diagnostic::error("unterminated fmt string literal")
                        .with_code(DiagnosticCode::LexUnterminatedFmtString)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "fmt string literal starts here",
                        )),
                );
            }
        }
    }

    fn lex_path_fmt_string(&mut self) {
        let start = self.offset;
        match literal::scan_quoted_literal(self.source, start, true) {
            Some(QuotedScan::Terminated(literal)) if literal.kind == QuotedLiteralKind::PathFmt => {
                self.offset = literal.end;
                self.record_quoted(start, literal);
                self.push(TokenKind::PathFmtString, start, self.offset);
            }
            Some(QuotedScan::Unterminated { end }) => {
                self.offset = end;
                self.diagnostics.push(
                    Diagnostic::error("unterminated path fmt string literal")
                        .with_code(DiagnosticCode::LexUnterminatedPathFmtString)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "path fmt string literal starts here",
                        )),
                );
            }
            None | Some(QuotedScan::Terminated(_)) => {
                self.offset += 1;
                self.diagnostics.push(
                    Diagnostic::error("unterminated path fmt string literal")
                        .with_code(DiagnosticCode::LexUnterminatedPathFmtString)
                        .with_label(Label::primary(
                            self.span(start, self.offset),
                            "path fmt string literal starts here",
                        )),
                );
            }
        }
    }

    /// Shell and Python habit: `'text'`. The whole quoted run on one line is
    /// skipped as one invalid region with a double-quote fix, when the text
    /// means the same inside `"..."`. A lone apostrophe is left to the
    /// generic unexpected-character report.
    fn report_single_quoted_text(&mut self, start: usize) -> bool {
        let rest = &self.source[start + 1..];
        let Some(close) = rest
            .find(['\'', '\n'])
            .filter(|&index| rest.as_bytes()[index] == b'\'')
        else {
            return false;
        };
        let text = &rest[..close];
        self.offset = start + 1 + close + 1;
        let span = self.span(start, self.offset);
        let mut diagnostic = Diagnostic::error("single quotes do not delimit strings in XSH")
            .with_code(DiagnosticCode::LexUnexpectedCharacter)
            .with_label(Label::primary(span, "XSH strings use double quotes"));
        if !text.contains(['"', '\\', '$', '{', '}']) {
            diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                span,
                "use double quotes",
                format!("\"{text}\""),
            ));
        }
        self.diagnostics.push(diagnostic);
        true
    }

    /// Shell habit: `$(command)`. XSH runs commands with `run`, so the whole
    /// substitution on one line is skipped as one invalid region.
    fn report_command_substitution(&mut self, start: usize) -> bool {
        if self.source.as_bytes().get(start + 1) != Some(&b'(') {
            return false;
        }
        let mut depth = 0usize;
        let mut end = None;
        for (index, byte) in self.source.as_bytes()[start + 1..].iter().enumerate() {
            match byte {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(start + 1 + index + 1);
                        break;
                    }
                }
                b'\n' => break,
                _ => {}
            }
        }
        self.offset = end.unwrap_or(start + 1);
        self.diagnostics.push(
            Diagnostic::error("`$(...)` command substitution is shell syntax")
                .with_code(DiagnosticCode::LexUnexpectedCharacter)
                .with_label(Label::primary(
                    self.span(start, self.offset),
                    "capture a command's output with `run.text COMMAND ?`",
                )),
        );
        true
    }

    fn lex_string(&mut self, kind: StringLiteralKind, raw_literal: bool, literal_start: usize) {
        let quote_start = self.offset;
        let literal = match literal::scan_quoted_literal(self.source, literal_start, true) {
            Some(QuotedScan::Terminated(literal)) => literal,
            Some(QuotedScan::Unterminated { end }) => {
                self.offset = end;
                self.diagnostics.push(
                    Diagnostic::error("unterminated string literal")
                        .with_code(if kind == StringLiteralKind::Bytes {
                            DiagnosticCode::LexUnterminatedBytes
                        } else {
                            DiagnosticCode::LexUnterminatedString
                        })
                        .with_label(Label::primary(
                            self.span(literal_start.min(quote_start), self.offset),
                            "string literal starts here",
                        )),
                );
                return;
            }
            None => {
                self.offset = quote_start;
                self.diagnostics.push(
                    Diagnostic::error("unterminated string literal")
                        .with_code(DiagnosticCode::LexUnterminatedString)
                        .with_label(Label::primary(
                            self.span(literal_start.min(quote_start), self.offset),
                            "string literal starts here",
                        )),
                );
                return;
            }
        };
        self.record_quoted(literal_start, literal);
        let mut has_interpolation = false;
        // Escapes only shrink and interpolation markers only copy verbatim, so the
        // raw content span is always a safe upper bound on the decoded length.
        let mut decoded = Vec::with_capacity(literal.content_end - literal.content_start);

        self.offset = literal.content_start;
        while self.offset < literal.content_end {
            let byte = self
                .peek_byte()
                .expect("offset is inside scanned string literal content");
            match byte {
                b'$' if self.peek_next_byte() == Some(b'{')
                    && kind == StringLiteralKind::Str
                    && !raw_literal =>
                {
                    has_interpolation = true;
                    if let Some(end) = literal::interpolation_close(self.source, self.offset + 2)
                        && end < literal.content_end
                    {
                        decoded.extend_from_slice(&self.source.as_bytes()[self.offset..end + 1]);
                        self.offset = end + 1;
                    } else {
                        decoded.extend_from_slice(b"${");
                        self.offset += 2;
                    }
                }
                b'\\' if !raw_literal => {
                    let escape_start = self.offset;
                    self.offset += 1;
                    self.decode_escape(
                        kind == StringLiteralKind::Bytes,
                        escape_start,
                        &mut decoded,
                    );
                }
                byte => {
                    decoded.push(byte);
                    self.offset += 1;
                }
            }
        }

        self.offset = literal.end;
        if kind == StringLiteralKind::Bytes {
            self.push(TokenKind::Bytes, literal_start, self.offset);
        } else {
            match String::from_utf8(decoded) {
                Ok(value) => match kind {
                    StringLiteralKind::Str => self.push(
                        TokenKind::String {
                            has_interpolation,
                            raw_literal,
                        },
                        literal_start,
                        self.offset,
                    ),
                    StringLiteralKind::Path => {
                        let _ = value;
                        self.push(TokenKind::PathString, literal_start, self.offset);
                    }
                    StringLiteralKind::Glob => {
                        let _ = value;
                        self.push(TokenKind::GlobString, literal_start, self.offset);
                    }
                    StringLiteralKind::Env => {
                        self.push(TokenKind::EnvString, literal_start, self.offset)
                    }
                    StringLiteralKind::Regex => {
                        self.push(TokenKind::Regex, literal_start, self.offset)
                    }
                    StringLiteralKind::Bytes => unreachable!(),
                },
                Err(_) => self.diagnostics.push(invalid_utf8_string_diagnostic(
                    self.span(literal_start, self.offset),
                )),
            }
        }
    }

    fn decode_escape(&mut self, bytes: bool, escape_start: usize, decoded: &mut Vec<u8>) {
        let Some(byte) = self.peek_byte() else {
            self.invalid_escape(escape_start, self.offset);
            return;
        };
        self.offset += 1;
        match byte {
            b'\\' => decoded.push(b'\\'),
            b'"' => decoded.push(b'"'),
            b'$' if !bytes => decoded.push(b'$'),
            b'n' => decoded.push(b'\n'),
            b'r' => decoded.push(b'\r'),
            b't' => decoded.push(b'\t'),
            b'0' => decoded.push(0),
            b'x' => {
                let hex_start = self.offset;
                if let Some(hex) = self.source.as_bytes().get(self.offset..self.offset + 2)
                    && hex.iter().all(u8::is_ascii_hexdigit)
                    && let Ok(hex) = std::str::from_utf8(hex)
                    && let Ok(value) = u8::from_str_radix(hex, 16)
                {
                    decoded.push(value);
                    self.offset += 2;
                    return;
                }
                self.invalid_escape(escape_start, hex_start);
            }
            b'u' if !bytes && self.peek_byte() == Some(b'{') => {
                self.offset += 1;
                let digits_start = self.offset;
                while matches!(self.peek_byte(), Some(byte) if byte.is_ascii_hexdigit()) {
                    self.offset += 1;
                }
                if self.peek_byte() == Some(b'}') {
                    let digits = &self.source[digits_start..self.offset];
                    self.offset += 1;
                    if let Ok(value) = u32::from_str_radix(digits, 16)
                        && let Some(ch) = char::from_u32(value)
                    {
                        let mut buf = [0; 4];
                        decoded.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        return;
                    }
                }
                self.invalid_escape(escape_start, self.offset);
            }
            b'u' if bytes => self.diagnostics.push(bytes_unicode_escape_diagnostic(
                self.span(escape_start, self.offset),
            )),
            b'\r' if self.peek_byte() == Some(b'\n') => {
                self.offset += 1;
                self.invalid_escape(escape_start, self.offset);
            }
            _ => self.invalid_escape(escape_start, self.offset),
        }
    }

    fn invalid_escape(&mut self, start: usize, end: usize) {
        self.diagnostics.push(invalid_escape_diagnostic(
            self.span(start, end.max(start + 1)),
        ));
    }

    fn record_quoted(&mut self, start: usize, quoted: literal::QuotedLiteral) {
        if !self.scan_only {
            self.quoted.push((start, quoted));
        }
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        if self.scan_only {
            return;
        }
        self.token_builder.push_kind(&kind, start);
        self.token_ends.push(u32::try_from(end).expect("token end exceeded u32 byte offset"));
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.source_id, start, end)
    }

    fn peek_byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset).copied()
    }

    fn peek_next_byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset + 1).copied()
    }
}

/// The tokens of `source`, without the end-of-file token, with their text.
pub fn lex_spellings(source: &str) -> Vec<(TokenTag, &str)> {
    let table = Lexer::new(SourceId::new(0), source)
        .lex_compact()
        .token_table;
    (0..table.len())
        .filter_map(|index| {
            let tag = table.tag_at(index)?;
            let span = table.span_at(index, SourceId::new(0), source)?;
            (tag != TokenTag::Eof).then(|| (tag, &source[span.range()]))
        })
        .collect()
}

/// Whether `left` written directly before `right` still lexes as the tokens
/// of `left` followed by the tokens of `right`. Printers that join tokens
/// without whitespace consult this instead of per-token rules.
pub fn tokens_stay_separate(left: &str, right: &str) -> bool {
    let joined = format!("{left}{right}");
    let mut expected = lex_spellings(left);
    expected.extend(lex_spellings(right));
    lex_spellings(&joined) == expected
}

/// `right` appended to `left`, separated by a space when written directly
/// after `left` its tokens would merge with `left`'s last token.
pub fn join_tokens(left: &str, right: &str) -> String {
    let last = lex_spellings(left).last().map_or("", |(_, text)| *text);
    let first = lex_spellings(right).first().map_or("", |(_, text)| *text);
    if tokens_stay_separate(last, first) {
        format!("{left}{right}")
    } else {
        format!("{left} {right}")
    }
}

/// Source spellings that cover every token kind and every lexer decision
/// that depends on the bytes around a token: each fixed spelling, each
/// keyword, an identifier for every identifier-start byte (so the `b"`,
/// `p"`, `g"`, `r"`, `rx"`, `f"`, `fp"`, `E>`, exponent, and duration-suffix
/// rules all meet a neighbor), and each literal form.
pub fn representative_token_texts() -> Vec<(TokenTag, String)> {
    let mut texts: Vec<(TokenTag, String)> = TokenTag::ALL
        .iter()
        .filter_map(|tag| {
            tag.fixed_text()
                .filter(|text| !text.is_empty())
                .map(|text| (*tag, text.to_owned()))
        })
        .collect();
    texts.extend(
        Keyword::ALL
            .iter()
            .map(|keyword| (TokenTag::Keyword, keyword.as_str().to_owned())),
    );
    for byte in (0u8..128).filter(|byte| is_ident_start(*byte)) {
        texts.push((TokenTag::Ident, char::from(byte).to_string()));
    }
    for (tag, text) in [
        (TokenTag::Ident, "rx"),
        (TokenTag::Ident, "fp"),
        (TokenTag::Ident, "name1"),
        (TokenTag::ProcIdent, "proc-name"),
        (TokenTag::Int, "1"),
        (TokenTag::Int, "0"),
        (TokenTag::Int, "0o7"),
        (TokenTag::Float, "1.5"),
        (TokenTag::Float, "1e3"),
        (TokenTag::Duration, "1s"),
        (TokenTag::Duration, "1ms"),
        (TokenTag::String, "\"s\""),
        (TokenTag::String, "r\"s\""),
        (TokenTag::String, "\"\"\"s\"\"\""),
        (TokenTag::PathString, "p\"s\""),
        (TokenTag::GlobString, "g\"s\""),
        (TokenTag::EnvString, "e\"S\""),
        (TokenTag::FmtString, "f\"s\""),
        (TokenTag::PathFmtString, "fp\"s\""),
        (TokenTag::Bytes, "b\"s\""),
        (TokenTag::Regex, "rx\"s\""),
        (TokenTag::Comment, "# c"),
        (TokenTag::Newline, "\n"),
        (TokenTag::DollarIdent, "$name"),
    ] {
        texts.push((tag, text.to_owned()));
    }
    texts
}

/// The integer spelling was lexed as octal, but its digits are invalid.
pub(super) fn invalid_octal_spelling(text: &str) -> bool {
    text.strip_prefix("0o").is_some_and(|digits| {
        digits.is_empty() || !digits.bytes().all(|byte| matches!(byte, b'0'..=b'7'))
    })
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::{Keyword, Lexer, SourceId, TokenTag};
    use crate::diagnostic::DiagnosticCode;

    #[test]
    fn tokenizes_keywords_identifiers_strings_comments_and_eof() {
        let source_id = SourceId::new(0);
        let output = Lexer::new(source_id, "let name = \"x\" # comment\nrun make\n").lex_compact();

        assert!(output.diagnostics.is_empty());
        let table = output.token_table;
        assert_eq!(
            (0..table.len())
                .filter_map(|index| table.tag_at(index))
                .collect::<Vec<_>>(),
            vec![
                TokenTag::Keyword,
                TokenTag::Ident,
                TokenTag::Equals,
                TokenTag::String,
                TokenTag::Comment,
                TokenTag::Newline,
                TokenTag::Keyword,
                TokenTag::Ident,
                TokenTag::Newline,
                TokenTag::Eof,
            ]
        );
        assert_eq!(table.keyword_at(0), Some(Keyword::Let));
        assert!(table.name_at(1).is_some_and(|name| name == "name"));
        assert_eq!(table.keyword_at(6), Some(Keyword::Run));
        assert!(table.name_at(7).is_some_and(|name| name == "make"));
        assert_eq!(
            table
                .string_flags_at(3)
                .map(|flags| (flags.has_interpolation, flags.raw_literal)),
            Some((false, false))
        );
    }

    #[test]
    fn preparation_checks_between_lexing_windows_without_changing_output() {
        use super::PREPARATION_WINDOW_BYTES;
        use crate::symbol::SymbolOwner;

        std::thread_local! {
            static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        fn checkpoint() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }

        let line = "#µ\n";
        assert_eq!(PREPARATION_WINDOW_BYTES % line.len(), 0);
        for windows in [0, 1, 2] {
            let comments = line.repeat(windows * (PREPARATION_WINDOW_BYTES / line.len()));
            for tail in ["let value = \"ok\"\n", "let value = b\"\\u{41}\"\n"] {
                let source = format!("{comments}{tail}");
                let source_id = SourceId::new(0);
                let symbols = SymbolOwner::new();
                let plain = Lexer::new_with_symbols(source_id, &source, symbols.clone()).lex_compact();
                let polled = Lexer::new_with_symbols(source_id, &source, symbols)
                    .lex_compact_with_checkpoint(Some(checkpoint));
                assert_eq!(CHECKS.with(|checks| checks.replace(0)), windows);
                assert_eq!(polled.token_table, plain.token_table);
                assert_eq!(polled.token_ends, plain.token_ends);
                assert_eq!(polled.quoted, plain.quoted);
                assert_eq!(format!("{:?}", polled.diagnostics), format!("{:?}", plain.diagnostics));
            }
        }
    }

    #[test]
    fn preparation_polls_inside_long_trivia_without_splitting_tokens() {
        use super::PREPARATION_WINDOW_BYTES;
        use crate::symbol::SymbolOwner;
        use std::cell::Cell;
        use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

        std::thread_local! {
            static CHECKS: Cell<usize> = const { Cell::new(0) };
        }
        fn count() {
            CHECKS.with(|checks| checks.set(checks.get() + 1));
        }
        #[derive(Debug)]
        struct Canceled;
        fn cancel() {
            panic_any(Canceled);
        }

        // The comment's ASCII byte before its repeated multibyte characters
        // makes the internal checkpoint fall between bytes of a code point.
        let comment = format!("#x{}", "µ".repeat(PREPARATION_WINDOW_BYTES));
        let whitespace = " \t".repeat(PREPARATION_WINDOW_BYTES);
        let source_id = SourceId::new(0);
        for (trivia, first_offset) in [(&comment, PREPARATION_WINDOW_BYTES + 1), (&whitespace, PREPARATION_WINDOW_BYTES)] {
            let mut interrupted = Lexer::new(source_id, trivia);
            let canceled = catch_unwind(AssertUnwindSafe(|| interrupted.lex_source(Some(cancel)))).unwrap_err();
            assert!(canceled.is::<Canceled>());
            assert_eq!(interrupted.offset, first_offset);
            assert!(interrupted.offset < trivia.len());

            for tail in ["", "\r\nlet value = \"ok\"\n", "\nlet value = b\"\\u{41}\"\n"] {
                let source = format!("{trivia}{tail}");
                let symbols = SymbolOwner::new();
                let plain = Lexer::new_with_symbols(source_id, &source, symbols.clone()).lex_compact();
                let polled = Lexer::new_with_symbols(source_id, &source, symbols)
                    .lex_compact_with_checkpoint(Some(count));
                assert!(CHECKS.with(|checks| checks.replace(0)) >= 2);
                assert_eq!(polled.token_table, plain.token_table);
                assert_eq!(polled.token_ends, plain.token_ends);
                assert_eq!(polled.quoted, plain.quoted);
                assert_eq!(format!("{:?}", polled.diagnostics), format!("{:?}", plain.diagnostics));
            }
        }
    }

    // Strings nested in interpolations past the limit are one diagnostic,
    // and the lexer stops where the limit is reached: every scan that
    // encloses the refused one ends with it. Each once went on from where
    // the refused scan started and read the rest of the input again, which
    // took minutes for a million levels. The scans are counted, not timed,
    // and run on the stack a binary lexes on: a main thread's at most, or
    // the larger one an unoptimized build prepares scripts on.
    #[test]
    fn nesting_past_the_limit_stops_the_lexer_at_the_limit() {
        use crate::syntax::literal::InterpolationScan;
        const LEVELS: usize = 200_000;
        let limit = u64::from(crate::syntax::arena::MAX_NESTING_DEPTH);
        for (open, close) in [("f\"{", "}\""), ("\"${", "}\"")] {
            let source = format!("let x = {}1{}\n", open.repeat(LEVELS), close.repeat(LEVELS));
            let (asked, codes, tokens) = std::thread::Builder::new()
                .stack_size(8 * 1024 * 1024)
                .spawn(move || {
                    crate::runner::on_preparation_stack(move || {
                        let before = InterpolationScan::asked();
                        let output = Lexer::new(SourceId::new(0), &source).lex_compact();
                        (
                            InterpolationScan::asked() - before,
                            output
                                .diagnostics
                                .iter()
                                .map(|diagnostic| diagnostic.code)
                                .collect::<Vec<_>>(),
                            output.token_table.len(),
                        )
                    })
                })
                .expect("spawn the lexing thread")
                .join()
                .expect("the lexer finishes");
            assert!(
                codes.contains(&Some(DiagnosticCode::ParseNestingDepth)),
                "{open}: {codes:?}"
            );
            // One scan per level up to the limit and the one that is
            // refused; the string's own scan and its decoding each ask once
            // more per level they reach.
            assert!(asked <= 4 * (limit + 1), "{open}: asked for {asked} scans");
            assert!(tokens < 16, "{open}: {tokens} tokens");
        }
    }

    #[test]
    fn number_token_ends_where_the_lexer_stopped() {
        // Token ends are recomputed from the source. A float takes no unit,
        // so the letters after one belong to the next token.
        for (source, expected) in [
            (
                "1.5s",
                vec![(TokenTag::Float, "1.5"), (TokenTag::Ident, "s")],
            ),
            (
                "2e3ms",
                vec![(TokenTag::Float, "2e3"), (TokenTag::Ident, "ms")],
            ),
            (
                "1.5MiB",
                vec![(TokenTag::Float, "1.5"), (TokenTag::Ident, "MiB")],
            ),
            ("90s", vec![(TokenTag::Duration, "90s")]),
            ("64MiB", vec![(TokenTag::Int, "64MiB")]),
            ("64", vec![(TokenTag::Int, "64")]),
        ] {
            assert_eq!(super::lex_spellings(source), expected, "{source}");
        }
    }

    #[test]
    fn regex_tokens_preserve_raw_contents_and_full_delimiter_spans() {
        let source = "rx\"\\d+\\$\\{name\\}\" rx\"\"\"(?x)\n[a-z]+ # flags\n\"\"\" rx";
        let output = Lexer::new(SourceId::new(0), source).lex_compact();
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let table = output.token_table;
        assert_eq!(table.tag_at(0), Some(TokenTag::Regex));
        assert_eq!(table.tag_at(1), Some(TokenTag::Regex));
        assert_eq!(table.tag_at(2), Some(TokenTag::Ident));
        let first = table.span_at(0, SourceId::new(0), source).unwrap();
        let second = table.span_at(1, SourceId::new(0), source).unwrap();
        assert_eq!(&source[first.range()], r#"rx"\d+\$\{name\}""#);
        assert_eq!(
            &source[second.range()],
            "rx\"\"\"(?x)\n[a-z]+ # flags\n\"\"\""
        );
    }

    #[test]
    fn tokenizes_command_interpolation_boundaries() {
        let output = Lexer::new(SourceId::new(0), "run make -j${cpu.count()}\n").lex_compact();

        assert!(output.diagnostics.is_empty());
        assert!(
            (0..output.token_table.len())
                .any(|index| output.token_table.tag_at(index) == Some(TokenTag::DollarLBrace))
        );
    }

    #[test]
    fn rejects_invalid_bytes_unicode_escape() {
        let output = Lexer::new(SourceId::new(0), "let b = b\"\\u{41}\"\n").lex_compact();

        assert_eq!(output.diagnostics.len(), 1);
        assert_eq!(
            output.diagnostics[0].code.map(DiagnosticCode::name),
            Some("lex.invalid-bytes-escape")
        );
    }
}
