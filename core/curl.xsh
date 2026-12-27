#!/bin/xsh
use lib.http_transfer
use lib.monotonic

const VERSION = "8.22.0"

# One command-line option: its long name, its short letter (or ""), whether it
# takes a value, and the key `apply` switches on.
type Spec = {long: Str, short: Str, value: Bool, key: Str}

const OPTIONS: List[Spec] = [
  {long: "silent", short: "s", value: false, key: "silent"},
  {long: "show-error", short: "S", value: false, key: "show_error"},
  {long: "fail", short: "f", value: false, key: "fail"},
  {long: "fail-with-body", short: "", value: false, key: "fail_with_body"},
  {long: "include", short: "i", value: false, key: "include"},
  {long: "show-headers", short: "i", value: false, key: "include"},
  {long: "head", short: "I", value: false, key: "head"},
  {long: "verbose", short: "v", value: false, key: "verbose"},
  {long: "location", short: "L", value: false, key: "location"},
  {long: "location-trusted", short: "", value: false, key: "location"},
  {long: "proto", short: "", value: true, key: "protocols"},
  {long: "proto-redir", short: "", value: true, key: "redirect_protocols"},
  {long: "insecure", short: "k", value: false, key: "insecure"},
  {long: "compressed", short: "", value: false, key: "compressed"},
  {long: "get", short: "G", value: false, key: "get"},
  {long: "globoff", short: "g", value: false, key: "globoff"},
  {long: "remote-name", short: "O", value: false, key: "remote_name"},
  {long: "remote-header-name", short: "J", value: false, key: "remote_header_name"},
  {long: "limit-rate", short: "", value: true, key: "limit_rate"},
  {long: "remote-time", short: "R", value: false, key: "remote_time"},
  {long: "create-dirs", short: "", value: false, key: "create_dirs"},
  {long: "progress-bar", short: "#", value: false, key: "progress_bar"},
  {long: "no-progress-meter", short: "", value: false, key: "no_progress"},
  {long: "http1.1", short: "", value: false, key: "already_default"},
  # Nothing below TLS 1.2 is spoken, output is passed on as it comes, and there is no configuration file.
  {long: "tlsv1", short: "", value: false, key: "already_default"},
  {long: "tlsv1.2", short: "", value: false, key: "already_default"},
  {long: "no-buffer", short: "N", value: false, key: "already_default"},
  {long: "disable", short: "q", value: false, key: "already_default"},
  {long: "output-dir", short: "", value: true, key: "output_dir"},
  {long: "no-clobber", short: "", value: false, key: "no_clobber"},
  {long: "remove-on-error", short: "", value: false, key: "remove_on_error"},
  {long: "fail-early", short: "", value: false, key: "fail_early"},
  {long: "retry-max-time", short: "", value: true, key: "retry_max_time"},
  {long: "time-cond", short: "z", value: true, key: "time_cond"},
  {long: "basic", short: "", value: false, key: "already_default"},
  {long: "version", short: "V", value: false, key: "version"},
  {long: "help", short: "h", value: false, key: "help"},
  {long: "output", short: "o", value: true, key: "output"},
  {long: "request", short: "X", value: true, key: "request"},
  {long: "header", short: "H", value: true, key: "header"},
  {long: "data", short: "d", value: true, key: "data"},
  {long: "data-ascii", short: "", value: true, key: "data"},
  {long: "data-raw", short: "", value: true, key: "data_raw"},
  {long: "data-binary", short: "", value: true, key: "data_binary"},
  {long: "data-urlencode", short: "", value: true, key: "data_urlencode"},
  {long: "json", short: "", value: true, key: "json"},
  {long: "form", short: "F", value: true, key: "form"},
  {long: "form-string", short: "", value: true, key: "form_string"},
  {long: "user", short: "u", value: true, key: "user"},
  {long: "user-agent", short: "A", value: true, key: "user_agent"},
  {long: "referer", short: "e", value: true, key: "referer"},
  {long: "cookie", short: "b", value: true, key: "cookie"},
  {long: "cookie-jar", short: "c", value: true, key: "cookie_jar"},
  {long: "dump-header", short: "D", value: true, key: "dump_header"},
  {long: "write-out", short: "w", value: true, key: "write_out"},
  {long: "connect-timeout", short: "", value: true, key: "connect_timeout"},
  {long: "max-time", short: "m", value: true, key: "max_time"},
  {long: "retry", short: "", value: true, key: "retry"},
  {long: "retry-delay", short: "", value: true, key: "retry_delay"},
  {long: "retry-connrefused", short: "", value: false, key: "retry_connrefused"},
  {long: "retry-all-errors", short: "", value: false, key: "retry_all_errors"},
  {long: "cacert", short: "", value: true, key: "cacert"},
  {long: "max-redirs", short: "", value: true, key: "max_redirs"},
  {long: "upload-file", short: "T", value: true, key: "upload_file"},
  {long: "range", short: "r", value: true, key: "range"},
  {long: "continue-at", short: "C", value: true, key: "continue_at"},
  {long: "max-filesize", short: "", value: true, key: "max_filesize"},
  {long: "stderr", short: "", value: true, key: "stderr"},
  {long: "url", short: "", value: true, key: "url"},
]

# Options real curl has that this applet does !implement. Each one stops
# with curl's "not supported by this build" diagnostic and status 4 rather than
# being accepted and ignored; anything else unknown is curl's "is unknown".
const UNSUPPORTED = [
  "proxy", "x", "config", "K", "parallel", "Z", "http1.0", "0", "http2", "http3",
  "ipv4", "4", "ipv6", "6", "netrc", "n", "digest", "ntlm", "negotiate", "anyauth",
  "oauth2-bearer", "next", "cert", "E",
  "key", "interface", "resolve", "connect-to", "unix-socket", "noproxy", "proxy-user", "U", "trace",
  "trace-ascii", "trace-time", "quote", "Q", "append", "a", "tlsv1.3", "ciphers",
  "capath", "path-as-is", "request-target", "speed-limit", "Y",
  "speed-time", "y", "alt-svc", "hsts", "doh-url", "xattr",
  "ssl", "ssl-reqd", "libcurl",
  "list-only", "l", "crlf", "ignore-content-length",
  "etag-save", "etag-compare", "variable", "aws-sigv4", "post301", "post302", "post303",
]

# One part of a `multipart/form-data` body. FILE is the name it is sent under, for a file.
type FormPart = {name: Str, body: Bytes, file: Str?, kind: Str?}

type Settings = {
  urls: List[Str],
  outputs: List[Str],
  silent: Bool,
  show_error: Bool,
  fail: Bool,
  fail_with_body: Bool,
  include: Bool,
  head: Bool,
  verbose: Bool,
  location: Bool,
  protocols: List[Str],
  redirect_protocols: List[Str],
  insecure: Bool,
  compressed: Bool,
  get: Bool,
  globoff: Bool,
  create_dirs: Bool,
  limit_rate: Int,
  output_dir: Str?,
  no_clobber: Bool,
  remove_on_error: Bool,
  fail_early: Bool,
  retry_max_time: Int,
  time_cond: Str?,
  progress_bar: Bool,
  no_progress: Bool,
  method: Str?,
  headers: List[Header],
  data: List[Bytes],
  form: List[FormPart],
  json: Bool,
  remote_header_name: Bool,
  remote_time: Bool,
  user: Str?,
  user_agent: Str?,
  referer: Str?,
  cookies: List[Str],
  cookie_jar: Str?,
  dump_header: Str?,
  write_out: Str?,
  connect_timeout: Duration?,
  max_time: Duration?,
  retries: Int,
  retry_delay: Int?,
  retry_connrefused: Bool,
  retry_all_errors: Bool,
  cacert: Path?,
  max_redirs: Int,
  upload_file: Str?,
  range: Str?,
  continue_at: Str?,
  max_filesize: Int?,
  stderr_to_stdout: Bool,
  want_version: Bool,
  want_help: Bool,
}

type Header = http_transfer.Header
type Request = http_transfer.Request

# Stands for the value of a `-H 'Name:'` header, which removes a default.
const REMOVE_MARK = "\0remove"

const HELP = """Usage: curl [options...] <url>
 -d, --data <data>            Post data
 -F, --form <name=content>    Post a form with files, as name=@file
 -f, --fail                   Fail fast with no output on HTTP errors
 -I, --head                   Show document info only
 -H, --header <header/@file>  Pass custom header(s) to server
 -h, --help                   Show this help
 -o, --output <file>          Write to file instead of stdout
 -O, --remote-name            Write output to file named as remote file
 -i, --show-headers           Show response headers in output
 -s, --silent                 Silent mode
 -T, --upload-file <file>     Transfer local FILE to destination
 -u, --user <user:password>   Server user and password
 -A, --user-agent <name>      Send User-Agent <name> to server
 -v, --verbose                Make the operation more talkative
 -z, --time-cond <time>       Transfer based on a time condition
     --limit-rate <speed>     Limit transfer speed to RATE
     --output-dir <dir>       Directory to save files in
     --no-clobber             Do not overwrite files that already exist
     --remove-on-error        Remove output file on errors
 -V, --version                Show version number and quit
"""

const METER_HEADER = "  % Total    % Received % Xferd  Average Speed  Time    Time    Time   Current\n                                 Dload  Upload  Total   Spent   Left   Speed\n"
const ALLOWED_METHODS = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"]
# The protocols this implementation speaks, which `--proto` and `--proto-redir` choose from.
const PROTOCOLS = ["http", "https"]
# Statuses curl treats as transient for --retry.
const TRANSIENT_STATUS = [408, 429, 500, 502, 503, 504]


proc fail_usage(message: Str, code = 2) [io, error] {
  io.write_stderr(f"curl: {message}\n")
  io.write_stderr("curl: try 'curl --help' or 'curl --manual' for more information\n")
  io.flush_stderr()
  exit code
}

pure initial() -> Settings {
  {
    urls: [], outputs: [], silent: false, show_error: false, fail: false, fail_with_body: false,
    include: false, head: false, verbose: false, location: false, insecure: false,
    protocols: PROTOCOLS, redirect_protocols: PROTOCOLS,
    compressed: false, get: false, globoff: false, create_dirs: false, limit_rate: 0, output_dir: null, no_clobber: false,
    remove_on_error: false, fail_early: false, retry_max_time: 0, time_cond: null, progress_bar: false,
    no_progress: false, method: null, headers: [], data: [], form: [], json: false, remote_header_name: false, remote_time: false, user: null, user_agent: null,
    referer: null, cookies: [], cookie_jar: null, dump_header: null, write_out: null,
    connect_timeout: null, max_time: null, retries: 0, retry_delay: null,
    retry_connrefused: false, retry_all_errors: false, cacert: null, max_redirs: 50,
    upload_file: null, range: null, continue_at: null, max_filesize: null,
    stderr_to_stdout: false, want_version: false, want_help: false,
  }
}

# curl takes seconds as a decimal number and rejects anything else.
proc seconds_ms(option: Str, text: Str) [io, error] -> Int {
  let parsed = text.parse_float()
  if let Ok(value) = parsed {
    if value < 0.0 { fail_usage(f"option {option}: expected a proper numerical parameter") }
    return (value * 1000.0).round() ?? 0
  } else {
    fail_usage(f"option {option}: expected a proper numerical parameter")
  }

  0
}

proc whole_number(option: Str, text: Str) [io, error] -> Int {
  let parsed = text.parse_int() ?? -1
  if parsed < 0 and text != "-1" {
    fail_usage(f"option {option}: expected a proper numerical parameter")
  }
  parsed
}

# `--proto` and `--proto-redir` name protocols separated by commas: a bare or
# `+` name permits one more, `-` denies one and `=` permits only that one.
proc protocol_set(option: Str, text: Str) [io, error] -> List[Str] {
  var chosen: List[Str] = PROTOCOLS
  for token in text.split(",") {
    let sign = if token.starts_with("+") or token.starts_with("-") or token.starts_with("=") { token.byte_slice(0, 1) } else { "" }
    let name = token.byte_slice(sign.byte_len()).lower()
    if name != "all" and name not in PROTOCOLS {
      io.write_stderr(f"curl: unrecognized protocol '{name}'\n")
      fail_usage(f"option {option}: is badly used here")
    }
    let named = if name == "all" { PROTOCOLS } else { [name] }
    chosen = if sign == "=" {
      named
    } else if sign == "-" {
      [protocol for protocol in chosen if protocol not in named]
    } else {
      [protocol for protocol in PROTOCOLS if protocol in chosen or protocol in named]
    }
  }
  if chosen.is_empty() { fail_usage(f"option {option}: is badly used here") }
  chosen
}

proc parse_header(settings: Settings, line: Str) [io, error] -> Settings {
  if line.starts_with("@") { fail_usage("option --header: reading headers from a file is not supported", 4) }
  let colon = line.find(":")
  if colon == null {
    if line.ends_with(";") {
      let name = line.byte_slice(0, line.byte_len() - 1).trim()
      return {...settings, headers: settings.headers.extend([{name: name, value: ""}])}
    }
    return settings
  }
  let at = colon
  let name = line.byte_slice(0, at).trim()
  let value = line.byte_slice(at + 1).trim()
  {...settings, headers: settings.headers.extend([{name: name, value: if value == "" { REMOVE_MARK } else { value }}])}
}

# PARTS with MORE at the end of the last one, since `--json` adds no `&`.
pure appended(parts: List[Bytes], more: Bytes) -> List[Bytes] {
  if parts.is_empty() { [more] } else { parts[..parts.len() - 1].extend([bytes.concat([parts[-1], more])]) }
}

proc literal_part(option: Str, value: Str) [io, error] -> FormPart {
  let pair = value.split("=", 1)
  if pair.len() < 2 { fail_usage(f"option {option}: is badly used here") }
  {name: pair[0], body: bytes.from_text(pair[1]), file: null, kind: null}
}

# The type that curl gives an upload by the ending of its name.
pure guessed_type(name: Str) -> Str {
  let lower = name.lower()
  for known in [
    {ending: ".gif", kind: "image/gif"}, {ending: ".jpg", kind: "image/jpeg"},
    {ending: ".jpeg", kind: "image/jpeg"}, {ending: ".png", kind: "image/png"},
    {ending: ".svg", kind: "image/svg+xml"}, {ending: ".txt", kind: "text/plain"},
    {ending: ".htm", kind: "text/html"}, {ending: ".html", kind: "text/html"},
    {ending: ".pdf", kind: "application/pdf"}, {ending: ".xml", kind: "application/xml"},
  ] {
    return known.kind when lower.ends_with(known.ending)
  }
  "application/octet-stream"
}

# The start of TEXT up to a semicolon, without the quotes around it, and what follows the semicolon.
pure form_word(text: Str) -> List[Str] {
  let quoted = rx"""^\s*"((?:[^"\\]|\\.)*)"[^;]*;?""".captures(text)
  if ! quoted.is_empty() {
    return [quoted[1].replace("\\\"", with: "\"").replace("\\\\", with: "\\"), text.byte_slice(quoted[0].byte_len())]
  }
  let pair = text.split(";", 1)
  [pair[0], if pair.len() > 1 { pair[1] } else { "" }]
}

# `-F name=content`, `name=@file` for an upload and `name=<file` for a file's
# text as the content. `;type=` and `;filename=` may follow.
proc form_part(option: Str, value: Str) [io, fs, error] -> FormPart {
  let pair = value.split("=", 1)
  if pair.len() < 2 { fail_usage(f"option {option}: is badly used here") }
  let mark = if pair[1].starts_with("@") or pair[1].starts_with("<") { pair[1].byte_slice(0, 1) } else { "" }
  var words = form_word(pair[1].byte_slice(mark.byte_len()))
  let content = words[0]
  var file = null
  var kind = null
  while words[1] != "" {
    let setting = words[1].split("=", 1)
    let name = setting[0].trim()
    words = form_word(if setting.len() > 1 and name in ["type", "filename"] { setting[1] } else { words[1] })
    if name == "type" {
      kind = words[0].trim()
    } else if name == "filename" {
      file = words[0]
    } else if kind != null and setting.len() > 1 and name not in ["headers", "encoder"] {
      # A parameter of the type itself, such as `; charset=utf-8`.
      kind = f"{kind}; {words[0].trim()}"
    }
  }
  return {name: pair[0], body: bytes.from_text(content), file: file, kind: kind} when mark == ""
  if mark == "@" {
    file = file ?? (if content == "-" { "-" } else { fp"{content}".name() })
    if kind == null and content != "-" { kind = guessed_type(file ?? content) }
  }
  {name: pair[0], body: data_part(option, f"@{content}", false, true), file: file, kind: kind}
}

pure quoted_name(name: Str) -> Str {
  name.replace("\\", with: "\\\\").replace("\"", with: "%22").replace("\r", with: "%0D").replace("\n", with: "%0A")
}

# The parts as one body, each behind a line with BOUNDARY.
pure form_body(parts: List[FormPart], boundary: Str) -> Bytes {
  let pieces = collect {
    for part in parts {
      let file = if part.file == null { "" } else { f"; filename=\"{quoted_name(part.file)}\"" }
      let kind = if part.kind == null { "" } else { f"Content-Type: {part.kind}\r\n" }
      yield bytes.from_text(f"--{boundary}\r\nContent-Disposition: form-data; name=\"{quoted_name(part.name)}\"{file}\r\n{kind}\r\n")
      yield part.body
      yield b"\r\n"
    }
    yield bytes.from_text(f"--{boundary}--\r\n")
  }
  bytes.concat(pieces)
}

# `-d @file` strips carriage returns and newlines from the file; `@-` reads
# standard input; `--data-binary` keeps the bytes exactly.
proc data_part(option: Str, value: Str, strip: Bool, files: Bool) [io, fs, error] -> Bytes {
  return bytes.from_text(value) when ! files or ! value.starts_with("@")
  let name = value.byte_slice(1)
  let raw = if name == "-" { io.stdin_bytes() } else { fp"{name}".read_bytes() }
  if let Ok(content) = raw {
    return content unless strip
    let kept = collect {
      for index in range(content.len()) {
        let byte = content.byte_at(index) ?? 0
        yield byte when byte != 10 and byte != 13
      }
    }
    return bytes.from_ints(kept) ?? b""
  } else {
    io.write_stderr(f"curl: Failed to open {name}\n")
    io.flush_stderr()
    fail_usage(f"option {option}: error encountered when reading a file", 26)
  }

  b""
}

# --data-urlencode forms: `content`, `=content`, `name=content`, `@file`,
# `name@file`.
proc urlencoded_part(value: Str) [io, fs, error] -> Bytes {
  let equals = value.find("=")
  let at = value.find("@")
  if equals != null and (at == null or equals < at) {
    let name = value.byte_slice(0, equals)
    let content = bytes.from_text(value.byte_slice(equals + 1))
    let encoded = http_transfer.percent_encode(content, true)
    return bytes.from_text(if name == "" { encoded } else { f"{name}={encoded}" })
  }
  if at != null {
    let name = value.byte_slice(0, at)
    let content = data_part("--data-urlencode", value.byte_slice(at), false, true)
    let encoded = http_transfer.percent_encode(content, true)
    return bytes.from_text(if name == "" { encoded } else { f"{name}={encoded}" })
  }
  bytes.from_text(http_transfer.percent_encode(bytes.from_text(value), true))
}

# A speed in bytes per second, with an optional k, m or g for powers of 1024.
proc rate_limit(text: Str) [io, error] -> Int {
  let found = rx"^([0-9]+(?:[.][0-9]*)?)([kKmMgG]?)[bB]?$".captures(text)
  if found.is_empty() { fail_usage("unsupported rate unit. Use G, M, K or B") }
  var value = found[1].parse_float() ?? 0.0
  for unit in ["k", "m", "g"] {
    break when found[2] == ""
    value = value * 1024.0
    break when unit == found[2].lower()
  }
  value.round() ?? 0
}

proc apply(settings: Settings, spec: Spec, option: Str, value: Str) [io, fs, error] -> Settings {
  match spec.key {
    "silent" => {...settings, silent: true}
    "show_error" => {...settings, show_error: true}
    "fail" => {...settings, fail: true}
    "fail_with_body" => {...settings, fail: true, fail_with_body: true}
    "include" => {...settings, include: true}
    "head" => {...settings, head: true}
    "verbose" => {...settings, verbose: true}
    "location" => {...settings, location: true}
    "protocols" => {...settings, protocols: protocol_set(option, value)}
    "redirect_protocols" => {...settings, redirect_protocols: protocol_set(option, value)}
    "insecure" => {...settings, insecure: true}
    "compressed" => {...settings, compressed: true}
    "get" => {...settings, get: true}
    "globoff" => {...settings, globoff: true}
    "create_dirs" => {...settings, create_dirs: true}
    "output_dir" => {...settings, output_dir: value}
    "no_clobber" => {...settings, no_clobber: true}
    "remove_on_error" => {...settings, remove_on_error: true}
    "fail_early" => {...settings, fail_early: true}
    "retry_max_time" => {...settings, retry_max_time: seconds_ms(option, value)}
    "time_cond" => {...settings, time_cond: value}
    "limit_rate" => {...settings, limit_rate: rate_limit(value)}
    "progress_bar" => {...settings, progress_bar: true}
    "no_progress" => {...settings, no_progress: true}
    "already_default" => settings
    "version" => {...settings, want_version: true}
    "help" => {...settings, want_help: true}
    "remote_name" => {...settings, outputs: settings.outputs.extend(["\0remote"])}
    "output" => {...settings, outputs: settings.outputs.extend([value])}
    "request" => {...settings, method: value}
    "header" => parse_header(settings, value)
    "data" => {...settings, data: settings.data.extend([data_part(option, value, true, true)])}
    "data_raw" => {...settings, data: settings.data.extend([data_part(option, value, false, false)])}
    "data_binary" => {...settings, data: settings.data.extend([data_part(option, value, false, true)])}
    "data_urlencode" => {...settings, data: settings.data.extend([urlencoded_part(value)])}
    "json" => {...settings, json: true, data: appended(settings.data, data_part(option, value, false, true))}
    "form" => {...settings, form: settings.form.extend([form_part(option, value)])}
    "form_string" => {...settings, form: settings.form.extend([literal_part(option, value)])}
    "remote_header_name" => {...settings, remote_header_name: true}
    "remote_time" => {...settings, remote_time: true}
    "user" => {...settings, user: value}
    "user_agent" => {...settings, user_agent: value}
    "referer" => {...settings, referer: value}
    "cookie" => {...settings, cookies: settings.cookies.extend([value])}
    "cookie_jar" => {...settings, cookie_jar: value}
    "dump_header" => {...settings, dump_header: value}
    "write_out" => {...settings, write_out: value}
    "connect_timeout" => {...settings, connect_timeout: time.millis(seconds_ms(option, value))}
    "max_time" => {...settings, max_time: time.millis(seconds_ms(option, value))}
    "retry" => {...settings, retries: whole_number(option, value)}
    "retry_delay" => {...settings, retry_delay: seconds_ms(option, value)}
    "retry_connrefused" => {...settings, retry_connrefused: true}
    "retry_all_errors" => {...settings, retry_all_errors: true}
    "cacert" => {
      let present = fp"{value}".exists() ?? false
      if !present {
        io.write_stderr(f"curl: The file '{value}' provided to --cacert does not exist\n")
        io.flush_stderr()
        fail_usage("option --cacert: is badly used here")
      }
      {...settings, cacert: fp"{value}"}
    }
    "max_redirs" => {...settings, max_redirs: whole_number(option, value)}
    "upload_file" => {...settings, upload_file: value}
    "range" => {...settings, range: value}
    "continue_at" => {...settings, continue_at: value}
    "max_filesize" => {...settings, max_filesize: whole_number(option, value)}
    "stderr" => {
      if value != "-" { fail_usage("option --stderr: only '-' is supported by this implementation", 4) }
      {...settings, stderr_to_stdout: true}
    }
    "url" => {...settings, urls: settings.urls.extend([value])}
    else => settings
  }
}

proc find_long(name: Str) [io, error] -> Spec? {
  for spec in OPTIONS {
    return spec when spec.long == name
  }
  let matches: List[Spec] = collect {
    for spec in OPTIONS {
      yield spec when spec.long.starts_with(name) and spec.long != ""
    }
  }
  return null when matches.is_empty()
  let first = matches[0]
  for spec in matches {
    if spec.key != first.key { fail_usage(f"option --{name}: is ambiguous") }
  }
  first
}

proc find_short(letter: Str) -> Spec? {
  for spec in OPTIONS {
    return spec when spec.short == letter
  }
  null
}

proc unsupported(name: Str, display: Str) [io, error] {
  if name in UNSUPPORTED {
    io.write_stderr(f"curl: option {display}: the installed libcurl version doesn't support this\n")
    io.write_stderr("curl: try 'curl --help' or 'curl --manual' for more information\n")
    io.flush_stderr()
    exit 4
  }
}

proc parse(argv: List[Str]) [io, fs, error] -> Settings {
  var settings = initial()
  var index = 0
  var operands_only = false
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if operands_only or word == "-" or !word.starts_with("-") {
      settings = {...settings, urls: settings.urls.extend([word])}
      continue
    }
    if word == "--" {
      operands_only = true
      continue
    }
    if word.starts_with("--") {
      var name = word.byte_slice(2)
      if name.starts_with("no-") and find_long(name) == null and find_long(name.byte_slice(3)) != null {
        name = name.byte_slice(3)
        let negated = find_long(name)
        if negated != null and !(negated ?? initial_spec()).value {
          let spec = negated ?? initial_spec()
          settings = negate(settings, spec)
          continue
        }
      }
      let found = find_long(name)
      if found == null {
        unsupported(name, f"--{name}")
        fail_usage(f"option --{name}: is unknown")
      }
      let spec = found ?? initial_spec()
      var value = ""
      if spec.value {
        if index >= argv.len() { fail_usage(f"option --{name}: requires parameter") }
        value = argv[index]
        index += 1
      }
      settings = apply(settings, spec, f"--{spec.long}", value)
      continue
    }
    var position = 1
    while position < word.byte_len() {
      let letter = word.byte_slice(position, 1)
      let found = find_short(letter)
      if found == null {
        unsupported(letter, f"-{letter}")
        fail_usage(f"option -{letter}: is unknown")
      }
      let spec = found ?? initial_spec()
      if spec.value {
        var value = word.byte_slice(position + 1)
        if value == "" {
          if index >= argv.len() { fail_usage(f"option -{letter}: requires parameter") }
          value = argv[index]
          index += 1
        }
        settings = apply(settings, spec, f"-{letter}", value)
        break
      }
      settings = apply(settings, spec, f"-{letter}", "")
      position += 1
    }
  }
  settings
}

pure initial_spec() -> Spec {
  {long: "", short: "", value: false, key: ""}
}

# `--no-OPTION` turns a switch back off.
pure negate(settings: Settings, spec: Spec) -> Settings {
  match spec.key {
    "silent" => {...settings, silent: false}
    "show_error" => {...settings, show_error: false}
    "fail" => {...settings, fail: false, fail_with_body: false}
    "include" => {...settings, include: false}
    "head" => {...settings, head: false}
    "verbose" => {...settings, verbose: false}
    "location" => {...settings, location: false}
    "insecure" => {...settings, insecure: false}
    "compressed" => {...settings, compressed: false}
    "get" => {...settings, get: false}
    "progress_bar" => {...settings, progress_bar: false}
    "no_progress" => {...settings, no_progress: false}
    "retry_connrefused" => {...settings, retry_connrefused: false}
    "retry_all_errors" => {...settings, retry_all_errors: false}
    else => settings
  }
}

pure plural(amount: Int, word: Str, many: Str) -> Str {
  if amount == 1 { f"{amount} {word}" } else { f"{amount} {many}" }
}

# curl's compact size column: plain bytes below 100000, then k, M, G.
pure size_column(bytes_count: Int) -> Str {
  let kilo = 1024
  let mega = 1048576
  let giga = 1073741824
  return f"{bytes_count}" when bytes_count < 100000
  return f"{bytes_count / kilo}k" when bytes_count < 10000 * kilo
  return f"{bytes_count / mega}.{bytes_count % mega / (mega / 10)}M" when bytes_count < 100 * mega
  return f"{bytes_count / mega}M" when bytes_count < 10000 * mega
  return f"{bytes_count / giga}.{bytes_count % giga / (giga / 10)}G" when bytes_count < 100 * giga
  f"{bytes_count / giga}G"
}

pure clock_column(elapsed_ms: Int) -> Str {
  let total = elapsed_ms / 1000
  return "" when total <= 0
  let minutes = total / 60
  let secs = total % 60
  let pad = if secs < 10 { "0" } else { "" }
  let minute_pad = if minutes < 10 { "0" } else { "" }
  if minutes >= 60 {
    f"{minutes / 60}:{if minutes % 60 < 10 { "0" } else { "" }}{minutes % 60}:{pad}{secs}"
  } else {
    f"{minute_pad}{minutes}:{pad}{secs}"
  }
}

const BAR = "########################################################################"


# One row of the meter. `total` is null while the size is unknown, and
# `current` is the speed of the last second.
pure meter_line(total: Int?, received: Int, elapsed_ms: Int, current: Int) -> Str {
  let speed = if elapsed_ms < 1 { received * 1000 } else { received * 1000 / elapsed_ms }
  let size = total ?? received
  var percent = 0
  var whole = 0
  if size > 0 and speed > 0 {
    percent = if size > 10000 { received / (size / 100) } else { received * 100 / size }
    if total != null { whole = size / speed }
  }
  let got = if total == null { 0 } else { percent }
  let left = whole - elapsed_ms / 1000
  let rx = size_column(received)
  f"{percent:>3} {size_column(size):>6} {got:>3} {rx:>6}   0      0 {size_column(speed):>6}      0 {clock_column(whole * 1000):>7} {clock_column(elapsed_ms):>7} {clock_column(left * 1000):>7} {size_column(current):>6}"
}

# One state of the bar that `-#` draws.
pure bar_text(total: Int, counted: Int) -> Str {
  let here = if counted > total { total } else { counted }
  let share = here.float() * 100.0 / total.float()
  f"{BAR.byte_slice(0, 72 * here / total):<72} {share.format(1):>5}%"
}

# Diagnostics and progress go to stderr and a failure to write them is
# ignored; a failed stdout write is curl's write error, status 23.
proc emit_bytes(data: Bytes) [io, error] {
  if let Err(_) = io.write_stdout_bytes(data) { exit 23 }
  if let Err(_) = io.flush_stdout() { exit 23 }
}

proc emit(text: Str, to_stdout: Bool) [io, error] {
  if to_stdout {
    emit_bytes(bytes.from_text(text))
  } else {
    let _ = io.write_stderr(text)
    let _ = io.flush_stderr()
  }
}

# One finished request's observable facts, enough for -w and -D.
type Outcome = {status: Int, reason: Str, headers: List[Header], bytes: Int, url: Str, redirects: Int, millis: Int, code: Int}

pure status_line(status: Int, reason: Str) -> Str {
  if reason == "" { f"HTTP/1.1 {status}" } else { f"HTTP/1.1 {status} {reason}" }
}

pure header_block(status: Int, reason: Str, headers: List[Header]) -> Str {
  var out = f"{status_line(status, reason)}\r\n"
  for header in headers {
    out = f"{out}{header.name}: {header.value}\r\n"
  }
  f"{out}\r\n"
}

type Cookie = {domain: Str, subdomains: Bool, path: Str, secure: Bool, expires: Int, name: Str, value: Str}


# A cookie jar file in Netscape format; `#HttpOnly_` marks HttpOnly cookies and
# every other `#` line is a comment.
proc load_jar(name: Str) [fs] -> List[Cookie] {
  let text = fp"{name}".read_text() ?? ""
  var jar: List[Cookie] = []
  for line in text.lines() {
    var row = line
    if row.starts_with("#HttpOnly_") { row = row.byte_slice(10) } else if row.starts_with("#") or row.trim() == "" { continue }
    let parts = row.split("\t")
    continue when parts.len() < 7
    jar += [{
      domain: parts[0], subdomains: parts[1] == "TRUE", path: parts[2], secure: parts[3] == "TRUE",
      expires: parts[4].parse_int() ?? 0, name: parts[5], value: parts[6],
    }]
  }
  jar
}

proc cookie_from(header: Str, host: Str, route: Str) [time] -> Cookie? {
  let parts = header.split(";")
  let pair = parts[0].split("=", 1)
  return null when pair.len() < 2
  var domain = host
  var subdomains = false
  var scope = route
  var secure = false
  var expires = 0
  var max_age = null
  for attribute in parts[1..] {
    let item = attribute.trim()
    let kv = item.split("=", 1)
    let key = kv[0].lower()
    let val = if kv.len() > 1 { kv[1].trim() } else { "" }
    if key == "domain" and val != "" {
      domain = if val.starts_with(".") { val } else { f".{val}" }
      subdomains = true
    } else if key == "path" and val.starts_with("/") {
      scope = val
    } else if key == "secure" {
      secure = true
    } else if key == "expires" {
      expires = http_transfer.http_date(val)
    } else if key == "max-age" {
      if let Ok(seconds_valid) = val.parse_int() {
        max_age = seconds_valid
      } else {
        max_age = null
      }
    }
  }
  if let age = max_age { expires = http_transfer.cookie_expiry(time.now() / 1000, age) }
  {domain: domain, subdomains: subdomains, path: scope, secure: secure, expires: expires, name: pair[0].trim(), value: pair[1].trim()}
}

pure cookie_applies(cookie: Cookie, host: Str, route: Str, https: Bool, now: Int) -> Bool {
  return false when cookie.secure and ! https
  return false when cookie.expires != 0 and cookie.expires < now
  return false unless route.starts_with(cookie.path)
  let bare = if cookie.domain.starts_with(".") { cookie.domain.byte_slice(1) } else { cookie.domain }
  host == bare or (cookie.subdomains and host.ends_with(f".{bare}"))
}

pure jar_text(jar: List[Cookie]) -> Str {
  var out = "# Netscape HTTP Cookie File\n# https://curl.se/docs/http-cookies.html\n# This file was generated by libcurl! Edit at your own risk.\n\n"
  for cookie in jar {
    let subdomains = if cookie.subdomains { "TRUE" } else { "FALSE" }
    let secure = if cookie.secure { "TRUE" } else { "FALSE" }
    out = f"{out}{cookie.domain}\t{subdomains}\t{cookie.path}\t{secure}\t{cookie.expires}\t{cookie.name}\t{cookie.value}\n"
  }
  out
}

type Rendered = {stdout: Str, stderr: Str}

# `-w` rendering: `%{name}`, `%header{name}`, `%%` and backslash escapes. A
# variable this implementation cannot know is reported the way curl reports an
# unknown one and prints nothing.
proc render_write_out(format: Str, outcome: Outcome, method: Str) [io, error] -> Rendered {
  var out = ""
  var err = ""
  var to_err = false
  var index = 0
  let total = format.byte_len()
  while index < total {
    let char = format.byte_slice(index, 1)
    var piece = ""
    if char == "\\" and index + 1 < total {
      let next = format.byte_slice(index + 1, 1)
      index += 2
      piece = if next == "n" { "\n" } else if next == "r" { "\r" } else if next == "t" { "\t" } else if next == "\\" { "\\" } else { f"\\{next}" }
    } else if char == "%" and index + 1 < total and format.byte_slice(index + 1, 1) == "%" {
      index += 2
      piece = "%"
    } else if char == "%" and format.byte_slice(index + 1, 7) == "header{" {
      let close = format.find("}", index) ?? -1
      if close < 0 {
        piece = "%"
        index += 1
      } else {
        let name = format.byte_slice(index + 8, close - index - 8)
        piece = http_transfer.header_value(outcome.headers, name) ?? ""
        index = close + 1
      }
    } else if char == "%" and index + 1 < total and format.byte_slice(index + 1, 1) == "{" {
      let close = format.find("}", index) ?? -1
      if close < 0 {
        piece = "%"
        index += 1
      } else {
        let name = format.byte_slice(index + 2, close - index - 2)
        index = close + 1
        if name == "stderr" {
          to_err = true
        } else if name == "stdout" {
          to_err = false
        } else {
          piece = write_out_value(name, outcome, method)
        }
      }
    } else {
      piece = char
      index += 1
    }
    if to_err { err = f"{err}{piece}" } else { out = f"{out}{piece}" }
  }
  {stdout: out, stderr: err}
}

proc write_out_value(name: Str, outcome: Outcome, method: Str) [io, error] -> Str {
  let size_header = header_block(outcome.status, outcome.reason, outcome.headers).byte_len()
  match name {
    "http_code" | "response_code" => if outcome.status == 0 { "000" } else { f"{outcome.status}" }
    "size_download" => f"{outcome.bytes}"
    "size_upload" => "0"
    "size_header" => f"{size_header}"
    "url_effective" => outcome.url
    "content_type" => http_transfer.header_value(outcome.headers, "content-type") ?? ""
    "exitcode" => f"{outcome.code}"
    "method" => method
    "scheme" => http_transfer.url_scheme(outcome.url) ?? ""
    "http_version" => "1.1"
    "time_total" => http_transfer.seconds_text(outcome.millis)
    "speed_download" => f"{if outcome.millis < 1 { outcome.bytes * 1000 } else { outcome.bytes * 1000 / outcome.millis }}"
    "num_redirects" => f"{outcome.redirects}"
    "redirect_url" => redirect_url(outcome)
    else => unknown_variable(name)
  }
}

# The URL a redirect answer points at, which is empty for any other status.
pure redirect_url(outcome: Outcome) -> Str {
  return "" when outcome.status not in [301, 302, 303, 307, 308]

  if let target = http_transfer.header_value(outcome.headers, "location") {
    return http_transfer.resolve_location(outcome.url, target)
  }
  ""
}

proc unknown_variable(name: Str) [io, error] -> Str {
  emit(f"curl: unknown --write-out variable: '{name}'\n", false)
  ""
}



type Attempt = {code: Int, again: Str?}

proc show_error(settings: Settings, code: Int, message: Str) [io, error] {
  return when settings.silent and ! settings.show_error
  emit(f"curl: ({code}) {message}\n", settings.stderr_to_stdout)
}

proc warn(settings: Settings, message: Str) [io, error] {
  return when settings.silent
  emit(f"Warning: {message}\n", settings.stderr_to_stdout)
}

type Failure = {code: Int, message: Str, again: Str?}

# The exit status, message and retry class of a failed transfer.
proc describe_failure(failure: http_transfer.TransferFailure, request: Request, host: Str, millis: Int) -> Failure {
  match failure {
    http_transfer.TransferFailure.Dns => {code: 6, message: f"Could not resolve host: {host} (Domain name not found)", again: null}
    http_transfer.TransferFailure.Connect => {
      code: 7,
      message: f"Failed to connect to {host}:{http_transfer.url_port(request.url)} after {millis} ms: Could not connect to server",
      again: "connection refused",
    }
    http_transfer.TransferFailure.ConnectTimeout => {code: 28, message: f"Connection timed out after {millis} milliseconds", again: "timeout"}
    http_transfer.TransferFailure.Timeout => {code: 28, message: f"Operation timed out after {millis} milliseconds with 0 bytes received", again: "timeout"}
    http_transfer.TransferFailure.Certificate => {
      code: 60,
      message: "SSL certificate problem: unable to get local issuer certificate\nMore details here: https://curl.se/docs/sslcerts.html\n\ncurl failed to verify the legitimacy of the server and therefore could not\nestablish a secure connection to it. To learn more about this situation and\nhow to fix it, please visit the webpage mentioned above.",
      again: null,
    }
    http_transfer.TransferFailure.Handshake {message} => {code: 35, message: f"TLS connect error: {message}", again: null}
    http_transfer.TransferFailure.EmptyReply => {code: 52, message: "Empty reply from server", again: "empty reply"}
    http_transfer.TransferFailure.Redirects => {code: 47, message: f"Maximum ({request.redirects}) redirects followed", again: null}
    http_transfer.TransferFailure.RefusedRedirect {scheme} => {code: 1, message: f"Protocol \"{scheme}\" is disabled (in redirect)", again: null}
    http_transfer.TransferFailure.Status {code} => {code: 22, message: f"The requested URL returned error: {code}", again: if code in TRANSIENT_STATUS { "HTTP error" } else { null }}
    http_transfer.TransferFailure.Scheme {message} => {code: 4, message: message, again: null}
    http_transfer.TransferFailure.Write => {code: 23, message: "client returned ERROR on write", again: null}
    http_transfer.TransferFailure.TrustStore => {code: 77, message: "error adding trust anchors from file", again: null}
    http_transfer.TransferFailure.Other {message} => {code: 56, message: f"Failure with receiving network data: {message}", again: null}
  }
}

# The default request headers curl sends, then the user's -H headers, which
# replace a default of the same name; `Name:` with no value removes it.
proc request_headers_for(settings: Settings, url: Str, body: Bytes, body_type: Str, resume_from: Int, jar: List[Cookie]) [fs, env, io, error, time] -> List[Header] {
  var headers: List[Header] = [{name: "Host", value: http_transfer.url_authority(url)}]
  if let credentials = settings.user {
    var text = credentials
    if text.find(":") == null {
      emit(f"Enter host password for user '{credentials}':", false)
      let line = io.stdin_line() ?? ""
      text = f"{credentials}:{line.trim()}"
    }
    if text != ":" { headers += [http_transfer.basic_authorization(text)] }
  }
  let agent = settings.user_agent ?? f"curl/{VERSION}"
  if agent != "" { headers += [{name: "User-Agent", value: agent}] }
  headers += [{name: "Accept", value: if settings.json { "application/json" } else { "*/*" }}]
  if let from = settings.referer { headers += [{name: "Referer", value: from}] }
  var pairs = []
  let host = http_transfer.url_host(url)
  let route = http_transfer.url_path(url)
  let https = http_transfer.url_scheme(url) == "https"
  for cookie in settings.cookies {
    if cookie.find("=") != null { pairs += [cookie] }
  }
  let now = time.now() / 1000
  for cookie in jar {
    if cookie_applies(cookie, host, route, https, now) { pairs += [f"{cookie.name}={cookie.value}"] }
  }
  if !pairs.is_empty() { headers += [{name: "Cookie", value: pairs.join("; ")}] }
  if settings.compressed { headers += [{name: "Accept-Encoding", value: "gzip"}] }
  if let span = settings.range { headers += [{name: "Range", value: f"bytes={span}"}] }
  if resume_from > 0 { headers += [{name: "Range", value: f"bytes={resume_from}-"}] }
  for custom in settings.headers {
    headers = http_transfer.without_header(headers, custom.name)
    if custom.value != REMOVE_MARK { headers += [custom] }
  }
  if !body.is_empty() or (!settings.data.is_empty() and !settings.get) {
    if !http_transfer.has_header(headers, "content-length") {
      headers += [{name: "Content-Length", value: f"{body.len()}"}]
    }
    if settings.upload_file == null and !http_transfer.has_header(headers, "content-type") {
      headers += [{name: "Content-Type", value: body_type}]
    }
  }
  headers
}

# The header for `-z`: the time of a file, or a date as HTTP writes it. A `-`
# in front asks for the document only if it has not changed since.
proc time_condition(settings: Settings, condition: Str) [fs, io, error, time] -> List[Header] {
  let turned = condition.starts_with("-")
  let text = if turned { condition.byte_slice(1) } else { condition }
  var since = http_transfer.http_date(text)
  if since == 0 {
    if let Ok(info) = fs.stat(fp"{text}") { since = info.mtime_ns / 1000000000 }
  }
  if since == 0 {
    warn(settings, "Illegal date format for -z, --time-cond (and not a file name). Disabling time condition. See curl_getdate(3) for valid date syntax.")
    return []
  }
  [{name: if turned { "If-Unmodified-Since" } else { "If-Modified-Since" }, value: http_transfer.http_date_text(since)}]
}

# The file name that a Content-Disposition header gives, without any directory, or null.
pure disposition_name(header: Str) -> Str? {
  let found = rx"""(?i);\s*filename=(?:"([^"]*)"|([^;\s]+))""".captures(header)
  return null when found.is_empty()
  let name = f"{found[1]}{found[2]}".replace("\\", with: "/").split("/")[-1]
  if name in ["", ".", ".."] { null } else { name }
}

# The remote name `-O` saves under; curl falls back to "curl_response".
proc remote_name(settings: Settings, url: Str) [io, error] -> Str {
  let name = http_transfer.url_file_name(url)
  return name when name != ""
  warn(settings, "No remote filename, uses \"curl_response\"")
  "curl_response"
}

# Build the body, method and URL from the data options and run the transfer
# with retries. Returns curl's exit status for this URL.
proc transfer(options: Settings, raw_url: Str, output: Str) [net, fs, process, env, io, error, time] -> Int {
  let located = http_transfer.without_credentials(if http_transfer.url_scheme(raw_url) == null { f"http://{raw_url}" } else { raw_url })
  let settings = if options.user == null { {...options, user: located.credentials} } else { options }
  var url = located.url
  let scheme = http_transfer.url_scheme(url) ?? "http"
  if scheme not in ["http", "https"] {
    show_error(settings, 1, f"Protocol \"{scheme}\" not supported")
    return 1
  }
  if scheme not in settings.protocols {
    show_error(settings, 1, f"Protocol \"{scheme}\" is disabled")
    return 1
  }
  if rx"[\x00-\x20\x7f]".matches(url) {
    show_error(settings, 3, "URL rejected: Malformed input to a URL function")
    return 3
  }
  if !settings.globoff and (url.find("[") != null or url.find("{") != null) {
    show_error(settings, 3, "URL using bad/illegal format or missing URL (URL globbing is not supported; use -g)")
    return 3
  }
  var body = b""
  var first = true
  let parts = collect {
    for part in settings.data {
      yield b"&" unless first
      yield part
      first = false
    }
  }
  body = bytes.concat(parts)
  var body_type = if settings.json { "application/json" } else { "application/x-www-form-urlencoded" }
  if ! settings.form.is_empty() {
    if ! settings.data.is_empty() { fail_usage("You can only select one HTTP request method") }
    let boundary = f"------------------------{(bytes.read_at(p"/dev/urandom", 0, 16) ?? b"0123456789abcdef").hex()}"
    body = form_body(settings.form, boundary)
    body_type = f"multipart/form-data; boundary={boundary}"
  }
  var method = settings.method ?? "GET"
  if settings.method == null {
    if settings.head { method = "HEAD" } else if settings.upload_file != null { method = "PUT" } else if (!settings.data.is_empty() and !settings.get) or !settings.form.is_empty() { method = "POST" }
  }
  if method not in ALLOWED_METHODS {
    show_error(settings, 4, f"HTTP method {method} is not supported by this implementation")
    return 4
  }
  if settings.get and !body.is_empty() {
    let text = body.utf8() ?? ""
    url = if url.find("?") != null { f"{url}&{text}" } else { f"{url}?{text}" }
    body = b""
  }
  if let source = settings.upload_file {
    var target = url
    if target.ends_with("/") { target = f"{target}{fp"{source}".basename()}" }
    url = target
    let content = if source == "-" { io.stdin_bytes() } else { fp"{source}".read_bytes() }
    if let Ok(bytes_in) = content {
      body = bytes_in
    } else {
      show_error(settings, 26, "Failed to open/read local data from file/application")
      return 26
    }
  }

  var dest = null
  if output == "\0remote" {
    dest = fp"{remote_name(settings, url)}"
  } else if output != "" and output != "-" {
    dest = fp"{output}"
  }
  if let directory = settings.output_dir {
    if let target = dest { dest = fp"{directory}/{target}" }
  }
  if settings.no_clobber {
    if let target = dest {
      var suffix = 1
      while fs.stat(dest ?? target, follow_symlinks: false) is Ok(_) and suffix <= 100 {
        dest = fp"{target}.{suffix}"
        suffix += 1
      }
    }
  }
  if let target = dest {
    let parent = target.parent()
    match parent.exists() {
      Ok(true) => {}
      Ok(false) => {
        guard settings.create_dirs else {
          return output_write_failure(settings, url, method)
        }
        if let Err(_) = parent.mkdir() {
          return output_write_failure(settings, url, method)
        }
      }
      Err(_) => return output_write_failure(settings, url, method)
    }
  }

  let jar: List[Cookie] = collect {
    for cookie in settings.cookies {
      yield @load_jar(cookie) when cookie.find("=") == null
    }
  }

  var resume_from = 0
  if let spec = settings.continue_at {
    if spec == "-" {
      if let target = dest {
        let known = target.metadata()
        if let Ok(info) = known {
          resume_from = info.size
        } else {
          resume_from = 0
        }
      }
    } else {
      resume_from = spec.parse_int() ?? 0
    }
  }

  var headers = request_headers_for(settings, url, body, body_type, resume_from, jar)
  if let condition = settings.time_cond { headers += time_condition(settings, condition) }
  let followed_protocols = [protocol for protocol in settings.redirect_protocols if protocol in settings.protocols]
  let restricted = settings.location and followed_protocols != PROTOCOLS
  let names_itself = settings.remote_header_name and output == "\0remote"
  let began = monotonic.now()?
  var left = settings.retries
  var wait_ms = settings.retry_delay ?? 1000
  while true {
    let request: Request = Request(method:, url:, headers:, body:, timeout: settings.max_time, connect_timeout: settings.connect_timeout, idle_timeout: null, redirects: if settings.location { settings.max_redirs } else { 0 }, return_redirects: !settings.location, verify: !settings.insecure, cacert: settings.cacert, fail_status: false)
    let result = attempt(settings, request, dest, resume_from, method, jar, if restricted { followed_protocols } else { null }, names_itself)
    return result.code when result.again == null or left == 0
    let reason = result.again
    let eligible = reason in ["HTTP error", "timeout"] or (reason == "connection refused" and settings.retry_connrefused) or settings.retry_all_errors
    return result.code unless eligible
    return result.code when settings.retry_max_time > 0 and monotonic.since_ms(began, monotonic.now()?) >= settings.retry_max_time
    warn(settings, f"Problem : {reason}. Retrying in {plural(wait_ms / 1000, "second", "seconds")}. {plural(left, "retry", "retries")} left.")
    time.sleep(time.millis(wait_ms))
    left -= 1
    if settings.retry_delay == null { wait_ms = wait_ms * 2 }
  }
  0
}

proc output_write_failure(settings: Settings, url: Str, method: Str) [fs, io, error] -> Int {
  show_error(settings, 23, "client returned ERROR on write")
  if settings.write_out != null {
    let outcome: Outcome = Outcome(
      status: 0, reason: "", headers: [], bytes: 0, url:, redirects: 0, millis: 0, code: 23,
    )
    finish_write_out(settings, outcome, method)
  }
  23
}

# Strip a gzip content coding from a buffered body through a scratch file,
# because the codec works on paths.
proc gunzip(data: Bytes) [fs, error] -> Result[Bytes] {
  let scratch = fs.tempdir()?
  let dir = scratch.host_path()?
  fp"{dir}/in.gz".write(data)
  compression.transform(fp"{dir}/in.gz", fp"{dir}/out", "gzip", true)
  Ok(fp"{dir}/out".read_bytes()?)
}

# What a transfer that broke off after `received` bytes of its body says.
pure cut_short(failure: http_transfer.TransferFailure, received: Int, total: Int?, millis: Int) -> Failure {
  match failure {
    http_transfer.TransferFailure.Timeout => {
      let of_all = if let size = total { f" out of {size}" } else { "" }
      {code: 28, message: f"Operation timed out after {millis} milliseconds with {received}{of_all} bytes received", again: "timeout"}
    }
    else => {
      if let size = total {
        {code: 18, message: f"end of response with {size - received} bytes missing", again: "partial file"}
      } else {
        {code: 18, message: "transfer closed with outstanding read data remaining", again: "partial file"}
      }
    }
  }
}

# Run one request and deliver its output as it arrives. The returned retry
# class is set for failures and statuses curl's --retry treats as transient.
proc attempt(settings: Settings, request: Request, planned: Path?, resume_from: Int, method: Str, jar: List[Cookie], redirect_protocols: List[Str]?, names_itself: Bool) [net, fs, process, io, error, time] -> Attempt {
  var dest = planned
  let host = http_transfer.url_host(request.url)
  let to_terminal = dest == null and unix.isatty(1)
  let meter = !settings.silent and !settings.no_progress and !settings.progress_bar and !to_terminal
  let bar = !settings.silent and !settings.no_progress and settings.progress_bar and !to_terminal
  let started = monotonic.now()?
  if settings.verbose {
    let route = http_transfer.url_path(request.url)
    emit(f"*   Trying {host}:{http_transfer.url_port(request.url)}...\n", settings.stderr_to_stdout)
    emit("* using HTTP/1.x\n", settings.stderr_to_stdout)
    emit(f"> {request.method} {route} HTTP/1.1\n", settings.stderr_to_stdout)
    for header in request.headers { emit(f"> {header.name}: {header.value}\n", settings.stderr_to_stdout) }
    emit("> \n", settings.stderr_to_stdout)
    if request.body.is_empty() {
      emit("* Request completely sent off\n", settings.stderr_to_stdout)
    } else {
      emit(f"}} [{request.body.len()} bytes data]\n* upload completely sent off: {request.body.len()} bytes\n", settings.stderr_to_stdout)
    }
  }
  if meter { emit(f"{METER_HEADER}\r{meter_line(null, 0, 0, 0)}", settings.stderr_to_stdout) }

  let opened = if let schemes = redirect_protocols {
    http_transfer.open_within(request, schemes, started)
  } else {
    match http_transfer.open(request) {
      Ok(incoming) => Ok(http_transfer.Followed(incoming:, redirects: incoming.redirect_count))
      Err(failure) => Err(failure)
    }
  }
  guard let response = opened else { |failure|
    let elapsed = monotonic.since_ms(started, monotonic.now()?)
    let described = describe_failure(failure, request, host, elapsed)
    if meter or bar { emit("\n", settings.stderr_to_stdout) }
    show_error(settings, described.code, described.message)
    if settings.write_out != null {
      let outcome: Outcome = Outcome(status: 0, reason: "", headers: [], bytes: 0, url: request.url, redirects: 0, millis: elapsed, code: described.code)
      finish_write_out(settings, outcome, method)
    }
    return {code: described.code, again: described.again}
  }
  let incoming = response.incoming
  let reply = http_transfer.head_of(incoming)
  if settings.verbose {
    emit(f"< {status_line(reply.status, reply.reason)}\n", settings.stderr_to_stdout)
    for header in reply.headers { emit(f"< {header.name}: {header.value}\n", settings.stderr_to_stdout) }
    emit("< \n", settings.stderr_to_stdout)
  }
  if let name = settings.dump_header {
    let block = header_block(reply.status, reply.reason, reply.headers)
    if name == "-" {
      emit(block, true)
    } else {
      if let Err(_) = fp"{name}".write(block) {
        show_error(settings, 23, "Failed writing header")
        return {code: 23, again: null}
      }
    }
  }

  var code = 0
  var again = null
  if reply.status in TRANSIENT_STATUS { again = "HTTP error" }
  # A 416 says that the file is here in full, and its body is about that.
  let complete = resume_from > 0 and reply.status == 416
  let failed = settings.fail and reply.status >= 400 and !complete
  if failed and !settings.fail_with_body {
    if meter or bar { emit("\n", settings.stderr_to_stdout) }
    if settings.head or settings.include { emit(header_block(reply.status, reply.reason, reply.headers), true) }
    show_error(settings, 22, f"The requested URL returned error: {reply.status}")
    return {code: 22, again: again}
  }
  if failed { code = 22 }
  var total = null
  if let length = http_transfer.header_value(reply.headers, "content-length") {
    let size = length.trim().parse_int() ?? -1
    if size >= 0 and !settings.head { total = size }
  }
  if resume_from > 0 and !complete and reply.status != 206 and !settings.head and method == "GET" and total != resume_from {
    show_error(settings, 33, "HTTP server doesn't seem to support byte ranges. Cannot resume.")
    return {code: 33, again: null}
  }
  let present = complete or reply.status == 304 or (resume_from > 0 and reply.status != 206)
  if let limit = settings.max_filesize {
    if (total ?? 0) > limit {
      show_error(settings, 63, "Maximum file size exceeded")
      return {code: 63, again: null}
    }
  }

  if names_itself {
    if let given = disposition_name(http_transfer.header_value(reply.headers, "content-disposition") ?? "") {
      # The server chose this name, so nothing that has it may change: not a file, and not what a link there leads to.
      let chosen = if let directory = settings.output_dir { fp"{directory}/{given}" } else { fp"{given}" }
      dest = chosen
      if let Err(_) = chosen.write_new(b"") {
        show_error(settings, 23, f"client returned ERROR on write: {given} is there already or can't be created")
        return {code: 23, again: null}
      }
    }
  }
  var sink = 1
  if !present {
    guard let fd = http_transfer.open_sink(dest, resume_from) else {
      show_error(settings, 23, "client returned ERROR on write")
      return {code: 23, again: null}
    }
    sink = fd
  }
  var unwritten = -1
  if settings.include or settings.head {
    let block = bytes.from_text(header_block(reply.status, reply.reason, reply.headers))
    if dest == null {
      emit_bytes(block)
    } else if !present and unix.write_all_fd(sink, block) is Err(_) {
      unwritten = block.len()
    }
  }

  # A gzip coding is taken off a whole body, and anything else goes on as it comes.
  let packed = settings.compressed and http_transfer.header_value(reply.headers, "content-encoding") == "gzip"
  var received = 0
  var broken: Failure? = null
  var shown_at = 0
  var shown_bytes = 0
  var current = 0
  let reads = ! settings.head and ! present
  let held: List[Bytes] = collect {
    while reads and unwritten < 0 {
      let elapsed = monotonic.since_ms(started, monotonic.now()?)
      if meter and elapsed - shown_at >= 1000 {
        current = (received - shown_bytes) * 1000 / (elapsed - shown_at)
        shown_at = elapsed
        shown_bytes = received
        emit(f"\r{meter_line(total, received, elapsed, current)}", settings.stderr_to_stdout)
      }

      if bar and elapsed - shown_at >= 100 {
        shown_at = elapsed
        if let size = total {
          if size + resume_from > 0 {
            emit(f"\r{bar_text(size + resume_from, received + resume_from)}", settings.stderr_to_stdout)
          }
        }
      }

      if settings.limit_rate > 0 {
        let due = received * 1000 / settings.limit_rate
        if due > elapsed { time.sleep(time.millis(due - elapsed)) }
      }

      guard let got = http_transfer.next_part(incoming) else { |failure|
        broken = cut_short(failure, received, total, monotonic.since_ms(started, monotonic.now()?))
        break
      }
      guard let part = got else { break }
      received += part.len()
      if let limit = settings.max_filesize {
        if received > limit {
          broken = {code: 63, message: "Maximum file size exceeded", again: null}
          break
        }
      }

      if packed {
        yield part
      } else if dest == null {
        emit_bytes(part)
      } else if unix.write_all_fd(sink, part) is Err(_) {
        unwritten = part.len()
      }
    }
  }
  let _ = incoming.close()
  if packed and broken == null and unwritten < 0 {
    if let Ok(plain) = gunzip(bytes.concat(held)) {
      if dest == null {
        emit_bytes(plain)
      } else if unix.write_all_fd(sink, plain) is Err(_) {
        unwritten = plain.len()
      }
    } else {
      broken = {code: 61, message: "Unrecognized content encoding type", again: null}
    }
  }
  if !present { http_transfer.close_sink(sink) }
  let elapsed = monotonic.since_ms(started, monotonic.now()?)
  if settings.verbose {
    if received > 0 { emit(f"{{ [{received} bytes data]\n", settings.stderr_to_stdout) }
    emit("* shutting down connection #0\n", settings.stderr_to_stdout)
  }
  if unwritten >= 0 {
    show_error(settings, 23, f"client returned ERROR on write of {unwritten} bytes")
    return {code: 23, again: null}
  }

  if settings.remote_time and code == 0 and broken == null {
    if let saved = dest { http_transfer.take_server_time(saved, reply.headers) }
  }
  if let jar_name = settings.cookie_jar {
    let now = time.now() / 1000
    var all: List[Cookie] = [cookie for cookie in jar if cookie.expires == 0 or cookie.expires >= now]
    for header in reply.headers {
      if header.name.lower() == "set-cookie" {
        if let made = cookie_from(header.value, host, cookie_dir(http_transfer.url_path(request.url))) {
          let kept: List[Cookie] = collect {
            for old in all {
              if ! (old.domain == made.domain and old.path == made.path and old.name == made.name) { yield old }
            }
          }
          all = kept.extend([made])
        }
      }
    }
    if jar_name == "-" {
      emit(jar_text(all), true)
    } else if let Err(_) = fp"{jar_name}".write(jar_text(all)) {
      show_error(settings, 23, "Failed writing cookie jar")
      return {code: 23, again: null}
    }
  }
  if meter { emit(f"\r{meter_line(total, received, elapsed, current)}\n", settings.stderr_to_stdout) }
  if bar {
    let size = (total ?? received) + resume_from
    emit(if broken == null or size == 0 { f"\r{BAR} 100.0%\n" } else { f"\r{bar_text(size, received + resume_from)}\n" }, settings.stderr_to_stdout)
  }
  if let failure = broken {
    code = failure.code
    again = failure.again
    show_error(settings, failure.code, failure.message)
    if settings.remove_on_error and resume_from == 0 {
      if let saved = dest {
        if saved.is_file() { let _ = saved.remove() }
      }
    }
  }
  if settings.write_out != null {
    let outcome: Outcome = Outcome(status: reply.status, reason: reply.reason, headers: reply.headers, bytes: received, url: reply.url, redirects: response.redirects, millis: elapsed, code:)
    finish_write_out(settings, outcome, method)
  }
  if failed and broken == null { show_error(settings, 22, f"The requested URL returned error: {reply.status}") }
  {code: code, again: again}
}

# The directory part of a request path, which RFC 6265 uses as the default
# cookie path.
pure cookie_dir(route: Str) -> Str {
  let parts = route.split("/")
  return "/" when parts.len() <= 2
  var out = ""
  for index in range(parts.len() - 1) {
    if parts[index] != "" { out = f"{out}/{parts[index]}" }
  }
  if out == "" { "/" } else { out }
}

proc finish_write_out(settings: Settings, outcome: Outcome, method: Str) [fs, io, error] {
  var format = settings.write_out ?? ""
  if format.starts_with("@") {
    let name = format.byte_slice(1)
    let text = if name == "-" { io.stdin_text() } else { fp"{name}".read_text() }
    format = text ?? ""
  }
  let rendered = render_write_out(format, outcome, method)
  if rendered.stdout != "" { emit(rendered.stdout, true) }
  if rendered.stderr != "" { emit(rendered.stderr, settings.stderr_to_stdout) }
}

proc main(...argv: List[Str]) [net, fs, process, env, io, error, time] {
  if argv.is_empty() {
    io.write_stderr("curl: try 'curl --help' or 'curl --manual' for more information\n")
    io.flush_stderr()
    exit 2
  }
  let settings = parse(argv)
  if settings.want_version {
    io.write_stdout(f"curl {VERSION} (XSH core, net module)\nProtocols: http https\nFeatures: Largefile SSL\n")
    io.flush_stdout()
    return
  }
  if settings.want_help {
    io.write_stdout(HELP)
    io.flush_stdout()
    return
  }
  if settings.urls.is_empty() {
    io.write_stderr("curl: (2) no URL specified\n")
    io.write_stderr("curl: try 'curl --help' or 'curl --manual' for more information\n")
    io.flush_stderr()
    exit 2
  }
  var code = 0
  var number = 0
  for url in settings.urls {
    let output = if number < settings.outputs.len() { settings.outputs[number] } else { "" }
    number += 1
    code = transfer(settings, url, output)
    break when code != 0 and settings.fail_early
  }
  exit code
}
