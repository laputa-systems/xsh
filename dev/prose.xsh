##! Prose guard. Nothing in XSH is defined in prose: a rule lives in Lean
##! (`formal/Xsh/`) or in code with a test that ties it to the implementation
##! (`formal/SPEC-PLAN.md`). This check keeps new normative prose out. It fails when
##! - a markdown file under `docs/`, directly in `formal/` or at the repository root
##!   is not in `policy`, or a file in `policy` no longer exists;
##! - a normative document on its way out (`leaving`) has more lines than its ceiling;
##! - a prose page states a rule: an RFC 2119 keyword in capitals outside code, a
##!   `::=` production, or a fence in a grammar notation.
##! The escape hatch is here, not in the documents: add a page to `pages` or an
##! `Exception` with its reason, in review. `leaving` only shrinks, to zero: delete
##! an entry with its document, and lower a ceiling whenever convenient.

## A rejected document set, one problem per line.
export error ProseError = Rejected

## A normative document on its way out of prose, with the most lines it may have.
export type Leaving = {path: Str, ceiling: Int}

## A line of a prose page that may keep rule language, and why.
export type Exception = {path: Str, text: Str, reason: Str}

## Which markdown files may exist and how each is checked.
export type Policy = {pages: List[Str], records: List[Str], leaving: List[Leaving], exceptions: List[Exception]}

## The repository's policy. `pages` define nothing: rationale, teaching, plans,
## records and proof documentation. `records` are directories of dated records
## (RFCs, reviews, measurements, design studies) that take new files.
export const policy = Policy(
  pages: [
    "AGENTS.md",
    "README.md",
    "SUPPORT.md",
    "TODO.md",
    "xsh-lean.md",
    "formal/IMPL.md",
    "formal/README.md",
    "formal/SPEC-PLAN.md",
    "docs/ARCHITECTURE.md",
    "docs/DESIGN.md",
    "docs/demos.md",
    "docs/DEVELOPMENT.md",
    "docs/fleet-surface-audit.md",
    "docs/forge-adoption.md",
    "docs/PERFORMANCE-INFERENCE.md",
    "docs/RELENG.md",
    "docs/SHOWCASE.md",
    "docs/SYNTAX-AUDIT.md",
    "docs/TESTING.md",
    "docs/agent-context.md",
    "docs/bun-product-dec04.md",
    "docs/charter.md",
    "docs/getting-started.md",
    "docs/performance-guide.md",
    "docs/python-porting-cases.md",
    "docs/python-porting-guide.md",
    "docs/roadmap.md",
    "docs/stack.md",
    "docs/rust-porting-guide.md",
    "docs/shell-porting-guide.md",
    "docs/typescript-porting-guide.md",
    "docs/user-tour.md",
    "docs/templates/agent-context.md",
    "docs/templates/getting-started.md",
    "docs/templates/python-porting-cases.md",
    "docs/templates/python-porting-guide.md",
    "docs/templates/rust-porting-guide.md",
    "docs/templates/shell-porting-guide.md",
    "docs/templates/typescript-porting-guide.md",
    "docs/templates/user-tour.md",
  ],
  records: ["docs/design/", "docs/measurements/", "docs/reviews/", "docs/rfc/"],
  leaving: [
    Leaving(path: "docs/SPEC.md", ceiling: 7681),
    Leaving(path: "docs/templates/SPEC.md", ceiling: 6736),
    Leaving(path: "docs/SPEC-INTERACTIVE.md", ceiling: 513),
    Leaving(path: "docs/XSHT-FMT.md", ceiling: 70),
    Leaving(path: "docs/ssh.md", ceiling: 352),
  ],
  exceptions: [],
)

const rule_word = rx"\b(MUST|SHALL|REQUIRED)\b"

const inline_code = rx"`[^`]*`"

const fence_open = rx"^ *(```|~~~) *([A-Za-z0-9_-]*)"

const grammar_fences = ["abnf", "antlr", "bnf", "ebnf", "grammar", "lalrpop", "peg", "pest"]

# The markdown files the guard covers, relative to `root`.
proc markdown_files(root: Path) [fs, error] -> Result[List[Str]] {
  let docs = fp"{root}/docs"
  var found = [
    f"docs/{entry.path.relative_to(docs)}"
    for entry in fs.walk(docs, stat: false)?
    if entry.kind == "file" and entry.name.ends_with(".md")
  ]
  found += [f"formal/{entry.name}" for entry in fs.children(fp"{root}/formal")? if entry.kind == "file" and entry.name.ends_with(".md")]
  found += [entry.name for entry in fs.children(root)? if entry.kind == "file" and entry.name.ends_with(".md")]
  found |> sort()
}

# Rule language in one prose page, as `PATH:LINE: problem`.
pure rule_lines(rel: Str, text: Str, exceptions: List[Exception]) -> List[Str] {
  var fenced = false
  var number = 0
  let found: List[Str] = collect {
    for line in text.lines() {
      number += 1
      continue when exceptions |> any { .path == rel and .text in line }
      yield f"{rel}:{number}: grammar production; define it in formal/Xsh/Syntax/Grammar" when "::=" in line
      let opened = fence_open.captures(line)
      if ! opened.is_empty() {
        yield f"{rel}:{number}: grammar fence; define it in formal/Xsh/Syntax/Grammar" when ! fenced and opened[2].lower() in grammar_fences
        fenced = ! fenced
        continue
      }
      yield f"{rel}:{number}: normative keyword; state the rule in Lean or in code with a test" when ! fenced and rule_word.matches(inline_code.replace(line, with: ""))
    }
  }
  found
}

## Every problem with the markdown under `root`, sorted by file.
export proc problems(root: Path, rules: Policy) [fs, error] -> Result[List[Str], Error] {
  let leaving_paths = [doc.path for doc in rules.leaving]
  let files = markdown_files(root)?
  let found: List[Str] = collect {
    for rel in files {
      if rel in leaving_paths {
        let count = fp"{root}/{rel}".read_lines()?.len()
        for doc in rules.leaving {
          yield f"{rel}: {count} lines, ceiling {doc.ceiling}; normative prose only shrinks: move the rule to Lean or code" when doc.path == rel and count > doc.ceiling
        }
      } else if rel in rules.pages or (rules.records |> any { rel.starts_with(.) }) {
        for problem in rule_lines(rel, fp"{root}/{rel}".read_text()?, rules.exceptions) {
          yield problem
        }
      } else {
        yield f"{rel}: not in the prose allowlist (dev/prose.xsh); define rules in Lean or code, and add a page that defines nothing to the list in review"
      }
    }
    for rel in [@rules.pages, @leaving_paths] {
      yield f"{rel}: listed in dev/prose.xsh but missing; delete its entry" when rel not in files
    }
  }
  found
}

## Fails with every problem `problems` finds under `root` with the repository's policy.
export proc check(root: Path) [fs, error] -> Result[Unit, Error] {
  let found = problems(root, policy)?
  guard found.is_empty() else {
    return Err(ProseError.Rejected(f"prose guard:\n{found.join("\n")}"))
  }
}
