use bench.codemode.harness_xsh.bindings
use bench.codemode.harness_xsh.boundary
use bench.codemode.harness_xsh.evaluate
use bench.codemode.harness_xsh.parity
use bench.codemode.harness_xsh.pytext

test decoding_replaces_each_maximal_invalid_subpart_as_python_does {
  assert boundary.clip(b"")? == ""
  assert boundary.clip(bytes.from_ints([0, 239, 187, 191, 194, 128, 224, 160, 128, 244, 143, 191, 191])?)? == "\x00\u{feff}\u{80}\u{800}\u{10ffff}"
  assert boundary.clip(bytes.from_ints([225, 128, 65, 240, 144, 128, 66])?)? == "\u{fffd}A\u{fffd}B"
  assert boundary.clip(bytes.from_ints([224, 159, 128, 244, 144, 128, 128])?)? == "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}"
  assert boundary.clip(bytes.from_ints([194, 255, 194, 128])?)? == "\u{fffd}\u{fffd}\u{80}"
  assert boundary.clip(bytes.from_ints([97, 255, 98])?)? == "a\u{fffd}b"
  assert boundary.clip(bytes.from_ints([226, 130])?)? == "\u{fffd}"
  assert boundary.clip(bytes.from_ints([120, 237, 160, 128, 121])?)? == "x\u{fffd}\u{fffd}\u{fffd}y"
  assert boundary.clip(bytes.from_ints([240, 159, 152])?)? == "\u{fffd}"
  assert boundary.clip(bytes.from_ints([195, 169, 192, 175])?)? == "é\u{fffd}\u{fffd}"
}

test boundary_keeps_lossy_output_and_child_status {
  let execution = boundary.execute(
    ["/bin/sh", "-c", r"printf 'a\342\202b'; printf '\377\000c' >&2; exit 7"],
    "lossy-output-fixture",
    15s,
    null,
  )?
  assert execution.exit == 7
  assert execution.stdout == "a\u{fffd}b"
  assert execution.stderr == "\u{fffd}\0c"
  assert ! execution.timed_out
}

test feedback_is_clipped_by_lines_then_characters {
  let long = [f"l{index}" for index in range(62)].join("\n")
  assert evaluate.clip_feedback(long).ends_with("l56\nl57\nl58\nl59\n[2 more lines]")
  let wide = evaluate.clip_feedback(["x" for index in range(7000)].join(""))
  assert wide.count_chars() == 6012
  assert wide.ends_with("xx\n[truncated]")
  assert evaluate.clip_feedback("  a\r\nb\x0bc\x1c  ") == "a\nb\nc"
}

test diagnostic_codes_and_commands_match_the_python_patterns {
  let checked = "err[parse.not-prefix]: x\nwarn[lint.a_b]: y\n  err[no]: z\nerr[parse.not-prefix]: again"
  assert evaluate.diagnostic_codes("xsh", checked) == ["lint.a_b", "parse.not-prefix"]
  assert evaluate.diagnostic_codes("ts", "a.mts(1,2): error TS2304: x\nerror TS7006: y error TS2304") == ["TS2304", "TS7006"]
  let program = "run.text --timeout=2s --accept=[0, 1] grep -c x\nrun git status\nlet x = run.capture --text ./tool.sh a"
  assert evaluate.external_commands("xsh", program) == ["./tool.sh", "git", "grep"]
  assert evaluate.external_commands("ts", "execFileSync(\"git\", []); spawn( 'ls' ); spawnSync(\x60./x\x60)") == ["./x", "git", "ls"]
}

test types_render_for_xsh_typescript_and_the_schema {
  let record = bindings.parse_type("{items: List[{name: Str, size: Int?}], next: Cursor?}")?
  assert record.xsh == "{items: List[{name: Str, size: Int?}], next: Cursor?}"
  assert record.ts == "{ items: ({ name: string; size: number | null })[]; next: Cursor | null }"
  assert record.schema == "{\"record\": [[\"items\", {\"list\": {\"record\": [[\"name\", \"Str\"], [\"size\", {\"optional\": \"Int\"}]]}}], [\"next\", {\"optional\": {\"ref\": \"Cursor\"}}]]}"
  let listed = bindings.parse_type("List[Entry?]")?
  assert [listed.xsh, listed.ts, listed.schema] == ["List[Entry?]", "(Entry | null)[]", "{\"list\": {\"optional\": {\"ref\": \"Entry\"}}}"]
  assert bindings.parse_type("List[Str") is Err(_)
  assert bindings.parse_type("Str Int") is Err(_)
  assert bindings.parse_type("Map<Str>") is Err(_)
}

test repair_prompt_and_sections_count_code_points {
  let original = "ctx\n## Your task\n\nT\n\n## Facts for this task\n\nF\n\n## How your program runs\n\nR é\n"
  let previous = [parity.Previous(code: "code1", feedback: "fb1"), parity.Previous(code: "c2", feedback: "")]
  let prompt = parity.repair_prompt(original, previous, "xsh")
  assert prompt == original + "\nYour previous answer:\n\n\x60\x60\x60xsh\ncode1\n\x60\x60\x60\n\nIt failed:\n\nfb1\n\nYour previous answer:\n\n\x60\x60\x60xsh\nc2\n\x60\x60\x60\n\nIt failed:\n\n\n\nReply with a corrected program in one \x60\x60\x60xsh code block, and nothing else.\n"
  assert parity.prompt_sections(prompt) == parity.Sections(context_chars: 4, task_chars: 17, facts_chars: 27, run_chars: 31, feedback_chars: 185)
  assert parity.prompt_sections("no marks é") == parity.Sections(context_chars: 0, task_chars: 0, facts_chars: 0, run_chars: 11, feedback_chars: 0)
}

test a_trial_continues_only_after_feedback_below_three_programs {
  assert parity.continues(0, "rejected", "err")
  assert parity.continues(1, "failed", "exit 3")
  assert !parity.continues(2, "rejected", "err")
  assert !parity.continues(0, "wrong", null)
  assert !parity.continues(0, "correct", null)
  assert !parity.continues(0, "infra-error", null)
}

test only_the_check_summary_timings_are_blanked {
  let line = "err[x]: y\nxsht check: 1 file in 0.02s (thread time by stage: discover 0.00s, load 0.01s, check 0.01s)"
  let slower = "err[x]: y\nxsht check: 1 file in 10.20s (thread time by stage: discover 0.01s, load 3.01s, check 7.18s)"
  assert parity.without_check_timing(line) == parity.without_check_timing(slower)
  assert parity.without_check_timing(line) != parity.without_check_timing(slower.replace("err[x]", with: "err[z]"))
  assert parity.without_check_timing("took 0.02s") == "took 0.02s"
}

test tree_effects_classify_like_fixtures {
  let file_entry = evaluate.Entry(kind: "file", size: 1, sha256: "1", mode: 420, mtime_ns: 1, inode: 1, target: null)
  let before = evaluate.Snapshot(["a", "b", "c", "d"], {
    a: file_entry,
    b: evaluate.Entry(kind: "file", size: 1, sha256: "2", mode: 420, mtime_ns: 1, inode: 1, target: null),
    c: evaluate.Entry(kind: "dir", size: null, sha256: null, mode: 493, mtime_ns: null, inode: null, target: null),
    d: evaluate.Entry(kind: "symlink", size: null, sha256: null, mode: null, mtime_ns: null, inode: null, target: "x"),
  })
  let after = evaluate.Snapshot(["a", "b", "d", "e"], {
    a: evaluate.Entry(kind: "file", size: 1, sha256: "1", mode: 420, mtime_ns: 2, inode: 1, target: null),
    b: evaluate.Entry(kind: "file", size: 1, sha256: "3", mode: 420, mtime_ns: 1, inode: 1, target: null),
    d: evaluate.Entry(kind: "symlink", size: null, sha256: null, mode: null, mtime_ns: null, inode: null, target: "y"),
    e: evaluate.Entry(kind: "dir", size: null, sha256: null, mode: 493, mtime_ns: null, inode: null, target: null),
  })
  assert evaluate.tree_effects(before, after) == evaluate.Tree(created: ["e"], deleted: ["c"], modified: ["b", "d"], rewritten_same_content: ["a"])
  assert evaluate.snapshot_json(before)?.starts_with("{\"a\": {")
}

test guide_failures_quote_output_as_python_repr_does {
  assert pytext.repr("")? == "''"
  assert pytext.repr("a'b")? == "\"a'b\""
  assert pytext.repr("a'b\"c")? == "'a\\'b\"c'"
  assert pytext.repr("x\ny\u{1}\t\\z\u{7f}")? == "'x\\ny\\x01\\t\\\\z\\x7f'"
}

test python_strip_keeps_control_whitespace_parity {
  let common = "\t\u{a0}é\u{3000}\n"
  assert pytext.strip(common) == common.trim()
  assert pytext.rstrip(common) == common.trim_end()
  for control in ["\u{1c}", "\u{1d}", "\u{1e}", "\u{1f}"] {
    let inner = "é" + control + "x"
    let text = "\u{a0}" + control + " " + inner + "\t" + control + "\u{3000}"
    assert pytext.strip(text) == inner
    assert pytext.rstrip(text) == "\u{a0}" + control + " " + inner
    assert pytext.strip(control).is_empty()
    assert pytext.rstrip(control).is_empty()
  }

  let stops = "\u{200b} \u{1f}\u{feff}"
  assert pytext.strip("\n" + stops + "\t") == stops
  assert pytext.rstrip(stops + "\t") == stops
}
