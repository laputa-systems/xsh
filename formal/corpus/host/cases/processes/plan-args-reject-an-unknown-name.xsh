# host-trace {"section": "11.9", "model": {"check": "plan-args", "args": ["bogus"]}}
let plan = process.command_argv("true", ["true"], bogus: 1)
let status = process.run(plan)?
