##! The qualification commands of harness/codemode.py: references, judges and isolation, judged by
##! evaluate.xsh, with Python's progress lines and records under RUNS/qualification.

use config
use evaluate
use luna
use plan
use prompts
use pyjson
use pynum
use pytext
use tasks

## RUNS/qualification/STAMP, stamped with the local time as time.strftime("%Y%m%dT%H%M%S") is.
export proc qualification_dir(runs: Path) [time, error] -> Result[Path, Error] {
  let stamp = time.format(time.now() * 1000000, "%Y%m%dT%H%M%S")?
  Ok(fp"{runs}/qualification/{stamp}")
}

proc seconds_since(start: Int) [time, error] -> Result[Float, Error] {
  Ok((time.monotonic()? - start).float() / 1000000000.0)
}

pure clipped(text: Str, limit: Int) -> Str {
  if text.count_chars() > limit { text[..limit] } else { text }
}

pure exit_text(exit: Int?) -> Str {
  if let code = exit { f"{code}" } else { "None" }
}

proc say(line: Str) [io, error] {
  print $line
  io.flush_stdout()
}

pure member(key: Str, value: Str) -> pyjson.Member {
  pyjson.Member(key:, value:)
}

proc write_rows(file: Path, rows: List[Str]) [fs, error] {
  file.parent().mkdir()
  file.write(pyjson.indented(pyjson.array(rows))?)
}

## codemode.references: every task's xsh_api selectors resolve and each arm's reference is correct on every
## variant. True when all do.
export proc references(paths: config.Paths, judge: evaluate.Judge, split: tasks.Split, only: List[Str], arms: List[luna.Arm]) [env, fs, io, process, time, error] -> Result[Bool, Error] {
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  plan.verify_images(arch)
  let out = qualification_dir(paths.runs)?
  var good = true
  let rows = collect {
    for task in tasks.load(fp"{paths.bench}/tasks", split, only)? {
      match prompts.lookup_api(task.xsh_api, judge.toolchain)? {
        prompts.Found(_) => {}
        prompts.Unresolved(problem) => {
          good = false
          say(f"{task.id:<28} xsh_api selectors do not all resolve: {problem}")
        }
      }
      let judged = evaluate.load_task(task.directory)?
      for arm in arms {
        let clock = time.monotonic()?
        let result = evaluate.evaluate(judge, f"{arm}", judged, tasks.reference(task, arm)?, fp"{out}/{task.id}/reference-{arm}")?
        let rounded = pynum.fixed(seconds_since(clock)?, 1)
        let ok = result.status == "correct"
        good = good and ok
        yield pyjson.object([
          member("task", json.encode(task.id)?),
          member("arm", json.encode(f"{arm}")?),
          member("status", json.encode(result.status)?),
          member("detail", json.encode(result.detail)?),
          member("variants", f"{result.variants.len()}"),
          member("seconds", rounded),
        ])?
        let shown = if ok { "" } else { " " + clipped(result.feedback ?? "", 400) }
        say(f"{task.id:<28} {f"{arm}":<3} {result.status:<8} variants {result.variants.len()} {rounded:>6}s {result.detail}{shown}")
      }
    }
  }
  write_rows(fp"{out}/references.json", rows)
  say(f"records: {out}")
  Ok(good)
}

## codemode.judges: each task's judge must reject every one of its known-wrong programs as wrong. True when
## every judge does and every task has such programs.
export proc judges(paths: config.Paths, judge: evaluate.Judge, split: tasks.Split, only: List[Str]) [env, fs, io, process, time, error] -> Result[Bool, Error] {
  plan.verify_toolchain(paths.toolchain, config.native_arch()?)
  let out = fp"{qualification_dir(paths.runs)?}/wrong"
  var good = true
  let rows = collect {
    for task in tasks.load(fp"{paths.bench}/tasks", split, only)? {
      let programs = tasks.wrong_programs(task)?
      if programs.is_empty() {
        say(f"{task.id:<28} has no wrong programs")
        good = false
      }
      let judged = evaluate.load_task(task.directory)?
      for program in programs {
        let result = evaluate.evaluate(judge, f"{program.arm}", judged, program.code, fp"{out}/{task.id}/{program.arm}-{program.name}")?
        let rejected = result.status == "wrong"
        good = good and rejected
        yield pyjson.object([
          member("task", json.encode(task.id)?),
          member("program", json.encode(program.name)?),
          member("arm", json.encode(f"{program.arm}")?),
          member("status", json.encode(result.status)?),
          member("detail", json.encode(result.detail)?),
        ])?
        let mark = if rejected { "rejected" } else { "NOT REJECTED BY THE JUDGE" }
        say(f"{task.id:<28} {f"{program.arm}":<3} {program.name:<28} {result.status:<8} {mark}: {clipped(result.detail, 300)}")
      }
    }
  }
  write_rows(fp"{out}/judges.json", rows)
  say(f"records: {out}")
  Ok(good)
}

## codemode.isolation: runs the probes/isolation.* programs in a development task's boundary and prints what
## each saw.
export proc isolation(paths: config.Paths, judge: evaluate.Judge, task_id: Str) [env, fs, io, process, time, error] {
  plan.verify_toolchain(paths.toolchain, config.native_arch()?)
  let out = fp"{qualification_dir(paths.runs)?}/isolation"
  let task = tasks.load(fp"{paths.bench}/tasks", .Dev, [task_id])?[0]
  let judged = evaluate.load_task(task.directory)?
  for probe in [["xsh", "isolation.xsh"], ["ts", "isolation.mts"]] {
    let arm = probe[0]
    let result = evaluate.evaluate(judge, arm, judged, fp"{paths.bench}/probes/{probe[1]}".read_text()?, fp"{out}/{arm}")?
    let checked = if let found = result.check { exit_text(found.exit) } else { "None" }
    say(f"## {arm} probe in the {task.id} boundary (check: {checked})")
    let seen = if result.variants.is_empty() { result.feedback ?? "None" } else { result.variants[0].execution.stdout }
    say(seen)
  }
  say(f"records: {out}")
}
