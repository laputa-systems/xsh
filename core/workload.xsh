#!/bin/xsh
##! Runs a program and reports as JSON what it and its descendants used.
use lib.proc_launch
use lib.workload

# A stopped run ends its program and reports nothing.
on INT [process] {
  exit 130
}

on TERM [process] {
  exit 143
}

## Runs COMMAND with this command's streams and exits with its status.
##
## The report is one line of JSON, on standard error unless --output names a
## file. Each figure says whether it is complete, partial or unavailable, and
## why. Put `--` before COMMAND, so that its options stay its own.
cli main(output = "", ...command: List[Str]) {
  if command.is_empty() {
    eprint "workload: no command given"
    exit 125
  }
  proc_launch.check_command(command[0])
  let report = workload.measure(process.command_argv(command[0], command, same_group: true), command)?
  let line = f"{json.encode(report)?}\n"
  if output == "" { io.write_stderr(line) } else { fp"{output}".write(line) }
  exit report.exit_code
}
