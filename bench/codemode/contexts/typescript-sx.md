# TypeScript for the static SX comparison

Write one Node.js ES module using built-in modules. Arguments after the module
path are in `process.argv.slice(2)`. Keep the program's output on stdout and
send diagnostics to stderr. Set `process.exitCode` for a task-defined failure.

- Use `node:path` to join paths and `node:fs` to inspect files. Read directory
  entries with their kinds or use `lstatSync` before deciding whether to follow
  links. File sizes are bytes. Use `Buffer.compare` when the task requires UTF-8
  byte order.
- Filter, transform, and sort arrays explicitly. Parse JSON with `JSON.parse`,
  check the input shape at its boundary, and serialize structured output with
  `JSON.stringify`. Handle missing fields before using them.
- Use `node:child_process` with an executable and an array of arguments. Set
  `cwd`, `env`, and a timeout explicitly when the task calls for them. Keep
  exit status, stdout, stderr, and spawn errors separate.
- Validate all inputs before touching the target. For atomic updates write a
  temporary sibling and rename it over the target only after validating the
  replacement. Use `try/finally` to clean up resources and temporary paths.
- Bound concurrent work explicitly. Preserve input order when the output
  contract requires it. For fixture services, follow the task's declared error
  and retry rules, especially for writes that must occur only once.
