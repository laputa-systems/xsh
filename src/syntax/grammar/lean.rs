//! The XSH grammar is defined in Lean, in
//! `formal/Xsh/Syntax/Grammar/Productions.lean`. `formal/scripts/ExportGrammar.lean`
//! writes the Rust copies (`productions.rs` and `operators.rs`), and the test here
//! renders those copies back into Lean and requires the result to match the
//! definition, apart from layout and comments. `Tokens.lean` is still generated
//! from the lexer's token vocabulary in `src/syntax/token.rs`.

use super::{
    Associativity, BINARY_OPERATORS, CONVERSION, Class, Grammar, Item, NameStatementForm,
    OperatorFamily, OperatorToken, PATTERN_TEST, PREFIX, PREFIX_OPERAND, Section, Term,
};
use crate::syntax::node::{BinaryOp, CoreCommand};
use crate::syntax::token::{Keyword, TokenTag};
use std::fmt::Write as _;

pub const TOKENS_MODULE: &str = "formal/Xsh/Syntax/Grammar/Tokens.lean";
pub const PRODUCTIONS_MODULE: &str = "formal/Xsh/Syntax/Grammar/Productions.lean";
/// The hand-written Lean transcription of the statement-head lookaheads.
pub const LOOKAHEAD_MODULE: &str = "formal/Xsh/Syntax/Grammar/Lookahead.lean";

/// The spans of `src/syntax/grammar.rs` that `Lookahead.lean` and the
/// terminal classes in `Basic.lean` transcribe by hand, each from the line
/// that starts with the first text up to the line that starts with the second.
pub const TRANSCRIBED_SPANS: [(&str, &str); 2] = [
    ("/// The operator that a token", "/// What a line that begins with a continuation token"),
    ("/// The token classes a terminal can match.", "/// A production body in extended BNF."),
];

/// The BLAKE3 digest of the transcribed spans of `source`, in hex.
pub fn transcribed_digest(source: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    for (start, end) in TRANSCRIBED_SPANS {
        let from = source.find(start).unwrap_or_else(|| panic!("grammar.rs has no line starting {start:?}"));
        let to = from + source[from..].find(end).unwrap_or_else(|| panic!("grammar.rs has no line starting {end:?}"));
        hasher.update(&source.as_bytes()[from..to]);
    }
    hasher.finalize().to_hex().to_string()
}

/// The hand-written Lean definition of the lexer.
pub const LEXER_MODULE: &str = "formal/Xsh/Syntax/Grammar/Lexer.lean";

/// The spans of the Rust lexer that `Lexer.lean` defines, each in a file
/// from the line that starts with the first text up to the second text.
pub const LEXER_SPANS: [(&str, &str, &str); 6] = [
    ("src/syntax/lexer.rs", "pub(crate) fn invalid_escape_diagnostic", "/// The tokens of `source`, without"),
    ("src/syntax/lexer.rs", "fn is_ident_start(byte: u8)", "#[cfg(test)]"),
    ("src/syntax/literal.rs", "pub(crate) fn scan_quoted_literal(", "pub(crate) fn interpolation_chunks("),
    ("src/syntax/literal.rs", "/// The offset just past the escape", "/// Byte ranges of each unescaped"),
    ("src/syntax/literal.rs", "fn quote_prefix_at(", "fn push_utf8("),
    ("src/syntax/grammar.rs", "/// A quoted literal form, selected by", "/// A `|>` stage that the parser reads"),
];

/// The spans of `src/syntax/grammar.rs` that `Lexer.lean` defines as the
/// grammar's token stream.
pub const TOKEN_STREAM_SPANS: [(&str, &str); 2] = [
    ("/// Whether a line beginning with `first`", "/// The spellings that continue an expression"),
    ("pub fn grammar_tokens<'s>", "/// Effect names, from the effect vocabulary."),
];

/// The hand-written Lean definition of how the parser reads quoted literals.
pub const LITERAL_MODULE: &str = "formal/Xsh/Syntax/Grammar/Literal.lean";

/// The spans of the Rust parser that `Literal.lean` defines, like
/// `LEXER_SPANS`.
pub const LITERAL_SPANS: [(&str, &str, &str); 6] = [
    ("src/syntax/literal.rs", "pub fn is_env_string_name(", "pub(crate) struct QuotedLiteral {"),
    ("src/syntax/literal.rs", "pub(crate) fn interpolation_chunks(", "/// The `{name}` and `{name.field}` interpolations"),
    ("src/syntax/literal.rs", "fn shorthand_end(", "pub(crate) fn scan_bare_path_at("),
    ("src/syntax/literal.rs", "/// Removes only source layout", "#[cfg(test)]"),
    ("src/syntax/parser/literals.rs", "impl<'a> Parser<'a> {", "pub(in crate::syntax::parser) fn parse_interpolation_expr_arena_only_for("),
    ("src/syntax/parser/expr.rs", "            (TokenTag::String, _) => {", "            (TokenTag::Slash, _)"),
];

/// The hand-written Lean definition of what number, duration and size
/// literals stand for and how an f-string part's width spec parses.
pub const NUMBER_LITERAL_MODULE: &str = "formal/Xsh/Syntax/Grammar/NumberLiteral.lean";

/// The spans of the Rust parser and checker that `NumberLiteral.lean`
/// defines, like `LEXER_SPANS`.
pub const NUMBER_LITERAL_SPANS: [(&str, &str, &str); 8] = [
    ("src/syntax/arena.rs", "const ARENA_ABSENT:", "const ARENA_RUN_FORM_FLAG:"),
    ("src/syntax/node.rs", "/// The digits of a size literal", "    pub fn write(&self, output: &mut String) {"),
    ("src/syntax/node.rs", "impl FloatLiteral {", "    pub fn write(&self, output: &mut String) {"),
    ("src/syntax/node.rs", "pub enum DurationUnit {", "    pub fn write(&self, output: &mut String) {"),
    ("src/syntax/grammar.rs", "/// Size literal suffixes with the number", "/// The size suffix written at"),
    ("src/syntax/parser/expr.rs", "            (TokenTag::Int, _) => {", "            (TokenTag::String, _) => {"),
    ("src/syntax/parser/literals.rs", "/// Parses one f-string interpolation body", "/// What a quoted literal in expression position"),
    ("src/sema/check/expr.rs", "            ArenaExprKind::Int(value) => {", "            ArenaExprKind::Str(value) => {"),
];

/// The hand-written Lean definition of diagnostic positions and excerpts.
pub const DIAGNOSTIC_MODULE: &str = "formal/Xsh/Syntax/Diagnostic/Render.lean";

/// The spans of the Rust renderer that `Render.lean` defines, like
/// `LEXER_SPANS`.
pub const DIAGNOSTIC_SPANS: [(&str, &str, &str); 5] = [
    ("src/diagnostic.rs", "impl MachineSpan {", "const SGR_RESET"),
    ("src/diagnostic.rs", "    pub fn render(&self, diagnostics", "fn severity_sgr("),
    ("src/diagnostic.rs", "fn underline_width(", "fn non_empty("),
    ("src/source.rs", "    fn line_starts(&self)", "    pub fn id(&self)"),
    ("src/source.rs", "    pub fn line_text(", "    pub fn inferred_span_end("),
];

/// The hand-written Lean definition of documentation blocks.
pub const DOC_BLOCKS_MODULE: &str = "formal/Xsh/Syntax/Grammar/DocBlocks.lean";

/// The spans of the Rust parser and checker that `DocBlocks.lean` defines,
/// like `LEXER_SPANS`.
pub const DOC_BLOCK_SPANS: [(&str, &str, &str); 3] = [
    ("src/syntax/arena.rs", "    pub fn module_doc_for(", "    pub fn export_doc("),
    ("src/syntax/arena.rs", "fn doc_comments_for_statements(", "/// The deepest nesting a source file may have"),
    ("src/sema/check.rs", "    fn check_public_docs(", "    fn callable_effects("),
];

/// The BLAKE3 digest of `spans` of the repository at `root`, in hex.
#[cfg(test)]
fn spans_digest(root: &std::path::Path, spans: &[(&str, &str, &str)]) -> String {
    let mut hasher = blake3::Hasher::new();
    for (file, start, end) in spans {
        let text = std::fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("read {file}: {error}"));
        let from = text.find(start).unwrap_or_else(|| panic!("{file} has no text {start:?}"));
        let to = from + text[from..].find(end).unwrap_or_else(|| panic!("{file} has no text {end:?}"));
        hasher.update(&text.as_bytes()[from..to]);
    }
    hasher.finalize().to_hex().to_string()
}

/// The BLAKE3 digest of the Rust text that implements `Lexer.lean`, read
/// from the repository at `root`, in hex.
#[cfg(test)]
pub fn lexer_digest(root: &std::path::Path) -> String {
    let mut spans = LEXER_SPANS.to_vec();
    spans.extend(TOKEN_STREAM_SPANS.map(|(start, end)| ("src/syntax/grammar.rs", start, end)));
    spans.push(("src/syntax/arena.rs", "pub const MAX_NESTING_DEPTH", ";"));
    spans_digest(root, &spans)
}

/// The BLAKE3 digest of the Rust text that implements `Literal.lean`, read
/// from the repository at `root`, in hex.
#[cfg(test)]
pub fn literal_digest(root: &std::path::Path) -> String {
    spans_digest(root, &LITERAL_SPANS)
}

/// The BLAKE3 digest of the Rust text that implements `NumberLiteral.lean`,
/// read from the repository at `root`, in hex.
#[cfg(test)]
pub fn number_literal_digest(root: &std::path::Path) -> String {
    spans_digest(root, &NUMBER_LITERAL_SPANS)
}

/// The BLAKE3 digest of the Rust text that implements `Render.lean`, read
/// from the repository at `root`, in hex.
#[cfg(test)]
pub fn diagnostic_digest(root: &std::path::Path) -> String {
    spans_digest(root, &DIAGNOSTIC_SPANS)
}

/// The BLAKE3 digest of the Rust text that implements `DocBlocks.lean`, read
/// from the repository at `root`, in hex.
#[cfg(test)]
pub fn doc_blocks_digest(root: &std::path::Path) -> String {
    spans_digest(root, &DOC_BLOCK_SPANS)
}

pub const TOKENS_HEADER: &str = "/-! Generated from `src/syntax/token.rs` and `src/syntax/node.rs`.\n\
Do not edit: change the Rust definition and run the ignored test\n\
`syntax::grammar::lean::tests::write_lean_token_module`. -/\n";

/// Drops comments and the whitespace that does not separate two words, so
/// that two renderings of the same Lean terms compare equal whatever their
/// layout. String literals are kept as written.
pub fn normalized(lean: &str) -> String {
    fn word(c: char) -> bool {
        c.is_alphanumeric() || matches!(c, '_' | '.' | '\'' | '«' | '»' | '?' | '!')
    }
    let chars = lean.chars().collect::<Vec<_>>();
    let mut out = String::new();
    let mut index = 0;
    let mut pending_space = false;
    while index < chars.len() {
        let c = chars[index];
        if c == '"' {
            if pending_space && out.chars().last().is_some_and(word) {
                out.push(' ');
            }
            pending_space = false;
            out.push(c);
            index += 1;
            while index < chars.len() {
                let d = chars[index];
                out.push(d);
                index += 1;
                if d == '\\' && index < chars.len() {
                    out.push(chars[index]);
                    index += 1;
                } else if d == '"' {
                    break;
                }
            }
        } else if c == '/' && chars.get(index + 1) == Some(&'-') {
            let mut depth = 0usize;
            while index < chars.len() {
                if chars[index] == '/' && chars.get(index + 1) == Some(&'-') {
                    depth += 1;
                    index += 2;
                } else if chars[index] == '-' && chars.get(index + 1) == Some(&'/') {
                    depth -= 1;
                    index += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    index += 1;
                }
            }
            pending_space = true;
        } else if c == '-' && chars.get(index + 1) == Some(&'-') {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            pending_space = true;
        } else if c.is_whitespace() {
            pending_space = true;
            index += 1;
        } else {
            if pending_space && word(c) && out.chars().last().is_some_and(word) {
                out.push(' ');
            }
            pending_space = false;
            out.push(c);
            index += 1;
        }
    }
    out
}

/// `ProcIdent` becomes `procIdent`.
fn lower_camel(debug: &str) -> String {
    let mut chars = debug.chars();
    let first = chars.next().expect("a variant has a name");
    first.to_lowercase().chain(chars).collect()
}

pub fn tag_name(tag: TokenTag) -> String {
    lower_camel(&format!("{tag:?}"))
}

pub fn keyword_name(keyword: Keyword) -> String {
    format!("«{}»", keyword.as_str())
}

fn string_literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            c => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
        }
    }
    out.push('"');
    out
}

/// `Tokens.lean`, rendered from the lexer's token vocabulary.
pub fn tokens_module() -> String {
    let mut out = String::from(TOKENS_HEADER);
    out.push_str("\nnamespace Xsh.Syntax.Grammar\n\n");
    out.push_str("/-- The lexer's token kinds (`TokenTag`). -/\ninductive TokenTag where\n");
    for tag in TokenTag::ALL {
        let _ = writeln!(out, "  | {}", tag_name(tag));
    }
    out.push_str("  deriving DecidableEq, Repr, Inhabited\n\n");
    out.push_str("def TokenTag.all : List TokenTag :=\n  [");
    out.push_str(&TokenTag::ALL.map(|tag| format!(".{}", tag_name(tag))).join(", "));
    out.push_str("]\n\n");
    out.push_str("/-- The fixed spelling of a punctuation token. -/\ndef TokenTag.fixedText? : TokenTag → Option String\n");
    for tag in TokenTag::ALL {
        if let Some(text) = tag.fixed_text() {
            let _ = writeln!(out, "  | .{} => some {}", tag_name(tag), string_literal(text));
        }
    }
    out.push_str("  | _ => none\n\n");
    out.push_str("/-- The reserved words (`Keyword`). -/\ninductive Keyword where\n");
    for keyword in Keyword::ALL {
        let _ = writeln!(out, "  | {}", keyword_name(keyword));
    }
    out.push_str("  deriving DecidableEq, Repr, Inhabited\n\n");
    out.push_str("def Keyword.all : List Keyword :=\n  [");
    out.push_str(&Keyword::ALL.map(|keyword| format!(".{}", keyword_name(keyword))).join(", "));
    out.push_str("]\n\n");
    out.push_str("def Keyword.spelling : Keyword → String\n");
    for keyword in Keyword::ALL {
        let _ = writeln!(out, "  | .{} => {}", keyword_name(keyword), string_literal(keyword.as_str()));
    }
    out.push_str("\n/-- The Rust variant of a token kind. -/\ndef TokenTag.rustName : TokenTag → String\n");
    for tag in TokenTag::ALL {
        let _ = writeln!(out, "  | .{} => {}", tag_name(tag), string_literal(&format!("{tag:?}")));
    }
    out.push_str("\n/-- The Rust variant of a reserved word. -/\ndef Keyword.rustName : Keyword → String\n");
    for keyword in Keyword::ALL {
        let _ = writeln!(out, "  | .{} => {}", keyword_name(keyword), string_literal(&format!("{keyword:?}")));
    }
    out.push_str("\n/-- Core command names (`CoreCommand`). -/\ndef coreCommandNames : List String :=\n  [");
    out.push_str(&CoreCommand::ALL.map(|command| string_literal(command.as_str())).join(", "));
    out.push_str("]\n\nend Xsh.Syntax.Grammar\n");
    out
}

fn binary_op_name(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::ResultFallback => "resultFallback",
        BinaryOp::Or => "or",
        BinaryOp::And => "and",
        BinaryOp::Eq => "eq",
        BinaryOp::Ne => "ne",
        BinaryOp::Lt => "lt",
        BinaryOp::Le => "le",
        BinaryOp::Gt => "gt",
        BinaryOp::Ge => "ge",
        BinaryOp::In => "member",
        BinaryOp::NotIn => "notMember",
        BinaryOp::Add => "add",
        BinaryOp::Sub => "sub",
        BinaryOp::Mul => "mul",
        BinaryOp::Div => "div",
        BinaryOp::Rem => "rem",
        BinaryOp::Union => "union",
        BinaryOp::Intersect => "intersect",
    }
}

fn operator_token(token: OperatorToken) -> String {
    match token {
        OperatorToken::Tag(tag) => format!(".tag .{}", tag_name(tag)),
        OperatorToken::Keyword(keyword) => format!(".keyword .{}", keyword_name(keyword)),
    }
}

fn family_name(family: OperatorFamily) -> String {
    lower_camel(&format!("{family:?}"))
}

fn section_name(section: Section) -> String {
    lower_camel(&format!("{section:?}"))
}

fn class_text(class: Class) -> String {
    match class {
        Class::Tag(tag) => format!(".tag .{}", tag_name(tag)),
        Class::Keyword(keyword) => format!(".keyword .{}", keyword_name(keyword)),
        Class::Word(word) => format!(".word {}", string_literal(word)),
        Class::Name => ".name".to_string(),
        Class::Label => ".label".to_string(),
        Class::Member => ".member".to_string(),
        Class::QuotedKey => ".quotedKey".to_string(),
        Class::WordPart(grouped) => format!(".wordPart {grouped}"),
        Class::GroupedEnd(grouped) => format!(".groupedEnd {grouped}"),
    }
}

fn term_text(term: &Term) -> String {
    format!("⟨{}, {}⟩", class_text(term.class), term.glued)
}

fn sequences_text(sequences: &[Vec<Term>]) -> String {
    let rendered = sequences
        .iter()
        .map(|sequence| format!("[{}]", sequence.iter().map(term_text).collect::<Vec<_>>().join(", ")))
        .collect::<Vec<_>>();
    format!("[{}]", rendered.join(", "))
}

fn name_statement_text(form: NameStatementForm) -> &'static str {
    match form {
        NameStatementForm::Expression => ".expression",
        NameStatementForm::Command => ".command",
        NameStatementForm::ProcCommand => ".procCommand",
        NameStatementForm::Context => ".context",
    }
}

fn item_text(item: &Item, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    let list = |name: &str, items: &[Item], out: &mut String| {
        if items.is_empty() {
            let _ = write!(out, "{indent}.{name} []");
            return;
        }
        let _ = writeln!(out, "{indent}.{name} [");
        for (index, item) in items.iter().enumerate() {
            item_text(item, depth + 1, out);
            out.push_str(if index + 1 == items.len() { "\n" } else { ",\n" });
        }
        let _ = write!(out, "{indent}]");
    };
    let unary = |name: &str, inner: &Item, out: &mut String| {
        let _ = writeln!(out, "{indent}.{name} (");
        item_text(inner, depth + 1, out);
        let _ = write!(out, ")");
    };
    match item {
        Item::Term(term) => {
            let _ = write!(out, "{indent}.term {}", term_text(term));
        }
        Item::NameStatement(form) => {
            let _ = write!(out, "{indent}.nameStatement {}", name_statement_text(*form));
        }
        Item::WordStart => {
            let _ = write!(out, "{indent}.wordStart");
        }
        Item::NotContextScope => {
            let _ = write!(out, "{indent}.notContextScope");
        }
        Item::Rule(name) => {
            let _ = write!(out, "{indent}.rule {}", string_literal(name));
        }
        Item::Seq(items) => list("seq", items, out),
        Item::Alt(items) => list("alt", items, out),
        Item::Opt(inner) => unary("opt", inner, out),
        Item::Star(inner) => unary("star", inner, out),
        Item::Plus(inner) => unary("plus", inner, out),
        Item::List { item, lines, min_one } => {
            let _ = writeln!(out, "{indent}.list {lines} {min_one} (");
            item_text(item, depth + 1, out);
            let _ = write!(out, ")");
        }
        Item::Not(sequences) => {
            let _ = write!(out, "{indent}.not {}", sequences_text(sequences));
        }
        Item::Peek(sequences) => {
            let _ = write!(out, "{indent}.peek {}", sequences_text(sequences));
        }
        Item::Line(inner) => unary("line", inner, out),
        Item::Group(inner) => unary("group", inner, out),
        Item::RunOption(inner) => unary("runOption", inner, out),
        Item::OptionBoundary(expected) => { let _ = write!(out, "{indent}.optionBoundary {expected}"); }
    }
}

/// The Lean terms of the productions and the operator table, in the form that
/// `Productions.lean` writes them. Only [`normalized`] text is compared, so the
/// definition may add comments and choose its own layout.
pub fn productions_terms(grammar: &Grammar) -> String {
    let mut out = String::from("import Xsh.Syntax.Grammar.Basic\n\nnamespace Xsh.Syntax.Grammar\n\n");
    let _ = writeln!(out, "def prefixPrecedence : Nat := {PREFIX}");
    let _ = writeln!(out, "def prefixOperandPrecedence : Nat := {PREFIX_OPERAND}");
    let _ = writeln!(out, "def conversionPrecedence : Nat := {CONVERSION}");
    let _ = writeln!(out, "def patternTestPrecedence : Nat := {PATTERN_TEST}");
    let _ = writeln!(out, "def startRule : String := {}\n", string_literal(Grammar::START));
    out.push_str("def binaryOperators : List BinaryOperator := [\n");
    for (index, operator) in BINARY_OPERATORS.iter().enumerate() {
        let second = match operator.second {
            Some(keyword) => format!("some .{}", keyword_name(keyword)),
            None => "none".to_string(),
        };
        let associativity = match operator.associativity {
            Associativity::Left => ".left",
            Associativity::Right => ".right",
        };
        let _ = write!(
            out,
            "  {{ op := .{}, spelling := {}, first := {}, second := {second},\n    precedence := {}, associativity := {associativity}, family := .{}, continuesLine := {} }}",
            binary_op_name(operator.op),
            string_literal(operator.spelling),
            operator_token(operator.first),
            operator.precedence,
            family_name(operator.family),
            operator.continues_line,
        );
        out.push_str(if index + 1 == BINARY_OPERATORS.len() { "\n" } else { ",\n" });
    }
    out.push_str("]\n\nnamespace Production\n\n");
    for rule in &grammar.rules {
        let _ = writeln!(out, "def «{}» : Rule where", rule.name);
        let _ = writeln!(out, "  section_ := .{}", section_name(rule.section));
        let _ = writeln!(out, "  name := {}", string_literal(rule.name));
        out.push_str("  body :=\n");
        item_text(&rule.body, 2, &mut out);
        out.push_str("\n\n");
    }
    out.push_str("end Production\n\ndef productions : List Rule := [\n");
    let names = grammar.rules.iter().map(|rule| format!("Production.«{}»", rule.name)).collect::<Vec<_>>();
    for chunk in names.chunks(4) {
        let _ = writeln!(out, "  {},", chunk.join(", "));
    }
    out.truncate(out.len() - 2);
    out.push_str("\n]\n\ndef grammar : Grammar where\n  rules := productions\n  start := startRule\n\nend Xsh.Syntax.Grammar\n");
    out
}

#[cfg(test)]
mod tests {
    use super::{
        DIAGNOSTIC_MODULE, DOC_BLOCKS_MODULE, LEXER_MODULE, LITERAL_MODULE, LOOKAHEAD_MODULE,
        NUMBER_LITERAL_MODULE, PRODUCTIONS_MODULE, TOKENS_MODULE, diagnostic_digest, doc_blocks_digest,
        lexer_digest, literal_digest, normalized, number_literal_digest, productions_terms, tokens_module,
        transcribed_digest,
    };
    use crate::syntax::grammar::grammar;

    fn path(relative: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    #[test]
    fn lean_token_module_is_generated_from_the_lexer() {
        let current = std::fs::read_to_string(path(TOKENS_MODULE)).unwrap_or_default();
        assert!(
            current == tokens_module(),
            "{TOKENS_MODULE} is stale; run the ignored test syntax::grammar::lean::tests::write_lean_token_module"
        );
    }

    /// The Rust productions and operator table are generated from
    /// `Productions.lean`; rendered back into Lean they must give the same terms.
    #[test]
    fn rust_grammar_is_generated_from_the_lean_definition() {
        let definition = std::fs::read_to_string(path(PRODUCTIONS_MODULE)).unwrap();
        let rendered = normalized(&productions_terms(grammar()));
        let written = normalized(&definition);
        if rendered != written {
            let at = rendered.bytes().zip(written.bytes()).take_while(|(a, b)| a == b).count();
            let from = rendered.floor_char_boundary(at.saturating_sub(80));
            let rust = &rendered[from..rendered.ceil_char_boundary((at + 80).min(rendered.len()))];
            let lean = &written[written.floor_char_boundary(from.min(written.len()))..written.ceil_char_boundary((at + 80).min(written.len()))];
            panic!(
                "src/syntax/grammar/productions.rs or operators.rs differs from {PRODUCTIONS_MODULE}; regenerate them with `cargo dev grammar` (after a merge too). Keep the definition in the constructor form it uses.\nRust: {rust}\nLean: {lean}"
            );
        }
    }

    #[test]
    fn normalized_lean_ignores_layout_and_comments() {
        assert_eq!(
            normalized("/-- doc -/ def a : Nat := -- note\n  f [ x,\n y ] \"a  b\""),
            normalized("def a : Nat := f [x, y] \"a  b\""),
        );
        assert_ne!(normalized("f \"a  b\""), normalized("f \"a b\""));
        assert_ne!(normalized("true false"), normalized("truefalse"));
    }

    /// `Lookahead.lean` defines the lookaheads and records the digest of the
    /// Rust text that implements them, so a change to that text fails here
    /// until the definition is revisited and the grammar corpus rerun.
    #[test]
    fn lean_lookahead_transcription_names_the_current_rust_rules() {
        let rust = std::fs::read_to_string(path("src/syntax/grammar.rs")).unwrap();
        let lean = std::fs::read_to_string(path(LOOKAHEAD_MODULE)).unwrap();
        let digest = transcribed_digest(&rust);
        assert!(
            lean.contains(&format!("\"{digest}\"")),
            "the Rust lookahead and terminal rules changed (digest {digest}); they implement {LOOKAHEAD_MODULE} and Basic.lean, so change those definitions to match, record the new digest in transcribedRustDigest and rerun the grammar corpus (docs/TESTING.md, Grammar proofs)"
        );
    }

    #[test]
    #[ignore = "writes the generated Lean token module"]
    fn write_lean_token_module() {
        std::fs::write(path(TOKENS_MODULE), tokens_module()).unwrap();
    }

    /// `Lexer.lean` defines the lexer and records the digest of the Rust
    /// text that implements it, so a change to that text fails here until
    /// the definition is revisited and the lexer corpus rerun.
    #[test]
    fn lean_lexer_names_the_current_rust_lexer() {
        let lean = std::fs::read_to_string(path(LEXER_MODULE)).unwrap();
        let digest = lexer_digest(&path(""));
        assert!(
            lean.contains(&format!("\"{digest}\"")),
            "the Rust lexer changed (digest {digest}); it implements {LEXER_MODULE}, so change that definition to match, record the new digest in lexerRustDigest and rerun the lexer corpus (docs/TESTING.md, Grammar proofs)"
        );
    }

    #[test]
    fn lean_literal_names_the_current_rust_literals() {
        let lean = std::fs::read_to_string(path(LITERAL_MODULE)).unwrap();
        let digest = literal_digest(&path(""));
        assert!(
            lean.contains(&format!("\"{digest}\"")),
            "the Rust reading of quoted literals changed (digest {digest}); it implements {LITERAL_MODULE}, so change that definition to match, record the new digest in literalRustDigest and rerun the lexer corpus (docs/TESTING.md, Grammar proofs)"
        );
    }

    #[test]
    fn lean_number_literal_names_the_current_rust_numbers() {
        let lean = std::fs::read_to_string(path(NUMBER_LITERAL_MODULE)).unwrap();
        let digest = number_literal_digest(&path(""));
        assert!(
            lean.contains(&format!("\"{digest}\"")),
            "the Rust reading of number literals or width specs changed (digest {digest}); it implements {NUMBER_LITERAL_MODULE}, so change that definition to match, record the new digest in numberLiteralRustDigest and rerun the lexer corpus (docs/TESTING.md, Grammar proofs)"
        );
    }

    #[test]
    fn lean_diagnostic_render_names_the_current_rust_renderer() {
        let lean = std::fs::read_to_string(path(DIAGNOSTIC_MODULE)).unwrap();
        let digest = diagnostic_digest(&path(""));
        assert!(
            lean.contains(&format!("\"{digest}\"")),
            "the Rust diagnostic renderer changed (digest {digest}); it implements {DIAGNOSTIC_MODULE}, so change that definition to match, record the new digest in renderRustDigest and rerun the diagnostic corpus (docs/TESTING.md, Grammar proofs)"
        );
    }

    #[test]
    fn lean_doc_blocks_name_the_current_rust_doc_blocks() {
        let lean = std::fs::read_to_string(path(DOC_BLOCKS_MODULE)).unwrap();
        let digest = doc_blocks_digest(&path(""));
        assert!(
            lean.contains(&format!("\"{digest}\"")),
            "the Rust documentation blocks changed (digest {digest}); they implement {DOC_BLOCKS_MODULE}, so change that definition to match, record the new digest in docBlocksRustDigest and rerun the lexer corpus (docs/TESTING.md, Grammar proofs)"
        );
    }

    /// Writes `.work/lexer-corpus.jsonl` for `formal/scripts/LexerCorpus.lean`:
    /// one line per source with what the Rust lexer gives for it.
    #[test]
    #[ignore = "writes the lexer corpus that formal/scripts/LexerCorpus.lean checks"]
    fn write_lean_lexer_corpus() {
        let root = path("");
        let mut files = Vec::new();
        corpus::xsh_files(&root, &mut files);
        files.sort();
        let mut lines = Vec::new();
        let mut sources = Vec::new();
        for file in &files {
            let Ok(source) = std::fs::read_to_string(file) else { continue };
            let name = file.strip_prefix(&root).unwrap_or(file).display().to_string();
            lines.push(corpus::line(&name, &source));
            sources.push((name, source));
        }
        let mut random = corpus::Random(0x9E37_79B9_7F4A_7C15);
        for (name, source) in &sources {
            for mutation in 0..corpus::MUTATIONS {
                let mutated = corpus::mutate(source, &mut random);
                lines.push(corpus::line(&format!("{name}~{mutation}"), &mutated));
            }
        }
        let texts = crate::syntax::lexer::representative_token_texts();
        for (left_tag, left) in &texts {
            for (right_tag, right) in &texts {
                let name = format!("pair:{left_tag:?}:{right_tag:?}");
                lines.push(corpus::line(&name, &format!("{left}{right}")));
            }
        }
        for (index, source) in corpus::EDGES.iter().enumerate() {
            lines.push(corpus::line(&format!("edge:{index}"), source));
        }
        for (index, source) in corpus::LITERAL_EDGES.iter().enumerate() {
            lines.push(corpus::line(&format!("literal-edge:{index}"), source));
        }
        for (index, source) in corpus::NUMBER_EDGES.iter().enumerate() {
            lines.push(corpus::line(&format!("number-edge:{index}"), source));
        }
        for (index, source) in corpus::FMT_SPEC_EDGES.iter().enumerate() {
            lines.push(corpus::line(&format!("spec-edge:{index}"), source));
        }
        for (index, source) in corpus::DOC_EDGES.iter().enumerate() {
            lines.push(corpus::line(&format!("doc-edge:{index}"), source));
        }
        for depth in 124..=132 {
            let fmt = format!("{}x{}", "f\"{".repeat(depth), "}\"".repeat(depth));
            lines.push(corpus::line(&format!("nested-fmt:{depth}"), &fmt));
            let command = format!("{}x{}", "\"${".repeat(depth), "}\"".repeat(depth));
            lines.push(corpus::line(&format!("nested-command:{depth}"), &command));
        }
        let out = path(".work/lexer-corpus.jsonl");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, lines.join("\n") + "\n").unwrap();
        eprintln!("wrote {} corpus sources to {}", lines.len(), out.display());
    }

    /// Writes `.work/diagnostic-corpus.jsonl` for
    /// `formal/scripts/DiagnosticCorpus.lean`: one line per source with
    /// diagnostics on it and what the Rust renderer prints for each.
    #[test]
    #[ignore = "writes the diagnostic corpus that formal/scripts/DiagnosticCorpus.lean checks"]
    fn write_lean_diagnostic_corpus() {
        let root = path("");
        let mut files = Vec::new();
        corpus::xsh_files(&root, &mut files);
        files.sort();
        let mut lines = Vec::new();
        let mut sources = Vec::new();
        for file in &files {
            let Ok(source) = std::fs::read_to_string(file) else { continue };
            let name = file.strip_prefix(&root).unwrap_or(file).display().to_string();
            lines.push(diagnostics::line(&name, &source, diagnostics::Spans::Lines));
            sources.push((name, source));
        }
        let mut random = corpus::Random(0x2545_F491_4F6C_DD1D);
        for (name, source) in &sources {
            for mutation in 0..corpus::MUTATIONS {
                let mutated = corpus::mutate(source, &mut random);
                lines.push(diagnostics::line(&format!("{name}~{mutation}"), &mutated, diagnostics::Spans::Real));
            }
        }
        for (index, source) in diagnostics::edges().iter().enumerate() {
            lines.push(diagnostics::line(&format!("edge:{index}"), source, diagnostics::Spans::Every));
        }
        let out = path(".work/diagnostic-corpus.jsonl");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, lines.join("\n") + "\n").unwrap();
        eprintln!("wrote {} corpus sources to {}", lines.len(), out.display());
    }

    mod diagnostics {
        use super::corpus::string;
        use crate::diagnostic::{Diagnostic, DiagnosticCode, DiagnosticRenderer, FixHint, Label, LabelStyle, Severity};
        use crate::sema::check::Checker;
        use crate::source::{SourceId, SourceMap, Span};
        use crate::syntax::lexer::Lexer;
        use crate::syntax::parser::Parser;
        use crate::syntax::token::TokenTag;
        use std::fmt::Write as _;

        /// Which spans a source's diagnostics carry besides the lexer, parser
        /// and documentation diagnostics of the source itself.
        pub enum Spans {
            Real,
            /// Labels drawn from the tokens and lines of the source.
            Lines,
            /// Labels at every offset of the source.
            Every,
        }

        /// Hand-written sources for the window: long lines, wide and
        /// multibyte characters, tabs, line ends and empty lines.
        pub fn edges() -> Vec<String> {
            vec![
                "let answer =\n".to_owned(),
                "\u{3b1}\r\n".to_owned(),
                format!("{}NEEDLE{}", "\u{3b1}".repeat(1000), "\u{3b2}".repeat(1000)),
                format!("{}\ntail\n", "\u{3b1}".repeat(2000)),
                format!("\u{3b1}{}", "\r".repeat(2000)),
                "\tif x {\n\t\treturn 1\n\t}\n".to_owned(),
                format!("let x = [{}]\n", "1, ".repeat(100)),
                format!("let s = \"{}\"\n{}", "\u{65e5}\u{672c}\u{8a9e}".repeat(80), "\u{1F600}".repeat(200)),
                "e\u{301}".repeat(100),
                "a\r\nb\r\n\r\nc".to_owned(),
                "x\ry\r\rz\n".to_owned(),
                String::new(),
                "no newline at end".to_owned(),
                "\n\n\n".to_owned(),
                format!("{}\n{}\n{}\n", "a".repeat(157), "b".repeat(158), "c".repeat(159)),
                format!("{}\u{1F600}\n{}\u{1F600}", "a".repeat(157), "b".repeat(158)),
                format!("{}\n{}", "x".repeat(400), "y".repeat(400)),
                "\u{feff}let x = 1".to_owned(),
                "a\u{2028}b\n".to_owned(),
                format!("\"{}\" + 1", "q".repeat(500)),
                format!("{}let x = 1", " ".repeat(300)),
                format!("{}\t{}", "\t".repeat(80), "w".repeat(100)),
            ]
        }

        /// The source's lines, as the start of each and the end of its text
        /// without its `\r` and `\n` bytes.
        fn lines(source: &str) -> Vec<(usize, usize, usize)> {
            let bytes = source.as_bytes();
            let mut starts = vec![0];
            starts.extend(bytes.iter().enumerate().filter(|(_, byte)| **byte == b'\n').map(|(index, _)| index + 1));
            (0..starts.len())
                .map(|line| {
                    let start = starts[line];
                    let end = starts.get(line + 1).copied().unwrap_or(bytes.len());
                    let mut content = end;
                    while content > start && matches!(bytes[content - 1], b'\r' | b'\n') {
                        content -= 1;
                    }
                    (start, content, end)
                })
                .collect()
        }

        fn label(primary: bool, start: usize, end: usize, message: Option<&str>) -> Label {
            Label {
                style: if primary { LabelStyle::Primary } else { LabelStyle::Secondary },
                span: Span::new(SourceId::new(0), start, end),
                message: message.map(str::to_owned),
            }
        }

        /// Labels drawn from each line of `source`: one of its tokens, and
        /// one of its end, its line break, a span from its last token into
        /// the next line, the whole line, or a span that ends inside a
        /// character; every token of a line too long for the window.
        fn line_labels(source: &str) -> Vec<Vec<Label>> {
            let lexed = Lexer::new(SourceId::new(0), source).lex_compact();
            let table = &lexed.token_table;
            let tokens = (0..table.len())
                .filter(|index| !matches!(table.tag_at(*index), Some(TokenTag::Newline | TokenTag::Eof) | None))
                .map(|index| (table.start_at(index).expect("token start"), lexed.token_ends[index] as usize))
                .collect::<Vec<_>>();
            let mut labels = Vec::new();
            for (line, (start, content, end)) in lines(source).into_iter().enumerate() {
                let on_line = tokens.iter().copied().filter(|(first, _)| (start..end.max(start + 1)).contains(first)).collect::<Vec<_>>();
                let mut line_labels = vec![match on_line.get(line % on_line.len().max(1)) {
                    Some((first, last)) => label(true, *first, *last, Some("m")),
                    None => label(true, start, start, None),
                }];
                let after = tokens.iter().find(|(first, _)| *first >= end).map_or(source.len(), |(_, last)| *last);
                line_labels.push(match line % 5 {
                    0 => label(false, content, content, None),
                    1 => label(false, content, end, Some("break")),
                    2 => label(false, on_line.last().map_or(start, |(first, _)| *first), after, None),
                    3 => label(false, start, content, None),
                    _ => match source[start..content].char_indices().find(|(_, c)| c.len_utf8() > 1) {
                        Some((offset, _)) => label(false, start, start + offset + 1, None),
                        None => label(false, on_line.first().map_or(start, |(first, _)| *first), source.len(), None),
                    },
                });
                if source[start..content].chars().count() > 150 {
                    line_labels.extend(on_line.iter().map(|(first, last)| label(false, *first, *last, None)));
                }
                labels.push(line_labels);
            }
            labels
        }

        /// Diagnostics that carry the labels of eight lines each, with each
        /// severity, codes, notes and fix hints in turn, and now and then a
        /// diagnostic with only a span or nothing to point at.
        fn line_diagnostics(source: &str) -> Vec<Diagnostic> {
            let mut out = Vec::new();
            for (group, chunk) in line_labels(source).chunks(8).enumerate() {
                let mut labels = chunk.concat();
                let severity = [Severity::Error, Severity::Warning, Severity::Note, Severity::Info][group % 4];
                if severity == Severity::Note {
                    for label in &mut labels {
                        label.style = LabelStyle::Secondary;
                    }
                }
                let first = labels[0].span;
                let mut diagnostic = Diagnostic::new(severity, "message");
                if severity == Severity::Error {
                    diagnostic.code = Some(DiagnosticCode::ParseExpectedExpression);
                }
                if group % 3 == 0 {
                    diagnostic.span = Some(first);
                }
                if group % 5 == 0 {
                    diagnostic.notes.push("a note".to_owned());
                }
                if group % 7 == 0 {
                    diagnostic.fix_hints.push(FixHint::replacement(first, "replace", "x"));
                    diagnostic.fix_hints.push(FixHint::new("advice"));
                    diagnostic.fix_hints.push(FixHint::deletion(first, "delete"));
                }
                // The renderer sorts labels by span and style with an
                // unstable sort, so labels that tie may print in any order.
                let mut seen = Vec::new();
                labels.retain(|label| {
                    let key = (label.span.start(), label.span.end(), label.style == LabelStyle::Primary);
                    let fresh = !seen.contains(&key);
                    seen.push(key);
                    fresh
                });
                diagnostic.labels = labels;
                out.push(diagnostic);
                if group % 50 == 0 {
                    out.push(Diagnostic::error("only a span").with_span(first));
                    out.push(Diagnostic::warning("nothing to point at"));
                }
            }
            out
        }

        /// One diagnostic for each offset of `source` (each 37th of a long
        /// one), with an empty label there and labels from it over seven
        /// bytes and to the end.
        fn every_diagnostics(source: &str) -> Vec<Diagnostic> {
            let step = if source.len() <= 600 { 1 } else { 37 };
            (0..=source.len())
                .step_by(step)
                .map(|offset| {
                    let mut diagnostic = Diagnostic::error("at an offset");
                    diagnostic.labels = vec![
                        label(true, offset, offset, Some("here")),
                        label(false, offset, (offset + 7).min(source.len()), None),
                        label(false, offset, source.len(), Some("to the end")),
                    ];
                    diagnostic
                })
                .collect()
        }

        /// `text` without the escape sequences that the renderer's colors
        /// write. A source may hold an escape byte of its own, so only these
        /// sequences are removed, from both renderings.
        fn without_color(text: &str) -> String {
            const SGR: [&str; 9] = [
                "\x1b[0m", "\x1b[1;31m", "\x1b[1;33m", "\x1b[1;34m", "\x1b[1;36m", "\x1b[2m", "\x1b[36m",
                "\x1b[32m", "\x1b[35m",
            ];
            SGR.iter().fold(text.to_owned(), |text, sequence| text.replace(sequence, ""))
        }

        fn machine(out: &mut String, sources: &SourceMap, span: Span) {
            let start = sources.location(span.source_id, span.start());
            let end = sources.location(span.source_id, span.end());
            match (start, end) {
                (Some(start), Some(end)) => {
                    let _ = write!(out, "[{},{},{},{}]", start.line, start.column, end.line, end.column);
                }
                _ => out.push_str("null"),
            }
        }

        fn optional(out: &mut String, text: Option<&str>) {
            match text {
                Some(text) => string(out, text),
                None => out.push_str("null"),
            }
        }

        /// One corpus line: the source, its diagnostics, what the Rust
        /// renderer prints for each without color, the machine span of each
        /// label, and whether the colored rendering shows the same text.
        pub fn line(name: &str, source: &str, spans: Spans) -> String {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            let mut diagnostics = parsed.diagnostics;
            diagnostics.extend(Checker::check_public_module_docs_for(&parsed.arena, parsed.arena.statements));
            match spans {
                Spans::Real => {}
                Spans::Lines => diagnostics.extend(line_diagnostics(source)),
                Spans::Every => diagnostics.extend(every_diagnostics(source)),
            }
            let mut sources = SourceMap::new();
            let id = sources.add_file("corpus.xsh", source);
            assert_eq!(id, SourceId::new(0));
            let mut color = true;
            let mut line = String::from("{\"name\":");
            string(&mut line, name);
            line.push_str(",\"source\":");
            string(&mut line, source);
            line.push_str(",\"diagnostics\":[");
            for (index, diagnostic) in diagnostics.iter().enumerate() {
                assert!(
                    diagnostic.span.iter().chain(diagnostic.labels.iter().map(|label| &label.span)).all(|span| span.source_id == id),
                    "{name}: a diagnostic points into another source"
                );
                if index > 0 {
                    line.push(',');
                }
                let plain = DiagnosticRenderer::new().with_color(false).render(std::slice::from_ref(diagnostic), &sources);
                let colored = DiagnosticRenderer::new().with_color(true).render(std::slice::from_ref(diagnostic), &sources);
                color &= without_color(&colored) == without_color(&plain);
                line.push_str("{\"severity\":");
                string(&mut line, diagnostic.severity.as_str());
                line.push_str(",\"code\":");
                optional(&mut line, diagnostic.code.map(DiagnosticCode::name));
                line.push_str(",\"message\":");
                string(&mut line, &diagnostic.message);
                line.push_str(",\"span\":");
                match diagnostic.span {
                    Some(span) => {
                        let _ = write!(line, "[{},{}]", span.start(), span.end());
                    }
                    None => line.push_str("null"),
                }
                line.push_str(",\"labels\":[");
                for (index, label) in diagnostic.labels.iter().enumerate() {
                    if index > 0 {
                        line.push(',');
                    }
                    let _ = write!(line, "[{},{},{},", label.style == LabelStyle::Primary, label.span.start(), label.span.end());
                    optional(&mut line, label.message.as_deref());
                    line.push(']');
                }
                line.push_str("],\"notes\":[");
                for (index, note) in diagnostic.notes.iter().enumerate() {
                    if index > 0 {
                        line.push(',');
                    }
                    string(&mut line, note);
                }
                line.push_str("],\"hints\":[");
                for (index, hint) in diagnostic.fix_hints.iter().enumerate() {
                    if index > 0 {
                        line.push(',');
                    }
                    line.push('[');
                    string(&mut line, &hint.message);
                    line.push(',');
                    optional(&mut line, hint.replacement.as_deref());
                    line.push(']');
                }
                line.push_str("],\"machine\":[");
                for (index, label) in diagnostic.labels.iter().enumerate() {
                    if index > 0 {
                        line.push(',');
                    }
                    machine(&mut line, &sources, label.span);
                }
                line.push_str("],\"spanMachine\":");
                match diagnostic.span {
                    Some(span) => machine(&mut line, &sources, span),
                    None => line.push_str("null"),
                }
                line.push_str(",\"rendered\":");
                string(&mut line, &plain);
                line.push('}');
            }
            let _ = write!(line, "],\"color\":{color}}}");
            line
        }
    }

    mod corpus {
        use crate::diagnostic::DiagnosticCode;
        use crate::source::SourceId;
        use crate::syntax::grammar::grammar_tokens;
        use crate::syntax::lexer::Lexer;
        use crate::sema::check::Checker;
        use crate::syntax::arena::{ArenaStmtKind, StmtId};
        use crate::syntax::node::FormatSpecKind;
        use crate::syntax::parser::{
            FmtSpecSplit, LiteralValue, NumberValue, Parser, fmt_spec_records, literal_records,
            number_records,
        };
        use crate::syntax::token::{Keyword, TokenTag};
        use std::fmt::Write as _;
        use std::path::{Path, PathBuf};

        /// How many mutated windows of each repository file the corpus holds.
        pub const MUTATIONS: usize = 4;

        /// Text that the mutations insert: the bytes that start or end a
        /// lexer decision.
        const SNIPPETS: [&str; 55] = [
            "\"", "\"\"\"", "\\", "\\\n", " \\\n", " \\\r\n", "{", "}", "${", "$", "f\"", "fp\"",
            "rx\"", "r\"", "b\"", "p\"", "e\"", "g\"", "'", "$(", "(", ")", "[", "0o", "0o9", "1e", "1e+",
            "1.", ".5", "ms", "KiB", "\\x", "\\xZ", "\\xff", "\\u{", "\\u{110000}", "\\u{D800}",
            "\\u{1F600}", "#", "\n", "\r\n", "\r", "\t", "\u{e9}", "E>", "E>>", "|>", ".", "-", "and",
            "not in", "\\\"", "{{", "}}", "$?",
        ];

        /// Hand-written sources for the lexer decisions that the
        /// repository rarely or never makes.
        pub const EDGES: [&str; 108] = [
            "",
            "\"unterminated",
            "\"a\\",
            "\"\"\"a\nb",
            "b\"\\u{41}\"",
            "b\"\\xff\"",
            "\"\\xff\"",
            "\"\\xc3\\xa9\"",
            "\"\\u{}\"",
            "\"\\u{41\"",
            "\"\\u{0000000041}\"",
            "\"\\u{FFFFFFFFF}\"",
            "\"\\$\" b\"\\$\"",
            "\"a\\\r\nb\"",
            "\"${ \"}\" }\"",
            "\"${ # }\n }\"",
            "\"${\"",
            "\"${ \\x }\"",
            "f\"{ {a: 1}.a }\"",
            "f\"{x # c\n}\"",
            "f\"{\"",
            "f\"\\u{7b}\"",
            "fp\"{p\"a\"}\"",
            "fp\"",
            "e\"HOME\" r\"\\\" rx\"\\d\"",
            "'single' 'a\"b' '\n'",
            "$(a (b) c) $(a\n) $",
            "0o 0o8 0oz 0o7_ 1e 1E- 1.e3 1.5e3ms 1KBps 1KB 1KiBx 1min 2h3",
            "a\\\nb",
            "run /tmp/0o/0oscratch /tmp/0xwork /tmp/0bwork",
            "run a \\",
            "run a \\ b",
            "run a\t\\\r\nb",
            "\\",
            "x\ry",
            "\u{e9}t\u{e9} \u{1F600}",
            "E> E>> E>>> Ex",
            "$name $1 ${ $? $",
            "a-b-c a- -a",
            "x\n# c\n\n  |> f\n.y\n. 1\nand z\nnot in w\n- v",
            "\"\"\"\"\"\"\" \"\"\"a\"\"\"\"",
            "error FirstError = Invalid\nerror SecondError = Invalid\n\nInvalid check_failure(message: Str) -> FirstError {\n  .Invalid(message)\n\nprint check_failure(\"invalid input\").message",
            "error FirstError = Invalid\nerror SecondError = Invalid\n\nInvalid check_failure(message: Str) -> FirstError {\n  .Invalid(message)\n\nprint check_failure(\"invalid input\").message\n",
            "error FirstError = Invalid\nerror SecondError = Invalid\n\npure check_failure(message: Str) -> FirstError {\n  .Invalid(message)\n}\n\nprint check_failure(\"invalid input\").message\n",
            "echo {\n.Invalid(message)\n",
            "echo literal\n.Invalid(message)\n",
            "echo literal\n# comment\n\n.Invalid(message)\n",
            "pure check_failure(message: Str) -> FirstError {\n# comment\n\n.Invalid(message)\n}\n",
            "let value = f()\n  .name\n",
            "let value = f()\n# comment\n\n  .name\n",
            "let value = f().name\n",
            "f(1, 2)\n",
            "let value = f (1, 2)\n",
            "f (1, 2)\n",
            "f .\n",
            "let value = run.text echo x{\n  .name\n",
            "let value = (run.text echo x{\n  .name)\n",
            "let value = (run.text echo{\n  .name)\n",
            "let value = (run.text echo x{\n# comment\n\n  .name)\n",
            "let value = try run.text echo x{\n  .name\n",
            "let value = (try run.text echo x{\n  .name)\n",
            "let value = spawn run.text echo x{\n  .name\n",
            "let value = (spawn run.text echo x{\n  .name)\n",
            "let value = wait run.text echo x{\n  .name\n",
            "let value = (wait run.text echo x{\n  .name)\n",
            "let value = (run.text echo x{\n  .require(Str))\n",
            "let value = (run.text echo x{\n  .require(1))\n",
            "let value = try run.text echo x{\n  .require(1)\n",
            "let value = run.text echo x{\n  .require(1)\n",
            "let value = (run.text echo x{\n  .name(, 1))\n",
            "let value = ({a: 1}\n  .a)\n",
            "let value = (run.text echo x{\n .require())\n",
            "let value = (run.text echo x{\n .require_exact(1))\n",
            "let value = (run.text echo x{\n .require_stripped(1))\n",
            "let value = (wait run.text echo x{\n .name (1))\n",
            "let value = (wait run.text echo x{\n .name [0])\n",
            "let value = (wait run.text echo x{\n .name .field)\n",
            "let value = (wait run.text echo x{\n .name (\n 1))\n",
            "let value = (wait run.text echo x{\n .name(,1))\n",
            "let value = (wait run.text echo x{\n .name[)\n",
            "run --timeout=wait run.text echo x{\n  .name (\n  1\n) true\n",
            "run --timeout=wait run.text echo x{\n  .name (\n  1\n)\n",
            "run --timeout=wait run.text echo x{\n  .name (\n  printf ready\n)\n",
            "run --timeout=wait run.text echo x{\n  .name(\n  1\n) true\n",
            "run --timeout=wait run.text echo x{\n  .name (1) true\n",
            "run --timeout=wait run.text echo x{\n  .name ( # comment\n  1\n) true\n",
            "run --cpumax=wait run.text echo x{\n  .name (\n  1\n) true\n",
            "run --accept=wait run.text echo x{\n  .name (\n  1\n) true\n",
            "run --timeout=spawn (wait run.text echo x{\n .name (\n 1\n)) true\n",
            "- - ! try { } < x * - { | x |\n}? and ctx ( ) < ( ) and ( ) < y and value |> enumerate\n. type |> batch\n. c? { ; | value | } as pure ( ) -> value . a ? / { [ ( ) <= c ] : Thing for { } in c > ( ) } == env ( ( ) > c ) { ; | Thing , | } not in retry backoff 2m .. 5s within 1h { | a | } % with Thing = y\n{\n} / ctx items { enum y { items } } as Stream [ proc ( ) -> a ] [ proc ( ) -> items , proc ( ) -> a ] ? not in\n- ctx a > ( ) { | x\n| } * ! wait ! y as Stream [ pure ( ) -> items ] [ items ? ] ? & true not in [ ] and ( a or ( ) ) <=\n! - { Thing : a < ( ) for value in ( ) >= b } as pure ( ) -> Set [ c ] ? as proc ( ) -> proc ( ) [ ] -> a %\n{ } unless within c . items { ; | a | } . require_stripped ( ) % [ ] <=\nx? as Set [ a ? ] ?\n",
            "ctx a\n.c {}\n",
            "ctx a\n.c? {}\n",
            "ctx a # c\n.c? {}\n",
            "ctx a .c? {}\n",
            "ctx (a\n .c?) {}\n",
            "ctx a\n .c?\n",
            "let value = ctx a\n.c? {}\n",
            "let value = ctx a .c? {}\n",
            "- ctx a |> enumerate\n.c? {}\n",
            "ctx (a)\n .c {}\n",
            "ctx (a # comment\n .c) {}\n",
            "ctx a(\n b) {}\n",
            "let value = ctx a(\n b)\n {}\n",
            "ctx a\n {}\n",
            "ctx a # comment\n {}\n",
            "let value = ctx a\n {}\n",
            "ctx a\n + b {}\n",
            "ctx (a\n + b) {}\n",
        ];

        /// Hand-written sources for how the parser reads quoted literals:
        /// escapes, f-string chunks and their diagnostics, path and
        /// environment strings, and block layout.
        pub const LITERAL_EDGES: [&str; 32] = [
            r#"f"${x}" f"${{x}}" f"$5 ${" f"a $name b""#,
            "f\"{}\" f\"{  }\" f\"{\u{3000}}\" f\"{\t}\" f\"{ x }\"",
            r#"p"${x}" p"$x" p"\${x}" p"a${" fp"{x}/y""#,
            r#"b"\u{41}" b"\u" b"\q" b"\x4" b"\xff\x00" b"a\$""#,
            r#""\x80" "\xc3" "\xc3\xa9" "a\x80b\x81""#,
            "x = \"\"\"\n  a\n   b\n\n  \"\"\"",
            "\"\"\"\r\n\t a\r\n\t \r\n\t \"\"\"",
            "\"\"\"\n  a\n b\n  \"\"\"",
            "\"\"\"\n a\n \"\"\" x",
            "r\"\"\"\n  \\n\n  \"\"\"",
            "f\"\"\"\n  {a +\nb}\n  c\n  \"\"\"",
            "f\"\"\"\n  {{a}}\n  {b} c\n  \"\"\"",
            "f\"\"\"\n{x}\n  y\n  \"\"\"",
            "\"\"\"\n    a\n  \n \n    \"\"\"",
            "\"\"\"\n\u{a0} a\n \"\"\"",
            "\"\"\"\na\"\"\"",
            "\"\"\"\n  a\n  \"\"\"  # c",
            "fp\"\"\"\n  a\n  \"\"\"",
            "b\"\"\"\n  a\n  \"\"\"",
            r#"e"A B" e"""HOME""" e"1x" e"{x}" e"" e"_a1""#,
            r#"f"a}b" f"{{" f"}}" f"{x # c}" f"{{}}" f"}""#,
            "f\"{a\nb}\" f\"\"\"{a\nb}\"\"\" f\"{a\r\nb}\"",
            r#""\u{1F600}" "\u{D800}" "\u{110000}" "\u{}" "\u{zz}" "\u" "\é" "\u{41""#,
            r#"rx"\d{2}" g"*.{a,b}" g"\*" r"\n""#,
            r#"f"{f"{x}"}" f"{"}"}" f"{m["k"]}" f"{ {a: 1}.a }""#,
            r#"f"\{x}" f"\u{7b}x\u{7d}" f"\\{x}""#,
            r#"p"$" p"\$x" p"\\${x}" p"${a}${b}""#,
            "\"a\\\nb\" \"a\\\r\nb\"",
            r#"f"x{y:>4}z" fp"{a}{b}" f"{a}{b}""#,
            r#""\t\0\r\n\"\\\$" b"\t\0\r\n\"\\""#,
            "f\"\"\"\n  a {x} b\n   {y}\n  \"\"\"",
            "\"\"\"\n\t\ta\n\t  b\n\t\"\"\"",
        ];

        /// Hand-written sources for what number, duration and size
        /// literals stand for: each bound of each range, malformed tokens,
        /// and floats that round, overflow and underflow.
        pub const NUMBER_EDGES: [&str; 9] = [
            "0 1 42 007 9223372036854775807 9223372036854775808 99999999999999999999999",
            "0o0 0o7 0o777 0o777777777777777777777 0o1000000000000000000000 0o 0o8 0o7_ 0o7KiB 0o17ms 0o00000000000000000000000001",
            "1KiB 1MiB 1GiB 1KB 1MB 1GB 0KiB 0007KB 8589934591GiB 8589934592GiB 9223372036854775KB 9223372036854776KB",
            "99999999999999999999KB 1KBps 1KiBx 4kib 1KiB_ 1GB2 9007199254740993MiB",
            "0ms 1ms 1s 1m 1h 007s 18446744073709551615ms 18446744073709551616ms 18446744073709551s 18446744073709552s",
            "307445734561825m 307445734561826m 5124095576030h 5124095576031h 1min 10ms5 99999999999999999999h",
            "1.0 0.1 1e3 1E+2 1e-2 1.5e3 1e400 5e-324 2e-324 0.0 0e999 1e 1e+ 1.e3 00.5 1.5e3ms",
            "123456789012345678901234567890.5 2.2250738585072014e-308 1.7976931348623157e308 1.7976931348623159e308 9007199254740993.0",
            "x.0 a[1] -5 1..3 1..=3 f(1, 2.5, 3s, 4KiB) 0.30000000000000004 4.9406564584124654e-324",
        ];

        /// Hand-written sources for the width spec of an f-string part.
        pub const FMT_SPEC_EDGES: [&str; 13] = [
            r#"f"{x:>4} {x:<4} {x:04} {x:>0004} {x:>1} {x:<007} {x:0001}""#,
            r#"f"{run.text printf %s /tmp/0oscratch ?}" f"{(run.text printf %s /tmp/0oscratch ?):>12}"#,
            r#"f"{x:>0} {x:00} {x:0} {x:} {x: >4} {x:>4 } {x:^4} {x:>+4} {x:4}""#,
            r#"f"{x:>18446744073709551615} {x:>18446744073709551616} {x:099999999999999999999}""#,
            r#"f"{x::4}" f"{x:>4:5}" f"{x:>4x}" f"{x:0o7}" f"{x:1e3}" f"{x:>-1}""#,
            r#"f"{a.b(c: 1):>3} {m["k"]:<2} {[1, 2]:>9} { {a: 1}.a :>3} {f"{y:>2}":>5}""#,
            r#"f"{x y:>3} {x,:>3} {x ?? 1:>3} {(x):>3} {x[1..2]:<3}""#,
            "f\"\"\"\n  {x\n  :>3}\n  {y:\n<2}\n  \"\"\"",
            r#"fp"{x:>3}/{y}" fp"{x:0}""#,
            "f\"{x:>3\u{3000}}\" f\"{x:>\u{663}}\" f\"{x:\u{3000}>3}\" f\"{x:>3\t}\"",
            r#"f"{if a { b } else { c }:>4}" f"{match x { _ => 1 }:<2}""#,
            r#"f"{x:>4}{y}" f"{x}{y:<1}" f"{{x:>4}}" f"{x:{y}}""#,
            r#"f"{x:>4 # c}" f"{"a:b":>4}" f"{x as Int:>4}" f"{-x:03}""#,
        ];

        /// Hand-written sources for documentation blocks: where a block
        /// starts, which lines join it, what may stand between a block and
        /// its declaration, and line ends.
        pub const DOC_EDGES: [&str; 27] = [
            "##! m\n## d\nexport let x = 1\n",
            "## d\nexport let x = 1\n",
            "#!/usr/bin/env xsh\n##! m\n## d\nexport let x = 1\n",
            "\n \t\n##! m\n\n## d\nexport let x = 1\n",
            "\u{3000}\n\u{a0}##! m\n## d\nexport let x = 1\n",
            "  ##! m\n  ##! n\n## d\n  export let x = 1\n",
            "##! a\n\n##! b\n## d\nexport let x = 1\n",
            "##! a\n## d\n\nexport let x = 1\n",
            "##! a\n## d\n# note\n  \t# n2\n  export let x = 1\n",
            "##! a\n## d\n### x\nexport let x = 1\n",
            "##! a\n## d\n## e\n#\n##\nexport let x = 1\n",
            "##! a\n## d\nlet y = 1\n## e\nexport let x = 1\n",
            "##! a\n## d\ncli main() {}\n",
            "##! a\n## d\ncli main() {}\n## e\nexport let x = 1\n## f\n",
            "##! a\r\n##! b\r\n## d\r\n\r\nexport let x = 1\r\n## e\r\nexport let y = 2",
            "x = 1 ## not a doc\n##! a\n## d\nexport let x = 1\n",
            "let z = 1\n##! a\n## d\nexport let x = 1\n",
            "##! a\nlet z = 1\n##! b\n## d\nexport let x = 1\n",
            "## d\n##! a\n## e\nexport let x = 1\n",
            "##! a\n## d\nexport let x = 1; export let y = 2\n",
            "##! a\n## d\n\t\r\nexport let x = 1\n",
            "##! a\n## d\rexport let x = 1\n",
            "##! a\n## d\r\r\nexport let x = 1\n",
            "##!",
            "##! a\n##",
            "##! a\n## d\n# c ## x\n#! y\nexport let x = 1\n## trailing",
            "##! a\n## d\nexport let x = \"\"\"\n## inside\n\"\"\"\n## e\nexport let y = 2\n",
        ];

        /// A xorshift generator, so the corpus is the same on every run.
        pub struct Random(pub u64);

        impl Random {
            fn below(&mut self, bound: usize) -> usize {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 % bound.max(1) as u64) as usize
            }
        }

        fn boundary(text: &str, random: &mut Random) -> usize {
            let mut at = random.below(text.len() + 1);
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            at
        }

        /// A window of up to 512 bytes of `source` with one to three edits:
        /// a snippet inserted, a few characters deleted, or a few repeated.
        pub fn mutate(source: &str, random: &mut Random) -> String {
            let start = boundary(source, random);
            let mut end = (start + 512).min(source.len());
            while !source.is_char_boundary(end) {
                end -= 1;
            }
            let mut text = source[start..end].to_owned();
            for _ in 0..=random.below(3) {
                let at = boundary(&text, random);
                let width = text[at..].chars().take(random.below(8) + 1).map(char::len_utf8).sum::<usize>();
                match random.below(3) {
                    0 => text.insert_str(at, SNIPPETS[random.below(SNIPPETS.len())]),
                    1 => text.replace_range(at..at + width, ""),
                    _ => {
                        let repeated = text[at..at + width].to_owned();
                        text.insert_str(at, &repeated);
                    }
                }
            }
            text
        }

        pub fn xsh_files(directory: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(directory).expect("read corpus directory") {
                let entry = entry.expect("read corpus entry");
                let path = entry.path();
                if entry.file_type().expect("corpus entry type").is_dir() {
                    if !matches!(entry.file_name().to_str(), Some("target" | ".git" | ".claude" | ".work")) {
                        xsh_files(&path, out);
                    }
                } else if path.extension().is_some_and(|extension| extension == "xsh") {
                    out.push(path);
                }
            }
        }

        pub fn string(out: &mut String, text: &str) {
            out.push('"');
            for c in text.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    c if (c as u32) < 0x20 => {
                        let _ = write!(out, "\\u{:04x}", c as u32);
                    }
                    c => out.push(c),
                }
            }
            out.push('"');
        }

        fn tag_index(tag: TokenTag) -> usize {
            TokenTag::ALL.iter().position(|candidate| *candidate == tag).expect("listed tag")
        }

        fn keyword_index(keyword: Option<Keyword>) -> i64 {
            keyword.map_or(-1, |keyword| {
                Keyword::ALL.iter().position(|candidate| *candidate == keyword).expect("listed keyword") as i64
            })
        }

        /// One corpus line: the source and what the Rust lexer gives for it.
        pub fn line(name: &str, source: &str) -> String {
            let lexed = Lexer::new(SourceId::new(0), source).lex_compact();
            let table = &lexed.token_table;
            let refused = lexed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::ParseNestingDepth));
            let mut line = String::from("{\"name\":");
            string(&mut line, name);
            line.push_str(",\"source\":");
            string(&mut line, source);
            let _ = write!(line, ",\"refused\":{refused},\"tokens\":[");
            for (index, end) in lexed.token_ends.iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                let _ = write!(
                    line,
                    "[{},{},{},{end}]",
                    tag_index(table.tag_at(index).expect("token tag")),
                    keyword_index(table.keyword_at(index)),
                    table.start_at(index).expect("token start"),
                );
            }
            line.push_str("],\"continuations\":[");
            let continuations = table.line_continuations().iter().map(u32::to_string).collect::<Vec<_>>();
            line.push_str(&continuations.join(","));
            line.push_str("],\"diagnostics\":[");
            for (index, diagnostic) in lexed.diagnostics.iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                let code = diagnostic.code.map_or("", DiagnosticCode::name);
                let span = diagnostic.labels.first().map_or(0..0, |label| label.span.range());
                let _ = write!(line, "[\"{code}\",{},{}]", span.start, span.end);
            }
            line.push_str("],\"grammar\":");
            if crate::syntax::grammar::grammar_lex_diagnostics_allow_parse(&lexed.diagnostics) {
                line.push('[');
                for (index, token) in grammar_tokens(source, table).iter().enumerate() {
                    if index > 0 {
                        line.push(',');
                    }
                    let _ = write!(line, "[{},{},", tag_index(token.tag), keyword_index(token.keyword));
                    string(&mut line, token.text);
                    let _ = write!(line, ",{},{},{}]", token.glued, token.next_glued, token.next_line_break);
                }
                line.push(']');
            } else {
                line.push_str("null");
            }
            line.push_str(",\"literals\":[");
            for (index, record) in literal_records(source).into_iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                let _ = write!(line, "[{},", record.start);
                match record.value {
                    None => line.push_str("null"),
                    Some(LiteralValue::Text(text)) => {
                        line.push_str("[\"text\",");
                        string(&mut line, &text);
                        line.push(']');
                    }
                    Some(LiteralValue::Name(name)) => {
                        line.push_str("[\"name\",");
                        string(&mut line, &name);
                        line.push(']');
                    }
                    Some(LiteralValue::Bytes(bytes)) => {
                        let bytes = bytes.iter().map(u8::to_string).collect::<Vec<_>>();
                        let _ = write!(line, "[\"bytes\",[{}]]", bytes.join(","));
                    }
                    Some(LiteralValue::Parts(parts)) => {
                        line.push_str("[\"parts\",[");
                        for (index, part) in parts.into_iter().enumerate() {
                            if index > 0 {
                                line.push(',');
                            }
                            match part {
                                Ok(text) => string(&mut line, &text),
                                Err(range) => {
                                    let _ = write!(line, "[{},{}]", range.start, range.end);
                                }
                            }
                        }
                        line.push_str("]]");
                    }
                }
                line.push_str(",[");
                for (index, (code, span)) in record.diagnostics.iter().enumerate() {
                    if index > 0 {
                        line.push(',');
                    }
                    let _ = write!(line, "[\"{code}\",{},{}]", span.start, span.end);
                }
                line.push_str("]]");
            }
            line.push_str("],\"numbers\":[");
            for (index, record) in number_records(source).into_iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                let (kind, value) = match record.value {
                    NumberValue::Int(value) => ("int", value.map(i128::from)),
                    NumberValue::Size(value) => ("size", value.map(i128::from)),
                    NumberValue::Float(bits) => ("float", bits.map(i128::from)),
                    NumberValue::Duration(millis) => ("duration", millis.map(i128::from)),
                };
                let value = value.map_or_else(|| "null".to_owned(), |value| value.to_string());
                let _ = write!(line, "[{},\"{kind}\",{value}]", record.start);
            }
            line.push_str("],\"specs\":[");
            for (index, record) in fmt_spec_records(source).into_iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                let _ = write!(line, "[{},", record.start);
                match record.split {
                    FmtSpecSplit::Unread => line.push_str("\"unread\""),
                    FmtSpecSplit::End => line.push_str("\"end\""),
                    FmtSpecSplit::Trailing => line.push_str("\"trailing\""),
                    FmtSpecSplit::Spec { colon, spec } => {
                        let _ = write!(line, "[\"spec\",{colon},");
                        match spec {
                            None => line.push_str("null"),
                            Some(spec) => {
                                let kind = match spec.kind {
                                    FormatSpecKind::RightAlign => "right",
                                    FormatSpecKind::LeftAlign => "left",
                                    FormatSpecKind::ZeroPad => "zero",
                                };
                                let _ = write!(line, "[\"{kind}\",{}]", spec.width);
                            }
                        }
                        line.push(']');
                    }
                }
                line.push(']');
            }
            line.push_str("],\"docs\":");
            // A source the parser panics on (an f-string width near
            // `usize::MAX` overflows the AST arena) has no documentation
            // record; the Lean checker counts it as unparsed.
            let parsed = (!refused)
                .then(|| {
                    std::panic::catch_unwind(|| {
                        let mut out = String::new();
                        docs(&mut out, source);
                        out
                    })
                    .ok()
                })
                .flatten();
            line.push_str(parsed.as_deref().unwrap_or("null"));
            line.push('}');
            line
        }

        fn span_pair(out: &mut String, span: crate::source::Span) {
            let _ = write!(out, "[{},{}]", span.start(), span.end());
        }

        fn indexed_spans(out: &mut String, statements: &[StmtId], spans: &[(StmtId, crate::source::Span)]) {
            out.push('[');
            for (index, (statement, span)) in spans.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let position = statements.iter().position(|candidate| candidate == statement).expect("a top-level statement");
                let _ = write!(out, "[{position},{},{}]", span.start(), span.end());
            }
            out.push(']');
        }

        fn span_list(out: &mut String, spans: &[crate::source::Span]) {
            out.push('[');
            for (index, span) in spans.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                span_pair(out, *span);
            }
            out.push(']');
        }

        /// The parser's top-level statements, the documentation it attaches
        /// to them and the diagnostics of checking the source as a module.
        fn docs(out: &mut String, source: &str) {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            let program = &parsed.arena;
            let statements = program.statement_ids().collect::<Vec<_>>();
            out.push_str("{\"statements\":[");
            for (index, statement) in statements.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let statement = program.arena.stmt(*statement);
                let kind = match statement.kind {
                    ArenaStmtKind::Export(_) => 0,
                    ArenaStmtKind::CliMain(_) => 1,
                    _ => 2,
                };
                let _ = write!(out, "[{kind},{},{}]", statement.span.start(), statement.span.end());
            }
            out.push_str("],\"module\":");
            match program.docs.module {
                Some(span) => span_pair(out, span),
                None => out.push_str("null"),
            }
            out.push_str(",\"exports\":");
            indexed_spans(out, &statements, &program.docs.exports);
            out.push_str(",\"cli\":");
            indexed_spans(out, &statements, &program.docs.cli_entries);
            out.push_str(",\"orphaned\":");
            span_list(out, &program.docs.orphaned);
            out.push_str(",\"duplicates\":");
            span_list(out, &program.docs.duplicate_modules);
            out.push_str(",\"diagnostics\":[");
            let diagnostics = Checker::check_public_module_docs_for(program, program.statements);
            for (index, diagnostic) in diagnostics.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let code = diagnostic.code.map_or("", DiagnosticCode::name);
                let span = diagnostic.labels.first().map_or(0..0, |label| label.span.range());
                let _ = write!(out, "[\"{code}\",{},{}]", span.start, span.end);
            }
            out.push_str("]}");
        }
    }
}

#[cfg(test)]
mod names_and_paths;
