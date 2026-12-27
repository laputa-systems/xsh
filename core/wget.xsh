#!/bin/xsh
use lib.gnu
use lib.http_transfer
use lib.monotonic

const VERSION = "1.25.0"

# Wget exit statuses.
const EXIT_GENERIC = 1
const EXIT_USAGE = 2
const EXIT_IO = 3
const EXIT_NETWORK = 4
const EXIT_TLS = 5
const EXIT_AUTH = 6
const EXIT_SERVER = 8

type Header = http_transfer.Header

type Options = {
  urls: List[Str],
  output: Str?,
  quiet: Bool,
  terse: Bool,
  verbose: Bool,
  resume: Bool,
  tries: Int,
  dns_timeout: Duration?,
  connect_timeout: Duration?,
  read_timeout: Duration?,
  headers: List[Header],
  agent: Str?,
  referer: Str?,
  verify: Bool,
  prefix: Str?,
  spider: Bool,
  server_response: Bool,
  user: Str?,
  password: Str?,
  method: Str?,
  body: Bytes?,
  no_clobber: Bool,
  timestamping: Bool,
  server_times: Bool,
  content_disposition: Bool,
  trust_server_names: Bool,
  show_progress: Bool,
  progress: Str?,
  limit_rate: Int,
  wait: Duration,
  wait_retry: Int,
  retry_refused: Bool,
  retry_statuses: List[Int],
  log_file: Str?,
  log_append: Bool,
  log_fd: Int,
  max_redirect: Int,
  input_file: Str?,
  ca_certificate: Path?,
  help: Bool,
  version: Bool,
}

# One accepted option: long name, short letter ("" for none), and whether it
# takes a value.
type Spec = {long: Str, short: Str, value: Bool}

const SPECS: List[Spec] = [
  {long: "output-document", short: "O", value: true},
  {long: "quiet", short: "q", value: false},
  {long: "no-verbose", short: "", value: false},
  {long: "verbose", short: "v", value: false},
  {long: "output-file", short: "o", value: true},
  {long: "append-output", short: "a", value: true},
  {long: "continue", short: "c", value: false},
  {long: "tries", short: "t", value: true},
  {long: "timeout", short: "T", value: true},
  {long: "dns-timeout", short: "", value: true},
  {long: "connect-timeout", short: "", value: true},
  {long: "read-timeout", short: "", value: true},
  {long: "wait", short: "w", value: true},
  {long: "waitretry", short: "", value: true},
  {long: "retry-connrefused", short: "", value: false},
  {long: "retry-on-http-error", short: "", value: true},
  {long: "limit-rate", short: "", value: true},
  {long: "timestamping", short: "N", value: false},
  {long: "no-use-server-timestamps", short: "", value: false},
  {long: "content-disposition", short: "", value: false},
  {long: "trust-server-names", short: "", value: false},
  {long: "no-cache", short: "", value: false},
  {long: "no-config", short: "", value: false},
  # Only links that recursion follows are held to HTTPS by --https-only.
  {long: "https-only", short: "", value: false},
  {long: "secure-protocol", short: "", value: true},
  {long: "no-hsts", short: "", value: false},
  {long: "no-directories", short: "", value: false},
  {long: "no-host-directories", short: "", value: false},
  {long: "header", short: "", value: true},
  {long: "user-agent", short: "U", value: true},
  {long: "referer", short: "", value: true},
  {long: "no-check-certificate", short: "", value: false},
  {long: "directory-prefix", short: "P", value: true},
  {long: "spider", short: "", value: false},
  {long: "server-response", short: "S", value: false},
  {long: "user", short: "", value: true},
  {long: "password", short: "", value: true},
  {long: "http-user", short: "", value: true},
  {long: "http-password", short: "", value: true},
  {long: "post-data", short: "", value: true},
  {long: "post-file", short: "", value: true},
  {long: "method", short: "", value: true},
  {long: "body-data", short: "", value: true},
  {long: "body-file", short: "", value: true},
  {long: "no-clobber", short: "", value: false},
  {long: "max-redirect", short: "", value: true},
  {long: "input-file", short: "i", value: true},
  {long: "ca-certificate", short: "", value: true},
  {long: "progress", short: "", value: true},
  {long: "show-progress", short: "", value: false},
  {long: "version", short: "V", value: false},
  {long: "help", short: "h", value: false},
]

# Real wget options this applet does not implement; each is refused rather
# than accepted and ignored.
const UNSUPPORTED = [
  "recursive", "r", "mirror", "m", "no-parent", "np", "level", "l", "span-hosts", "H",
  "background", "b", "execute", "e",
  "load-cookies", "save-cookies", "keep-session-cookies",
  "convert-links", "k", "page-requisites", "p", "random-wait",
  "bind-address", "inet4-only", "4", "inet6-only", "6", "no-proxy", "proxy",
  "default-page", "adjust-extension", "E", "force-html",
  "F", "base", "B", "accept", "A", "reject", "R", "include-directories", "I", "exclude-directories",
  "X", "force-directories", "x", "cut-dirs",
  "certificate", "private-key", "ignore-length", "debug", "d",
  "start-pos", "compression",
  "if-modified-since", "quota", "Q", "delete-after", "unlink",
  "save-headers", "ask-password", "use-askpass", "xattr", "config", "hsts-file",
  "local-encoding", "remote-encoding", "unlink", "restrict-file-names", "ignore-case", "i",
  "relative", "L", "follow-ftp", "ftp-user", "ftp-password", "no-passive-ftp", "preserve-permissions",
]

const HELP = """GNU Wget 1.25.0 (XSH core), a non-interactive network retriever.
Usage: wget [OPTION]... [URL]...

  -V,  --version           display the version of Wget and exit
  -h,  --help              print this help
  -o,  --output-file=FILE    log messages to FILE
  -a,  --append-output=FILE  append messages to FILE
  -q,  --quiet             quiet (no output)
  -nv, --no-verbose        turn off verboseness, without being quiet
  -O,  --output-document=FILE  write documents to FILE
  -c,  --continue          resume getting a partially-downloaded file
  -t,  --tries=NUMBER      set number of retries to NUMBER (0 unlimits)
       --retry-connrefused  retry even if connection is refused
       --retry-on-http-error=ERRORS  comma-separated list of HTTP errors to retry
  -T,  --timeout=SECONDS   set all timeout values to SECONDS
       --dns-timeout=SECS, --connect-timeout=SECS, --read-timeout=SECS  set one of them
  -w,  --wait=SECONDS      wait SECONDS between retrievals
       --waitretry=SECONDS  wait 1..SECONDS between retries of a retrieval
       --limit-rate=RATE   limit download rate to RATE
  -N,  --timestamping      don't re-retrieve files unless newer than local
       --no-use-server-timestamps  don't set the local file's timestamp by the one on the server
       --content-disposition  honor the Content-Disposition header when choosing local file names
       --trust-server-names  use the name specified by the redirection URL's last component
       --progress=TYPE     select progress gauge type
       --show-progress     display the progress bar in any verbosity mode
  -P,  --directory-prefix=PREFIX  save files to PREFIX/..
  -U,  --user-agent=AGENT  identify as AGENT instead of Wget/VERSION
       --header=STRING     insert STRING among the headers
       --referer=URL       include 'Referer: URL' header in HTTP request
       --user=USER, --password=PASS  set HTTP credentials
       --post-data=STRING  use the POST method; send STRING as the data
       --post-file=FILE    use the POST method; send contents of FILE
       --method=HTTPMethod  use method "HTTPMethod" in the request
       --body-data=STRING, --body-file=FILE  send STRING or the contents of FILE as data
       --no-cache          disallow server-cached data
       --no-check-certificate  don't validate the server's certificate
       --ca-certificate=FILE  file with the bundle of CA's
       --spider            don't download anything
  -S,  --server-response   print server response
  -nc, --no-clobber        skip downloads that would download to existing files
       --max-redirect=NUMBER  maximum redirections allowed per page
  -i,  --input-file=FILE   download URLs found in local or external FILE
"""

# `Usage` text wget prints after a usage error, with the status it exits with.
proc usage_failure(message: Str, status: Int) [io, error] {
  io.write_stderr(f"wget: {message}\nUsage: wget [OPTION]... [URL]...\n\nTry `wget --help' for more options.\n")
  io.flush_stderr()
  exit status
}

proc log(options: Options, text: Str) [io, error] {
  return when options.quiet
  let _ = unix.write_all_fd(options.log_fd, bytes.from_text(text))
}

# Error lines survive --no-verbose but not --quiet.
proc log_verbose(options: Options, text: Str) [io, error] {
  return when options.terse
  log(options, text)
}

pure initial() -> Options {
  {
    urls: [], output: null, quiet: false, terse: false, verbose: false, resume: false, tries: 20,
    dns_timeout: null, connect_timeout: null, read_timeout: null,
    headers: [], agent: null, referer: null, verify: true, prefix: null, spider: false,
    server_response: false, user: null, password: null, method: null, body: null, no_clobber: false,
    timestamping: false, server_times: true, content_disposition: false, trust_server_names: false,
    show_progress: false, progress: null, limit_rate: 0, wait: 0ms, wait_retry: 10, retry_refused: false, retry_statuses: [],
    log_file: null, log_append: false, log_fd: 2,
    max_redirect: 20, input_file: null, ca_certificate: null, help: false, version: false,
  }
}

proc number(option: Str, text: Str) [io, error] -> Int {
  let parsed = text.parse_int() ?? -1
  if parsed < 0 {
    io.write_stderr(f"wget: {option}: Invalid number '{text}'.\n")
    io.flush_stderr()
    exit EXIT_USAGE
  }
  parsed
}

proc seconds(option: Str, text: Str) [io, error] -> Duration {
  let parsed = text.parse_float()
  if let Ok(value) = parsed {
    return time.millis((value * 1000.0).round() ?? 0) when value >= 0.0
  }

  io.write_stderr(f"wget: {option}: Invalid time period '{text}'\n")
  io.flush_stderr()
  exit EXIT_USAGE
}

# A download rate: a number with an optional k, m, g or t for powers of 1024.
proc rate_limit(text: Str) [io, error] -> Int {
  let found = rx"^([0-9]+(?:[.][0-9]*)?|[.][0-9]+)([kKmMgGtT]?)$".captures(text)
  if found.is_empty() {
    io.write_stderr(f"wget: --limit-rate: Invalid byte value '{text}'\n")
    io.flush_stderr()
    exit EXIT_USAGE
  }
  var value = found[1].parse_float() ?? 0.0
  for unit in ["k", "m", "g", "t"] {
    break when found[2] == ""
    value = value * 1024.0
    break when unit == found[2].lower()
  }
  value.round() ?? 0
}

proc file_body(name: Str) [fs, io, error] -> Bytes {
  match fp"{name}".read_bytes() {
    Ok(content) => content
    Err(failure) => {
      io.write_stderr(f"BODY data file '{name}' missing: {gnu.strerror(failure)}\n")
      io.flush_stderr()
      exit EXIT_IO
    }
  }
}

proc apply(options: Options, spec: Spec, value: Str) [fs, io, error] -> Options {
  match spec.long {
    "output-document" => {...options, output: value}
    "quiet" => {...options, quiet: true}
    "no-verbose" => {...options, terse: true}
    "continue" => {...options, resume: true}
    "tries" => {...options, tries: number("--tries", value)}
    "timeout" => {
      let limit = seconds("--timeout", value)
      {...options, dns_timeout: limit, connect_timeout: limit, read_timeout: limit}
    }
    "dns-timeout" => {...options, dns_timeout: seconds("--dns-timeout", value)}
    "connect-timeout" => {...options, connect_timeout: seconds("--connect-timeout", value)}
    "read-timeout" => {...options, read_timeout: seconds("--read-timeout", value)}
    "wait" => {...options, wait: seconds("--wait", value)}
    "waitretry" => {...options, wait_retry: number("--waitretry", value)}
    "retry-connrefused" => {...options, retry_refused: true}
    "retry-on-http-error" => {...options, retry_statuses: [number("--retry-on-http-error", code) for code in value.split(",")]}
    "limit-rate" => {...options, limit_rate: rate_limit(value)}
    "timestamping" => {...options, timestamping: true}
    "no-use-server-timestamps" => {...options, server_times: false}
    "content-disposition" => {...options, content_disposition: true}
    "trust-server-names" => {...options, trust_server_names: true}
    "no-cache" => {...options, headers: options.headers.extend([{name: "Cache-Control", value: "no-cache"}, {name: "Pragma", value: "no-cache"}])}
    "verbose" => {...options, verbose: true, terse: false}
    "output-file" => {...options, log_file: value, log_append: false}
    "append-output" => {...options, log_file: value, log_append: true}
    "secure-protocol" => {
      # TLS 1.2 and 1.3 are what is spoken, so only a floor of 1.2 or less can be kept.
      if value not in ["auto", "PFS", "TLSv1", "TLSv1_1", "TLSv1_2"] {
        io.write_stderr(f"wget: --secure-protocol: Invalid value '{value}'.\n")
        io.flush_stderr()
        exit EXIT_USAGE
      }
      options
    }
    "show-progress" => {...options, show_progress: true}
    "header" => {
      let colon = value.find(":")
      if colon == null {
        io.write_stderr(f"wget: --header: Invalid header '{value}'.\n")
        io.flush_stderr()
        exit EXIT_USAGE
      }
      let at = colon
      {...options, headers: options.headers.extend([{name: value.byte_slice(0, at).trim(), value: value.byte_slice(at + 1).trim()}])}
    }
    "user-agent" => {...options, agent: value}
    "referer" => {...options, referer: value}
    "no-check-certificate" => {...options, verify: false}
    "directory-prefix" => {...options, prefix: value}
    "spider" => {...options, spider: true}
    "server-response" => {...options, server_response: true}
    "user" => {...options, user: value}
    "password" => {...options, password: value}
    "http-user" => {...options, user: value}
    "http-password" => {...options, password: value}
    "post-data" => {...options, method: "POST", body: bytes.from_text(value)}
    "post-file" => {...options, method: "POST", body: file_body(value)}
    "method" => {...options, method: value.upper()}
    "body-data" => {...options, body: bytes.from_text(value)}
    "body-file" => {...options, body: file_body(value)}
    "no-clobber" => {...options, no_clobber: true}
    "max-redirect" => {...options, max_redirect: number("--max-redirect", value)}
    "input-file" => {...options, input_file: value}
    "ca-certificate" => {...options, ca_certificate: fp"{value}"}
    "progress" => {
      if value.split(":")[0] not in ["dot", "bar"] {
        io.write_stderr(f"wget: --progress: Invalid progress type '{value}'.\n")
        io.flush_stderr()
        exit EXIT_USAGE
      }
      {...options, progress: value}
    }
    "version" => {...options, version: true}
    "help" => {...options, help: true}
    else => options
  }
}

proc lookup_long(name: Str) -> Spec? {
  for spec in SPECS {
    return spec when spec.long == name
  }
  var found: Spec? = null
  for spec in SPECS {
    if spec.long.starts_with(name) {
      return null when found != null
      found = spec
    }
  }
  found
}

proc lookup_short(letter: Str) -> Spec? {
  for spec in SPECS {
    return spec when spec.short == letter
  }
  null
}

proc refuse(name: Str, display: Str) [io, error] {
  if name in UNSUPPORTED {
    io.write_stderr(f"wget: {display}: this option is not supported by this implementation\n")
    io.flush_stderr()
    exit EXIT_USAGE
  }
}

proc parse(argv: List[Str]) [fs, io, error] -> Options {
  var options = initial()
  var index = 0
  var operands_only = false
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if operands_only or word == "-" or !word.starts_with("-") {
      options = {...options, urls: options.urls.extend([word])}
      continue
    }
    if word == "--" {
      operands_only = true
      continue
    }
    if word == "-nv" {
      options = {...options, terse: true}
      continue
    }
    # Without recursion there are no directories to leave out.
    continue when word in ["-nd", "-nH"]
    if word == "-nc" {
      options = {...options, no_clobber: true}
      continue
    }
    if word.starts_with("--") {
      let equals = word.find("=")
      let name = if equals == null { word.byte_slice(2) } else { word.byte_slice(2, equals - 2) }
      let found = lookup_long(name)
      if found == null {
        refuse(name, f"--{name}")
        usage_failure(f"unrecognized option '{word}'", EXIT_USAGE)
      }
      let spec = found ?? {long: "", short: "", value: false}
      var value = ""
      if spec.value {
        if equals != null {
          value = word.byte_slice(equals + 1)
        } else {
          if index >= argv.len() { usage_failure(f"option '--{spec.long}' requires an argument", EXIT_USAGE) }
          value = argv[index]
          index += 1
        }
      } else if equals != null {
        usage_failure(f"option '--{spec.long}' doesn't allow an argument", EXIT_USAGE)
      }
      options = apply(options, spec, value)
      continue
    }
    var position = 1
    while position < word.byte_len() {
      let letter = word.byte_slice(position, 1)
      let found = lookup_short(letter)
      if found == null {
        refuse(letter, f"-{letter}")
        usage_failure(f"invalid option -- '{letter}'", EXIT_USAGE)
      }
      let spec = found ?? {long: "", short: "", value: false}
      if spec.value {
        var value = word.byte_slice(position + 1)
        if value == "" {
          if index >= argv.len() { usage_failure(f"option requires an argument -- '{letter}'", EXIT_USAGE) }
          value = argv[index]
          index += 1
        }
        options = apply(options, spec, value)
        break
      }
      options = apply(options, spec, "")
      position += 1
    }
  }
  options
}

pure unit_rate(rate: Float) -> Str {
  var value = rate
  var unit = "B/s"
  for next in ["KB/s", "MB/s", "GB/s", "TB/s"] {
    if value >= 1024.0 {
      value = value / 1024.0
      unit = next
    }
  }
  let precision = if value >= 99.95 { 0 } else if value >= 9.995 { 1 } else { 2 }
  f"{value.format(precision)} {unit}"
}

# Rate in bytes per second; a transfer faster than the clock tick counts as
# one millisecond, as wget substitutes the clock resolution.
pure rate_of(total: Int, millis: Int) -> Float {
  let span = if millis < 1 { 1 } else { millis }
  total.float() * 1000.0 / span.float()
}

# The letter-suffixed 5-column speed of a dot progress row.
pure dot_rate(rate: Float) -> Str {
  var value = rate
  var unit = " "
  for next in ["K", "M", "G", "T"] {
    if value >= 1024.0 {
      value = value / 1024.0
      unit = next
    }
  }
  let precision = if value >= 99.95 { 0 } else if value >= 9.995 { 1 } else { 2 }
  f"{value.format(precision)}{unit}"
}

# `Length:` sizes: 1500 -> 1.5K, 20000 -> 20K, 2500000 -> 2.4M.
pure human_size(size: Int) -> Str {
  return f"{size}" when size < 1024
  var value = size.float()
  var unit = ""
  for next in ["K", "M", "G", "T"] {
    if value >= 1024.0 {
      value = value / 1024.0
      unit = next
    }
  }
  f"{value.format(if value < 9.995 { 1 } else { 0 })}{unit}"
}

pure elapsed_text(millis: Int) -> Str {
  let value = millis.float() / 1000.0
  let precision = if value >= 100.0 { 0 } else if value >= 10.0 { 1 } else if value >= 1.0 { 2 } else { 3 }
  var text = value.format(precision)
  if text.find(".") != null {
    while text.ends_with("0") { text = text.byte_slice(0, text.byte_len() - 1) }
    if text.ends_with(".") { text = text.byte_slice(0, text.byte_len() - 1) }
  }
  if text == "" { "0s" } else { f"{text}s" }
}

# The dot-style progress wget prints on a stream that is not a terminal: one
# dot per kilobyte, ten to a cluster, fifty to a row, with the percentage and
# speed on each row and the elapsed time on the last.
pure progress_rows(total: Int?, counted: Int, fetched: Int, skipped: Int, millis: Int) -> Str {
  let dots = counted / 1024
  # A row that holds nothing yet has no speed.
  let ends_full = counted % 51200 == 0
  let rate = rate_of(fetched, millis)
  var rows = if skipped > 0 and skipped < 1024 { f"{0:>6}K\n" } else { "" }
  var row = 0
  while row * 50 <= dots {
    var text = ""
    var count = 0
    while count < 50 and row * 50 + count < dots {
      text = if row * 50 + count < skipped / 1024 { f"{text}," } else { f"{text}." }
      if count % 10 == 9 and count < 49 and row * 50 + count + 1 < dots { text = f"{text} " }
      count += 1
    }
    let last = (row + 1) * 50 > dots
    let label = f"{row * 50:>6}K"
    var padded = text
    while padded.byte_len() < 54 { padded = f"{padded} " }
    var tail = ""
    if last {
      let size = total ?? 0
      let share = if size > 0 { f"{counted * 100 / size:>3}%" } else { "" }
      tail = f"{share} {dot_rate(if ends_full { 0.0 } else { rate }):>5}={elapsed_text(millis)}"
    } else {
      let size = total ?? counted
      let done = (row + 1) * 50 * 1024
      let percent = if size > 0 { done * 100 / size } else { 100 }
      tail = f"{percent:>3}% {dot_rate(rate):>5} 0s"
    }
    rows = f"{rows}{label} {padded}{tail}\n"
    row += 1
  }
  rows
}

# Sizes and rates of the bar, with three significant digits.
pure scaled(amount: Float, exact: Bool) -> Str {
  return amount.format(0) when amount < 1024.0 and exact
  var value = amount / 1024.0
  var unit = "K"
  for next in ["M", "G", "T"] {
    if value >= 1024.0 {
      value = value / 1024.0
      unit = next
    }
  }
  let precision = if exact or value < 9.995 { 2 } else if value < 99.95 { 1 } else { 0 }
  f"{value.format(precision)}{unit}"
}

pure first_chars(text: Str, count: Int) -> Str {
  var out = ""
  var taken = 0
  for character in text {
    break when taken == count
    out = f"{out}{character}"
    taken += 1
  }
  out
}

pure repeated(mark: Str, count: Int) -> Str {
  if count > 0 { mark.repeat(count) ?? "" } else { "" }
}

# One state of the bar that a terminal gets, `columns` wide: the name, how much
# of the whole is here (`+` for what an earlier attempt fetched), the size, the
# speed, and the time left or, when `done`, the time it took.
pure bar_line(name: Str, columns: Int, total: Int?, counted: Int, skipped: Int, millis: Int, done: Bool, turn: Int) -> Str {
  let width = columns - 1
  let name_width = width / 4
  let room = width - name_width - 40
  let label = if name.count_chars() > name_width { first_chars(name, name_width) } else { name }
  let named = f"{label}{repeated(" ", name_width - label.count_chars())}"
  var gauge = ""
  var share = "    "
  let size = total ?? 0
  if size > 0 {
    let here = if counted > size { size } else { counted }
    share = f"{here * 100 / size:>3}%"
    let filled = here * room / size
    let kept = skipped * room / size
    let head = if filled > kept { f"{repeated("=", filled - kept - 1)}>" } else { "" }
    gauge = f"{repeated("+", kept)}{head}{repeated(" ", room - filled)}"
  } else {
    let span = room - 3
    let swing = if span > 0 { turn % (2 * span) } else { 0 }
    let at = if swing > span { 2 * span - swing } else { swing }
    gauge = f"{repeated(" ", at)}<=>{repeated(" ", span - at)}"
  }
  let rate = rate_of(counted - skipped, millis)
  let speed = if millis < 150 or rate < 1.0 { "--.-K" } else if rate < 1024.0 { f"{rate.format(0)} " } else { scaled(rate, false) }
  var tail = ""
  if done {
    tail = f"    in {elapsed_text(millis)}"
  } else if size > 0 and millis >= 3000 and counted > skipped {
    let left = (size - counted) * millis / (counted - skipped) / 1000
    tail = if left >= 3600 { f"    eta {left / 3600}h {left % 3600 / 60}m" } else if left >= 60 { f"    eta {left / 60}m {left % 60}s" } else { f"    eta {left}s" }
  }
  f"\r{named} {share}[{gauge}] {scaled(counted.float(), true):>7}  {speed:>5}B/s{tail:<15}"
}

proc stamp() [time, error] -> Str {
  time.format_ms(time.now(), "%Y-%m-%d %H:%M:%S") ?? ""
}

# How a failed attempt is reported: the text that completes the current line,
# wget's exit status, and whether wget tries again.
type Plan = {status: Int, line: Str, retry: Bool}

# The outcome of one URL: wget's exit status and what it downloaded.
type Retrieved = {status: Int, bytes: Int, millis: Int, saved: Bool}

# Where a download goes: a path to create, or standard output.
type Target = {path: Path?, label: Str, stdout: Bool}

# Whether something has this name already, even a link that leads nowhere.
proc name_taken(path: Path) [fs] -> Bool {
  fs.stat(path, follow_symlinks: false) is Ok(_)
}

# The first of NAME, NAME.1, NAME.2, ... that does not exist, as wget picks
# when it would otherwise overwrite; `reuse` keeps NAME itself.
proc unique_name(directory: Path?, base: Str, reuse: Bool) [fs] -> Path {
  let first = if let dir = directory { fp"{dir}/{base}" } else { fp"{base}" }
  return first when reuse or ! name_taken(first)
  var suffix = 1
  while true {
    let candidate = if let dir = directory { fp"{dir}/{base}.{suffix}" } else { fp"{base}.{suffix}" }
    return candidate unless name_taken(candidate)
    suffix += 1
  }
  first
}

# The name a URL is saved under: its last part with the query, `%XX` read as
# the byte it stands for unless that is a slash or a control character.
pure local_name(url: Str) -> Str {
  let route = url.split("#")[0]
  let parts = route.split("?", 1)
  let base = parts[0].split("/")[-1]
  let query = if parts.len() > 1 { f"?{parts[1]}" } else { "" }
  let kept = rx"%(2[fF]|[01][0-9a-fA-F]|7[fF])".replace(query.replace("/", with: "%2F"), with: "%25$1")
  let name = rx"%(2[fF]|[01][0-9a-fA-F]|7[fF])".replace(if base == "" or parts[0].split("/").len() < 4 { "index.html" } else { base }, with: "%25$1")
  http_transfer.percent_decode(f"{name}{kept}")
}

# A URL with the characters that may not stand in a request written as `%XX`.
pure escaped(url: Str) -> Str {
  let marked = rx"%(?![0-9A-Fa-f]{2})".replace(url, with: "%25")
  return marked unless rx"""[^!#-;=?-Z_a-z~\[\]]""".matches(marked)
  let made = collect {
    for character in marked {
      yield if rx"""[!#-;=?-Z_a-z~\[\]]""".matches(character) { character } else { http_transfer.percent_encode(bytes.from_text(character), false) }
    }
  }
  made.join("")
}

# What wget says when the body of a response ends too soon.
pure cut_short(failure: http_transfer.TransferFailure, at: Int, total: Int?) -> Str {
  if failure is http_transfer.TransferFailure.Timeout {
    return if let size = total { f"Read error at byte {at}/{size} (Operation timed out). " } else { f"Read error at byte {at} (Operation timed out)." }
  }
  if total == null { f"Read error at byte {at} (Success)." } else { f"Connection closed at byte {at}. " }
}

# The file name that a Content-Disposition header gives, without any directory, or null.
pure disposition_name(header: Str) -> Str? {
  let encoded = rx"""(?i);\s*filename\*=\s*"?UTF-8'[^']*'([^;"\s]+)""".captures(header)
  let plain = rx"""(?i);\s*filename=\s*(?:"((?:[^"\\]|\\.)*)"|([^;\s]+))""".captures(header)
  var name = ""
  if ! encoded.is_empty() {
    name = http_transfer.percent_decode(encoded[1])
  } else if ! plain.is_empty() {
    name = f"{plain[1]}{plain[2]}"
    name = rx"""\\(["\\])""".replace(name, with: "$1")
  }
  name = name.replace("\\", with: "/").split("/")[-1]
  if name in ["", ".", ".."] or name.find("\0") != null { null } else { name }
}

# One URL start to finish. Returns wget's exit status for it. Every document
# goes to the same file under -O, and `first` says that this is the first.
proc retrieve(options: Options, raw_url: Str, first: Bool) [net, fs, process, env, io, error, time] -> Retrieved {
  var url = raw_url
  let scheme = http_transfer.url_scheme(url)
  if scheme == null {
    url = f"http://{url}"
  } else if scheme not in ["http", "https"] {
    log(options, f"{raw_url}: Unsupported scheme '{scheme}'.\n")
    return {status: EXIT_GENERIC, bytes: 0, millis: 0, saved: false}
  }
  let located = http_transfer.without_credentials(url)
  url = escaped(located.url)
  var host = http_transfer.url_host(url)
  var port = http_transfer.url_port(url)

  var directory = null
  if let prefix = options.prefix { directory = fp"{prefix}" }
  let reuse = options.no_clobber or options.resume or options.timestamping
  var target: Target = Target(path: null, label: "", stdout: false)
  if let named = options.output {
    if named == "-" {
      target = {path: null, label: "STDOUT", stdout: true}
    } else {
      target = {path: fp"{named}", label: named, stdout: false}
    }
  } else if !options.spider {
    let chosen = local_name(url) |> unique_name(directory, _, reuse)
    if options.no_clobber and name_taken(chosen) {
      log(options, f"File '{chosen}' already there; not retrieving.\n\n")
      return {status: 0, bytes: 0, millis: 0, saved: false}
    }
    target = {path: chosen, label: f"{chosen}", stdout: false}
  }

  # `have` is how much of the document is here already, from an earlier run or
  # from an attempt that broke off, and `origin` where the document starts in
  # its file.
  var have = 0
  var origin = 0
  var local_time = 0
  if let target_path = target.path {
    if let Ok(info) = target_path.metadata() {
      if options.output != null and !first {
        origin = info.size
      } else if options.resume {
        have = info.size
      }
      if options.timestamping { local_time = fs.stat(target_path)?.mtime_ns / 1000000000 }
    }
  }

  var headers: List[Header] = []
  headers += [{name: "Host", value: http_transfer.url_authority(url)}]
  headers += [{name: "User-Agent", value: options.agent ?? f"Wget/{VERSION}"}]
  headers += [{name: "Accept", value: "*/*"}]
  headers += [{name: "Accept-Encoding", value: "identity"}]
  if let from = options.referer { headers += [{name: "Referer", value: from}] }
  if let name = options.user {
    headers += [http_transfer.basic_authorization(f"{name}:{options.password ?? ""}")]
  } else if let credentials = located.credentials {
    headers += [http_transfer.basic_authorization(credentials)]
  }
  if local_time > 0 { headers += [{name: "If-Modified-Since", value: http_transfer.http_date_text(local_time)}] }
  var body = b""
  var method = options.method ?? "GET"
  if let data = options.body {
    body = data
    headers += [{name: "Content-Type", value: "application/x-www-form-urlencoded"}]
    headers += [{name: "Content-Length", value: f"{body.len()}"}]
  }
  for custom in options.headers {
    headers = http_transfer.without_header(headers, custom.name)
    headers += [custom]
  }
  if options.spider and options.method == null { method = "HEAD" }

  # Creating the destination up front reports an unwritable path before any
  # request is made, the way wget opens its -O file first.
  if let named = options.output {
    if named != "-" and first and have == 0 {
      match fp"{named}".write(b"") {
        Ok(_) => {}
        Err(failure) => {
          log(options, f"{named}: {gnu.strerror(failure)}\n")
          return {status: EXIT_GENERIC, bytes: 0, millis: 0, saved: false}
        }
      }
    }
  } else if let prefix = directory {
    let _ = prefix.mkdir()
  }

  # Redirects are followed here, one hop at a time, so each hop is announced
  # the way wget does and a failure on a later hop is reported against it.
  var attempt = 1
  var hops = 0
  var fetched = 0
  var spent = 0
  let kind_of_progress = (options.progress ?? "").split(":")
  let bar = options.progress == "bar:force" or (kind_of_progress[0] != "dot" and options.log_file == null and unix.isatty(options.log_fd))
  let shows_progress = options.show_progress or ! (options.quiet or options.terse)
  let progress_options = if options.show_progress { {...options, quiet: false, terse: false} } else { options }
  while true {
    if attempt > 1 {
      let pause = if attempt - 1 > options.wait_retry { options.wait_retry } else { attempt - 1 }
      if pause > 0 { time.sleep(time.seconds(pause)) }
    }
    let last = options.tries != 0 and attempt >= options.tries
    let tag = if attempt > 1 { f"(try:{attempt:>2})  " } else { "" }
    if options.spider and attempt == 1 {
      log_verbose(options, "Spider mode enabled. Check if remote file exists.\n")
    }
    log_verbose(options, f"--{stamp()}--  {tag}{url}\n")
    var announce = ""
    if looks_numeric(host) {
      announce = f"Connecting to {host}:{port}... "
    } else {
      if let Ok(found) = dns.resolve_host(host) {
        let addresses = collect {
          for entry in found { yield entry.addr }
        }
        log_verbose(options, f"Resolving {host} ({host})... {addresses.join(", ")}\n")
        announce = f"Connecting to {host} ({host})|{addresses[0]}|:{port}... "
      } else {
        log_verbose(options, f"Resolving {host} ({host})... failed: Name does not resolve.\n")
        log(options, f"wget: unable to resolve host address '{host}'\n")
        return {status: EXIT_NETWORK, bytes: 0, millis: 0, saved: false}
      }
    }
    log_verbose(options, announce)
    var sent = headers
    if have > 0 { sent = http_transfer.without_header(sent, "Range").extend([{name: "Range", value: f"bytes={have}-"}]) }
    let request: http_transfer.Request = http_transfer.Request(method:, url:, headers: sent, body:, timeout: null, connect_timeout: options.connect_timeout, idle_timeout: options.read_timeout, redirects: 0, return_redirects: true, verify: options.verify, cacert: options.ca_certificate, fail_status: false)
    guard let incoming = http_transfer.open(request) else { |failure|
      let plan = failure_plan(failure, host, options.retry_refused)
      log_verbose(options, plan.line)
      if !plan.retry or last {
        if plan.retry { log_verbose(options, "Giving up.\n\n") }
        return {status: plan.status, bytes: 0, millis: 0, saved: false}
      }
      log_verbose(options, "Retrying.\n\n")
      attempt += 1
      continue
    }
    let reply = http_transfer.head_of(incoming)
    log_verbose(options, "connected.\n")
    if options.server_response {
      log_verbose(options, "HTTP request sent, awaiting response... \n")
      log_verbose(options, f"  HTTP/1.1 {reply.status} {reply.reason}\n")
      for header in reply.headers { log_verbose(options, f"  {header.name}: {header.value}\n") }
    } else {
      log_verbose(options, f"HTTP request sent, awaiting response... {reply.status} {reply.reason}\n")
    }
    if let next = http_transfer.redirect_request(request, reply) {
      let _ = incoming.close()
      log_verbose(options, f"Location: {http_transfer.header_value(reply.headers, "location") ?? ""} [following]\n")
      if hops >= options.max_redirect {
        log_verbose(options, f"{options.max_redirect} redirections exceeded.\n")
        return {status: EXIT_SERVER, bytes: 0, millis: 0, saved: false}
      }
      hops += 1
      attempt = 1
      url = next.url
      method = next.method
      headers = next.headers
      body = next.body
      host = http_transfer.url_host(url)
      port = http_transfer.url_port(url)
      continue
    }
    let length = content_length(reply.headers)
    if reply.status == 401 and options.user == null {
      log_verbose(options, "\nUsername/Password Authentication Failed.\n")
      return {status: EXIT_AUTH, bytes: 0, millis: 0, saved: false}
    }
    if have > 0 and (reply.status == 416 or (reply.status == 200 and length != null and have >= length)) {
      log_verbose(options, "\n    The file is already fully retrieved; nothing to do.\n\n")
      return {status: 0, bytes: 0, millis: 0, saved: false}
    }
    if reply.status == 304 and options.timestamping {
      log_verbose(options, f"File '{target.label}' not modified on server. Omitting download.\n\n")
      return {status: 0, bytes: 0, millis: 0, saved: false}
    }
    if reply.status >= 400 {
      if options.terse { log(options, f"{url}:\n") }
      if options.spider {
        log(options, "Remote file does not exist -- broken link!!!\n")
        log_verbose(options, "\n")
        return {status: EXIT_SERVER, bytes: 0, millis: 0, saved: false}
      }
      log(options, f"{stamp()} ERROR {reply.status}: {reply.reason}.\n{if options.terse { "" } else { "\n" }}")
      if reply.status in options.retry_statuses and !last {
        let _ = incoming.close()
        attempt += 1
        continue
      }
      return {status: EXIT_SERVER, bytes: 0, millis: 0, saved: false}
    }
    let kind = http_transfer.header_value(reply.headers, "content-type")
    if options.spider {
      if options.terse { log(options, f"{stamp()} URL: {url} {reply.status} {reply.reason}\n") }
      log_verbose(options, spider_summary(length, kind))
      return {status: 0, bytes: 0, millis: 0, saved: false}
    }

    # A server that knows nothing of ranges sends the document from its start,
    # and what is here already is passed over.
    let partial = have > 0 and reply.status == 206
    if partial and range_start(reply.headers) != have {
      log_verbose(options, "\nThe server answered with another part than the one asked for.\n\n")
      return {status: EXIT_GENERIC, bytes: 0, millis: 0, saved: false}
    }
    var total = length
    if partial {
      total = range_total(reply.headers)
      if total == null and length != null { total = length + have }
    }
    let changed = http_transfer.http_date(http_transfer.header_value(reply.headers, "last-modified") ?? "")
    if local_time > 0 and changed > 0 and changed <= local_time {
      if let target_path = target.path {
        let here = target_path.metadata()?.size
        if total == null or total == here {
          log_verbose(options, f"Server ignored If-Modified-Since header for file '{target.label}'.\nYou might want to add --no-if-modified-since option.\n\n")
          return {status: 0, bytes: 0, millis: 0, saved: false}
        }
      }
    }
    if options.output == null and attempt == 1 {
      var given = null
      if options.trust_server_names and hops > 0 {
        given = local_name(url)
      }
      if options.content_disposition {
        if let named = disposition_name(http_transfer.header_value(reply.headers, "content-disposition") ?? "") { given = named }
      }
      if let name = given {
        let chosen = unique_name(directory, name, reuse)
        if options.no_clobber and name_taken(chosen) {
          log(options, f"File '{chosen}' already there; not retrieving.\n\n")
          return {status: 0, bytes: 0, millis: 0, saved: false}
        }
        target = {path: chosen, label: f"{chosen}", stdout: false}
      }
    }

    log_verbose(options, length_line(total, kind, have, partial))
    log_verbose(options, f"Saving to: '{target.label}'\n")
    guard let sink = http_transfer.open_sink(target.path, origin + have) else { |failure|
      log(options, f"\nCannot write to '{target.label}' ({gnu.strerror(failure)}).\n")
      return {status: EXIT_IO, bytes: 0, millis: 0, saved: false}
    }
    let before = if partial { have } else { 0 }
    var passed_over = if partial { 0 } else { have }
    var received = 0
    var broken: http_transfer.TransferFailure? = null
    var unwritten = null
    var drawn = -1000
    var turn = 0
    let columns = if bar { screen_columns(options.log_fd) } else { 80 }
    let name = target.label.split("/")[-1]
    let started = monotonic.now()?
    if shows_progress { log(progress_options, "\n") }
    while true {
      let elapsed = monotonic.since_ms(started, monotonic.now()?)
      if bar and shows_progress and elapsed - drawn >= 200 {
        log(progress_options, bar_line(name, columns, total, before + received, before, elapsed, false, turn))
        drawn = elapsed
        turn += 1
      }
      if options.limit_rate > 0 {
        let due = received * 1000 / options.limit_rate
        if due > elapsed { time.sleep(time.millis(due - elapsed)) }
      }
      guard let got = http_transfer.next_part(incoming) else { |failure|
        broken = failure
        break
      }
      guard let part = got else { break }
      received += part.len()
      let skip = if passed_over > part.len() { part.len() } else { passed_over }
      passed_over -= skip
      let written = unix.write_all_fd(sink, if skip > 0 { part.slice(skip, part.len()) } else { part })
      if let Err(failure) = written {
        unwritten = failure
        break
      }
      if before + received > have { have = before + received }
    }
    let _ = incoming.close()
    http_transfer.close_sink(sink)
    let elapsed = monotonic.since_ms(started, monotonic.now()?)
    fetched += received
    spent += elapsed
    if let failure = unwritten {
      log(options, f"\nCannot write to '{target.label}' ({gnu.strerror(failure)}).\n")
      return {status: EXIT_IO, bytes: 0, millis: 0, saved: false}
    }
    let counted = before + received
    if shows_progress {
      if bar {
        log(progress_options, f"{bar_line(name, columns, total, counted, before, elapsed, true, turn)}\n\n")
      } else {
        log(progress_options, f"{progress_rows(total, counted, received, before, elapsed)}\n")
      }
    }
    let rate = rate_of(received, elapsed) |> unit_rate(_)
    if let failure = broken {
      log_verbose(options, f"{stamp()} ({rate}) - {cut_short(failure, counted, total)}")
      if last {
        log_verbose(options, "Giving up.\n\n")
        return {status: EXIT_NETWORK, bytes: 0, millis: 0, saved: false}
      }
      log_verbose(options, "Retrying.\n\n")
      attempt += 1
      continue
    }
    if options.timestamping and changed == 0 { log_verbose(options, "Last-modified header missing -- time-stamps turned off.\n") }
    if let target_path = target.path {
      if options.server_times and changed > 0 { http_transfer.take_server_time(target_path, reply.headers) }
    }
    let verb = if target.stdout { "written to stdout" } else { f"'{target.label}' saved" }
    let sizes = if let size = total { f"[{counted}/{size}]" } else { f"[{counted}]" }
    if options.terse {
      log(options, f"{stamp()} URL:{url} {sizes} -> \"{target.label}\" [{attempt}]\n")
    } else {
      log(options, f"{stamp()} ({rate}) - {verb} {sizes}\n\n")
    }
    return {status: 0, bytes: fetched, millis: spent, saved: true}
  }
  {status: 0, bytes: 0, millis: 0, saved: false}
}

proc screen_columns(fd: Int) [io, error] -> Int {
  let columns = if unix.isatty(fd) { unix.window_size(fd)?.cols } else { 80 }
  if columns < 45 { 80 } else { columns }
}

pure looks_numeric(host: Str) -> Bool {
  host.find(":") != null or rx"^[0-9.]+$".matches(host)
}

pure content_length(headers: List[Header]) -> Int? {
  let text = http_transfer.header_value(headers, "content-length")
  if let value = text {
    let parsed = value.trim().parse_int() ?? -1
    return parsed when parsed >= 0
  }
  null
}

# The complete size in `Content-Range: bytes FROM-TO/TOTAL`.
pure range_total(headers: List[Header]) -> Int? {
  let text = http_transfer.header_value(headers, "content-range")
  if let value = text {
    let slash = value.find("/")
    if slash != null {
      let parsed = value.byte_slice(slash + 1).trim().parse_int() ?? -1
      return parsed when parsed >= 0
    }
  }
  null
}

# Where the part in `Content-Range: bytes FROM-TO/TOTAL` starts.
pure range_start(headers: List[Header]) -> Int? {
  let found = rx"^ *bytes +([0-9]+)-".captures(http_transfer.header_value(headers, "content-range") ?? "")
  if found.is_empty() { null } else { found[1].parse_int() ?? null }
}

pure sized(count: Int) -> Str {
  if count >= 1024 { f"{count} ({human_size(count)})" } else { f"{count}" }
}

pure length_line(total: Int?, kind: Str?, resume_from: Int, partial: Bool) -> Str {
  let label = if let type_name = kind { f" [{type_name}]" } else { "" }
  if let size = total {
    if partial {
      return f"Length: {sized(size)}, {sized(size - resume_from)} remaining{label}\n"
    }
    return f"Length: {sized(size)}{label}\n"
  }
  f"Length: unspecified{label}\n"
}

pure spider_summary(total: Int?, kind: Str?) -> Str {
  f"{length_line(total, kind, 0, false)}Remote file exists and could contain further links,\nbut recursion is disabled -- not retrieving.\n\n"
}

# What completes the connect and response line for each cause of failure.
pure failure_plan(failure: http_transfer.TransferFailure, host: Str, refused: Bool) -> Plan {
  match failure {
    http_transfer.TransferFailure.Dns => {status: EXIT_NETWORK, line: f"failed: Name does not resolve.\nwget: unable to resolve host address '{host}'\n", retry: false}
    http_transfer.TransferFailure.Connect => {status: EXIT_NETWORK, line: "failed: Connection refused.\n", retry: refused}
    http_transfer.TransferFailure.ConnectTimeout => {status: EXIT_NETWORK, line: "failed: Operation timed out.\n", retry: true}
    http_transfer.TransferFailure.Timeout => {status: EXIT_NETWORK, line: "connected.\nHTTP request sent, awaiting response... Read error (Operation timed out) in headers.\n", retry: true}
    http_transfer.TransferFailure.EmptyReply => {status: EXIT_NETWORK, line: "connected.\nHTTP request sent, awaiting response... No data received.\n", retry: true}
    http_transfer.TransferFailure.Certificate => {
      status: EXIT_TLS,
      line: f"connected.\nERROR: cannot verify {host}'s certificate, issued by unknown authority:\n  Unable to locally verify the issuer's authority.\nTo connect to {host} insecurely, use `--no-check-certificate'.\n",
      retry: false,
    }
    http_transfer.TransferFailure.Handshake {message} => {status: EXIT_TLS, line: f"connected.\n{message}\nUnable to establish SSL connection.\n", retry: false}
    http_transfer.TransferFailure.TrustStore => {status: EXIT_TLS, line: "failed: Cannot read the CA certificate file.\n", retry: false}
    http_transfer.TransferFailure.Redirects {message} => {status: EXIT_SERVER, line: f"{message}.\n", retry: false}
    http_transfer.TransferFailure.RefusedRedirect {scheme} => {status: EXIT_SERVER, line: f"redirect to {scheme} refused.\n", retry: false}
    http_transfer.TransferFailure.Write {message} => {status: EXIT_IO, line: f"{message}\n", retry: false}
    http_transfer.TransferFailure.Scheme {message} => {status: EXIT_GENERIC, line: f"{message}\n", retry: false}
    http_transfer.TransferFailure.Status {code} => {status: EXIT_SERVER, line: f"ERROR {code}.\n", retry: false}
    http_transfer.TransferFailure.Other {message} => {status: EXIT_NETWORK, line: f"failed: {message}.\n", retry: false}
  }
}

proc open_log(name: Str, append: Bool) [fs, io, error] -> Result[Int, Error] {
  let path = fp"{name}"
  if ! append or ! path.exists() { path.write(b"") }
  unix.open_fd(path, write: true, nonblock: false, flags: ["append"])
}

proc main(...argv: List[Str]) [net, fs, process, env, io, error, time] {
  var options = parse(argv)
  if options.version {
    gnu.write_text(f"GNU Wget {VERSION} (XSH core, net module)\n")
    return
  }
  if options.help {
    gnu.write_text(HELP)
    return
  }
  var urls = options.urls
  if let list = options.input_file {
    let text = if list == "-" { io.stdin_text() } else { fp"{list}".read_text() }
    match text {
      Ok(content) => {
        for line in content.lines() {
          if line.trim() != "" { urls += [line.trim()] }
        }
      }
      Err(failure) => {
        log(options, f"{list}: {gnu.strerror(failure)}\n")
        exit EXIT_GENERIC
      }
    }
  }
  if options.verbose and options.quiet { usage_failure("Can't be verbose and quiet at the same time.", EXIT_GENERIC) }
  if options.timestamping and options.no_clobber { usage_failure("Can't timestamp and not clobber old files at the same time.", EXIT_GENERIC) }
  if urls.is_empty() {
    if let list = options.input_file {
      log(options, f"No URLs found in {list}.\n")
      return
    }
    usage_failure("missing URL", EXIT_GENERIC)
  }
  if let name = options.log_file {
    match open_log(name, options.log_append) {
      Ok(fd) => { options = {...options, log_fd: fd} }
      Err(failure) => {
        io.write_stderr(f"{name}: {gnu.strerror(failure)}\n")
        io.flush_stderr()
        exit EXIT_GENERIC
      }
    }
  }
  if options.timestamping and options.output != null {
    log(options, "WARNING: timestamping does nothing in combination with -O. See the manual\nfor details.\n\n")
    options = {...options, timestamping: false}
  }
  let began = monotonic.now()?
  var status = 0
  var files = 0
  var total = 0
  var spent = 0
  var first = true
  for url in urls {
    if ! first and options.wait > 0ms { time.sleep(options.wait) }
    let outcome = retrieve(options, url, first)
    first = false
    if outcome.status != 0 and status == 0 { status = outcome.status }
    if outcome.saved {
      files += 1
      total += outcome.bytes
      spent += outcome.millis
    }
  }
  if urls.len() > 1 and files > 0 {
    let wall = monotonic.since_ms(began, monotonic.now()?)
    log(options, f"FINISHED --{stamp()}--\nTotal wall clock time: {elapsed_text(wall)}\nDownloaded: {files} files, {human_size(total)} in {elapsed_text(spent)} ({unit_rate(rate_of(total, spent))})\n")
  }
  exit status
}
