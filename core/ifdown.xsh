#!/bin/xsh
use lib.dhcp_live as live
use lib.net_state

error IfdownError = Usage : Usage | Config | Hook | State

type Interface = {
  logical: Str,
  family: Str,
  method: Str,
  address: Str,
  netmask: Str,
  gateway: Str,
  pre_down: List[Str],
  down: List[Str],
  post_down: List[Str],
}

type Config = {auto: List[Str], interfaces: List[Interface]}

type InterfaceSelection = {physical: Str, logical: Str}

pure empty_interface() -> Interface {
  let pre_down = []
  let down = []
  let post_down = []

  {
    logical: "",
    family: "",
    method: "",
    address: "",
    netmask: "",
    gateway: "",
    pre_down,
    down,
    post_down,
  }
}

pure empty_config() -> Config {
  let auto = []
  let interfaces: List[Interface] = []
  {auto, interfaces}
}

proc default_interfaces_path() [env] -> Result[Path] {
  let raw = env("XSH_IFUP_INTERFACES") ?? { |_|
    "/etc/network/interfaces"
  }
  fp"{raw}"
}

proc default_state_path() [env] -> Result[Path] {
  let raw = env("XSH_IFUP_STATE") ?? { |_|
    "/run/network/ifstate"
  }
  fp"{raw}"
}

pure first_word(line: Str) -> Str {
  let words = line.words()

  return "" when words.is_empty()

  words[0]
}

pure rest_after_word(line: Str) -> Str {
  let word = first_word(line)

  return "" when word == ""

  line.split("") |> drop(word.count_chars()).join("").trim()
}

pure add_unique(items: List[Str], item: Str) -> List[Str] {
  return items when item in items

  items.push(item)
}

pure glob_match(pattern: Str, text: Str) -> Bool {
  return true when pattern == "*"

  return pattern == text unless "*" in pattern

  let parts = pattern.split("*")

  return parts[1] in text when pattern.starts_with("*") and pattern.ends_with("*")

  return text.ends_with(parts[1]) when pattern.starts_with("*")

  return text.starts_with(parts[0]) when pattern.ends_with("*")

  text.starts_with(parts[0]) and text.ends_with(parts[1])
}

pure append_current(config: Config, current: Interface) -> Config {
  return config when current.logical == ""

  {...config, interfaces: config.interfaces.push(current)}
}

proc parse_source_path(source: Str, config: Config) [fs, error] -> Result[Config] {
  let path_value = fp"{source}"

  return parse_interfaces_file(path_value, config)? unless "*" in source

  let dir = path_value.parent()
  let pattern = path_value.name()
  var result = config

  return result unless dir.exists()

  for entry in fs.children(dir)?
    |> where .kind == "file" and glob_match(pattern, .name)
    |> sort-by .name {
    result = parse_interfaces_file(entry.path, result)?
  }

  result
}

proc parse_interfaces_file(path_value: Path, config: Config) [fs, error] -> Result[Config] {
  guard path_value.exists() else {
    return config
  }

  var result = config
  var current = empty_interface()

  for raw in path_value.lines()? {
    let line = raw.trim()
    continue when line == "" or line.starts_with("#")
    let fields = line.words()
    continue when fields.is_empty()

    match fields[0] {
      "source" => {
        result = append_current(result, current)
        current = empty_interface()

        if fields.len() != 2 {
          return Err(IfdownError.Config(f"{path_value}: source expects one path"))
        }

        result = parse_source_path(fields[1], result)?
      }
      "source-directory" => {
        result = append_current(result, current)
        current = empty_interface()

        if fields.len() != 2 {
          return Err(IfdownError.Config(f"{path_value}: source-directory expects one path"))
        }

        let dir = fp"{fields[1]}"

        if dir.exists() {
          for entry in fs.children(dir)?
            |> where .kind == "file"
            |> sort-by .name {
            result = parse_interfaces_file(entry.path, result)?
          }
        }
      }
      "auto" => {
        for name in fields |> drop(1) {
          result = {...result, auto: add_unique(result.auto, name)}
        }
      }
      "iface" => {
        result = append_current(result, current)

        if fields.len() < 4 {
          return Err(IfdownError.Config(f"{path_value}: iface expects name, address family, and method"))
        }

        current = {...empty_interface(), logical: fields[1], family: fields[2], method: fields[3]}
      }
      "pre-down" => {
        if current.logical == "" {
          return Err(IfdownError.Config(f"{path_value}: pre-down outside iface stanza"))
        }

        current = {...current, pre_down: current.pre_down.push(rest_after_word(line))}
      }
      "down" => {
        if current.logical == "" {
          return Err(IfdownError.Config(f"{path_value}: down outside iface stanza"))
        }

        current = {...current, down: current.down.push(rest_after_word(line))}
      }
      "post-down" => {
        if current.logical == "" {
          return Err(IfdownError.Config(f"{path_value}: post-down outside iface stanza"))
        }

        current = {...current, post_down: current.post_down.push(rest_after_word(line))}
      }
      "pre-up" | "up" | "post-up" => {}
      "address" => {
        # handled by ifup
        if fields.len() >= 2 and current.logical != "" {
          current = {...current, address: fields[1]}
        }
      }
      "netmask" => {
        if fields.len() >= 2 and current.logical != "" {
          current = {...current, netmask: fields[1]}
        }
      }
      "gateway" => {
        if fields.len() >= 2 and current.logical != "" {
          current = {...current, gateway: fields[1]}
        }
      }
      else => {}
    }
  }

  append_current(result, current)
}

proc find_stanza(config: Config, logical: Str) [error] -> Result[Interface] {
  for stanza in config.interfaces {
    return stanza when stanza.logical == logical
  }

  Err(IfdownError.Config(f"unknown interface {logical}"))
}

proc report_action(verbose: Bool, action: Str) [io, error] {
  if verbose { io.write_stdout(action + "\n") }
}

proc run_hook(command: Str, physical: Str, stanza: Interface, phase: Str, verbose: Bool) [process, error, io] {
  return when command == ""

  let env_record = {
    IFACE: physical,
    LOGICAL: stanza.logical,
    ADDRFAM: stanza.family,
    METHOD: stanza.method,
    MODE: "stop",
    PHASE: phase,
    VERBOSITY: if verbose { "1" } else { "0" },
    IF_ADDRESS: stanza.address,
    IF_NETMASK: stanza.netmask,
    IF_GATEWAY: stanza.gateway,
  }

  report_action(verbose, f"hook {phase} {physical}: {command}")
  let status = process.run(process.command_argv("/bin/sh", ["sh", "-c", command], env: env_record))?

  if ! status.ok {
    return Err(IfdownError.Hook(f"{phase} command failed for {physical}: {command}"))
  }
}

proc run_parts(dir: Path, physical: Str, stanza: Interface, phase: Str, verbose: Bool) [fs, process, error, io] {
  guard dir.exists() else {
    return
  }

  for entry in fs.children(dir)?
    |> where .kind == "file"
    |> sort-by .name {
    let env_record = {
      IFACE: physical,
      LOGICAL: stanza.logical,
      ADDRFAM: stanza.family,
      METHOD: stanza.method,
      MODE: "stop",
      PHASE: phase,
      VERBOSITY: if verbose { "1" } else { "0" },
      IF_ADDRESS: stanza.address,
      IF_NETMASK: stanza.netmask,
      IF_GATEWAY: stanza.gateway,
    }

    report_action(verbose, f"hook {phase} {physical}: {entry.path}")
    let status = process.run(process.command_argv(entry.path, [entry.path], env: env_record))?

    return Err(IfdownError.Hook(f"{entry.path} failed for {physical}")) unless status.ok
  }
}

proc state_remove_iface(state_path: Path, physical: Str) [fs, error] {
  guard state_path.exists() else {
    return
  }

  let text = state_path.read_text()?
  let new_lines = collect {
    for line in text.lines() {
      let fields = line.words()
      continue when fields.len() >= 1 and fields[0].split("=")[0] == physical
      yield line
    }
  }

  if new_lines.is_empty() {
    state_path.remove(missing_ok: false)
    return
  }

  state_path.write_atomic(new_lines.join("\n"))
}

## Takes a DHCP interface down. A running dhcpc is asked to release through its
## control socket: it sends a unicast RELEASE, withdraws the state it owns and
## its resolver contribution, and keeps the link up so that ifup can bring it
## back without a new process. Without a running client, ifdown releases the
## recorded lease itself, withdraws the same state and then takes the link
## down, as every other method does.
proc teardown_dhcp(physical: Str, wait_seconds: Int, verbose: Bool) [fs, process, net, env, time, error, io] {
  let settings = live.settings_from_environment(physical)?
  guard let held = live.lock_interface(settings)? else {
    report_action(verbose, f"dhcp {physical}: a supervised client owns the interface")
    live.set_admin_down(settings, true)
    ctx f"{physical}: the client holds the interface lock but its control socket does not answer" {
      live.ask(settings, "down")
    }
    let state = live.await_state(settings, ["admin_down"], wait_seconds * 1000)?
    guard state == "admin_down" else {
      return Err(IfdownError.State(f"{physical}: the supervised client did not release within {wait_seconds}s (state {state ?? "unknown"})"))
    }
    report_action(verbose, f"dhcp {physical}: released")
    return
  }
  fs.unlock(held)
  report_action(verbose, f"dhcp_release {physical}")
  let done = live.release_offline(settings)?
  report_action(verbose, f"dhcp {physical}: {done}")
  report_action(verbose, f"link_down {physical}")
  linux.link_down(physical)
}

## Takes a static interface down: removes its default routes and, when the
## stanza has an address, its IPv4 addresses, then takes the link down.
proc teardown_static(physical: Str, stanza: Interface, verbose: Bool) [fs, process, env, error, io] {
  let state = net_state.observe()?

  for route in state.routes {
    continue when route.family != .Inet or route.table != net_state.TABLE_MAIN or route.prefix != 0
    for hop in route.hops {
      let gateway = hop.gateway ?? ""
      let named = [link.name for link in state.links if link.ifindex == (hop.ifindex ?? -1)]
      if gateway != "" and named == [physical] {
        report_action(verbose, f"del_default_ipv4_route {physical} {gateway}")
        linux.del_default_ipv4_route(gateway, interface: physical)
      }
    }
  }

  if stanza.address != "" {
    report_action(verbose, f"flush_ipv4_addresses {physical}")
    linux.flush_ipv4_addresses(physical)
  }

  report_action(verbose, f"link_down {physical}")
  linux.link_down(physical)
}

proc deconfigure_interface(config: Config, state_path: Path, physical: Str, logical: Str, wait_seconds: Int, verbose: Bool) [fs, process, net, env, time, error, io] {
  guard state_path.exists() else {
    return
  }

  let state_text = state_path.read_text()?
  var found = false

  for line in state_text.lines() {
    let fields = line.words()

    if fields.len() >= 1 and fields[0] == f"{physical}={logical}" {
      found = true
    }
  }

  return unless found

  let stanza = find_stanza(config, logical)?

  if stanza.family != "inet" {
    return Err(IfdownError.Config(f"{stanza.logical}: unsupported address family {stanza.family}"))
  }

  for command in stanza.pre_down {
    run_hook(command, physical, stanza, "pre-down", verbose)
  }

  run_parts(p"/etc/network/if-pre-down.d", physical, stanza, "pre-down", verbose)

  match stanza.method {
    "loopback" | "manual" => {
      report_action(verbose, f"link_down {physical}")
      linux.link_down(physical)
    }
    "static" => teardown_static(physical, stanza, verbose)
    "dhcp" => teardown_dhcp(physical, wait_seconds, verbose)
    else => return Err(IfdownError.Config(f"{stanza.logical}: unsupported method {stanza.method}"))
  }

  for command in stanza.down {
    run_hook(command, physical, stanza, "down", verbose)
  }

  for command in stanza.post_down {
    run_hook(command, physical, stanza, "post-down", verbose)
  }

  run_parts(p"/etc/network/if-post-down.d", physical, stanza, "post-down", verbose)
  state_remove_iface(state_path, physical)
}

pure split_iface_arg(arg: Str) -> InterfaceSelection {
  let parts = arg.split("=", maxsplit: 1)

  return {physical: parts[0], logical: parts[1]} when parts.len() >= 2

  {physical: arg, logical: arg}
}

type IfdownOptions = {all: Bool, verbose: Bool, patience: Str?, operands: List[Str]}

stream state_configured_ifaces(state_path: Path) [fs, error] -> Stream[InterfaceSelection] {
  guard state_path.exists() else {
    return
  }

  for line in state_path.read_lines()? {
    let fields = line.words()

    if fields.len() >= 1 {
      let parts = fields[0].split("=", maxsplit: 1)

      yield {physical: parts[0], logical: parts[1]} when parts.len() >= 2
    }
  }
}

proc main(...argv: List[Str]) [fs, process, net, env, time, error, io] {
  let opts: IfdownOptions = cli.applet(
    argv,
    {
      all: {
        form: "-a --all",
        default: false,
        help: "deconfigure every configured interface",
      },
      verbose: {
        form: "-v --verbose",
        default: false,
        help: "report each action",
      },
      patience: {
        form: "--wait SECONDS",
        help: "wait this long for a running dhcpc to release (default 10); it keeps the link up, while without one ifdown releases the recorded lease and takes the link down",
      },
      operands: {
        form: "...INTERFACE",
      },
    },
  )?
  let {all, verbose, patience, operands} = opts
  let wait_seconds = if let text = patience { text as Int } else { 10 }

  if ! all and operands.is_empty() {
    return Err(IfdownError.Usage("ifdown: expected -a or interface name"))
  }

  let config = parse_interfaces_file(default_interfaces_path()?, empty_config())?
  let state_path = default_state_path()?

  if all {
    for item in state_configured_ifaces(state_path) {
      deconfigure_interface(config, state_path, item.physical, item.logical, wait_seconds, verbose)
    }
  }

  for operand in operands {
    let selection = split_iface_arg(operand)
    deconfigure_interface(config, state_path, selection.physical, selection.logical, wait_seconds, verbose)
  }
}
