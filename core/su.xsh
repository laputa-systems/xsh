#!/bin/xsh
use lib.auth
use lib.gnu

const DEFAULT_PATH = "/usr/bin:/sbin:/bin"

type SuOptions = {login: Bool, preserve_env: Bool, shell: Str, command: Str, user: Str, extra_args: List[Str]}

pure parse_su_args(argv: List[Str]) -> Result[SuOptions] {
  let options = cli.applet(
    argv,
    {
      login: {
        form: "-l --login",
        default: false,
      },
      preserve_env: {
        form: "-m -p --preserve-environment --preserve-env",
        default: false,
      },
      shell: {
        form: "-s --shell SHELL",
        default: "",
      },
      command: {
        form: "-c --command COMMAND",
        default: "",
      },
      operands: {
        form: "...USER",
      },
    },
  )?
  var login = options.login
  var operands = options.operands

  if ! operands.is_empty() and operands[0] == "-" {
    login = true
    operands = operands |> drop(1)
  }

  let target = if operands.is_empty() { "root" } else { operands[0] }
  let empty_rest = []
  let rest = if operands.len() <= 1 { empty_rest } else { operands |> drop(1) }

  {
    login: login,
    preserve_env: options.preserve_env,
    shell: options.shell,
    command: options.command,
    user: target,
    extra_args: rest,
  }
}

# The program and arguments of the session: `-c` and a plain session run the
# account's shell, and operands after the user name a program to run directly.
pure session_words(options: SuOptions, shell: Str) -> List[Str] {
  return [shell, "-c", options.command, @options.extra_args] when options.command != ""
  return options.extra_args when ! options.extra_args.is_empty()
  [shell]
}

proc session_environment(entry: auth.PasswdEntry, options: SuOptions, shell: Str) [env, error] -> Result[Map[Str, Bytes], Error] {
  var values: Map[Str, Bytes] = {}
  if options.login {
    if let Ok(terminal) = e"TERM" { values["TERM"] = bytes.from_text(terminal) }
    values["PATH"] = bytes.from_text(DEFAULT_PATH)
  }
  if ! options.preserve_env {
    values["HOME"] = entry.home.bytes()
    values["SHELL"] = bytes.from_text(shell)
    values["USER"] = bytes.from_text(entry.name)
    values["LOGNAME"] = bytes.from_text(entry.name)
    values["PATH"] = bytes.from_text(e"PATH" ?? DEFAULT_PATH)
  }
  Ok(values)
}

# Becomes the target user and replaces this process with the session, so no
# copy of `su` waits behind it and signals and exit status are the session's
# own. A credential change cannot be undone, so a failure after it ends `su`.
proc start_session(entry: auth.PasswdEntry, options: SuOptions) [fs, process, env, error, io] -> Result[Int, Error] {
  let shell = if options.shell != "" {
    path.absolute(fp"{options.shell}").display()
  } else if entry.shell != "" {
    entry.shell
  } else {
    "/bin/sh"
  }
  let words = session_words(options, shell)
  let environment = session_environment(entry, options, shell)?
  let identity = unix.id()?
  if applet.current_euid() != entry.uid or identity.egid != entry.gid {
    let groups = user.groups(entry.name, primary_gid: entry.gid)?
    unix.set_credentials(uid: entry.uid, gid: entry.gid, groups:)
  }
  let replaced = if options.login {
    let plan = process.command_argv(words[0], words, cwd: entry.home, env: environment, env_clear: true)
    unix.exec_env(plan, environment, argv0: f"-{fp"{shell}".basename()}")
  } else {
    unix.exec(process.command_argv(words[0], words, env: environment))
  }
  if let Err(failure) = replaced {
    let _ = auth.fail("su", f"failed to execute {words[0]}: {gnu.strerror(failure)}")
    return Ok(if failure is NotFound { 127 } else { 126 })
  }
  Ok(0)
}

proc main(...argv: List[Str]) [fs, process, env, error, io] -> Result[Int] {
  let options = parse_su_args(argv)?

  match auth.lookup_user(options.user) {
    Ok(entry) => {
      let typed_entry: auth.PasswdEntry = entry
      let current = auth.current_user_name()?

      if applet.current_euid() != 0 and options.user != current {
        match auth.authenticate(typed_entry) {
          Ok(_) => {}
          Err(error) => return auth.fail("su", error.message)
        }
      }

      start_session(typed_entry, options)?
    }
    Err(error) => auth.fail("su", error.message)
  }
}

exit main(@args)?
