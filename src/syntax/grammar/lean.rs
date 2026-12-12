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
        LOOKAHEAD_MODULE, PRODUCTIONS_MODULE, TOKENS_MODULE, normalized, productions_terms, tokens_module,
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
                "src/syntax/grammar/productions.rs or operators.rs differs from {PRODUCTIONS_MODULE}; after `lake build Xsh.Syntax.Grammar.Productions`, run `lean --run formal/scripts/ExportGrammar.lean`. Keep the definition in the constructor form it uses.\nRust: {rust}\nLean: {lean}"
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
}
