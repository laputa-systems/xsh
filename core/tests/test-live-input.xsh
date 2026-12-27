# A command behind a pipe that stays open has to pass on what has come, as in
# `tail -f log | grep word`, and to stop reading once nobody reads its output.

# Lines that keep coming until nobody reads them.
const LINES = "i=1; while echo \"a $i\" 2>/dev/null; do i=$((i + 1)); sleep 0.05; done"

type Case = {command: Str, args: Str, take: Int, out: Str}

test test_text_commands_pass_lines_on_while_the_input_stays_open { |ctx|
  let cases: List[Case] = [
    {command: "cat", args: "", take: 1, out: "a 1\n"},
    {command: "cut", args: "-d ' ' -f 2", take: 2, out: "1\n2\n"},
    {command: "cut", args: "-c 1-3", take: 1, out: "a 1\n"},
    {command: "expand", args: "", take: 1, out: "a 1\n"},
    {command: "grep", args: "a", take: 2, out: "a 1\na 2\n"},
    {command: "grep", args: "-v 1", take: 1, out: "a 2\n"},
    {command: "nl", args: "", take: 2, out: "     1\ta 1\n     2\ta 2\n"},
    {command: "od", args: "-An -tx1", take: 1, out: " 61 20 31 0a 61 20 32 0a 61 20 33 0a 61 20 34 0a\n"},
    {command: "rg", args: "-n a", take: 2, out: "1:a 1\n2:a 2\n"},
    {command: "rg", args: "-b 2", take: 1, out: "4:a 2\n"},
    {command: "rg", args: "-m 2 a", take: 9, out: "a 1\na 2\n"},
    {command: "sed", args: "s/a/b/", take: 2, out: "b 1\nb 2\n"},
    {command: "sed", args: "3q", take: 9, out: "a 1\na 2\na 3\n"},
    {command: "sed", args: "'$d'", take: 1, out: "a 1\n"},
    {command: "sed", args: "'N;s/\\n/-/'", take: 1, out: "a 1-a 2\n"},
    {command: "tail", args: "-n +3", take: 1, out: "a 3\n"},
    {command: "tail", args: "-c +3", take: 1, out: "1\n"},
    {command: "tr", args: "a b", take: 1, out: "b 1\n"},
    {command: "unexpand", args: "", take: 1, out: "a 1\n"},
    {command: "uniq", args: "", take: 1, out: "a 1\n"},
    {command: "uniq", args: "-c", take: 1, out: "      1 a 1\n"},
  ]
  for index, case in cases {
    let out = test.temp_file(ctx, name: f"live-{index}", contents: b"")?
    let script = f"({LINES}) | \"$0\" \"$1\" {case.args} | head -n {case.take}"
    let argv = ["sh", "-c", script, ctx.xsh_bin.display(), fp"{ctx.core_dir}/{case.command}.xsh".display()]
    let child = process.command_argv(p"/bin/sh", argv, test.temp_dir(ctx, name: f"live-dir-{index}")?, {LC_ALL: "C", PATH: "/usr/bin:/bin"}, b"", out, p"/dev/null", timeout: 20s)
    let ran = process.run(child)
    assert ran is Ok(_), f"{case.command} {case.args}: no output while its input stays open"
    assert out.read_text()? == case.out, f"{case.command} {case.args}: {out.read_text()?}"
  }
}

test test_records_that_cross_the_size_of_one_read_stay_whole { |ctx|
  # Lines of many lengths, one of them longer than two reads, and no newline at the end.
  let lines = [@["x".repeat(at * 37 % 211)? + f" {at}" for at in range(1500)], "y".repeat(150000)? + " z", "end 1"]
  let input = bytes.from_text(lines.join("\n"))
  let dir = test.temp_dir(ctx, name: "live-whole")?
  let numbered = [f"{at + 1}:{line}\n" for {index: at, value: line} in lines |> enumerate()].join("")
  let ends = [line.split(" ")[1] + "\n" for line in lines].join("")
  for case in [
    {command: "cut", args: ["-d", " ", "-f", "2"], out: ends},
    {command: "sed", args: ["s/^[^ ]* //"], out: ends.byte_slice(0, length: ends.byte_len() - 1)},
    {command: "sed", args: ["-n", "$p"], out: "end 1"},
    {command: "sed", args: ["-n", "$="], out: f"{lines.len()}\n"},
    {command: "rg", args: ["-n", ""], out: numbered},
    {command: "uniq", args: [], out: lines.join("\n") + "\n"},
    {command: "expand", args: [], out: lines.join("\n")},
    {command: "tail", args: ["-n", "+1502"], out: "end 1"},
    {command: "nl", args: ["-w", "1", "-s", ":", "-b", "a"], out: numbered},
  ] {
    let out = test.temp_file(ctx, name: "live-out", contents: b"")?
    let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/{case.command}.xsh".display(), @case.args]
    let status = process.run(process.command_argv(ctx.xsh_bin, argv, dir, {LC_ALL: "C"}, input, out, p"/dev/null"))?
    assert status.exit_code()? == 0 and out.read_text()? == case.out, f"{case.command} {case.args.join(" ")}"
  }
}

# A named pipe waits for its other end. `$1` is the command, `$2` its pipe.
test test_commands_wait_for_the_other_end_of_a_named_pipe { |ctx|
  let from_pipe = [
    {command: "awk", args: "'{n++} END{print n}' \"$2\"", out: "2\n"},
    {command: "awk", args: "\"BEGIN{while((getline l < \\\"$2\\\") > 0) n++; print n}\"", out: "2\n"},
    {command: "comm", args: "-12 \"$2\" lines", out: "a\nb\n"},
    {command: "fold", args: "-w 1 \"$2\"", out: "a\nb\n"},
    {command: "paste", args: "\"$2\" lines", out: "a\ta\nb\tb\n"},
    {command: "split", args: "-l 1 \"$2\" && cat xaa xab", out: "a\nb\n"},
  ]
  let to_pipe = [
    {command: "awk", args: "\"{print > \\\"$2\\\"}\" lines", out: "a\nb\n"},
    {command: "awk", args: "\"{print >> \\\"$2\\\"}\" lines", out: "a\nb\n"},
    {command: "dd", args: "if=lines of=\"$2\" status=none", out: "a\nb\n"},
    {command: "sed", args: "-n \"w $2\" lines", out: "a\nb\n"},
  ]
  # Each side comes late, and in two parts where it writes.
  let cases = [
    @[{...case, script: "(sleep 0.2; { echo a; sleep 0.2; echo b; } > \"$2\") & \"$0\" \"$1\" "} for case in from_pipe],
    @[{...case, script: "(sleep 0.6; cat \"$2\") & \"$0\" \"$1\" "} for case in to_pipe],
  ]
  for index, case in cases {
    let dir = test.temp_dir(ctx, name: f"pipe-{index}")?
    fp"{dir}/lines".write("a\nb\n")
    fs.mkfifo(fp"{dir}/pipe", 0o600)
    let out = test.temp_file(ctx, name: f"pipe-out-{index}", contents: b"")?
    let argv = ["sh", "-c", case.script + case.args + "; wait", ctx.xsh_bin.display(), fp"{ctx.core_dir}/{case.command}.xsh".display(), "pipe"]
    let ran = process.run(process.command_argv(p"/bin/sh", argv, dir, {LC_ALL: "C", PATH: "/usr/bin:/bin"}, b"", out, p"/dev/null", timeout: 20s))
    assert ran is Ok(_), f"{case.command} {case.args}: the other end of the pipe was not waited for"
    assert out.read_text()? == case.out, f"{case.command} {case.args}: {out.read_text()?}"
  }
}

test test_awk_writes_one_file_by_both_redirections { |ctx|
  let dir = test.temp_dir(ctx, name: "awk-both")?
  fp"{dir}/lines".write("a\nb\n")
  let program = "{print > \"new\"; print >> \"new\"} END{close(\"new\"); while((getline line < \"new\") > 0) print line}"
  let out = fp"{dir}/out"
  let ran = process.run(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), fp"{ctx.core_dir}/awk.xsh".display(), program, "lines"], dir, {LC_ALL: "C"}, b"", out, p"/dev/null"))?
  assert ran.exited_with(0)
  assert out.read_text()? == "a\na\nb\nb\n"
}
