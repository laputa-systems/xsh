type Entry = {level: Int, text: Str}

const START = "<!-- toc:start -->"
const END = "<!-- toc:end -->"
const FENCE = "```"

pure slug_of(text: Str) -> Str {
  rx"[^a-z0-9 -]".replace(text.lower(), with: "").replace(" ", with: "-")
}

pure heading(line: Str) -> Entry? {
  if line.starts_with("### ") {
    return Entry(level: 3, text: line.byte_slice(4, line.byte_len() - 4).trim())
  }

  if line.starts_with("## ") {
    return Entry(level: 2, text: line.byte_slice(3, line.byte_len() - 3).trim())
  }

  null
}

let file = p"/work/doc.md"
let lines = file.read_text()?.lines()
let starts = [i for i in range(lines.len()) if lines[i] == START]
let ends = [i for i in range(lines.len()) if lines[i] == END]
if starts.len() != 1 or ends.len() != 1 or starts[0] > ends[0] {
  eprint "doc.md needs exactly one start marker line and, after it, one end marker line"
  exit 2
}

let first = starts[0]
let last = ends[0]
var fenced = false
var seen: Map[Int] = {}
var toc: List[Str] = []
for i in range(lines.len()) {
  if i > first and i < last {
    continue
  }

  let line = lines[i]
  if line.starts_with(FENCE) {
    fenced = ! fenced
    continue
  }

  if fenced {
    continue
  }

  let found = heading(line)
  if found == null or found.text.is_empty() {
    continue
  }

  let slug = slug_of(found.text)
  if slug.is_empty() {
    continue
  }

  let count = seen.get(slug) ?? 0
  seen[slug] = count + 1
  let unique = if count == 0 { slug } else { f"{slug}-{count}" }
  let indent = if found.level == 3 { "  " } else { "" }
  toc += [f"{indent}- [{found.text}](#{unique})"]
}

let updated = lines[..first + 1] + toc + lines[last..]
file.write_atomic(updated.join("\n") + "\n")
print f"entries={toc.len()}"
