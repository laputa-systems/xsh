const rules = "lint.command-signature,lint.command-signature-advisory"
const flags = "-b\n  -c\n  -t\n  -z\n  --binary\n  --check\n  --tag\n  --text\n  --zero\n  --quiet\n  --status\n  --strict\n  --warn\n  --ignore-missing\n"

type Captured = {status: Status, stdout: Str, stderr: Str}

type SignatureCase = {
  config: Str,
  source: Str,
  status: Int,
  headers: List[Str],
  labels: List[Str],
  locations: List[Str],
}

pure signature(name: Str, reviewed: Str, pinned: Str, complete: Bool) -> Str {
  f"[command-signature.{name}]\nreviewed-version = {reviewed}\npinned-version = {pinned}\ncomplete = {complete}\nflags = {flags}"
}

pure headers(stderr: Str) -> List[Str] {
  collect {
    for line in stderr.lines() {
      yield line when line.starts_with("warn[") or line.starts_with("err[") or line.starts_with("note[")
    }
  }
}

proc assert_diagnostics(reported: Captured, case: SignatureCase) {
  assert reported.status.exited_with(case.status), case.source + reported.stderr
  assert headers(reported.stderr) == case.headers, reported.stderr
  let labels = [line.trim() for line in reported.stderr.lines() if line.trim().starts_with("^")]
  assert labels == case.labels, reported.stderr
  let locations = [line.trim().split("/")[-1] for line in reported.stderr.lines() if "command.xsh:" in line]
  assert locations == case.locations, reported.stderr
  assert "help: " not in reported.stderr, reported.stderr
}

proc expect_signature(root: Path, case: SignatureCase) [fs, process, env, error] {
  let file = fp"{root}/command.xsh"
  let config = fp"{root}/xsht-config.ini"
  config.write(case.config)
  file.write(case.source)
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), case.source + checked.stderr
  let reported = run.capture --text "xsht" lint --only $rules $file
  assert_diagnostics(reported, case)
  let fixed = run.capture --text "xsht" lint --fix --only $rules $file
  assert_diagnostics(fixed, case)
  assert file.read_text()? == case.source
  assert config.read_text()? == case.config
}

test test_command_signature_checks_complete_and_incomplete_versions { |ctx|
  let root = test.temp_dir(ctx, name: "command-signature")?
  let complete = signature("sha256sum", "9.5", "9.5", true)
  for case in [
    SignatureCase(
      config: complete,
      source: "proc main() {\n  run sha256sum -bc --quiet --check -- --not-a-flag\n}\n",
      status: 0,
      headers: [],
      labels: [],
      locations: [],
    ),
    SignatureCase(
      config: complete,
      source: "proc main() {\n  run sha256sum --quite file\n}\n",
      status: 1,
      headers: [
        "err[lint.command-signature]: `sha256sum` has no listed flag `--quite`",
      ],
      labels: [
        "^^^^^^^ version 9.5 has no such flag",
      ],
      locations: [
        "command.xsh:2:17",
      ],
    ),
    SignatureCase(
      config: signature("sha256sum", "9.5", "9.5", false),
      source: "proc main() {\n  run sha256sum --anything -q\n}\n",
      status: 1,
      headers: [
        "warn[lint.command-signature-advisory]: `sha256sum` has no listed flag `--anything`",
        "warn[lint.command-signature-advisory]: `sha256sum` has no listed flag `-q`",
      ],
      labels: [
        "^^^^^^^^^^ the signature is partial",
        "^^ the signature is partial",
      ],
      locations: [
        "command.xsh:2:17",
        "command.xsh:2:28",
      ],
    ),
    SignatureCase(
      config: signature("sha256sum", "9.5", "9.6", true),
      source: "proc main() {\n  run sha256sum --quite\n}\n",
      status: 1,
      headers: [
        "warn[lint.command-signature-advisory]: `sha256sum` has no listed flag `--quite`",
      ],
      labels: [
        "^^^^^^^ the signature was reviewed for version 9.5 but version 9.6 is pinned",
      ],
      locations: [
        "command.xsh:2:17",
      ],
    ),
  ] {
    expect_signature(root, case)
  }
}

test test_command_signature_stops_at_dynamic_or_value_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "command-signature")?
  let complete = signature("sha256sum", "9.5", "9.5", true)
  for case in [
    SignatureCase(
      config: complete,
      source: r"""proc probe(tool: Str, command: List[Str], extra: List[Str]) {
  run @command --bogus
  run sha256sum @extra --bogus
  run sha256sum (tool) --bogus
  run other --bogus
}
proc main() {}
""",
      status: 0,
      headers: [],
      labels: [],
      locations: [],
    ),
    SignatureCase(
      config: complete + "value-flags = -o\n  --output\n",
      source: "proc main() {\n  run sha256sum -o -weird --output=-weird --output -weird -bo -weird file\n}\n",
      status: 0,
      headers: [],
      labels: [],
      locations: [],
    ),
  ] {
    expect_signature(root, case)
  }
}

test test_command_signature_handles_absent_tool_and_no_configuration { |ctx|
  let root = test.temp_dir(ctx, name: "command-signature")?
  for case in [
    SignatureCase(
      config: signature("xsh-46-absent-tool", "1", "1", true),
      source: "proc main() {\n  run xsh-46-absent-tool --bad\n}\n",
      status: 1,
      headers: [
        "err[lint.command-signature]: `xsh-46-absent-tool` has no listed flag `--bad`",
      ],
      labels: [
        "^^^^^ version 1 has no such flag",
      ],
      locations: [
        "command.xsh:2:26",
      ],
    ),
    SignatureCase(
      config: "",
      source: "proc main() {\n  run sha256sum --quite\n}\n",
      status: 0,
      headers: [],
      labels: [],
      locations: [],
    ),
  ] {
    expect_signature(root, case)
  }
}
