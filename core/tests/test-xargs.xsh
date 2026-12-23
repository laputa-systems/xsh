test test_xargs_quotes_and_nul_preserve_argument_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-args")?
  let input = fp"{root}/input"
  input.write("one 'two words' three\\ four\n")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- printf "<%s>\n" < $input
  assert out == "<one>\n<two words>\n<three four>\n"
  input.write(b"one two\0three\xff\0")
  let nul = run.bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -0 printf "<%s>\n" < $input
  assert nul == b"<one two>\n<three\xff>\n"
}

test test_xargs_batch_replacement_empty_and_status { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-batch")?
  let input = fp"{root}/input"
  input.write("one\ntwo\nthree\n")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -n2 printf "[%s][%s]\n" < $input
  assert out == "[one][two]\n[three][]\n"
  let replaced = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- "-I{}" printf "<{}>\n" < $input
  assert replaced == "<one>\n<two>\n<three>\n"
  input.write("")
  let empty = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -r printf "called" < $input
  assert empty == ""
  input.write("arg\n")
  let failure = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- sh -c "exit 7" < $input
  assert failure.status.exited_with(123)
}

# A completed batch must run before the producer closes stdin or sends
# another token. The producer reads the command's output before sending more.
proc check_open_batch(ctx: TestContext, nul: Bool) [fs, process, time, error] {
  let root = test.temp_dir(ctx, name: "xargs-open-batch")?
  let ack = fp"{root}/ack"
  fs.mkfifo(ack, mode: 384)
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let handshake = r"""set -eu
exec 3>&1
(
  if [ "$2" = nul ]; then printf 'one\0two\0'; else printf 'one\ntwo\n'; fi
  IFS= read -r first
  printf '%s\n' "$first" >&3
  if [ "$2" = nul ]; then printf 'three\0four\0'; else printf 'three\nfour\n'; fi
  IFS= read -r second
  printf '%s\n' "$second" >&3
) < "$1" | (shift 2; exec "$@") > "$1"
"""
  let mode = if nul { p"nul" } else { p"words" }
  let flags = if nul { [p"-0"] } else { [] }
  let plan = process.command_argv(
    "sh",
    [
      p"sh", p"-c", handshake as Path, p"sh", ack, mode,
      ctx.xsh_bin, fp"{ctx.core_dir}/xargs.xsh", p"--", @flags,
      p"-n2", p"printf", "[%s][%s]\\n" as Path,
    ],
    cwd: root, stdout: out, stderr: err, timeout: 5s,
  )
  assert process.run(plan)?.exited_with(0), err.read_text()?
  assert out.read_text()? == "[one][two]\n[three][four]\n"
  assert err.read_text()? == ""
  Ok()
}

test test_xargs_runs_full_word_batches_before_input_eof { |ctx|
  check_open_batch(ctx, false)
}

test test_xargs_runs_full_nul_batches_before_input_eof { |ctx|
  check_open_batch(ctx, true)
}

test test_xargs_size_cap_still_precedes_batch_completion { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-count-size-cap")?
  let input = fp"{root}/input"
  input.write("abcd\nefgh\n")
  let applet = fp"{ctx.core_dir}/xargs.xsh"
  let split = run.capture --text ${ctx.xsh_bin} $applet -- -n2 -s25 printf "[%s][%s]" < $input
  assert split.status.exited_with(0), split.stderr
  assert split.stdout == "[abcd][][efgh][]"
  assert split.stderr == ""
  let strict = run.capture --text ${ctx.xsh_bin} $applet -- -n2 -s25 -x printf "[%s][%s]" < $input
  assert strict.status.exited_with(1)
  assert strict.stdout == ""
  assert strict.stderr == "xargs: argument list too long\n"
}

test test_xargs_eof_marker_flushes_preceding_batch { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-marker")?
  let input = fp"{root}/input"
  input.write("one\ntwo\nSTOP\nignored\n")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -E STOP printf "<%s>\n" < $input
  assert out == "<one>\n<two>\n"
}

test test_xargs_eof_option_without_argument_disables_the_marker { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-eof-optional")?
  let input = fp"{root}/input"
  input.write("a\n_\nb\n")
  let unmarked = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -e printf "<%s>" < $input
  assert unmarked == "<a><_><b>", unmarked
  let attached = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -e_ printf "<%s>" < $input
  assert attached == "<a>", attached
  let long = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- --eof printf "<%s>" < $input
  assert long == "<a><_><b>", long
}

test test_xargs_parallel_and_fatal_child_status { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-parallel")?
  let input = fp"{root}/input"
  input.write("one\ntwo\nthree\n")
  let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -P2 -n1 sh -c "printf '%s\\n' \"$1\"" sh < $input
  assert result.status.exited_with(0)
  assert result.stdout.split("\n").len() == 4
  let fatal = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -n1 sh -c "printf '%s\\n' \"$1\"; exit 255" sh < $input
  assert fatal.status.exited_with(124)
  assert fatal.stdout == "one\n"
  assert fatal.stderr == "xargs: sh: exited with status 255; aborting\n"
}

test test_xargs_logical_lines_empty_replacement_and_size_bound { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-lines")?
  let input = fp"{root}/input"
  input.write("one two\n\nthree\nfour\n")
  let lines = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -L2 sh -c "printf '%s\\n' \"$#\"" sh < $input
  assert lines == "3\n1\n"
  input.write("")
  let empty = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- "-I{}" printf called < $input
  assert empty == ""
  input.write("long-argument-value\n")
  let bounded = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -s20 printf "%s" < $input
  assert bounded.status.exited_with(1)
  assert bounded.stdout == ""
}

test test_xargs_argfile_preserves_child_standard_input { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-argfile")?
  let input = fp"{root}/input"
  let arguments = fp"{root}/args"
  input.write("payload\n")
  arguments.write("unused\n")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -a $arguments sh -c "cat" < $input
  assert out == "payload\n"
}

test test_xargs_token_spans_reader_chunk_boundary { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-chunk")?
  let input = fp"{root}/input"
  var block = "v"
  for _ in range(16) { block = f"{block}{block}" }
  let prefix = block.byte_slice(0,65535)
  input.write(f"{prefix}\\ tail\n")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- printf "%s" < $input
  assert out.byte_len() == 65540
  assert out.byte_slice(65535) == " tail"
}

test test_xargs_trailing_blanks_continue_logical_line { |ctx|
  let root = test.temp_dir(ctx, name: "xargs-continuation")?
  let input = fp"{root}/input"
  input.write("one \ntwo\nthree\n")
  let out = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/xargs.xsh" -- -L1 sh -c "printf '%s\\n' \"$#\"" sh < $input
  assert out == "2\n1\n"
}

use core.lib.findutils_fixture as fixture
use support.requires

# Every command line of the recorded GNU xargs corpus, in four shares that run
# in parallel; the corpus and the fixture tree are described in
# tests/data/findutils/regen.xsh.
proc check_share(ctx: TestContext, part: Int) [fs, process, time, error] {
  let root = test.temp_dir(ctx, name: f"xargs-corpus-{part}")?
  let work = test.temp_dir(ctx, name: f"xargs-corpus-out-{part}")?
  fixture.build(root)
  fixture.build_hostile(root)
  defer fixture.restore(root)
  let corpus = fp"{ctx.core_dir}/tests/data/findutils/xargs.jsonl"
  let failures = fixture.run_corpus(ctx.xsh_bin, fp"{ctx.core_dir}/xargs.xsh", corpus, root, work, part, 4)?
  assert failures.is_empty(), failures.join("\n")
  Ok()
}

test test_xargs_matches_recorded_gnu_output_0 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 0)
}
test test_xargs_matches_recorded_gnu_output_1 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 1)
}
test test_xargs_matches_recorded_gnu_output_2 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 2)
}
test test_xargs_matches_recorded_gnu_output_3 { |ctx|
  requires.raw_filenames(ctx)
  check_share(ctx, 3)
}

# A command word and an -a file name that are not valid UTF-8 reach the
# command unchanged.
test test_xargs_accepts_non_utf8_command_and_file { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "xargs-raw-operands")?
  let list = bytes.concat([root.bytes(), b"/l\xff"]) as Path
  list.write("one two\n")
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let script = fp"{ctx.core_dir}/xargs.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, p"--", script, p"-a", list, p"printf", p"[%s]", b"\xff:" as Path], root, {LC_ALL: "C"}, b"", out, err)
  let status = process.run(plan)?
  assert status.exited_with(0), err.read_text()?
  assert out.read_bytes()? == b"[\xff:][one][two]"
}
