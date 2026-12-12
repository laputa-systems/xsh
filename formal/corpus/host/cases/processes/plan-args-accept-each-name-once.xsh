# host-trace {"section": "11.9", "model": {"check": "plan-args", "args": ["cwd", "timeout", "detach"]}}
let plan = process.command_argv("true", ["true"], cwd: p".", timeout: 5s, detach: true)
let status = process.run(plan)?
