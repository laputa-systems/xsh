##! Test support: runs a scenario in private user, mount and network
##! namespaces from an ordinary test, as root of the user namespace for any
##! caller. A server that drops group privileges, like dnsmasq, cannot do so
##! inside a user namespace, so `execute_as_real_root` omits it and needs real
##! root with network administration. The scenario's steps are the driver's;
##! this module only writes the scenario file, enters the namespaces and
##! returns the directory the driver filled. A kernel that refuses the
##! namespaces skips the test with the reason, never passes it.
use tests.support.dhcp_types as types

## An empty step of the given action, to be refined with field updates.
export pure step(action: Str) -> types.Step {
  types.Step(do: action, name: null, file: null, ms: null, args: [], text: null, signal: null, side: null)
}

## Starts the scripted XSH server with the script file `script`.
export pure server_xsh(script: Path) -> types.Step {
  {...step("server_xsh"), file: script.display()}
}

## Starts dnsmasq on the server end with the extra command-line `flags`.
export pure dnsmasq(flags: List[Str]) -> types.Step {
  {...step("dnsmasq"), args: flags}
}

## Records one side's frames into the pcap `file` with tcpdump.
export pure tcpdump(side: Str, file: Str) -> types.Step {
  {...step("tcpdump"), side: side, file: file}
}

## Records the frames of one side into the pcap `file`.
export pure capture(side: Str, file: Str) -> types.Step {
  {...step("capture"), side: side, file: file}
}

## Waits `ms` milliseconds.
export pure sleep(ms: Int) -> types.Step {
  {...step("sleep"), ms: ms}
}

## Waits until `file` contains `text`, for at most `ms` milliseconds.
export pure wait_for(file: Str, text: Str, ms: Int) -> types.Step {
  {...step("wait_for"), file: file, text: text, ms: ms}
}

## Runs the minimal probe client with the transaction id `xid`.
export pure probe(xid: Int) -> types.Step {
  {...step("probe"), text: f"{xid}"}
}

## Writes a snapshot of the client namespace named `name`.
export pure snapshot(name: Str) -> types.Step {
  {...step("snapshot"), name: name}
}

## Waits for the client's address and route, then snapshots the observed state.
export pure snapshot_bound(name: Str, address: Str, gateway: Str, ms: Int) -> types.Step {
  {...step("snapshot_bound"), name: name, file: address, text: gateway, ms: ms}
}

## A scenario's directory, or why the environment cannot run it.
export enum Run { Ran(Path), Unavailable(Str) }

## Runs `steps` in a fresh world below the test's temporary directory and
## returns that directory, or null after skipping the test.
export proc execute(ctx: TestContext, name: Str, steps: List[types.Step]) [fs, process, env, error] -> Result[Path?, Error] {
  match run_scenario(ctx, name, steps, true)? {
    Ran(dir) => Ok(dir)
    Unavailable(reason) => {
      test.skip(reason)
      Ok(null)
    }
  }
}

## Like `execute`, but without a user namespace, for a server that must drop
## group privileges. Returns why it cannot run unless the caller is root and
## may build mount and network namespaces; the caller skips with that reason.
export proc execute_as_real_root(ctx: TestContext, name: Str, steps: List[types.Step]) [fs, process, env, error] -> Result[Run, Error] {
  guard unix.id()?.uid == 0 else {
    return Ok(.Unavailable("this scenario needs real root, because its server drops group privileges"))
  }
  run_scenario(ctx, name, steps, false)
}

## Namespace launch failures are currently reported as a spawn error with a
## step-specific message, not a typed errno. Recognize only known refusals.
export pure namespace_setup_refused(spawn_error: Bool, message: Str) -> Bool {
  spawn_error and message in [
    "write failed /proc/self/setgroups: Permission denied",
    "unshare failed: Operation not permitted",
    "unshare failed: Permission denied",
  ]
}

## Classify the outcome of the driver, never its arbitrary diagnostic text.
export proc classify_driver(name: Str, dir: Path, log: Path, outcome: Result[Status, Error], aborted = false) [fs, error] -> Result[Run, Error] {
  match outcome {
    Err(failure) => {
      if namespace_setup_refused(failure is ProcessError.Spawn, failure.message) {
        return Ok(.Unavailable("the kernel refuses user, mount and network namespaces"))
      }
      Err(failure)
    }
    Ok(status) => {
      if aborted {
        return Ok(.Ran(dir)) when status.shell_code()? == 137
        return Err(error.failure(f"scenario {name} was not killed ({status.shell_code()?}): {log.read_text()?}"))
      }
      return Ok(.Ran(dir)) when status.exited_with(0)
      Err(error.failure(f"scenario {name} failed ({status.shell_code()?}): {log.read_text()?}"))
    }
  }
}

## A refusal receipt is produced only by the isolated route-netlink probe.
export pure route_probe_refused(status: Status, output: Str, diagnostics: Str) -> Bool {
  status.exited_with(92) and output == "DHCP route netlink refused\n" and diagnostics == ""
}

## Checks the same route-netlink open used to create the veth, inside a
## separately owned namespace with exactly the driver's namespace mapping.
## A successful open does not waive any subsequent scenario assertion.
export proc route_netlink_unavailable(ctx: TestContext, mapped: Bool) [fs, process, error] -> Result[Str?, Error] {
  let dir = test.temp_dir(ctx, name: "dhcp-route-probe")?
  let out = fp"{dir}/probe.out"
  let err = fp"{dir}/probe.err"
  let probe_file = fp"{ctx.core_dir}/tests/support/dhcp_route_probe.xsh"
  let plan = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, probe_file],
    dir,
    {XSH_MODULE_PATH: ctx.core_dir, LC_ALL: "C", XSH_EXECUTION_PHRASE: ""},
    b"",
    out,
    err,
    timeout: 5s,
  )
  let kinds = if mapped { ["user", "mnt", "net"] } else { ["mnt", "net"] }
  match linux.run_in_namespaces(plan, unshare: kinds, map_root_user: mapped) {
    Err(failure) => {
      return Ok("the kernel refuses user, mount and network namespaces") when namespace_setup_refused(failure is ProcessError.Spawn, failure.message)
      Err(failure)
    }
    Ok(status) => {
      let output = out.read_text()?
      let diagnostics = err.read_text()?
      return Ok("the kernel refuses route netlink sockets") when route_probe_refused(status, output, diagnostics)
      return Ok(null) when status.exited_with(0) and output == "" and diagnostics == ""
      Err(error.failure(f"DHCP route netlink probe failed ({status.shell_code()?}): {output}{diagnostics}"))
    }
  }
}

proc run_scenario(ctx: TestContext, name: Str, steps: List[types.Step], mapped: Bool) [fs, process, env, error] -> Result[Run, Error] {
  guard system.uname()?.sysname == "Linux" else {
    return Ok(.Unavailable("DHCP scenarios require Linux namespaces"))
  }
  if let reason = route_netlink_unavailable(ctx, mapped)? {
    return Ok(.Unavailable(reason))
  }
  let launch = launch_driver(ctx, name, steps, mapped)?
  classify_driver(name, launch.dir, launch.log, launch.outcome)
}

type Launch = {dir: Path, log: Path, outcome: Result[Status, Error]}

proc launch_driver(ctx: TestContext, name: Str, steps: List[types.Step], mapped: Bool) [fs, process, error] -> Result[Launch, Error] {
  let dir = test.temp_dir(ctx, name:)?
  let scenario = types.Scenario(xsh: ctx.xsh_bin.display(), core: ctx.core_dir.display(), dir: dir.display(), steps:)
  let file = fp"{dir}/scenario.json"
  file.write(json.encode(scenario)?)
  let log = fp"{dir}/driver.log"
  let plan = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, fp"{ctx.core_dir}/tests/support/dhcp_driver.xsh", file],
    dir,
    {XSH_MODULE_PATH: ctx.core_dir, LC_ALL: "C", XSH_EXECUTION_PHRASE: ""},
    b"",
    log,
    log,
    timeout: 120s,
  )
  let kinds = if mapped { ["user", "mnt", "net"] } else { ["mnt", "net"] }
  Launch(dir:, log:, outcome: linux.run_in_namespaces(plan, unshare: kinds, map_root_user: mapped))
}

## Runs `steps` like `execute`, for steps that end with `abort`: the driver
## must die by SIGKILL. Returns the scenario directory, or null after skipping.
export proc execute_aborted(ctx: TestContext, name: Str, steps: List[types.Step]) [fs, process, env, error] -> Result[Path?, Error] {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("DHCP scenarios require Linux namespaces")
    return Ok(null)
  }
  if let reason = route_netlink_unavailable(ctx, true)? {
    test.skip(reason)
    return Ok(null)
  }
  let launch = launch_driver(ctx, name, steps, true)?
  match classify_driver(name, launch.dir, launch.log, launch.outcome, aborted: true)? {
    Ran(dir) => Ok(dir)
    Unavailable(reason) => {
      test.skip(reason)
      Ok(null)
    }
  }
}

## Kills the driver itself with SIGKILL.
export pure abort() -> types.Step {
  step("abort")
}

## Starts the supervised client with `args` (`{dir}` stands for the scenario
## directory) as the job `name`.
export pure client(name: Str, args: List[Str]) -> types.Step {
  {...step("client"), name: name, args: args}
}

## Runs the applet `file` (such as `ifup`) with `args` to completion; its
## output and status land in `NAME.out` and `NAME.status`.
export pure run_applet(file: Str, name: Str, args: List[Str]) -> types.Step {
  {...step("applet"), file: file, name: name, args: args}
}

## Writes `text` to the scenario file `file`.
export pure write(file: Str, text: Str) -> types.Step {
  {...step("write"), file: file, text: text}
}

## Runs a fixture action (`link_add_dummy`, `address_add4`, ...) in the client
## namespace.
export pure fixture(action: Str, args: List[Str]) -> types.Step {
  {...step("fixture"), file: action, args: args}
}

## Deletes and recreates the veth pair, which gives the client end a new index.
export pure recreate() -> types.Step {
  step("recreate")
}

## Configures the address and brings the server end up after recreation.
export pure server_link_up() -> types.Step {
  step("server_link_up")
}

## Signals the job `name`.
export pure kill(name: Str, signal: Str) -> types.Step {
  {...step("kill"), name: name, signal: signal}
}

## Takes the client end down (`down`) or up (`up`).
export pure link(state: Str) -> types.Step {
  {...step("link"), text: state}
}

## Copies the scenario file `source` to `target`, to keep a moment of a file
## that later changes.
export pure copy(source: Str, target: Str) -> types.Step {
  {...step("copy"), file: source, text: target}
}

## Stops the server job `name` with a kill.
export pure server_stop(name: Str) -> types.Step {
  {...step("server_stop"), name: name, signal: "KILL"}
}

## Samples the CPU time, resident memory, context switches and descriptors of
## the job `name` before and after `ms` milliseconds into `measure-NAME.json`.
export pure measure(name: Str, ms: Int) -> types.Step {
  {...step("measure"), name: name, ms: ms}
}

## Prints a `VMMARK text` line, which a host driving a virtual machine reads
## from the serial console to know a stage has been reached.
export pure mark(text: Str) -> types.Step {
  {...step("mark"), text: text}
}

## Samples the monotonic, boot, wall and hardware clocks every 100 ms for `ms`
## milliseconds into `file`.
export pure sample_clocks(file: Str, ms: Int) -> types.Step {
  {...step("sample"), file: file, ms: ms}
}

## Steps the wall clock by `ms` milliseconds (negative to go back). Only for a
## disposable machine.
export pure wall_step(ms: Int) -> types.Step {
  {...step("wall_step"), ms: ms}
}
