# host-trace {"section": "11.9", "model": {"check": "plan-spawn", "args": ["same_group", "detach"]}}
let plan = process.command_argv("true", ["true"], same_group: true, detach: true)
let handle = spawn plan ?
