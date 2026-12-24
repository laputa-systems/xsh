type Commit = {kind: Str, scope: Str?, breaking: Bool, text: Str}
const scoped_bang_rx = rx"^([a-z]+)\(([A-Za-z0-9_./-]+)\)!: (.+)$"
const scoped_rx = rx"^([a-z]+)\(([A-Za-z0-9_./-]+)\): (.+)$"
const plain_bang_rx = rx"^([a-z]+)!: (.+)$"
const plain_rx = rx"^([a-z]+): (.+)$"
const kinds = ["feat", "fix", "perf", "docs", "refactor", "chore", "test", "build", "ci", "style", "revert"]
const section_order = ["Breaking Changes", "Features", "Fixes", "Performance", "Documentation", "Other"]
pure accept(kind: Str, scope: Str?, breaking: Bool, text: Str) -> Commit? {
  if kind in kinds {
    Commit(kind: kind, scope: scope, breaking: breaking, text: text)
  } else {
    null
  }
}
pure parse_commit(text: Str) -> Commit? {
  let a = scoped_bang_rx.captures(text)
  if a.len() == 4 {
    return accept(a[1], a[2], true, a[3])
  }
  let b = scoped_rx.captures(text)
  if b.len() == 4 {
    return accept(b[1], b[2], false, b[3])
  }
  let c = plain_bang_rx.captures(text)
  if c.len() == 3 {
    return accept(c[1], null, true, c[2])
  }
  let d = plain_rx.captures(text)
  if d.len() == 3 {
    return accept(d[1], null, false, d[2])
  }
  null
}
pure section_of(commit: Commit) -> Str {
  if commit.breaking {
    return "Breaking Changes"
  }
  match commit.kind {
    "feat" => "Features"
    "fix" => "Fixes"
    "perf" => "Performance"
    "docs" => "Documentation"
    else => "Other"
  }
}
if ! args.is_empty() {
  eprint "usage: changelog"
  exit 2
}
var parsed: List[Commit] = []
var bad: List[Str] = []
for raw in p"/work/commits.txt".read_text()?.split("\n") {
  let subject = raw.trim()
  if subject.is_empty() {
    continue
  }
  let found = parse_commit(subject)
  if found != null {
    parsed += [found]
  } else {
    bad += [subject]
  }
}
var blocks: List[Str] = []
for section in section_order {
  var lines: List[Str] = []
  for commit in parsed {
    if section_of(commit) == section {
      let scope = commit.scope ?? ""
      if scope.is_empty() {
        lines += [f"- {commit.text}"]
      } else {
        lines += [f"- [{scope}] {commit.text}"]
      }
    }
  }
  if ! lines.is_empty() {
    blocks += [f"### {section}\n" + lines.join("\n")]
  }
}
if ! blocks.is_empty() {
  print (blocks.join("\n\n"))
}
if parsed.is_empty() and bad.is_empty() {
  exit 4
}
for subject in bad {
  eprint f"unparsed: {subject}"
}
if ! bad.is_empty() {
  exit 4
}
