if args.len() != 0 {
  eprint "usage: main.xsh takes no arguments"
  exit 2
}

let journal = p"/work/journal.log"
let text = journal.read_text()?
let dropped_tail = !text.is_empty() and !text.ends_with("\n")
# Make the final split field nonempty; it is never a complete record.
let lines = (text + "x").split("\n")
var state: Map[Str] = {}

for i in range(lines.len() - 1) {
  let fields = lines[i].split("\t")
  if fields.len() < 2 {
    eprint f"malformed journal record at line {i + 1}"
    exit 4
  }

  let op = fields[0]
  let key = fields[1]
  if !key.is_empty() and op == "S" and fields.len() >= 3 {
    state[key] = fields[2..].join("\t")
  } else if !key.is_empty() and op == "D" and fields.len() == 2 {
    state = state.remove(key)
  } else {
    eprint f"malformed journal record at line {i + 1}"
    exit 4
  }
}

var records: List[Str] = []
for {key, value} in state {
  records += [f"S\t{key}\t{value}\n"]
}
journal.write_atomic(records.join(""))?
print (json.encode({live: state.len(), dropped_tail: dropped_tail})?)
