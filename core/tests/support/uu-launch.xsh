# Keep only the upstream harness environment and caller overrides. Inherited
# environment values retain their raw bytes when the applet replaces the launcher.
type Launch = {caller_keys: List[Str], umask: Int?}

# CAP_SYS_TIME lets clock_settime(2) change the host's real-time clock.
const CAP_SYS_TIME = 25
# CAP_SETPCAP lets the launcher remove a capability from its bounding set.
const CAP_SETPCAP = 8

# A transcribed applet must not change the host clock. Upstream runs its
# `date --set` cases only where the runner cannot set the clock, and they
# expect that refusal; a runner with CAP_SYS_TIME, such as root on a VM, would
# otherwise move the real clock back to 2020. An exec restores capabilities
# from the inheritable, ambient and, for root, bounding sets, so remove
# CAP_SYS_TIME from each of them. Refuse to start the applet if one keeps it.
proc deny_clock_setting() [env, process, error] {
  return when system.uname()?.sysname != "Linux"
  let state = linux.privileges()?
  if CAP_SYS_TIME in state.ambient { linux.set_ambient_capability(CAP_SYS_TIME, false) }
  if CAP_SYS_TIME in state.inheritable {
    let inheritable = collect { for cap in state.inheritable { yield cap when cap != CAP_SYS_TIME } }
    linux.set_capabilities(effective: state.effective, permitted: state.permitted, inheritable:)
  }
  if CAP_SYS_TIME in state.bounding and CAP_SETPCAP in state.effective {
    linux.drop_bounding_capability(CAP_SYS_TIME)
  }
  let after = linux.privileges()?
  let root = unix.id()?.euid == 0
  assert ! (CAP_SYS_TIME in after.ambient) and ! (CAP_SYS_TIME in after.inheritable) and ! (root and CAP_SYS_TIME in after.bounding), "the applet could still set the system clock"
}

proc main(...words: List[Bytes]) [env, process, fs, error] {
  let launch = json.decode(words[0] as Str)?.require(Launch)?
  deny_clock_setting()
  let kept = ["PATH", "LD_PRELOAD", "LLVM_PROFILE_FILE"].extend(launch.caller_keys)
  var environment: Map[Str, Bytes] = {LC_ALL: b"C", TZ: b"UTC"}
  for entry in env.entries()? {
    if let Ok(name) = entry.name.utf8() {
      if name in kept { environment[name] = entry.value }
    }
  }
  let argv = [word as Path for word in words[1..]]
  if let mask = launch.umask {
    assert mask >= 0 and mask <= 0o777, "umask must contain only permission bits"
    # A shell changes only this child mask. Re-enter the launcher to clear shell
    # environment additions and retain the applet's explicit standalone argv0.
    let xsh = applet.current_exe()?
    let launcher = process.script_path()?
    let metadata = json.encode({caller_keys: launch.caller_keys, umask: null})?
    let setup = [p"/bin/sh", p"-c", p"umask \"$1\" || exit; shift; exec \"$@\"; ", p"uu-mask",
      fp"{mask / 64}{mask / 8 % 8}{mask % 8}", xsh, launcher, fp"{metadata}"].extend(argv)
    unix.exec_env(process.command_argv(p"/bin/sh", setup), environment)
  }
  # A standalone command is invoked by its name even when resolved to an absolute executable path.
  unix.exec_env(process.command_argv(argv[0], argv), environment, argv0: argv[0].basename())
}
