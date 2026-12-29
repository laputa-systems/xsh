type Attempt = {attempt: Int, log: Str, result: Str, code: Int?}

pure parse_decimal(text: Str, maximum: Int, allow_padding: Bool) -> Int {
  # States: leading whitespace, plus, digits, trailing whitespace.
  var state = 0
  var value = 0
  for i in range(text.byte_len()) {
    let b = text.byte_at(i) ?? -1
    if allow_padding and (b == 32 or b == 9) {
      return -1 if state == 1
      if state == 2 {
        state = 3
      }
      continue
    }
    if allow_padding and state == 0 and b == 43 {
      state = 1
      continue
    }
    return -1 if state == 3 or b < 48 or b > 57
    state = 2
    value = value * 10 + b - 48
    return -1 if value > maximum
  }
  return -1 if state < 2
  value
}

if args.len() < 3 {
  eprint "usage: ATTEMPTS SECONDS COMMAND [ARG ...]"
  exit 2
}

let attempts = parse_decimal(args[0], 20, false)
let seconds = parse_decimal(args[1], 10, true)
if attempts < 0 or seconds < 0 {
  eprint "invalid ATTEMPTS or SECONDS"
  exit 2
}

let limit = if seconds == 0 { "1" } else { f"{seconds}" }

let wrapper = """
  exec 3>"$1"
  limit=$2
  shift 2

  (exec "$@" >&3 2>&1 3>&-) &
  child=$!
  exec 3>&-

  (
    sleeper=
    trap 'if [ -n "$sleeper" ]; then
      kill -TERM "$sleeper" 2>/dev/null
      wait "$sleeper" 2>/dev/null
    fi
    exit 0' TERM

    sleep "$limit" </dev/null >/dev/null 2>&1 &
    sleeper=$!
    if wait "$sleeper"; then
      # Once termination starts, do not let cancellation suppress the marker.
      trap '' TERM
      if kill -KILL "$child" 2>/dev/null; then
        printf '%s' timeout
      fi
    fi
  ) &
  watchdog=$!

  wait "$child" 2>/dev/null
  status=$?
  kill -TERM "$watchdog" 2>/dev/null
  wait "$watchdog" 2>/dev/null
  exit "$status"
  """

let command = args[2..]
var reports: List[Attempt] = []
var succeeded = false
for i in range(attempts) {
  let attempt = i + 1
  let number = f"{attempt}"
  let log = f"attempt-{attempt}.log"
  let out = env ({RETRY_ATTEMPT: number}) {
    run.capture --bytes sh -c $wrapper sh $log $limit @command
  }?

  var result = "timeout"
  var code: Int? = null
  if out.stdout.is_empty() {
    let status = out.status.exit_code()?
    code = status
    succeeded = status == 0
    result = if succeeded { "ok" } else { "failed" }
  }
  reports += [Attempt(attempt: attempt, log: log, result: result, code: code)]
  if succeeded {
    break
  }
}

print (json.encode({attempts: reports})?)
exit 0 if succeeded
exit 4
