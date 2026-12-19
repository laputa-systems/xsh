# Source census tests cover discovery, classification, exclusion, import resolution,
# duplicates and the summary over a fixture repository, the segment-aware
# exclusion globs and the shebang interpreters. Where the Python test patched
# the parser, these give the census a stub `xsht` that fails one file.
use performance.census

const SOURCES: Map[Str] = {
  "bin/start": "#!/usr/bin/env -S xsh --\nuse lib.helper\nlet plugin = module.load(path)\n",
  "lib/helper.xsh": "pure value() -> Int { 1 }\n",
  "tests/xsh/case.xsh": "test case { assert true }\n",
  "tests/fixtures/check/invalid.xsh": "invalid",
  "examples/a.xsh": "print \"same\"\n",
  "examples/b.xsh": "print \"same\"\n",
  "bin/other": "#!/bin/sh\necho hi\n",
  "xsht-config.ini": "module_path = .\nexclude = tests/fixtures/**/*.xsh\n",
}

# Accepts every file but `examples/b.xsh`, as `xsht ast` would reject it.
const STUB_XSHT = """#!/bin/sh
case "$2" in */examples/b.xsh) exit 1 ;; esac
exit 0
"""

pure record(report: census.Report, rel: Str) -> census.FileRecord {
  [file for file in report.files if file.path == rel][0]
}

proc fixture_repo(ctx: TestContext) [fs, process, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name: "census-repo")?
  run git init -q $root
  for {key: rel, value: text} in SOURCES {
    let target = fp"{root}/{rel}"
    target.parent().mkdir()
    target.write(text)
  }

  run git -C $root add .
  run git -C $root -c user.name=Test -c "user.email=test@example.com" commit -qm fixture
  root
}

test test_discovery_classification_duplicates_and_summary { |ctx|
  let root = fixture_repo(ctx)?
  let stub = fp"{test.temp_dir(ctx, name: "census-stub")?}/xsht"
  stub.write(STUB_XSHT, mode: 0o755)
  let report = census.census([root], xsht: stub)?
  let paths = [file.path for file in report.files]
  assert (paths |> sort()) == ["bin/start", "examples/a.xsh", "examples/b.xsh", "lib/helper.xsh",
    "tests/fixtures/check/invalid.xsh", "tests/xsh/case.xsh"]
  assert record(report, "bin/start").role == "program"
  assert record(report, "lib/helper.xsh").role == "library"
  assert record(report, "tests/xsh/case.xsh").role == "test"
  assert record(report, "tests/fixtures/check/invalid.xsh").role == "rejection fixture"
  assert record(report, "tests/fixtures/check/invalid.xsh").status == "excluded"
  assert record(report, "examples/b.xsh").status == "parse-failed"
  assert record(report, "examples/a.xsh").status == "parsed"
  assert record(report, "bin/start").imports[0].module == "lib.helper"
  assert record(report, "bin/start").imports[0].resolved == "lib/helper.xsh"
  assert record(report, "bin/start").dynamic_imports == ["module.load(path)"]
  assert ([file.path for file in report.duplicates[0].files] |> sort()) == ["examples/a.xsh", "examples/b.xsh"]
  assert report.repos[0].root == root.resolve()?.display()
  assert report.repos[0].xsht == stub.display()
  let summary = report.summary
  assert summary.candidates == 6
  assert summary.classified == 6
  assert summary.unclassified == 0
  assert summary.unresolved_imports == 0
  assert summary.duplicate_groups == 1
  assert (summary.counts |> map .count |> sum()) == 6
  let failed = [line for line in census.summary_lines(report) if "parse-failed" in line]
  assert failed == [f"{root.resolve()?} | example | parse-failed: 1"]
}

test test_census_retains_bytewise_utf8_replacement { |ctx|
  let root = fixture_repo(ctx)?
  let stub = fp"{test.temp_dir(ctx, name: "census-stub")?}/xsht"
  stub.write(STUB_XSHT, mode: 0o755)
  let source = b"let plugin = module.load(\xc3\xa9\xff\xe2\x82)\n"
  assert bytes.write_at(fp"{root}/examples/lossy.xsh", 0, source, create: true)? == source.len()
  run git -C $root add examples/lossy.xsh

  let report = census.census([root], xsht: stub)?
  let file = record(report, "examples/lossy.xsh")
  assert file.status == "parsed"
  assert file.dynamic_imports == ["module.load(é\u{fffd}\u{fffd}\u{fffd})"]
}

test test_real_parser_accepts_and_rejects { |ctx|
  let dir = test.temp_dir(ctx, name: "census-parse")?
  fp"{dir}/good.xsh".write("print \"ok\"\n")
  fp"{dir}/bad.xsh".write("let = \n")
  let parser = fp"{ctx.xsh_bin.parent()}/xsht"
  if ! parser.exists() { test.skip("no xsht beside the test's xsh") }
  assert census.parse(parser, dir, "good.xsh")? == "parsed"
  assert census.parse(parser, dir, "bad.xsh")? == "parse-failed"
}

test test_parser_path_prefers_the_verification_build { |ctx|
  let root = test.temp_dir(ctx, name: "census-parser")?
  for profile in ["verification", "debug"] {
    fp"{root}/target/{profile}".mkdir()
    fp"{root}/target/{profile}/xsht".write("#!/bin/sh\n", mode: 0o755)
  }

  assert census.parser_path(root)? == fp"{root}/target/verification/xsht"
  fp"{root}/target/verification/xsht".chmod(0o644)
  assert census.parser_path(root)? == fp"{root}/target/debug/xsht"
}

test test_exclusion_globs_respect_path_segments { |_|
  assert census.matches("tests/fixtures/a.xsh", "tests/fixtures/**/*.xsh")
  assert census.matches("tests/fixtures/deep/a.xsh", "tests/fixtures/**/*.xsh")
  assert ! census.matches("docs/snippets/a/deep/a.xsh", "docs/snippets/*/a.xsh")
  assert census.matches("core/tests/data/x/y.xsh", "core/tests/data/**/*.xsh")
  assert census.matches("dev/performance/corpus/witnesses/source-read.a.xsh", "dev/performance/corpus/witnesses/source-read.*.xsh")
  assert ! census.matches("target/a.rs", "target/**/*.xsh")
  assert census.matches("target/a.xsh", "target/**/*.xsh")
  assert census.matches("ab-cd-ef.xsh", "ab*cd*ef.xsh")
  assert ! census.matches("abcdef.xsh", "ab*cdcd*ef.xsh")
}

test test_shebang_interpreters { |_|
  assert census.shebang(b"#!/bin/xsh\n")
  assert census.shebang(b"#!/usr/bin/env xsh\n")
  assert census.shebang(b"#!/usr/bin/env -S xsh --\nprint 1\n")
  assert ! census.shebang(b"#!/usr/bin/env bash\n# xsh\n")
  assert ! census.shebang(b"#!\n")
  assert ! census.shebang(b"#!/usr/bin/env 'xsh\n")
  assert ! census.shebang(b"#!/bin/\xff xsh\n")
  assert ! census.shebang(b"print 1\n")
  assert census.shell_words("a 'b c' \"d\\\"e\" f\\ g \"h\\i\"") == ["a", "b c", "d\"e", "f g", "h\\i"]
  assert census.shell_words("''") == [""]
  assert census.shell_words("a\\") == null
}

test test_classification_follows_rule_order { |_|
  for case in [
    {rel: "core/tests/fixtures/errors/a.xsh", rule: "rejection"},
    {rel: "src/generated/a.xsh", rule: "generated"},
    {rel: "bench/x/a.xsh", rule: "benchmark"},
    {rel: "dev/performance/a.xsh", rule: "benchmark"},
    {rel: "docs/snippets/a.xsh", rule: "example"},
    {rel: "core/tests/support/a.xsh", rule: "test-support"},
    {rel: "core/tests/a.xsh", rule: "tests"},
    {rel: "packages/x/files/a.xsh", rule: "installed"},
    {rel: "core/lib/a.xsh", rule: "library"},
    {rel: "core/a.xsh", rule: "entry"},
    {rel: "dev/a.xsh", rule: "workspace-module"},
    {rel: "a.xsh", rule: "workspace-script"},
    {rel: "other/a.xsh", rule: "no-match"},
  ] {
    let role = census.classify(case.rel, "", false)
    assert role.rule == case.rule, case.rel
    let listed = [rule.role for rule in census.ROLE_RULES if rule.rule == case.rule]
    assert listed == [role.role] or case.rule == "no-match", case.rel
  }

  assert census.classify("other/a.xsh", "cli main() {}\n", false).rule == "entry"
  assert census.classify("other/a.xsh", "test one {\n}\n", false).rule == "tests"
  assert census.classify("other/a", "", true).rule == "entry"
}

test test_config_entries_read_continuations { |_|
  let config = "include = dev\nmodule_path = .\n  dev\n  # note\n  core\nexclude = a/**\n[lint]\nmodule_path = no\n"
  assert census.config_entries(config, "module_path") == [".", "dev", "core"]
  assert census.config_entries(config, "exclude") == ["a/**"]
  assert census.config_entries(config, "missing") == []
}

test test_parse_args_follows_the_argparse_interface { |_|
  let options = census.parse_args(["--repo", ".", "--repo=../l", "--json", "out.json"])?
  assert options.repos == [p".", p"../l"] and options.json == p"out.json" and ! options.help
  assert census.parse_args(["-h"])?.help
  for case in [
    {argv: [""][..0], message: "the following arguments are required: --repo, --json"},
    {argv: ["--repo", "."], message: "the following arguments are required: --json"},
    {argv: ["--repo"], message: "argument --repo: expected one argument"},
    {argv: ["--repo", ".", "--json", "x", "extra"], message: "unrecognized arguments: extra"},
  ] {
    match census.parse_args(case.argv) {
      Ok(_) => assert false, case.message
      Err(error) => assert error.message == case.message
    }
  }
}
