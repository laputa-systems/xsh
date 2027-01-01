test test_find_boolean_expression_prune_and_print0 { |ctx|
  let root = test.temp_dir(ctx, name: "find-expression")?
  let dir = fp"{root}/dir"
  dir.mkdir()
  fp"{dir}/keep.txt".write("keep")
  fp"{dir}/skip".mkdir()
  fp"{dir}/skip/hidden.txt".write("hidden")
  let out = run.bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -name skip -prune -o -type f -name "*.txt" -print0
  assert out == bytes.from_text(f"{dir}/keep.txt\0")
}

test test_find_exec_and_depth_first_delete { |ctx|
  let root = test.temp_dir(ctx, name: "find-actions")?
  let dir = fp"{root}/dir"
  dir.mkdir()
  fp"{dir}/file".write("contents")
  let observed1 = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -type f -exec printf "<%s>\n" "{}" ";"
  assert observed1 == f"<{dir}/file>\n"
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -delete
  assert ! dir.exists()?
}

test test_find_parentheses_negation_depth_and_predicates { |ctx|
  let root = test.temp_dir(ctx, name: "find-depth")?
  let dir = fp"{root}/dir"
  dir.mkdir()
  fp"{dir}/A.TXT".write("1234")
  fp"{dir}/empty".write("")
  fp"{dir}/sub".mkdir()
  fp"{dir}/sub/hidden".write("hidden")
  let valid = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -maxdepth 1 "(" -iname "*.txt" -o -type f -empty ")" -print
  assert valid.split("\n").len() == 3
  let sized = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -type f -size 4c -print
  assert sized == f"{dir}/A.TXT\n"
}

test test_find_batched_exec_and_execdir { |ctx|
  let root = test.temp_dir(ctx, name: "find-batch")?
  let dir = fp"{root}/dir"
  dir.mkdir()
  fp"{dir}/one".write("one")
  fp"{dir}/two".write("two")
  let batched = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -type f -exec sh -c "printf '%s\\n' \"$#\"" sh "{}" "+"
  assert batched == "2\n"
  let local = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -type f -execdir /bin/pwd ";"
  assert local == f"{dir}\n{dir}\n"
}

test test_find_explicit_posix_regex_and_delete_prune_guard { |ctx|
  let root = test.temp_dir(ctx, name: "find-regex")?
  let dir = fp"{root}/dir"
  dir.mkdir()
  fp"{dir}/red.txt".write("red")
  fp"{dir}/blue.log".write("blue")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -regextype posix-extended -regex ".*/(red|blue)\\.txt"
  assert out == f"{dir}/red.txt\n"
  let dangerous = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $dir -prune -delete
  assert dangerous.status.exited_with(1)
  assert fp"{dir}/red.txt".exists()?
}

test test_find_metadata_survives_delete_for_later_actions { |ctx|
  let root = test.temp_dir(ctx, name: "find-delete-print")?
  let file = fp"{root}/file"
  file.write("contents")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $file -delete -type f -print
  assert out == f"{file}\n"
  assert ! file.exists()?
}

test test_find_symbolic_and_octal_permissions { |ctx|
  let root = test.temp_dir(ctx, name: "find-permissions")?
  let file = fp"{root}/file"
  file.write("contents", mode: 0o640)
  let exact = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $file -perm "u=rw,g=r" -print
  assert exact == f"{file}\n"
  let all = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $file -perm "-u+r,g+r" -print
  assert all == f"{file}\n"
  let any = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/find.xsh" -- $file -perm /111 -print
  assert any.status.exited_with(0)
  assert any.stdout == ""
}

use core.lib.findutils_fixture as fixture
use support.requires

# Every command line of the recorded GNU find corpus, in six shares that run
# in parallel; the corpus and the fixture tree are described in
# tests/data/findutils/regen.xsh.
proc check_share(ctx: TestContext, part: Int) [fs, process, time, error] {
  let root = test.temp_dir(ctx, name: f"find-corpus-{part}")?
  let work = test.temp_dir(ctx, name: f"find-corpus-out-{part}")?
  fixture.build(root)
  fixture.build_hostile(root)
  defer fixture.restore(root)
  var corpus = fp"{ctx.core_dir}/tests/data/findutils/find.jsonl"
  if unix.id()?.euid == 0 {
    let selected = ["bb_dot_slashes_name_dot", "bb_dot_slashes_name_slashes", "printf_G", "uid_plus"]
    let lines = collect {
      for line in corpus.read_text()?.split("\n") {
        var adjusted = line
        for name in selected {
          if line.find(f"\"name\":\"{name}\"") != null {
            adjusted = adjusted.replace("\"flags\":\"", with: "\"flags\":\"n")
          }
        }
        yield adjusted
      }
    }
    corpus = fp"{work}/root-corpus.jsonl"
    corpus.write(lines.join("\n"))
  }
  let failures = fixture.run_corpus(ctx.xsh_bin, fp"{ctx.core_dir}/find.xsh", corpus, root, work, part, 6)?
  assert failures.is_empty(), failures.join("\n")
  Ok()
}

# The recorded traversal order is deliberately not fixed, but every named
# file must keep its own UTC year even when fixture creation straddles New Year.
test test_find_ctime_year_expected_rows {
  let c = fixture.Case(name: "printf_C_ctime_year", flags: "s", input: b"", args: ["tree/times", "-type", "f", "-printf", "%CY-%f\\n"])
  let years: Map[Str] = {new: "2027", mid: "2026", old: "2026"}
  let frozen = b"2026-new\n2026-mid\n2026-old\n"
  let expected = fixture.ctime_year_rows(frozen, years)?
  assert expected == b"2027-new\n2026-mid\n2026-old\n"
  assert fixture.same_output(c, expected, b"2026-old\n2027-new\n2026-mid\n")
  assert !fixture.same_output(c, expected, b"2026-old\n2026-new\n2026-mid\n")
  assert !fixture.same_output(c, expected, b"2026-old\n2027-new\n2026-old\n")
  assert !fixture.same_output(c, expected, b"2026-old\n2027-new\n")
  assert fixture.ctime_year_rows(b"2026-new\n2026-mid\n2026-mid\n", years) is Err(_)
  assert fixture.ctime_year_rows(b"2026-new\n2026-mid\n", years) is Err(_)
  assert fixture.ctime_year_rows(b"2026-new\n2026-mid\n2026-other\n", years) is Err(_)
  assert fixture.ctime_year_rows(b"26-new\n2026-mid\n2026-old\n", years) is Err(_)
  assert fixture.ctime_year_rows(b"2030-new\n2029-mid\n2029-old\n", years)? == expected
}

test test_find_matches_recorded_gnu_output_0 { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  check_share(ctx, 0)
}
test test_find_matches_recorded_gnu_output_1 { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  check_share(ctx, 1)
}
test test_find_matches_recorded_gnu_output_2 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 2)
}
test test_find_matches_recorded_gnu_output_3 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 3)
}
test test_find_matches_recorded_gnu_output_4 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 4)
}
test test_find_matches_recorded_gnu_output_5 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 5)
}

# Operands that are not valid UTF-8 reach the applet as raw bytes: start
# points, name patterns and -exec arguments are matched and passed unchanged.
test test_find_accepts_non_utf8_operands { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "find-raw-operands")?
  let dir = bytes.concat([root.bytes(), b"/d\xff"]) as Path
  dir.mkdir()
  Path.parse_bytes(bytes.concat([dir.bytes(), b"/n\xfe.txt"]))?.write("x")
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let script = fp"{ctx.core_dir}/find.xsh"
  let pattern = b"n\xfe*" as Path
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, p"--", script, p"--", dir, p"-name", pattern, p"-printf", p"%f\\n"], root, {LC_ALL: "C"}, b"", out, err)
  let status = process.run(plan)?
  assert status.exited_with(0), err.read_text()?
  assert out.read_bytes()? == b"n\xfe.txt\n"
  let exec_plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, p"--", script, p"--", dir, p"-type", p"f", p"-exec", p"printf", p"[%s]", p"{}", p";"], root, {LC_ALL: "C"}, b"", out, err)
  let exec_status = process.run(exec_plan)?
  assert exec_status.exited_with(0), err.read_text()?
  assert out.read_bytes()? == bytes.concat([b"[", dir.bytes(), b"/n\xfe.txt]"])
}
