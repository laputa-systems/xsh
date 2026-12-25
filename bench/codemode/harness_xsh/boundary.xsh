##! The container boundary: the pinned checker, the fixture service and the
##! program run, each a docker run with the same flags, retries and output limits.

use config
use pytext

const XSH_IMAGE = config.XSH_IMAGE
const TS_IMAGE_TAG = config.TS_IMAGE_TAG
const PATH_VALUE = "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
const CHECK_TIMEOUT = 300s
const DOCKER_TIMEOUT = 120s
const FIXTURE_TIMEOUT = 60s
const START_ATTEMPTS = 3
const SERVICE_READY_NS = 60000000000
const SERVICE_POLL = 50ms
const SERVICE_STOP_WAIT = 20s
const OUTPUT_LIMIT = 200000
const STARTED_AT = "{{.State.StartedAt}}"

## Docker could not start a container, the fixture service did not come up, or a contained fixture did not finish.
export error BoundaryError = Unstarted | ServiceDown | RepairFailed | FixtureFailed

## One container run as boundary.Execution records it; exit is null when it timed out.
export type Execution = {command: List[Str], exit: Int?, stdout: Str, stderr: Str, seconds: Float, timed_out: Bool}

## The pinned xsh and xsht binaries mounted into every XSH container.
export type Toolchain = {xsh: Path, xsht: Path}

## What a program run needs from its variant's setup.
export type Launch = {argv: List[Str], env: List[List[Str]], stdin: Path?, timeout: Duration}

## A started fixture service, for the run that joins its network.
export type ServiceRun = {spec: Str, directory: Path, harness: Path}

## A program run and the service ledger lines it left, the ready record excluded.
export type Ran = {execution: Execution, calls: List[Str]}

## boundary.container_name: a fresh container name for one kind of run.
export proc container_name(kind: Str) [fs, error] -> Result[Str, Error] {
  let digest = hash.sha256(bytes.read_at(p"/dev/urandom", 0, 16)?)
  Ok(f"codemode-{kind}-{digest.hex()[..12]}")
}

## boundary.base_flags: the docker run flags every container shares.
export proc base_flags(name: Str, network: Str) [process, error] -> Result[List[Str], Error] {
  let id = unix.id()?
  Ok([
    "docker", "run", "--rm", "--name", name, "--network", network,
    "--cpus", config.CONTAINER_CPUS, "--memory", config.CONTAINER_MEMORY, "--pids-limit", config.CONTAINER_PIDS,
    "--read-only", "--tmpfs", "/tmp:rw,exec,size=256m,mode=1777", "--user", f"{id.uid}:{id.gid}",
    "--security-opt", "no-new-privileges", "--cap-drop", "ALL",
    "-e", "HOME=/tmp", "-e", "TMPDIR=/tmp", "-e", f"PATH={PATH_VALUE}", "-e", "LANG=C.UTF-8",
  ])
}

## boundary.xsh_mounts: the pinned toolchain mounted read-only and the masked interpreters.
export pure xsh_mounts(toolchain: Toolchain) -> List[Str] {
  var mounts = ["-v", f"{toolchain.xsh}:/usr/local/bin/xsh:ro", "-v", f"{toolchain.xsht}:/usr/local/bin/xsht:ro"]
  for masked in config.MASKED_INTERPRETERS {
    mounts += ["-v", f"/dev/null:{masked}:ro"]
  }
  mounts
}

## boundary.clip: decode with replacement and cut at OUTPUT_LIMIT characters.
export pure clip(data: Bytes) -> Result[Str, Error] {
  let decoded = data.decode_lossy()
  if decoded.count_chars() > OUTPUT_LIMIT {
    return Ok(decoded[..OUTPUT_LIMIT] + f"\n[output truncated at {OUTPUT_LIMIT} characters]\n")
  }
  Ok(decoded)
}

proc kill_container(name: Str) [process, error] {
  let _ = try run.capture --text --timeout=DOCKER_TIMEOUT docker kill $name
  let _ = try run.capture --text --timeout=DOCKER_TIMEOUT docker rm -f $name
}

proc started(name: Str) [process, error] -> Result[Bool] {
  let found = run.capture --text --timeout=DOCKER_TIMEOUT docker inspect -f $STARTED_AT $name
  Ok(found.status.ok and !found.stdout.trim().starts_with("0001-01-01"))
}

proc seconds_since(start: Int) [time, error] -> Result[Float] {
  Ok((time.monotonic()? - start).float() / 1000000000.0)
}

pure renamed(command: List[Str], name: Str, attempt_name: Str) -> List[Str] {
  [if part == name { attempt_name } else { part } for part in command]
}

## boundary.execute: one container run, restarted when docker could not start it.
export proc execute(command: List[Str], name: Str, timeout: Duration, stdin: Path?) [fs, process, time, error] -> Result[Execution, Error] {
  for attempt in range(START_ATTEMPTS) {
    let attempt_name = if attempt == 0 { name } else { f"{name}-r{attempt}" }
    let argv = renamed(command, name, attempt_name)
    let outcome = tempdir scratch {
      let stdout = fp"{scratch}/stdout"
      let stderr = fp"{scratch}/stderr"
      let plan = if let source = stdin {
        process.command_argv(argv[0], argv, stdin: source, stdout:, stderr:)
      } else {
        process.command_argv(argv[0], argv, stdin: b"", stdout:, stderr:)
      }
      let clock = time.monotonic()?
      let handle = spawn plan?
      let finished = process.wait_timeout([handle], timeout)?
      if finished == null {
        handle.cancel(signal: "KILL", kill_after: 0ms)
      }
      let seconds = seconds_since(clock)?
      let out = clip(stdout.read_bytes()?)?
      let err = clip(stderr.read_bytes()?)?
      if let done = finished {
        let exit = if done.status.exited() { done.status.exit_code()? } else { -done.status.signal_number()? }
        let unstarted = exit == 125 and "docker" in err.lower()
        let ran: Execution? = if unstarted { null } else { Execution(command: argv, exit:, stdout: out, stderr: err, seconds:, timed_out: false) }
        ran
      } else {
        let ran = started(attempt_name)?
        kill_container(attempt_name)
        let timed: Execution? = if ran { Execution(command: argv, exit: null, stdout: out, stderr: err, seconds:, timed_out: true) } else { null }
        timed
      }
    }?
    if let execution = outcome {
      return Ok(execution)
    }
  }
  Err(BoundaryError.Unstarted(f"docker did not start {name} in {START_ATTEMPTS} attempts"))
}

## boundary.check_xsh: xsht check of /task/main.xsh with no network.
export proc check_xsh(program: Path, toolchain: Toolchain) [fs, process, time, error] -> Result[Execution, Error] {
  let name = container_name("check")?
  let command = [@base_flags(name, "none")?, @xsh_mounts(toolchain), "-v", f"{program}:/task:ro", "-w", "/task", XSH_IMAGE, "xsht", "check", "/task/main.xsh"]
  execute(command, name, CHECK_TIMEOUT, null)
}

## xsht lint --fix of /task/main.xsh in place, limited to the toolchain's own exact repairs.
export proc repair_xsh(program: Path, toolchain: Toolchain) [fs, process, time, error] -> Result[Execution, Error] {
  let name = container_name("repair")?
  let command = [
    @base_flags(name, "none")?, @xsh_mounts(toolchain), "-v", f"{program}:/task", "-w", "/task", XSH_IMAGE,
    "xsht", "lint", "--fix", "--only", "exact", "/task/main.xsh",
  ]
  execute(command, name, CHECK_TIMEOUT, null)
}

## boundary.run_xsht: the pinned xsht on the host, or in the pinned image when the host cannot execute it.
export proc run_xsht(arguments: List[Str], toolchain: Toolchain, timeout: Duration) [fs, process, time, error] -> Result[Execution, Error] {
  let xsht = toolchain.xsht
  let clock = time.monotonic()?
  match try run.capture --text --timeout=timeout $xsht @arguments {
    Ok(ran) => {
      return Ok(Execution(
        command: [xsht.display(), @arguments], exit: ran.status.exit_code()?, stdout: ran.stdout, stderr: ran.stderr,
        seconds: seconds_since(clock)?, timed_out: false,
      ))
    }
    Err(ProcessError.ExecFailure {..}) => {}
    Err(failure) => {
      return Err(failure)
    }
  }
  let name = container_name("xsht")?
  let command = [@base_flags(name, "none")?, @xsh_mounts(toolchain), XSH_IMAGE, "xsht", @arguments]
  let ran = execute(command, name, timeout, null)?
  guard !ran.timed_out else {
    fail f"xsht {arguments.join(" ")} ran longer than {timeout}"
  }
  Ok(ran)
}

## boundary.check_ts: tsc over the program's tsconfig.json.
export proc check_ts(program: Path) [fs, process, time, error] -> Result[Execution, Error] {
  let name = container_name("check")?
  let command = [@base_flags(name, "none")?, "-v", f"{program}:/task:ro", "-w", "/task", TS_IMAGE_TAG, "/opt/ts/node_modules/.bin/tsc", "-p", "/task/tsconfig.json", "--pretty", "false"]
  execute(command, name, CHECK_TIMEOUT, null)
}

## The container command of run_fixture.
export proc fixture_command(name: Str, command: Str, task: Path, variant: Str, work: Path, extra: Path, harness: Path, host: Path) [process, error] -> Result[List[Str], Error] {
  Ok([
    @base_flags(name, "none")?, "-v", f"{harness}:/codemode/harness:ro", "-v", f"{host}:/codemode/harness_xsh/fixture_host.py:ro",
    "-v", f"{task}:/task:ro", "-v", f"{work}:/fixture/work", "-v", f"{extra.parent()}:/fixture/extra", XSH_IMAGE,
    "python3", "-I", "-B", "/codemode/harness_xsh/fixture_host.py", command, "/task", variant, "/fixture/work", f"/fixture/extra/{extra.name()}",
  ])
}

## A task fixture's setup or judge, with no network and no view of the host beyond the task, `work` and `extra`'s directory.
export proc run_fixture(command: Str, task: Path, variant: Str, work: Path, extra: Path, harness: Path, host: Path) [fs, process, time, error] -> Result[Execution, Error] {
  let name = container_name("fixture")?
  execute(fixture_command(name, command, task, variant, work, extra, harness, host)?, name, FIXTURE_TIMEOUT, null)
}

proc ledger(file: Path) [fs, error] -> Result[List[Str]] {
  guard file.exists() else {
    return Ok([])
  }
  let lines = [line for line in pytext.splitlines(file.read_text()?) if !pytext.strip(line).is_empty()]
  Ok([line for line in lines if !(json.get(json.decode(line)?, ["ready"], false) == true)])
}

proc program_command(arm: Str, program: Path, work: Path, launch: Launch, toolchain: Toolchain, network: Str, name: Str) [process, error] -> Result[List[Str]] {
  var flags = [@base_flags(name, network)?, "-v", f"{program}:/task:ro", "-v", f"{work}:/work", "-w", "/work"]
  for pair in launch.env {
    flags += ["-e", f"{pair[0]}={pair[1]}"]
  }
  if launch.stdin != null {
    flags += ["-i"]
  }
  if arm == "xsh" {
    let tail = if launch.argv.is_empty() { [] } else { ["--", @launch.argv] }
    return Ok([@flags, @xsh_mounts(toolchain), XSH_IMAGE, "xsh", "/task/main.xsh", @tail])
  }
  Ok([@flags, TS_IMAGE_TAG, "node", "/task/main.mts", @launch.argv])
}

## boundary.run_program without a service: the program alone with no network.
export proc run_alone(arm: Str, program: Path, work: Path, launch: Launch, toolchain: Toolchain) [fs, process, time, error] -> Result[Ran, Error] {
  let name = container_name("run")?
  let command = program_command(arm, program, work, launch, toolchain, "none", name)?
  Ok(Ran(execute(command, name, launch.timeout + 10s, launch.stdin)?, []))
}

proc stop_service(name: Str, handle: ProcessHandle) [process, error] {
  let _ = run.capture --text docker stop -t 2 $name
  if process.wait_timeout([handle], SERVICE_STOP_WAIT)? == null {
    kill_container(name)
    guard process.wait_timeout([handle], SERVICE_STOP_WAIT)? != null else {
      fail f"the fixture service container {name} did not exit"
    }
  }
}

## A running fixture service: its container name, the process holding its stdin and the ledger it writes.
export type Service = {name: Str, handle: ProcessHandle, calls: Path}

## boundary.start_service: the service container named `name`, ready to take a program on its network.
export proc start_service(name: Str, service: ServiceRun) [fs, process, time, error] -> Result[Service, Error] {
  let directory = service.directory
  directory.mkdir()
  let spec = fp"{directory}/spec.json"
  spec.write(service.spec)
  let record = fp"{directory}/calls.jsonl"
  let stderr = fp"{directory}/service.stderr"
  let command = [@base_flags(name, "none")?, "-i", "-v", f"{service.harness}/service.mjs:/svc/service.mjs:ro", TS_IMAGE_TAG, "node", "/svc/service.mjs", "8080"]
  let handle = spawn process.command_argv(command[0], command, stdin: spec, stdout: record, stderr:)?
  let deadline = time.monotonic()? + SERVICE_READY_NS
  var ready = false
  while !ready and time.monotonic()? < deadline {
    if record.exists() and "\"ready\":true" in record.read_text()? {
      ready = true
    } else if process.wait_timeout([handle], SERVICE_POLL)? != null {
      let text = stderr.read_bytes()?.decode_lossy()
      let tail = if text.count_chars() > 2000 { text[text.count_chars() - 2000..] } else { text }
      return Err(BoundaryError.ServiceDown(f"the fixture service exited early: {tail}"))
    }
  }
  if !ready {
    kill_container(name)
    handle.cancel(signal: "KILL", kill_after: 0ms)
    return Err(BoundaryError.ServiceDown("the fixture service did not become ready"))
  }
  Ok(Service(name:, handle:, calls: record))
}

## Service.stop.
export proc stop(service: Service) [process, error] {
  stop_service(service.name, service.handle)
}

## Service.calls: the ledger lines the service wrote, the ready record excluded.
export proc calls(service: Service) [fs, error] -> Result[List[Str], Error] {
  ledger(service.calls)
}

## boundary.start_service, then run_program on the service's network, then Service.stop and Service.calls.
export proc run_with_service(arm: Str, program: Path, work: Path, launch: Launch, toolchain: Toolchain, service: ServiceRun) [fs, process, time, error] -> Result[Ran, Error] {
  let name = container_name("svc")?
  let run_name = container_name("run")?
  let run_command = program_command(arm, program, work, launch, toolchain, f"container:{name}", run_name)?
  let hosted = start_service(name, service)?
  let execution = execute(run_command, run_name, launch.timeout + 10s, launch.stdin)
  stop(hosted)
  Ok(Ran(execution?, calls(hosted)?))
}
