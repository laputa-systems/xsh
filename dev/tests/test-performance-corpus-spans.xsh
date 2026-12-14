##! Native tests of the corpus tools that edit the practical corpus views:
##! `apply_spans.xsh` (the selected annotation edits), `append_probes.xsh` (the
##! signature probes) and `pycompat.xsh` (the command line, `repr`, `resolve`
##! and table reading that they keep from the Python tools). The entries run
##! as processes, since the refusal text, the exit status and the files left
##! behind are their contract.

use performance.corpus.pycompat

type Run = {code: Int, stdout: Str, stderr: Str}

# The fixture: a checkout scratch directory below `.work/tmp`, the inventory,
# and the two reduced roots.
type Fixture = {base: Path, inventory: Path, xsh: Path, laputa: Path, checkout: Path}

const XSH_REVISION = "xsh-pin"
const LAPUTA_REVISION = "laputa-pin"

const WC = "pure byte_count(size: Int) -> Int { size }\n"
const SORT = "pure padded_decimal(value: Int, width: Int) -> Str { f\"{value}\" }\npure other(x: Int) -> Int { x }\n"
const AWK = "pure directive_operand(line: Str, directive: Str) -> Str? { null }\npure newlines(count: Int) -> Str { \"\" }\n"
const GENERATION = "pure generation_sorted_unique(values: List[Str]) -> List[Str] { values }\npure generation_plan_dto(value: Int) -> Int { value }\n"

const HEADER = [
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

# One inventory row: the site, its place and the edit of its byte span.
type Row = {
  site: Int,
  project: Str,
  path: Str,
  kind: Str,
  declaration: Str,
  visibility: Str,
  initializer: Str,
  owner: Str,
  source: Str,
  needle: Str,
}

# Each refusal: the selection, the root arguments to replace, the message and
# whether it leaves the reduced roots untouched.
const REFUSALS = [
  {
    sites: "",
    message: "site selectors must be ids or project|path|kind|line|owner",
  },
  {
    sites: "0,",
    message: "site selectors must be ids or project|path|kind|line|owner",
  },
  {
    sites: "a|b|c",
    message: "site selectors must be ids or project|path|kind|line|owner",
  },
  {
    sites: "xsh|core/wc.xsh|parameter|1|nobody",
    message: "site selector matched 0 rows: xsh|core/wc.xsh|parameter|1|nobody",
  },
  {
    sites: "0,0",
    message: "select at least one unique inventory site",
  },
  {
    sites: "0,99,77",
    message: "inventory site ids do not exist: [77, 99]",
  },
  {
    sites: "3",
    message: "site 3 is not a private local, pure, or proc-parameter type annotation",
  },
  {
    sites: "4",
    message: "site 4 is not a private local or function type annotation",
  },
  {
    sites: "6",
    message: "site 6 carries a retained Map or .require() contract",
  },
  {
    sites: "7",
    message: "site 7 is not a private local or function type annotation",
  },
  {
    sites: "8",
    message: "site 8 is not a private local, pure, or proc-parameter type annotation",
  },
  {
    sites: "9",
    message: "site 9 is outside the four-file practical corpus",
  },
  {
    sites: "2,10",
    message: "selected annotation spans overlap in core/sort.xsh",
  },
]

const APPLY_USAGE = "usage: apply_spans.xsh [-h]\n                       inventory site_ids xsh_revision laputa_revision\n                       xsh_root laputa_root\n"
const PROBES_USAGE = "usage: append_probes.xsh [-h]\n                         inventory xsh_revision laputa_revision views output\n"

pure row(
  site: Int,
  project: Str,
  path: Str,
  source: Str,
  needle: Str,
  kind = "parameter",
  declaration = "pure",
  visibility = "private",
  initializer = "none",
) -> Row {
  Row(site:, project:, path:, kind:, declaration:, visibility:, initializer:, owner: f"owner {site}", source:, needle:)
}

pure render_row(site: Row, revision: Str) -> Str {
  let start = site.source.find(site.needle) ?? -1
  let fields = [
    f"{site.site}",
    site.project,
    revision,
    site.path,
    site.kind,
    site.declaration,
    site.visibility,
    site.initializer,
    "1",
    site.owner,
    f"{start}",
    f"{start + site.needle.byte_len()}",
    site.needle,
  ]
  fields.join("\t")
}

# The sites of the fixture, by id.
pure rows() -> List[Row] {
  [
    row(0, "xsh", "core/wc.xsh", WC, ": Int"),
    row(1, "xsh", "core/wc.xsh", WC, "-> Int", kind: "return"),
    row(2, "xsh", "core/sort.xsh", SORT, ": Int", declaration: "proc"),
    row(3, "xsh", "core/sort.xsh", SORT, "-> Str", kind: "return", declaration: "proc"),
    row(4, "xsh", "core/awk.xsh", AWK, ": Str", visibility: "exported"),
    row(5, "laputa", "pm/generation.xsh", GENERATION, ": List[Str]"),
    row(6, "xsh", "core/sort.xsh", SORT, ": Int", kind: "local", declaration: "local", initializer: "map-typed"),
    row(7, "xsh", "core/sort.xsh", SORT, ": Int", kind: "field"),
    row(8, "xsh", "core/sort.xsh", SORT, ": Int", declaration: "schema"),
    row(9, "xsh", "core/cut.xsh", WC, ": Int"),
    row(10, "xsh", "core/sort.xsh", SORT, "e: Int"),
    row(11, "xsh", "core/awk.xsh", AWK, ": Str"),
  ]
}

proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

# Runs one entry of the corpus tools with the xsh of this test.
proc entry(ctx: TestContext, script: Str, args: List[Str]) [fs, process, env, error] -> Result[Run, Error] {
  let repo = repository(ctx)?
  let path = fp"{repo}/dev/performance/corpus/{script}.xsh"
  let result = run.capture --text --timeout=120s $ctx.xsh_bin $path -- @args
  Ok(Run(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr))
}

proc put(location: Path, text: Str) [fs, error] {
  location.parent().mkdir()
  location.write(text)
}

# Writes the reduced roots and the inventory below `.work/tmp` of the checkout.
proc fixture(ctx: TestContext, name: Str) [fs, error] -> Result[Fixture, Error] {
  let checkout = repository(ctx)?
  let base = fp"{checkout}/.work/tmp/corpus-spans-test-{name}"
  base.remove()
  let xsh = fp"{base}/xsh"
  let laputa = fp"{base}/laputa"
  put(fp"{xsh}/core/wc.xsh", WC)
  put(fp"{xsh}/core/sort.xsh", SORT)
  put(fp"{xsh}/core/awk.xsh", AWK)
  put(fp"{laputa}/pm/generation.xsh", GENERATION)
  let lines = [render_row(site, if site.project == "xsh" { XSH_REVISION } else { LAPUTA_REVISION }) for site in rows()]
  let inventory = fp"{base}/sites.tsv"
  put(inventory, HEADER.join("\t") + "\n" + lines.join("\n") + "\n")
  Ok(Fixture(base:, inventory:, xsh:, laputa:, checkout:))
}

# The arguments of `apply_spans.xsh` for the fixture and a site selection.
pure apply_args(fixed: Fixture, sites: Str) -> List[Str] {
  [f"{fixed.inventory}", sites, XSH_REVISION, LAPUTA_REVISION, f"{fixed.xsh}", f"{fixed.laputa}"]
}

# The text of each file of the reduced roots, in order.
proc tree(fixed: Fixture) [fs, error] -> Result[List[Str], Error] {
  Ok(
    [
      fp"{fixed.xsh}/core/wc.xsh".read_text()?,
      fp"{fixed.xsh}/core/sort.xsh".read_text()?,
      fp"{fixed.xsh}/core/awk.xsh".read_text()?,
      fp"{fixed.laputa}/pm/generation.xsh".read_text()?,
    ],
  )
}

const ORIGINAL = [WC, SORT, AWK, GENERATION]

test test_apply_spans_erases_the_selected_sites_in_every_file_and_prints_nothing { |ctx|
  let fixed = fixture(ctx, "apply")?
  defer { let _ = fixed.base.remove() }
  let applied = entry(ctx, "apply_spans", apply_args(fixed, "0,1,2,5,11"))?
  assert applied.code == 0, applied.stderr
  assert applied.stdout == "" and applied.stderr == ""
  assert tree(fixed)? == [
    "pure byte_count(size)  { size }\n",
    "pure padded_decimal(value, width: Int) -> Str { f\"{value}\" }\npure other(x: Int) -> Int { x }\n",
    "pure directive_operand(line, directive: Str) -> Str? { null }\npure newlines(count: Int) -> Str { \"\" }\n",
    "pure generation_sorted_unique(values) -> List[Str] { values }\npure generation_plan_dto(value: Int) -> Int { value }\n",
  ]
}

test test_selectors_name_a_site_by_project_path_kind_line_and_owner { |ctx|
  let fixed = fixture(ctx, "selectors")?
  defer { let _ = fixed.base.remove() }
  let applied = entry(
    ctx,
    "apply_spans",
    apply_args(fixed, "xsh|core/wc.xsh|parameter|1|owner 0,laputa|pm/generation.xsh|parameter|1|owner 5"),
  )?
  assert applied.code == 0, applied.stderr
  let after = tree(fixed)?
  assert after[0] == "pure byte_count(size) -> Int { size }\n"
  assert after[3] == "pure generation_sorted_unique(values) -> List[Str] { values }\npure generation_plan_dto(value: Int) -> Int { value }\n"
  assert after[1] == SORT and after[2] == AWK
}

test test_apply_spans_refuses_what_it_must_and_leaves_the_roots_untouched { |ctx|
  let fixed = fixture(ctx, "refusals")?
  defer { let _ = fixed.base.remove() }
  for refusal in REFUSALS {
    let refused = entry(ctx, "apply_spans", apply_args(fixed, refusal.sites))?
    assert refused.code == 1, refusal.sites
    assert refused.stdout == "", refusal.sites
    assert refused.stderr == refusal.message + "\n", refusal.sites + ": " + refused.stderr
    assert tree(fixed)? == ORIGINAL, refusal.sites
  }
}

test test_apply_spans_refuses_a_different_pin_roots_outside_the_checkout_and_nested_roots { |ctx|
  let fixed = fixture(ctx, "roots")?
  defer { let _ = fixed.base.remove() }
  let wrong_xsh = entry(
    ctx,
    "apply_spans",
    [f"{fixed.inventory}", "0", "other", LAPUTA_REVISION, f"{fixed.xsh}", f"{fixed.laputa}"],
  )?
  assert wrong_xsh.code == 1 and wrong_xsh.stderr == "site 0 has a different pinned source revision\n", wrong_xsh.stderr
  let wrong_laputa = entry(
    ctx,
    "apply_spans",
    [f"{fixed.inventory}", "5", XSH_REVISION, "other", f"{fixed.xsh}", f"{fixed.laputa}"],
  )?
  assert wrong_laputa.code == 1 and wrong_laputa.stderr == "site 5 has a different pinned source revision\n", wrong_laputa.stderr
  let outside = entry(
    ctx,
    "apply_spans",
    [f"{fixed.inventory}", "0", XSH_REVISION, LAPUTA_REVISION, "/tmp", f"{fixed.laputa}"],
  )?
  assert outside.code == 1 and outside.stderr == "inventory and reduced roots must stay under this checkout's .work/tmp\n", outside.stderr
  for pair in [[fixed.xsh, fixed.xsh], [fixed.xsh, fp"{fixed.xsh}/core"], [fp"{fixed.laputa}/pm", fixed.laputa]] {
    let nested = entry(
      ctx,
      "apply_spans",
      [f"{fixed.inventory}", "0", XSH_REVISION, LAPUTA_REVISION, f"{pair[0]}", f"{pair[1]}"],
    )?
    assert nested.code == 1 and nested.stderr == "XSH and Laputa reduced roots must be separate directories\n", nested.stderr
  }

  assert tree(fixed)? == ORIGINAL
}

test test_apply_spans_refuses_a_stale_source_a_bad_span_and_a_link_out_of_the_root { |ctx|
  let fixed = fixture(ctx, "stale")?
  defer { let _ = fixed.base.remove() }
  fp"{fixed.xsh}/core/wc.xsh".write("pure byte_count(size: Str) -> Int { size }\n")
  let stale = entry(ctx, "apply_spans", apply_args(fixed, "0"))?
  assert stale.code == 1 and stale.stderr == "site 0 no longer matches its source bytes\n", stale.stderr
  fp"{fixed.xsh}/core/wc.xsh".write(WC)
  let text = fixed.inventory.read_text()?
  let bad_end = text.replace("\towner 0\t20\t25\t", with: "\towner 0\t20\t9999\t")
  assert bad_end != text
  fixed.inventory.write(bad_end)
  let span = entry(ctx, "apply_spans", apply_args(fixed, "0"))?
  assert span.code == 1 and span.stderr == "site 0 has an invalid byte span\n", span.stderr
  fixed.inventory.write(text)
  let elsewhere = fp"{fixed.base}/elsewhere.xsh"
  elsewhere.write(WC)
  fp"{fixed.xsh}/core/wc.xsh".remove()
  fp"{fixed.xsh}/core/wc.xsh".symlink(to: elsewhere)
  let escaped = entry(ctx, "apply_spans", apply_args(fixed, "0"))?
  assert escaped.code == 1 and escaped.stderr == "source path escapes reduced root: core/wc.xsh\n", escaped.stderr
  assert elsewhere.read_text()? == WC
}

test test_apply_spans_writes_the_files_before_the_one_it_refuses { |ctx|
  let fixed = fixture(ctx, "partial")?
  defer { let _ = fixed.base.remove() }
  fp"{fixed.laputa}/pm/generation.xsh".write("pure generation_sorted_unique(values: Int) -> List[Str] { values }\n")
  let refused = entry(ctx, "apply_spans", apply_args(fixed, "0,5"))?
  assert refused.code == 1 and refused.stderr == "site 5 no longer matches its source bytes\n", refused.stderr
  assert fp"{fixed.xsh}/core/wc.xsh".read_text()? == "pure byte_count(size) -> Int { size }\n"
}

test test_apply_spans_refuses_an_inventory_it_cannot_read { |ctx|
  let fixed = fixture(ctx, "inventory")?
  defer { let _ = fixed.base.remove() }
  let text = fixed.inventory.read_text()?
  let lines = text.split("\n")
  let cases = [
    {
      name: "header only",
      text: lines[0] + "\n",
      message: "inventory has no rows or is missing required columns",
    },
    {
      name: "no edit column",
      text: text.replace("\tedit\n", with: "\n"),
      message: "inventory has no rows or is missing required columns",
    },
    {
      name: "empty",
      text: "",
      message: "inventory has no rows or is missing required columns",
    },
    {
      name: "duplicate site",
      text: text.replace("\n1\txsh", with: "\n0\txsh"),
      message: "duplicate inventory site 0",
    },
    {
      name: "bad escape",
      text: text.replace("\t: Int\n", with: "\t\\q\n"),
      message: "inventory contains an invalid escaped field",
    },
    {
      name: "not an integer",
      text: text.replace("\n2\txsh", with: "\nx\txsh"),
      message: "invalid literal for int() with base 10: 'x'",
    },
  ]
  for case in cases {
    fixed.inventory.write(case.text)
    let refused = entry(ctx, "apply_spans", apply_args(fixed, "0"))?
    assert refused.code == 1, case.name
    assert refused.stderr == case.message + "\n", case.name + ": " + refused.stderr
    assert tree(fixed)? == ORIGINAL, case.name
  }
}

test test_apply_spans_reads_crlf_blank_lines_and_quoted_fields_as_the_python_csv_reader_did { |ctx|
  let fixed = fixture(ctx, "csv")?
  defer { let _ = fixed.base.remove() }
  let text = fixed.inventory.read_text()?
  let variants = [
    text.replace("\n", with: "\r\n"),
    text.replace("\n", with: "\n\n"),
    text.replace("owner 0", with: "\"own,er \"\"0\"\"\"").replace("owner 5", with: "mid\"quote"),
  ]
  for variant in variants {
    fixed.inventory.write(variant)
    let applied = entry(ctx, "apply_spans", apply_args(fixed, "0,5"))?
    assert applied.code == 0, applied.stderr
    assert tree(fixed)?[0] == "pure byte_count(size) -> Int { size }\n"
    put(fp"{fixed.xsh}/core/wc.xsh", WC)
    put(fp"{fixed.laputa}/pm/generation.xsh", GENERATION)
  }
}

# The usage text of a tool with its names and refusal.
pure usage(program: Str, shape: Str, refusal: Str) -> Str {
  shape + f"{program}: error: {refusal}\n"
}

test test_both_entries_print_the_python_help_and_refuse_a_bad_command_line { |ctx|
  let apply_help = APPLY_USAGE + "\npositional arguments:\n  inventory\n  site_ids         comma-separated inventory ids or exact\n                   project|path|kind|line|owner selectors\n  xsh_revision\n  laputa_revision\n  xsh_root\n  laputa_root\n\noptions:\n  -h, --help       show this help message and exit\n"
  let probes_help = PROBES_USAGE + "\npositional arguments:\n  inventory\n  xsh_revision\n  laputa_revision\n  views\n  output\n\noptions:\n  -h, --help       show this help message and exit\n"
  for words in [["-h"], ["--help"], ["--h"], ["a", "-h"], ["-hx"]] {
    let apply = entry(ctx, "apply_spans", words)?
    assert apply.code == 0 and apply.stdout == apply_help and apply.stderr == "", words.join(" ")
    let probes = entry(ctx, "append_probes", words)?
    assert probes.code == 0 and probes.stdout == probes_help and probes.stderr == "", words.join(" ")
  }

  let missing = entry(ctx, "apply_spans", [])?
  assert missing.code == 2 and missing.stdout == ""
  assert missing.stderr == usage(
    "apply_spans.xsh",
    APPLY_USAGE,
    "the following arguments are required: inventory, site_ids, xsh_revision, laputa_revision, xsh_root, laputa_root",
  ), missing.stderr
  let extra = entry(ctx, "apply_spans", ["a", "b", "c", "d", "e", "f", "g", "--bogus"])?
  assert extra.code == 2 and extra.stderr == usage("apply_spans.xsh", APPLY_USAGE, "unrecognized arguments: g --bogus"), extra.stderr
  let few = entry(ctx, "append_probes", ["a", "b"])?
  assert few.code == 2 and few.stderr == usage(
    "append_probes.xsh",
    PROBES_USAGE,
    "the following arguments are required: laputa_revision, views, output",
  ), few.stderr
  let folded = entry(ctx, "append_probes", ["a", "b", "c", "d", "e", "--"])?
  assert folded.code == 1, "a trailing -- is folded into the last positional: " + folded.stderr
  let kept = entry(ctx, "append_probes", ["a", "b", "c", "d", "e", "f", "--", "--"])?
  assert kept.code == 2 and kept.stderr == usage("append_probes.xsh", PROBES_USAGE, "unrecognized arguments: f -- --"), kept.stderr
}

# The signature views below the fixture: original and reduced copies of both roots.
proc views(fixed: Fixture) [fs, error] -> Result[Path, Error] {
  let base = fp"{fixed.base}/views"
  for view in ["original", "reduced"] {
    put(fp"{base}/{view}/xsh/core/wc.xsh", WC)
    put(fp"{base}/{view}/xsh/core/sort.xsh", SORT)
    put(fp"{base}/{view}/xsh/core/awk.xsh", AWK)
    put(fp"{base}/{view}/laputa/pm/generation.xsh", GENERATION)
  }

  Ok(base)
}

pure probe_args(fixed: Fixture, source: Path, output: Path) -> List[Str] {
  [f"{fixed.inventory}", XSH_REVISION, LAPUTA_REVISION, f"{source}", f"{output}"]
}

test test_append_probes_copies_every_view_and_appends_one_probe_per_declaration { |ctx|
  let fixed = fixture(ctx, "probes")?
  defer { let _ = fixed.base.remove() }
  let source = views(fixed)?
  fp"{source}/original/xsh/core/wc.xsh".write(WC.replace("\n", with: ""))
  fp"{source}/original/xsh/link".symlink(to: p"core/wc.xsh")
  let output = fp"{fixed.base}/probes"
  let done = entry(ctx, "append_probes", probe_args(fixed, source, output))?
  assert done.code == 0, done.stderr
  assert done.stdout == "" and done.stderr == ""
  for view in ["original", "reduced"] {
    let wc = if view == "original" { WC } else { WC }
    assert fp"{output}/{view}/xsh/core/wc.xsh".read_text()? == wc + "reveal_type(byte_count)\n", view
    assert fp"{output}/{view}/xsh/core/sort.xsh".read_text()? == SORT + "reveal_type(padded_decimal)\n", view
    assert fp"{output}/{view}/xsh/core/awk.xsh".read_text()? == AWK + "reveal_type(directive_operand)\nreveal_type(newlines)\n", view
    assert fp"{output}/{view}/laputa/pm/generation.xsh".read_text()? == GENERATION + "reveal_type(generation_sorted_unique)\nreveal_type(generation_plan_dto)\n", view
  }

  assert fp"{output}/original/xsh/link".readlink()? == p"core/wc.xsh"
  assert fp"{source}/original/xsh/core/wc.xsh".read_text()? == WC.replace("\n", with: "")
}

test test_append_probes_adds_the_missing_final_newline_and_keeps_carriage_returns { |ctx|
  let fixed = fixture(ctx, "probes-newline")?
  defer { let _ = fixed.base.remove() }
  let source = views(fixed)?
  let bare = "pure byte_count(size: Int) -> Int { size }"
  fp"{source}/original/xsh/core/wc.xsh".write(bare)
  fp"{source}/reduced/xsh/core/wc.xsh".write(bare + "\r\n")
  let output = fp"{fixed.base}/probes"
  let done = entry(ctx, "append_probes", probe_args(fixed, source, output))?
  assert done.code == 0, done.stderr
  assert fp"{output}/original/xsh/core/wc.xsh".read_text()? == bare + "\nreveal_type(byte_count)\n"
  assert fp"{output}/reduced/xsh/core/wc.xsh".read_text()? == bare + "\r\nreveal_type(byte_count)\n"
}

test test_append_probes_refuses_a_bad_pin_a_bad_location_and_a_bad_view { |ctx|
  let fixed = fixture(ctx, "probes-refusals")?
  defer { let _ = fixed.base.remove() }
  let source = views(fixed)?
  let output = fp"{fixed.base}/probes"
  let pins = entry(ctx, "append_probes", [f"{fixed.inventory}", "other", LAPUTA_REVISION, f"{source}", f"{output}"])?
  assert pins.code == 1 and pins.stderr == "inventory source pin does not match xsh:core/wc.xsh\n", pins.stderr
  let laputa = entry(ctx, "append_probes", [f"{fixed.inventory}", XSH_REVISION, "other", f"{source}", f"{output}"])?
  assert laputa.code == 1 and laputa.stderr == "inventory source pin does not match laputa:pm/generation.xsh\n", laputa.stderr
  let outside = entry(ctx, "append_probes", [f"{fixed.inventory}", XSH_REVISION, LAPUTA_REVISION, "/tmp", f"{output}"])?
  assert outside.code == 1 and outside.stderr == "inventory and signature views must stay under this checkout's .work/tmp\n", outside.stderr
  output.mkdir()
  let present = entry(ctx, "append_probes", probe_args(fixed, source, output))?
  assert present.code == 1 and present.stderr == f"signature view output already exists: {output}\n", present.stderr
  output.remove()
  fp"{source}/reduced/laputa".remove()
  let absent = entry(ctx, "append_probes", probe_args(fixed, source, output))?
  assert absent.code == 1 and absent.stderr == f"signature source view is missing: {source}/reduced/laputa\n", absent.stderr
  put(fp"{source}/reduced/laputa/pm/generation.xsh", GENERATION)
  fixed.inventory.write(HEADER.join("\t") + "\n")
  let empty = entry(ctx, "append_probes", probe_args(fixed, source, fp"{fixed.base}/probes2"))?
  assert empty.code == 1 and empty.stderr == "inventory has no source rows\n", empty.stderr
}

test test_append_probes_refuses_a_source_that_cannot_carry_its_probe { |ctx|
  let fixed = fixture(ctx, "probes-sources")?
  defer { let _ = fixed.base.remove() }
  let source = views(fixed)?
  let cases = [
    {
      path: "original/xsh/core/awk.xsh",
      text: AWK.replace("pure newlines", with: "pure newlines_"),
      message: "probe declaration is missing: core/awk.xsh:newlines",
    },
    {
      path: "reduced/xsh/core/wc.xsh",
      text: WC + "reveal_type(byte_count)\n",
      message: "probe already exists in core/wc.xsh",
    },
  ]
  for index in range(cases.len()) {
    let case = cases[index]
    fp"{source}/{case.path}".write(case.text)
    let refused = entry(ctx, "append_probes", probe_args(fixed, source, fp"{fixed.base}/out-{index}"))?
    assert refused.code == 1 and refused.stdout == "", case.message
    assert refused.stderr == case.message + "\n", refused.stderr
    put(fp"{source}/{case.path}", if index == 0 { AWK } else { WC })
  }

  fp"{source}/original/laputa/pm/generation.xsh".remove()
  fp"{source}/original/laputa/pm/generation.xsh".symlink(to: p"../../../xsh/core/wc.xsh")
  let linked = entry(ctx, "append_probes", probe_args(fixed, source, fp"{fixed.base}/out-link"))?
  assert linked.code == 1 and linked.stderr == "probe source is missing or escapes its view: pm/generation.xsh\n", linked.stderr
}

# --- pycompat ---------------------------------------------------------------

const TOOL = pycompat.CommandLine(
  program: "tool.py",
  usage: "usage: tool.py [-h] --root R [--jobs N] [--kind K] input",
  help: "help text",
  positionals: ["input"],
  flags: [
    pycompat.Flag(name: "--root", number: false, repeat: true),
    pycompat.Flag(name: "--jobs", number: true, repeat: false),
    pycompat.Flag(name: "--kind", number: false, repeat: false),
  ],
  required: ["--root"],
)

# The message of the refusal that parsing `words` ends in, or "ok".
pure outcome(words: List[Str]) -> Str {
  match pycompat.parse(TOOL, words) {
    Ok(_) => "ok"
    Err(pycompat.ArgumentExit.Help {message}) => "help " + message
    Err(pycompat.ArgumentExit.Usage {message}) => message.split("\n")[1]
    Err(failure) => failure.message
  }
}

test test_parse_reads_options_prefixes_inline_values_and_negative_numbers {
  let parsed = pycompat.parse(TOOL, ["--ro", "a", "in", "--jo=-3", "--root=b", "--kind", "x", "--kind", "y"])?
  assert parsed.positionals == ["in"]
  assert parsed.repeated.get("--root")? == ["a", "b"]
  assert parsed.single.get("--jobs")? == "-3"
  assert parsed.single.get("--kind")? == "y"
  let dashed = pycompat.parse(TOOL, ["--root", "r", "--", "-x"])?
  assert dashed.positionals == ["-x"]
}

test test_parse_refuses_in_the_order_argparse_does {
  assert outcome(["--root", "r", "i", "--jobs", "x"]) == "tool.py: error: argument --jobs: invalid int value: 'x'"
  assert outcome(["--root", "r", "i", "--jobs"]) == "tool.py: error: argument --jobs: expected one argument"
  assert outcome(["--root", "r", "i", "--jobs", "--kind"]) == "tool.py: error: argument --jobs: expected one argument"
  assert outcome(["i"]) == "tool.py: error: the following arguments are required: --root"
  assert outcome([]) == "tool.py: error: the following arguments are required: input, --root"
  assert outcome(["--root", "r", "i", "j", "--zzz"]) == "tool.py: error: unrecognized arguments: j --zzz"
  assert outcome(["--root", "r", "i", "--j", "1", "--k=a", "-h"]) == "help help text"
  assert outcome(["--root", "r", "i", "--help=1"]) == "tool.py: error: argument -h/--help: ignored explicit argument '1'"
  assert outcome(["--root", "r", "i", "--jobs=1", "--root=r", "--kind="]) == "ok"
}

test test_repr_follows_python_for_quotes_escapes_and_control_characters {
  assert pycompat.repr("plain") == "'plain'"
  assert pycompat.repr("it's") == "\"it's\""
  assert pycompat.repr("it's \"q\"") == "'it\\'s \"q\"'"
  assert pycompat.repr("a\\b\n\t\r") == "'a\\\\b\\n\\t\\r'"
  assert pycompat.repr("\u{1}\u{7f}") == "'\\x01\\x7f'"
  assert pycompat.repr_list(["a", "b'"]) == "['a', \"b'\"]"
}

test test_resolve_keeps_the_missing_tail_and_follows_a_dangling_link { |ctx|
  let base = test.temp_dir(ctx, name: "resolve")?.resolve()?
  let missing = pycompat.resolve(fp"{base}/a/./b/../c")?
  assert missing == fp"{base}/a/c"
  fp"{base}/real".mkdir()
  fp"{base}/link".symlink(to: p"real")
  assert pycompat.resolve(fp"{base}/link/x/y")? == fp"{base}/real/x/y"
  fp"{base}/dangling".symlink(to: p"nowhere")
  assert pycompat.resolve(fp"{base}/dangling")? == fp"{base}/nowhere"
  fp"{base}/absolute".symlink(to: fp"{base}/far")
  assert pycompat.resolve(fp"{base}/absolute/x")? == fp"{base}/far/x"
  assert pycompat.resolve(p"/")? == p"/"
}

test test_read_table_takes_the_first_row_as_the_header_and_skips_later_blank_rows { |ctx|
  let base = test.temp_dir(ctx, name: "table")?.resolve()?
  let file = fp"{base}/t.tsv"
  file.write("a\tb\n1\t2\n\n3\n4\t5\t6\n")
  let table = pycompat.read_table(file)?
  assert table.fields == ["a", "b"]
  assert table.rows.len() == 3
  assert table.rows[0].get("a")? == "1" and table.rows[0].get("b")? == "2"
  assert table.rows[1].get("a")? == "3" and "b" not in table.rows[1].keys()
  assert table.rows[2].get("b")? == "5" and table.rows[2].keys() == ["a", "b"]
  file.write("\na\tb\n1\t2\n")
  assert pycompat.read_table(file)?.fields == []
  file.write("")
  assert pycompat.read_table(file)?.rows.is_empty()
}

test test_under_work_tmp_is_a_resolved_containment_check { |ctx|
  let base = test.temp_dir(ctx, name: "contain")?.resolve()?
  fp"{base}/.work/tmp/inside".mkdir()
  fp"{base}/outside".mkdir()
  assert pycompat.under_work_tmp(base, fp"{base}/.work/tmp/inside/new")?
  assert pycompat.under_work_tmp(base, fp"{base}/.work/tmp")?
  assert ! pycompat.under_work_tmp(base, fp"{base}/outside")?
  fp"{base}/.work/tmp/hop".symlink(to: fp"{base}/outside")
  assert ! pycompat.under_work_tmp(base, fp"{base}/.work/tmp/hop/x")?
}
