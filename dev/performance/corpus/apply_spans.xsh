##! Applies selected annotation edits of the practical corpus to reduced copies
##! of its sources. Run it from anywhere:
##!
##!     xsh dev/performance/corpus/apply_spans.xsh -- INVENTORY SITE_IDS XSH_REVISION LAPUTA_REVISION XSH_ROOT LAPUTA_ROOT
##!
##! SITE_IDS is a comma-separated list of inventory ids or exact
##! `project|path|kind|line|owner` selectors. Each selected site must be a
##! private local, pure or proc-parameter type annotation of the four practical
##! files, pinned at the given revisions, and its bytes must still match the
##! inventory. The edits are written in place below the two reduced roots, which
##! must be separate directories below this checkout's `.work/tmp`. A refused
##! request exits 1 with its reason on standard error and a refused command line
##! exits 2; nothing is printed on success.

use pycompat

const COMMAND = pycompat.CommandLine(
  program: "apply_spans.xsh",
  usage: "usage: apply_spans.xsh [-h]\n                       inventory site_ids xsh_revision laputa_revision\n                       xsh_root laputa_root",
  help: "usage: apply_spans.xsh [-h]\n                       inventory site_ids xsh_revision laputa_revision\n                       xsh_root laputa_root\n\npositional arguments:\n  inventory\n  site_ids         comma-separated inventory ids or exact\n                   project|path|kind|line|owner selectors\n  xsh_revision\n  laputa_revision\n  xsh_root\n  laputa_root\n\noptions:\n  -h, --help       show this help message and exit",
  positionals: ["inventory", "site_ids", "xsh_revision", "laputa_revision", "xsh_root", "laputa_root"],
  flags: [],
  required: [],
)

const REQUIRED_COLUMNS = [
  "site",
  "project",
  "source_commit",
  "path",
  "kind",
  "declaration_kind",
  "visibility",
  "initializer",
  "line",
  "owner",
  "edit_start",
  "edit_end",
  "edit",
]

const DECIMAL = rx"^[0-9]+$"

# One edit of a file: its byte span and the inventory site that owns it.
type Edit = {start: Int, end: Int, site: Str}

# The files of the practical corpus that a project allows.
pure allowed_paths(project: Str) -> List[Str] {
  match project {
    "xsh" => ["core/wc.xsh", "core/sort.xsh", "core/awk.xsh"]
    "laputa" => ["pm/generation.xsh"]
    else => []
  }
}

# The text that an inventory field holds after the escapes \\, \t, \r and \n.
pure unescape(value: Str) -> Result[Str, Error] {
  return Ok(value) when "\\" not in value
  var output = ""
  var escaped = false
  for character in value {
    guard escaped else {
      if character == "\\" { escaped = true } else { output += character }
      continue
    }

    escaped = false
    if character == "\\" {
      output += "\\"
    } else if character == "t" {
      output += "\t"
    } else if character == "r" {
      output += "\r"
    } else if character == "n" {
      output += "\n"
    } else {
      fail "inventory contains an invalid escaped field"
    }
  }

  fail "inventory contains an invalid escaped field" when escaped
  Ok(output)
}

# The integer in the inventory field `name` of `row`.
pure number(row: Map[Str], name: Str) -> Result[Int, Error] {
  let text = row.get(name)?
  if let Ok(value) = text.trim().parse_int() {
    Ok(value)
  } else {
    fail f"invalid literal for int() with base 10: {pycompat.repr(text)}"
  }
}

# The ids of the sites that `value` selects, as ids or exact selectors.
pure select_sites(value: Str, rows: List[Map[Str]]) -> Result[List[Int], Error] {
  let selected = collect {
    for selector in value.split(",") {
      if DECIMAL.matches(selector) {
        yield selector as Int
        continue
      }

      let fields = selector.split("|", maxsplit: 4)
      fail "site selectors must be ids or project|path|kind|line|owner" when fields.len() != 5
      var matches = [
        number(row, "site")?
        for row in rows
        if row.get("project")? == fields[0] and row.get("path")? == fields[1] and row.get("kind")? == fields[2]
          and row.get("line")? == fields[3] and unescape(row.get("owner")?)? == fields[4]
      ]
      fail f"site selector matched {matches.len()} rows: {selector}" when matches.len() != 1
      yield @matches
    }
  }

  fail "select at least one unique inventory site" when selected.is_empty() or selected.len() != (selected
    |> unique-by { |id| id }).len()
  Ok(selected)
}

# Refuses a site that is not a private local, pure or proc-parameter type
# annotation of the practical corpus at the pinned revision.
pure check_site(row: Map[Str], id: Int, roots: Map[Path], revisions: Map[Str]) -> Result[Unit, Error] {
  let project = row.get("project")?
  let kind = row.get("kind")?
  let declaration = row.get("declaration_kind")?
  fail f"site {id} is outside the four-file practical corpus" when project not in roots.keys() or row.get("path")? not in allowed_paths(
    project,
  )
  fail f"site {id} has a different pinned source revision" when row.get("source_commit")? != (revisions.get(project) ?? "")
  fail f"site {id} is not a private local or function type annotation" when row.get("visibility")? != "private" or kind not in [
    "local",
    "parameter",
    "return",
  ]
  let proc_parameter = declaration == "proc" and kind == "parameter"
  fail f"site {id} is not a private local, pure, or proc-parameter type annotation" when declaration not in [
    "local",
    "pure",
  ] and ! proc_parameter
  fail f"site {id} carries a retained Map or .require() contract" when kind == "local" and row.get("initializer")? in [
    "map-typed",
    "require-target",
  ]
  Ok()
}

# Applies the edits of one file to its bytes, last span first.
pure erased(content: Bytes, edits: List[Edit]) -> Bytes {
  var result = content
  for edit in edits |> sort-by(desc: true) { |e| {a: e.start, b: e.end, c: e.site} } {
    result = bytes.concat([result[..edit.start], result[edit.end..]])
  }

  result
}

# Applies the selected sites below the reduced roots.
proc apply(argv: List[Str], checkout: Path) [fs, error] {
  let parsed = pycompat.parse(COMMAND, argv)?
  let inventory = pycompat.resolve(fp"{parsed.positionals[0]}")?
  let xsh_root = pycompat.resolve(fp"{parsed.positionals[4]}")?
  let laputa_root = pycompat.resolve(fp"{parsed.positionals[5]}")?
  let nested = ! pycompat.under_work_tmp(checkout, inventory)? or ! pycompat.under_work_tmp(checkout, xsh_root)? or ! pycompat.under_work_tmp(
    checkout,
    laputa_root,
  )?
  fail "inventory and reduced roots must stay under this checkout's .work/tmp" when nested
  fail "XSH and Laputa reduced roots must be separate directories" when laputa_root.starts_with(xsh_root) or xsh_root.starts_with(
    laputa_root,
  )

  let table = pycompat.read_table(inventory)?
  let complete = REQUIRED_COLUMNS |> all { |name| name in table.fields }
  fail "inventory has no rows or is missing required columns" when table.rows.is_empty() or ! complete
  var by_id: Map[Map[Str]] = {}
  for row in table.rows {
    let id = number(row, "site")?
    fail f"duplicate inventory site {id}" when f"{id}" in by_id.keys()
    by_id[f"{id}"] = row
  }

  let selected = select_sites(parsed.positionals[1], table.rows)?
  let missing = selected |> where { |id| f"{id}" not in by_id.keys() } |> sort
  fail f"inventory site ids do not exist: [{(missing |> map { |id| f"{id}" }).join(", ")}]" when ! missing.is_empty()

  let roots: Map[Path] = {xsh: xsh_root, laputa: laputa_root}
  let revisions: Map[Str] = {xsh: parsed.positionals[2], laputa: parsed.positionals[3]}
  var by_file: Map[List[Map[Str]]] = {}
  let order: List[Str] = collect {
    for id in selected {
      let row = by_id.get(f"{id}")?
      check_site(row, id, roots, revisions)
      let key = f"{row.get("project")?}\t{row.get("path")?}"
      yield key when key not in by_file.keys()
      by_file[key] = (by_file.get(key) ?? []) + [row]
    }
  }

  for key in order {
    let rows = by_file.get(key)?
    let project = rows[0].get("project")?
    let relative = rows[0].get("path")?
    let root = roots.get(project)?
    let location = fp"{root}/{relative}"
    fail f"source path escapes reduced root: {relative}" when ! pycompat.resolve(location)?.starts_with(root)
    var content = location.read_bytes()?
    let edits: List[Edit] = collect {
      for row in rows {
        let start = number(row, "edit_start")?
        let end = number(row, "edit_end")?
        let site = row.get("site")?
        fail f"site {site} has an invalid byte span" when start < 0 or end < start or end > content.len()
        fail f"site {site} no longer matches its source bytes" when content[start..end] != bytes.from_text(
          unescape(row.get("edit")?)?,
        )
        yield Edit(start:, end:, site:)
      }
    }

    let ordered = edits |> sort-by { |e| {a: e.start, b: e.end, c: e.site} }
    for index in range(ordered.len() - 1) {
      fail f"selected annotation spans overlap in {relative}" when ordered[index].end > ordered[index + 1].start
    }

    location.write(erased(content, edits))
  }

  Ok()
}

let checkout = process.script_path()?.resolve()?.parent().parent().parent().parent()
exit pycompat.finish(apply(args, checkout))
