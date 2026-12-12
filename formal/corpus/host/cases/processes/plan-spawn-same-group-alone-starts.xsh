# host-trace {"section": "11.9", "model": {"check": "plan-spawn", "args": ["same_group"]}}
let plan = process.command_argv("true", ["true"], same_group: true)
let handle = spawn plan ?
let status = wait handle?
