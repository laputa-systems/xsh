##! Native tests of the corpus tree tools: the tree comparison and digest, the
##! tab-separated reader and writer, and the refusals of the command lines.
##! They cover the behaviour that the Python tools kept without a test.

use performance.corpus.trees
use performance.corpus.tsv

const PAIR_LINES = [
  "file contents differ: a/x",
  "missing path in right tree: a.b",
  "path metadata differs: c",
  "extra path in right tree: e",
  "path metadata differs: m",
]

type Run = {code: Int, stdout: Str, stderr: Str}

proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

# Runs one entry of the corpus tools with the xsh of this test.
proc entry(ctx: TestContext, script: Str, args: List[Str]) [fs, process, env, error] -> Result[Run, Error] {
  let repo = repository(ctx)?
  let path = fp"{repo}/dev/performance/corpus/{script}.xsh"
  let result = env ({XSH_MODULE_PATH: f"{repo}/dev"}) {
    run.capture --text --timeout=120s $ctx.xsh_bin $path -- @args
  }?
  Run(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr)
}

proc put(path: Path, text: Str, mode: Int) [fs, error] {
  path.parent().mkdir()
  path.write(text, mode:)
}

# A pair of trees that differ in every way the comparison reports.
proc write_pair(root: Path) [fs, error] {
  put(fp"{root}/left/a/x", "1", 0o644)
  put(fp"{root}/right/a/x", "2", 0o644)
  put(fp"{root}/left/a.b", "q", 0o644)
  put(fp"{root}/left/m", "m", 0o644)
  put(fp"{root}/right/m", "m", 0o600)
  put(fp"{root}/right/e", "z", 0o644)
  fp"{root}/left/d".mkdir()
  fp"{root}/right/d".mkdir()
  fp"{root}/left/c".symlink(to: p"a")
  fp"{root}/right/c".symlink(to: p"d")
}

test test_trees_report_differences_in_path_order { |ctx|
  let root = ctx.temp_root
  write_pair(root)
  let found = trees.differences(fp"{root}/left", fp"{root}/right")?
  assert [trees.describe(difference) for difference in found] == PAIR_LINES
  assert trees.differences(fp"{root}/left", fp"{root}/left")?.is_empty()
}

test test_path_order_sorts_components_not_text {
  assert trees.path_order(["a.b", "a/b", "a", "b"]) == ["a", "a/b", "a.b", "b"]
}

test test_compare_tree_reports_differences_and_exit_status { |ctx|
  let root = ctx.temp_root
  write_pair(root)
  let same = entry(ctx, "compare_tree", [f"{root}/left", f"{root}/left"])?
  assert same.code == 0
  assert same.stderr == ""
  let different = entry(ctx, "compare_tree", [f"{root}/left", f"{root}/right"])?
  assert different.code == 1
  assert different.stderr == PAIR_LINES.join("\n") + "\n"
  let usage = entry(ctx, "compare_tree", [f"{root}/left"])?
  assert usage.code == 1
  assert usage.stderr == "usage: compare_tree.xsh LEFT RIGHT\n"
}

test test_view_digest_hashes_paths_modes_and_contents { |ctx|
  let root = fp"{ctx.temp_root}/dg"
  put(fp"{root}/a/x", "1", 0o644)
  put(fp"{root}/a.b", "q", 0o600)
  put(fp"{root}/d/empty", "", 0o644)
  for directory in [root, fp"{root}/a", fp"{root}/d"] {
    directory.chmod(0o755)
  }
  let digest = trees.view_digest(root)?
  assert digest == trees.ViewDigest(name: "dg", count: 5, digest: "7387533e5f2cfb9b0138cd8019060c05956347c2d137143cad8376e3a69317df")
  let printed = entry(ctx, "typing/view_digest", [f"{root}"])?
  assert printed.code == 0
  assert printed.stdout == "dg\t5\t7387533e5f2cfb9b0138cd8019060c05956347c2d137143cad8376e3a69317df\n"
}

test test_tsv_reads_and_writes_tables_as_csv_does {
  let table = [["a", "b\tc", "d\"e", "x\ny", ""], [], ["plain"], [""], ["\"q"]]
  let text = "a\t\"b\tc\"\t\"d\"\"e\"\t\"x\ny\"\t\n\nplain\n\"\"\n\"\"\"q\"\n"
  assert tsv.render(table) == text
  assert tsv.rows(text)? == table
  assert tsv.rows("a\t\"b\"\"c\"\td\"e\n\n\"x\ty\"\n")? == [["a", "b\"c", "d\"e"], [], ["x\ty"]]
}

test test_command_lines_refuse_as_argparse_does { |ctx|
  let cohort = entry(ctx, "typing/cohort", [])?
  assert cohort.code == 2
  assert cohort.stdout == ""
  assert "error: the following arguments are required: originals" in cohort.stderr
  let validate = entry(ctx, "typing/validate", [])?
  assert validate.code == 2
  assert validate.stderr == "usage: validate.xsh [-h] [--retain RETAIN] original reduced\nvalidate.xsh: error: the following arguments are required: original, reduced\n"
  let unknown = entry(ctx, "typing/validate", ["a", "b", "--nope"])?
  assert unknown.code == 2
  assert "validate.xsh: error: unrecognized arguments: --nope" in unknown.stderr
}
