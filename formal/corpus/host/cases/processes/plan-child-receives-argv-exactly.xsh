# host-trace {"section": "11.9", "model": {"check": "plan-child", "argv": ["custom0", "-c", "printf '%s\\n' \"$0\"; exit 4"], "exit": 4}}
let plan = process.command_argv("sh", ["custom0", "-c", "printf '%s\n' \"$0\"; exit 4"])
let status = process.run(plan)?
print ${status.exit_code()?}
