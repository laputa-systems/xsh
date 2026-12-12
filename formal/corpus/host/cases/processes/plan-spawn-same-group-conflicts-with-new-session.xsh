# host-trace {"section": "11.9", "model": {"check": "plan-spawn", "args": ["same_group", "new_session"]}}
let plan = process.command_argv("true", ["true"], same_group: true, new_session: true)
let handle = spawn plan ?
