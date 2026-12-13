##! harness/guidecheck.py: runs every check of a guide's checks.json and every example of the guide in the
##! pinned XSH image, with no network, as the guide states them.

use boundary
use config
use pytext

const EXAMPLE = rx"(?s)```xsh\n(.*?)```\n\n```text\n(.*?)```"
const BOUNDARY_TIMEOUT = 120s

## One guide check: what it ran, whether the guide's statement held, and why.
export type Check = {name: Str, ok: Bool, detail: Str}

type Spec = {guide: Str, checks: List[Map[Any]]}

enum Expect: Str { Run = "run", Reject = "reject" }

type Item = {file: Str, expect: Expect, code: Str?, args: List[Str], status: Int, compare: Bool}

proc run_in_boundary(directory: Path, toolchain: boundary.Toolchain, argv: List[Str]) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let name = boundary.container_name("guide")?
  let command = [
    @boundary.base_flags(name, "none")?, @boundary.xsh_mounts(toolchain), "-v", f"{directory}:/task:ro", "-w", "/tmp",
    config.XSH_IMAGE, @argv,
  ]
  boundary.execute(command, name, BOUNDARY_TIMEOUT, null)
}

pure exit_text(exit: Int?) -> Str {
  if let code = exit { f"{code}" } else { "None" }
}

pure clipped(text: Str, limit: Int) -> Str {
  if text.count_chars() > limit { text[..limit] } else { text }
}

pure item(raw: Map[Any]) -> Result[Item, Error] {
  Ok(Item(
    file: raw.get("file")?.require()?,
    expect: raw.get("expect")?.require()?,
    code: (raw.get("code") ?? null).require()?,
    args: (raw.get("args") ?? []).require()?,
    status: (raw.get("status") ?? 0).require()?,
    compare: (raw.get("compare") ?? true).require()?,
  ))
}

pure named_code(code: Str?) -> Str? {
  guard let found = code else {
    return null
  }
  if found.is_empty() { null } else { found }
}

pure stem(file: Str) -> Str {
  let name = fp"{file}".name()
  let parts = name.split(".")
  if parts.len() > 1 and !parts[0].is_empty() { parts[..-1].join(".") } else { name }
}

proc check_one(directory: Path, toolchain: boundary.Toolchain, spec: Item) [fs, process, time, error] -> Result[Check, Error] {
  let file = spec.file
  let name = pytext.strip(f"{file} {spec.args.join(" ")}")
  let checked = run_in_boundary(directory, toolchain, ["xsht", "check", f"/task/{file}"])?
  let output = checked.stdout + checked.stderr
  if spec.expect == .Reject {
    guard checked.exit == 2 else {
      return Ok(Check(name:, ok: false, detail: f"xsht check exited {exit_text(checked.exit)}, expected 2"))
    }
    let code = named_code(spec.code)
    if let wanted = code {
      guard f"err[{wanted}]" in output else {
        return Ok(Check(name:, ok: false, detail: f"the rejection lacks {wanted}: {clipped(pytext.strip(output), 300)}"))
      }
    }
    let ran = run_in_boundary(directory, toolchain, ["xsh", f"/task/{file}"])?
    if ran.exit != 2 or !ran.stdout.is_empty() {
      return Ok(Check(name:, ok: false, detail: f"xsh exited {exit_text(ran.exit)} with output {pytext.repr(clipped(ran.stdout, 100))?}, expected 2 and none"))
    }
    return Ok(Check(name:, ok: true, detail: f"rejected with {code ?? "a check error"}; xsh exits 2 and runs nothing"))
  }
  if checked.exit != 0 {
    return Ok(Check(name:, ok: false, detail: f"xsht check exited {exit_text(checked.exit)}: {clipped(pytext.strip(output), 500)}"))
  }
  let tail = if spec.args.is_empty() { [] } else { ["--", @spec.args] }
  let ran = run_in_boundary(directory, toolchain, ["xsh", f"/task/{file}", @tail])?
  if ran.exit != spec.status {
    return Ok(Check(name:, ok: false, detail: f"xsh exited {exit_text(ran.exit)}, expected {spec.status}: {clipped(pytext.strip(ran.stderr), 500)}"))
  }
  let expected = fp"{directory}/{stem(file)}.out"
  if spec.compare and expected.exists() and ran.stdout != expected.read_text()? {
    return Ok(Check(name:, ok: false, detail: f"stdout differs:\n{ran.stdout}"))
  }
  Ok(Check(name:, ok: true, detail: "ran as stated"))
}

proc check_examples(guide: Path, scratch: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[List[Check], Error] {
  let text = guide.read_text()?
  let found = EXAMPLE.find(text)
  let spec = Item(file: "example.xsh", expect: .Run, code: null, args: [], status: 0, compare: true)
  let results: List[Check] = collect {
    for index in range(found.len()) {
      let groups = EXAMPLE.captures(found[index].text)
      let directory = fp"{scratch}/example-{index}"
      directory.mkdir()
      fp"{directory}/example.xsh".write(groups[1])
      fp"{directory}/example.out".write(groups[2])
      yield check_one(directory, toolchain, spec)?
    }
  }
  Ok(results)
}

proc fresh_scratch(root: Path, prefix: Str) [fs, error] -> Result[Path, Error] {
  root.mkdir()
  for _ in range(100) {
    let suffix = hash.sha256(bytes.read_at(p"/dev/urandom", 0, 16)?).hex()[..8]
    let candidate = fp"{root}/{prefix}{suffix}"
    continue when candidate.exists()
    candidate.mkdir()
    return Ok(candidate)
  }
  fail f"no fresh scratch directory under {root}"
}

## guidecheck.verify: every check of contexts/checks/STEM/checks.json, its xsht api selectors, then every
## example of the guide, in that order. Scratch copies go under RUNS/guide-checks.
export proc verify(contexts: Path, runs: Path, toolchain: boundary.Toolchain, context: Str) [fs, process, time, error] -> Result[List[Check], Error] {
  let guide = fp"{contexts}/{context}"
  let checks = fp"{contexts}/checks/{stem(context)}"
  let decoded = json.read(fp"{checks}/checks.json")?
  let spec = decoded.require(Spec)?
  guard spec.guide == context else {
    fail f"{checks}/checks.json checks {spec.guide}, not {context}"
  }
  let raw: Map[Any] = decoded.require()?
  let scratch = fresh_scratch(fp"{runs}/guide-checks", f"{stem(context)}-")?
  let copy = fp"{scratch}/checks"
  let _ = fs.copy_tree(checks, copy)?
  var results = [check_one(copy, toolchain, item(entry)?)? for entry in spec.checks]
  for selector in (raw.get("api") ?? []).require(List[Str])? {
    let found = run_in_boundary(copy, toolchain, ["xsht", "api", "--strict", selector])?
    results += [Check(name: f"xsht api {selector}", ok: found.exit == 0, detail: f"exit {exit_text(found.exit)}")]
  }
  for selector in (raw.get("plain") ?? []).require(List[Str])? {
    let found = run_in_boundary(copy, toolchain, ["xsht", "api", selector])?
    results += [Check(name: f"xsht api {selector}", ok: found.exit == 0 and !("api: " in found.stderr), detail: f"exit {exit_text(found.exit)}")]
  }
  for terms in (raw.get("search") ?? []).require(List[Str])? {
    let found = run_in_boundary(copy, toolchain, ["xsht", "api", f"search:{terms}"])?
    results += [Check(name: f"xsht api search:{terms}", ok: found.exit == 0 and "api: " in found.stdout, detail: f"exit {exit_text(found.exit)}")]
  }
  results += check_examples(guide, scratch, toolchain)?
  Ok(results)
}
