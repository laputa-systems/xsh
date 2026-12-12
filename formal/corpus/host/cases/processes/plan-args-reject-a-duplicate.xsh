# host-trace {"section": "11.9", "model": {"check": "plan-args", "args": ["cwd", "cwd"]}}
let plan = process.command_argv("true", ["true"], cwd: p".", cwd: p".")
let status = process.run(plan)?
