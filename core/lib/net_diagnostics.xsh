##! What dig, host and nslookup take, ask and print. The exchange itself is in
##! dns_client and the message format in dns_message.
use gnu
use lib.dns_client
use lib.dns_message

error DiagnosticError = Usage : Usage | Network : Generic

## One question of a dig command, with what to print of its answer.
export type Lookup = {
  name: Str,
  record: Str,
  class: Str,
  short: Bool,
  command: Bool,
  comments: Bool,
  question: Bool,
  answer: Bool,
  authority: Bool,
  additional: Bool,
  stats: Bool,
  ttl: Bool,
  show_class: Bool,
  recurse: Bool,
  edns: Bool,
  dnssec: Bool,
  payload: Int,
  tcp: Bool,
  keep_truncated: Bool,
  search: Bool,
  timeout: Duration,
  attempts: Int,
}

## A dig command: its server, and its questions in order.
export type DigOptions = {server: Str, port: Int, family: Int, help: Bool, version: Bool, lookups: List[Lookup]}

## An nslookup command.
export type NslookupOptions = {
  name: Str,
  record: Str,
  class: Str,
  server: Str,
  port: Int,
  timeout: Duration,
  attempts: Int,
  recurse: Bool,
  tcp: Bool,
  help: Bool,
  version: Bool,
}

## A host command.
export type HostOptions = {
  record: Str,
  class: Str,
  all: Bool,
  verbose: Bool,
  tcp: Bool,
  ipv4: Bool,
  ipv6: Bool,
  norecurse: Bool,
  wait: Int,
  forever: Bool,
  retries: Int,
  port: Int,
  operands: List[Str],
}

# The answer that a name doesn't exist, after which the next domain is tried.
const NXDOMAIN = 3

const MODIFIERS = [
  "short",
  "all",
  "cmd",
  "comments",
  "question",
  "answer",
  "authority",
  "additional",
  "stats",
  "ttlid",
  "class",
  "recurse",
  "rdflag",
  "edns",
  "dnssec",
  "cookie",
  "do",
  "bufsize",
  "tcp",
  "vc",
  "ignore",
  "search",
  "defname",
  "time",
  "timeout",
  "tries",
  "retry",
]

const NEEDS_VALUE = ["bufsize", "time", "timeout", "tries", "retry"]

const DIG_HELP = """
Usage: dig [@SERVER] [OPTION]... NAME [TYPE] [CLASS] [NAME...]
Ask a name server for the records of a name and print its answer.

  @SERVER        ask this server, not the ones in /etc/resolv.conf
  -t TYPE        record type: A, AAAA, MX, TXT, NS, SOA, CNAME, SRV, ANY...
  -x ADDRESS     look up the name of an address
  -p PORT        port of the server
  -q NAME        the name, where it could be read as something else
  -c CLASS       class, IN by default
  -4, -6         ask over IPv4 or IPv6 only
  +short         print the answers alone
  +noall         print nothing, but for what comes after, such as +answer
  +[no]answer, +[no]authority, +[no]additional, +[no]question,
  +[no]comments, +[no]stats, +[no]cmd, +[no]ttlid, +[no]class
                 choose what to print
  +tcp           ask over TCP
  +norecurse     ask only for what the server knows itself
  +dnssec        ask for signatures too
  +search        try the domains of /etc/resolv.conf
  +time=N        wait N seconds for each answer (5)
  +tries=N       ask N times (3)
"""

const NSLOOKUP_HELP = """
Usage: nslookup [OPTION]... NAME [SERVER]
Ask a name server for the records of a name.

  -type=TYPE, -query=TYPE   record type: A, AAAA, MX, TXT, NS, SOA, PTR, ANY...
  -class=CLASS              class, IN by default
  -port=PORT                port of the server
  -timeout=SECONDS          wait this long for each answer (5)
  -retry=NUMBER             ask again this often (3)
  -norecurse                ask only for what the server knows itself
  -vc                       ask over TCP
"""

pure default_lookup() -> Lookup {
  {
    name: "",
    record: "A",
    class: "IN",
    short: false,
    command: true,
    comments: true,
    question: true,
    answer: true,
    authority: true,
    additional: true,
    stats: true,
    ttl: true,
    show_class: true,
    recurse: true,
    edns: true,
    dnssec: false,
    payload: dns_client.PAYLOAD,
    tcp: false,
    keep_truncated: false,
    search: false,
    timeout: 5s,
    attempts: 3,
  }
}

# A transfer comes in many messages, over TCP alone. One message of it would
# look like a whole zone, so it is refused rather than cut.
pure is_transfer(raw: Str) -> Bool {
  raw.upper().starts_with("IXFR=") or (dns_message.type_number(raw) ?? 0) in [251, 252]
}

pure record_name(raw: Str) -> Result[Str, Error] {
  return Err(DiagnosticError.Usage(f"{raw}: zone transfers are not supported")) when is_transfer(raw)
  guard dns_message.type_number(raw) != null else {
    return Err(DiagnosticError.Usage(f"unsupported query type '{raw}'"))
  }
  Ok(raw.upper())
}

pure class_text(raw: Str) -> Result[Str, Error] {
  guard let number = dns_message.class_number(raw) else {
    return Err(DiagnosticError.Usage(f"unsupported query class '{raw}'"))
  }
  Ok(dns_message.class_name(number))
}

pure whole_number(raw: Str, what: Str, least: Int, most: Int) -> Result[Int, Error] {
  let value = raw.parse_int_decimal() ?? -1
  return Err(DiagnosticError.Usage(f"{what} must be between {least} and {most}")) when value < least or value > most
  Ok(value)
}

pure reverse_or_fail(address: Str) -> Result[Str, Error] {
  guard let name = dns_message.reverse_name(address) else {
    return Err(DiagnosticError.Usage(f"invalid address '{address}'"))
  }
  Ok(name)
}

# `+noans` and the like: any beginning that fits one modifier alone.
pure modifier_name(typed: Str) -> Str? {
  return typed when typed in MODIFIERS
  let fitting = [item for item in MODIFIERS if typed != "" and item.starts_with(typed)]
  if fitting.len() == 1 {
    fitting[0]
  } else if fitting == ["time", "timeout"] {
    "time"
  } else if fitting == ["tcp"] {
    "tcp"
  } else {
    null
  }
}

pure modified(lookup: Lookup, word: Str) -> Result[Lookup, Error] {
  let unknown = DiagnosticError.Usage(f"unsupported modifier '{word}'")
  let equals = word.find("=")
  let typed = (if let at = equals { word.byte_slice(1, length: at - 1) } else { word.byte_slice(1) }).lower()
  let value = if let at = equals { word.byte_slice(at + 1) } else { "" }
  let plain = modifier_name(typed)
  let on = plain != null or !typed.starts_with("no")
  let known = if on { plain } else { modifier_name(typed.byte_slice(2)) }
  guard let name = known else { return Err(unknown) }
  if name in NEEDS_VALUE {
    return Ok({...lookup, payload: dns_client.PAYLOAD}) when name == "bufsize" and ! on
    return Err(DiagnosticError.Usage(f"modifier '{word}' needs a number, as in +{name}=1")) when equals == null or !on
  }
  # None is ever sent, so there is only one to turn off.
  return Err(unknown) when name == "cookie" and on
  Ok(
    match name {
      "cookie" => lookup
      "short" => {
        ...lookup,
        short: on,
        command: if on { false } else { lookup.command },
        comments: if on { false } else { lookup.comments },
        stats: if on { false } else { lookup.stats },
      }
      "all" => {
        ...lookup,
        command: on,
        comments: on,
        question: on,
        answer: on,
        authority: on,
        additional: on,
        stats: on,
      }
      "cmd" => {...lookup, command: on}
      "comments" => {...lookup, comments: on}
      "question" => {...lookup, question: on}
      "answer" => {...lookup, answer: on}
      "authority" => {...lookup, authority: on}
      "additional" => {...lookup, additional: on}
      "stats" => {...lookup, stats: on}
      "ttlid" => {...lookup, ttl: on}
      "class" => {...lookup, show_class: on}
      "recurse" | "rdflag" => {...lookup, recurse: on}
      "edns" => {...lookup, edns: on, dnssec: on and lookup.dnssec}
      "dnssec" | "do" => {...lookup, dnssec: on, edns: on or lookup.edns}
      "tcp" | "vc" => {...lookup, tcp: on}
      "ignore" => {...lookup, keep_truncated: on}
      "search" | "defname" => {...lookup, search: on}
      "bufsize" => {...lookup, payload: whole_number(value, "bufsize", 0, 65535)?}
      "time" | "timeout" => {...lookup, timeout: whole_number(value, "time", 1, 86400)? * 1s}
      "tries" => {...lookup, attempts: whole_number(value, "tries", 1, 1000)?}
      else => {...lookup, attempts: whole_number(value, "retry", 0, 999)? + 1}
    },
  )
}

## Parse dig's questions, options and `+` modifiers. What stands before the
## first name counts for every name, what follows a name for that name alone.
export proc dig_options(argv: List[Str]) [error] -> Result[DigOptions, Error] {
  var common = default_lookup()
  var lookups: List[Lookup] = []
  var server = ""
  var port = dns_client.DNS_PORT
  var family = 0
  var help = false
  var version = false
  for token in cli.tokens(argv, ["p", "t", "x", "q", "c"])? {
    let current = if lookups.is_empty() { common } else { lookups[-1] }
    var changed = current
    var added = null
    if token.kind == "operand" {
      let word = token.name
      if word.starts_with("@") {
        return Err(DiagnosticError.Usage("missing nameserver after @")) when word == "@"
        server = word.byte_slice(1)
      } else if word in ["-4", "-6"] {
        family = if word == "-4" { 4 } else { 6 }
      } else if word.starts_with("+") {
        changed = modified(current, word)?
      } else if dns_message.type_number(word) != null or is_transfer(word) {
        changed = {...current, record: record_name(word)?}
      } else if dns_message.class_number(word) != null {
        changed = {...current, class: class_text(word)?}
      } else {
        added = {...common, name: word}
      }
    } else {
      match token.name {
        "p" => port = whole_number(token.value, "port", 1, 65535)?
        "t" => changed = {...current, record: record_name(token.value)?}
        "c" => changed = {...current, class: class_text(token.value)?}
        "q" => added = {...common, name: token.value}
        "x" => added = {...common, name: reverse_or_fail(token.value)?, record: "PTR"}
        "h" | "help" => help = true
        "v" | "version" => version = true
        else => return Err(DiagnosticError.Usage(f"unsupported option '{token.name}'"))
      }
    }
    if let lookup = added {
      lookups = lookups + [lookup]
    } else if lookups.is_empty() {
      common = changed
    } else {
      lookups[lookups.len() - 1] = changed
    }
  }
  if lookups.is_empty() {
    # Without a name it is the root of all names, and its servers.
    let record = if common.record == "A" { "NS" } else { common.record }
    lookups = [{...common, name: ".", record}]
  }
  Ok({server, port, family, help, version, lookups})
}

## Parse nslookup's noninteractive query, server, port and timeout options.
export proc nslookup_options(argv: List[Str]) [error] -> Result[NslookupOptions, Error] {
  var opts: NslookupOptions = NslookupOptions(
    name: "",
    record: "",
    class: "IN",
    server: "",
    port: dns_client.DNS_PORT,
    timeout: 5s,
    attempts: 3,
    recurse: true,
    tcp: false,
    help: false,
    version: false,
  )
  for word in argv {
    if !word.starts_with("-") or word == "-" {
      if opts.name == "" {
        opts = {...opts, name: word}
      } else if opts.server == "" {
        opts = {...opts, server: word}
      } else {
        return Err(DiagnosticError.Usage("expected NAME [SERVER]"))
      }
      continue
    }
    let equals = word.find("=")
    let key = if let at = equals { word.byte_slice(0, length: at) } else { word }
    let value = if let at = equals { word.byte_slice(at + 1) } else { "" }
    opts = match key {
      "-type" | "-ty" | "-query" | "-querytype" | "-q" if equals != null => {...opts, record: record_name(value)?}
      "-class" | "-cl" if equals != null => {...opts, class: class_text(value)?}
      "-port" | "-po" if equals != null => {...opts, port: whole_number(value, "port", 1, 65535)?}
      "-timeout" | "-ti" if equals != null => {...opts, timeout: whole_number(value, "timeout", 1, 86400)? * 1s}
      "-retry" | "-ret" if equals != null => {...opts, attempts: whole_number(value, "retry", 0, 999)? + 1}
      "-recurse" | "-rec" => {...opts, recurse: true}
      "-norecurse" | "-norec" => {...opts, recurse: false}
      "-vc" => {...opts, tcp: true}
      "-novc" => {...opts, tcp: false}
      "-h" | "--help" => {...opts, help: true}
      "-version" | "--version" => {...opts, version: true}
      else => { return Err(DiagnosticError.Usage(f"unsupported option '{word}'")) }
    }
  }
  if opts.name == "" and !opts.help and !opts.version { return Err(DiagnosticError.Usage("expected NAME [SERVER]")) }
  Ok(opts)
}

# Puts each field at its column with tabs, or one character further on where
# the text before it is too long, as zone files are laid out.
pure columns(fields: List[Str], stops: List[Int], shift = 0) -> Str {
  var out = ""
  var at = 0
  for index, field in fields {
    if index > 0 {
      let stop = stops[index - 1]
      let target = if stop < at + 1 { at + 1 } else { stop }
      let tabs = target / 8 - at / 8
      if tabs > 0 {
        for _ in range(tabs) { out += "\t" }
        at = target / 8 * 8
      }
      while at < target {
        out += " "
        at += 1
      }
    }
    out += field
    at += field.byte_len() - (if index == 0 { shift } else { 0 })
  }
  out
}

## One record as a line of a zone file.
export pure record_text(record: dns_message.ResourceRecord, ttl = true, class = true) -> Str {
  var fields = [record.name]
  if ttl { fields = [@fields, f"{record.ttl}"] }
  if class { fields = [@fields, dns_message.class_name(record.class)] }
  columns([@fields, dns_message.type_name(record.kind), record.data], [24, 32, 40, 48])
}

# The mark in front of the name does not count for the columns.
pure question_text(question: dns_message.Question) -> Str {
  columns([";" + question.name, dns_message.class_name(question.class), dns_message.type_name(question.kind)], [32, 40], shift: 1)
}

pure section(title: Str, lines: List[Str], shown: Bool, comments: Bool) -> Str {
  return "" when !shown or lines.is_empty()
  let head = if comments { f";; {title} SECTION:\n" } else { "" }
  head + lines.join("\n") + "\n" + (if comments { "\n" } else { "" })
}

pure header_text(message: dns_message.Message) -> Str {
  let bits = [
    {value: 32768, name: "qr"},
    {value: dns_message.AUTHORITATIVE, name: "aa"},
    {value: dns_message.TRUNCATED, name: "tc"},
    {value: 256, name: "rd"},
    {value: 128, name: "ra"},
    {value: 32, name: "ad"},
    {value: 16, name: "cd"},
  ]
  let flags = [f" {item.name}" for item in bits if message.flags.bit_and(item.value) != 0].join("")
  let additional = message.additional.len() + (if message.edns == null { 0 } else { 1 })
  let counts = f"QUERY: {message.questions.len()}, ANSWER: {message.answers.len()}, AUTHORITY: {message.authority.len()}, ADDITIONAL: {additional}"
  var out = f";; ->>HEADER<<- opcode: {dns_message.opcode_name(message.flags)}, status: {dns_message.rcode_name(message.rcode)}, id: {message.id}\n"
  out += f";; flags:{flags}; {counts}\n"
  if message.flags.bit_and(256) != 0 and message.flags.bit_and(128) == 0 {
    out += ";; WARNING: recursion requested but not available\n"
  }
  out
}

## The parts of a message that `lookup` asks to see, as dig lays them out.
export pure message_text(message: dns_message.Message, lookup: Lookup) -> Str {
  var out = ""
  if lookup.comments {
    out += header_text(message) + "\n"
    if let edns = message.edns {
      out += f";; OPT PSEUDOSECTION:\n; EDNS: version: {edns.version}, flags:{if edns.dnssec { " do" } else { "" }}; udp: {edns.payload}\n"
    }
  }
  out += section("QUESTION", [question_text(item) for item in message.questions], lookup.question, lookup.comments)
  out += section("ANSWER", record_lines(message.answers, lookup), lookup.answer, lookup.comments)
  out += section("AUTHORITY", record_lines(message.authority, lookup), lookup.authority, lookup.comments)
  out + section("ADDITIONAL", record_lines(message.additional, lookup), lookup.additional, lookup.comments)
}

pure record_lines(records: List[dns_message.ResourceRecord], lookup: Lookup) -> List[Str] {
  [record_text(record, ttl: lookup.ttl, class: lookup.show_class) for record in records]
}

pure policy_of(timeout: Duration, attempts: Int, tcp: Bool, keep_truncated = false) -> dns_client.Policy {
  {timeout, attempts, tcp, keep_truncated, family: 0}
}

proc servers_or_exit(server: Str, port: Int, family: Int) [net, error, process, env] -> List[dns_client.Endpoint] {
  match dns_client.endpoints(server, port, family) {
    Ok(found) if !found.is_empty() => found
    else => {
      gnu.error(if server == "" { "no name server is configured" } else { f"couldn't get address for '{server}': not found" })
      exit 1
    }
  }
}

proc bad_name(name: Str, status: Int) [process, env] -> Unit {
  gnu.error(f"'{name}' is not a legal name")
  exit status
}

proc now_text() [env, time, error] -> Result[Str, Error] {
  time.format(time.now() * 1000000, "%a %b %d %H:%M:%S %Z %Y")
}

proc dig_one(opts: DigOptions, lookup: Lookup, servers: List[dns_client.Endpoint], banner: Str) [net, fs, time, process, env, io, error] -> Bool {
  let names = if lookup.search { dns_client.search_names(lookup.name) } else { [lookup.name] }
  let edns = if lookup.edns { {version: 0, dnssec: lookup.dnssec, payload: lookup.payload} } else { null }
  var answered = null
  for name in names {
    let query = dns_message.Query(
      id: 0,
      name:,
      kind: dns_message.type_number(lookup.record) ?? 1,
      class: dns_message.class_number(lookup.class) ?? 1,
      recurse: lookup.recurse,
      edns:,
    )
    guard let exchanged = dns_client.exchange(query, servers, policy_of(lookup.timeout, lookup.attempts, lookup.tcp or lookup.record == "ANY", keep_truncated: lookup.keep_truncated)) else {
      bad_name(name, 10)
      return false
    }
    for line in exchanged.failures { gnu.write_text(line + "\n") }
    answered = exchanged.reply
    break when answered == null
    break when answered.message.rcode != NXDOMAIN
  }
  guard let reply = answered else {
    gnu.write_text(banner + ";; no servers could be reached\n")
    return false
  }
  if lookup.short {
    for record in reply.message.answers {
      gnu.write_text(record.data + "\n") when lookup.answer
    }
    return true
  }
  var out = if reply.truncated and lookup.comments { ";; Truncated, retrying in TCP mode.\n" } else { "" }
  out += banner
  if lookup.comments { out += ";; Got answer:\n" }
  out += message_text(reply.message, lookup)
  if lookup.stats {
    out += f";; Query time: {reply.elapsed_ms} msec\n"
    out += f";; SERVER: {dns_client.endpoint_text(reply.endpoint)}({if opts.server == "" { reply.endpoint.host } else { opts.server }}) ({if reply.tcp { "TCP" } else { "UDP" }})\n"
    out += f";; WHEN: {now_text()?}\n;; MSG SIZE  rcvd: {reply.message.size}\n\n"
  }
  gnu.write_text(out)
  true
}

## Execute dig.
export proc dig(argv: List[Str]) [net, fs, time, process, env, io, error] -> Unit {
  guard let opts = dig_options(argv) else { |failure|
    gnu.usage_error(failure.message, 1)
    return
  }
  if opts.help {
    gnu.help(DIG_HELP)
    return
  }
  if opts.version {
    gnu.version("dig")
    return
  }
  let servers = servers_or_exit(opts.server, opts.port, opts.family)
  var answered = true
  for index, lookup in opts.lookups {
    var banner = ""
    if index == 0 and opts.lookups[-1].command {
      banner = f"\n; <<>> dig <<>> {argv.join(" ")}\n"
      if opts.server != "" { banner += f"; ({servers.len()} server{if servers.len() == 1 { "" } else { "s" }} found)\n" }
      banner += ";; global options: +cmd\n"
    }
    if !dig_one(opts, lookup, servers, banner) { answered = false }
  }
  if !answered { exit 9 }
}

pure without_dot(name: Str) -> Str {
  if name != "." and name.ends_with(".") { name.byte_slice(0, length: name.byte_len() - 1) } else { name }
}

# How host and nslookup go through the names that a typed one can stand for:
# the first answer that isn't an error, or else the last one.
proc first_answer(names: List[Str], record: Str, class: Str, recurse: Bool, servers: List[dns_client.Endpoint], policy: dns_client.Policy) [net, fs, time, error] -> Result[dns_client.Exchange, Error] {
  var last = dns_client.Exchange(null, [])
  for name in names {
    let query = dns_message.Query(
      id: 0,
      name:,
      kind: dns_message.type_number(record) ?? 1,
      class: dns_message.class_number(class) ?? 1,
      recurse:,
      edns: null,
    )
    last = dns_client.exchange(query, servers, {...policy, tcp: policy.tcp or record == "ANY"})?
    guard let reply = last.reply else { return Ok(last) }
    return Ok(last) when reply.message.rcode != NXDOMAIN
  }
  Ok(last)
}

# Where the aliases of an answer lead: the name to ask about next.
pure alias_end(message: dns_message.Message, name: Str) -> Str {
  var current = name
  for record in message.answers {
    if record.kind == dns_message.TYPE_CNAME { current = record.data }
  }
  current
}

pure nslookup_line(record: dns_message.ResourceRecord) -> Str {
  let name = without_dot(record.name)
  match record.kind {
    1 | 28 => f"Name:\t{name}\nAddress: {record.data}\n"
    2 => f"{name}\tnameserver = {record.data}\n"
    5 => f"{name}\tcanonical name = {record.data}\n"
    12 => f"{name}\tname = {record.data}\n"
    15 => f"{name}\tmail exchanger = {record.data}\n"
    16 => f"{name}\ttext = {record.data}\n"
    33 => f"{name}\tservice = {record.data}\n"
    6 if record.parts.len() == 7 => {
      let parts = record.parts
      f"{name}\n\torigin = {without_dot(parts[0])}\n\tmail addr = {without_dot(parts[1])}\n\tserial = {parts[2]}\n\trefresh = {parts[3]}\n\tretry = {parts[4]}\n\texpire = {parts[5]}\n\tminimum = {parts[6]}\n"
    }
    else => f"{name}\trdata_{record.kind} = {record.data}\n"
  }
}

## Execute nslookup's noninteractive query.
export proc nslookup(argv: List[Str]) [net, fs, time, process, env, io, error] -> Unit {
  guard let opts = nslookup_options(argv) else { |failure|
    gnu.usage_error(failure.message, 1)
    return
  }
  if opts.help {
    gnu.help(NSLOOKUP_HELP)
    return
  }
  if opts.version {
    gnu.version("nslookup")
    return
  }
  let servers = servers_or_exit(opts.server, opts.port, 0)
  let policy = policy_of(opts.timeout, opts.attempts, opts.tcp)
  let reverse = dns_message.reverse_name(opts.name)
  # The name of an address comes without the server, unless a type was asked for.
  var headed = reverse != null and opts.record == ""
  let records = if reverse != null { ["PTR"] } else if opts.record == "" { ["A", "AAAA"] } else { [opts.record] }
  var names = if let name = reverse { [name] } else { dns_client.search_names(opts.name) }
  var body = ""
  var asked = opts.name
  var seen = []
  for record in records {
    guard let exchanged = first_answer(names, record, opts.class, opts.recurse, servers, policy) else {
      bad_name(names[0], 1)
      return
    }
    for line in exchanged.failures { gnu.write_text(line + "\n") }
    guard let reply = exchanged.reply else {
      gnu.write_text(";; no servers could be reached\n\n")
      exit 1
    }
    let message = reply.message
    let own = message.flags.bit_and(dns_message.AUTHORITATIVE) != 0
    if !headed {
      let shown = if opts.server == "" { reply.endpoint.host } else { opts.server }
      gnu.write_text(f"Server:\t\t{shown}\nAddress:\t{dns_client.endpoint_text(reply.endpoint)}\n\n")
      if message.rcode == 0 and !own { gnu.write_text("Non-authoritative answer:\n") }
    }
    headed = true
    if message.rcode != 0 {
      gnu.write_text(body + "\n") when body != ""
      gnu.write_text(f"** server can't find {without_dot(message.questions[0].name)}: {dns_message.rcode_name(message.rcode)}\n\n")
      exit 1
    }
    if record == records[0] { asked = without_dot(message.questions[0].name) }
    for item in message.answers {
      let line = nslookup_line(item)
      # The second question follows the same aliases.
      continue when item.kind == dns_message.TYPE_CNAME and line in seen
      seen = [@seen, line]
      body += line
    }
    names = [alias_end(message, message.questions[0].name)]
    if record not in ["A", "AAAA"] and !own {
      if body == "" { body = f"*** Can't find {asked}: No answer\n" }
      body += "\nAuthoritative answers can be found from:\n" + [nslookup_line(item) for item in message.authority].join("")
    }
  }
  if body == "" { body = f"*** Can't find {asked}: No answer\n" }
  gnu.write_text(body + "\n")
}

pure host_line(record: dns_message.ResourceRecord) -> Str {
  let name = without_dot(record.name)
  match record.kind {
    1 => f"{name} has address {record.data}"
    28 => f"{name} has IPv6 address {record.data}"
    2 => f"{name} name server {record.data}"
    5 => f"{name} is an alias for {record.data}"
    12 => f"{name} domain name pointer {record.data}"
    15 => f"{name} mail is handled by {record.data}"
    16 => f"{name} descriptive text {record.data}"
    else => f"{name} has {dns_message.type_name(record.kind)} record {record.data}"
  }
}

## Execute host.
export proc host(opts: HostOptions) [net, fs, time, process, env, io, error] -> Unit {
  if opts.operands.is_empty() or opts.operands.len() > 2 {
    gnu.usage_error("expected NAME [SERVER]", 1)
    return
  }
  let typed = opts.operands[0]
  let server = if opts.operands.len() > 1 { opts.operands[1] } else { "" }
  if opts.record != "" and is_transfer(opts.record) {
    gnu.usage_error(f"{opts.record}: zone transfers are not supported", 2)
    return
  }
  if opts.record != "" and dns_message.type_number(opts.record) == null {
    gnu.usage_error(f"invalid type: {opts.record}", 2)
    return
  }
  if opts.class != "" and dns_message.class_number(opts.class) == null {
    gnu.usage_error(f"invalid class: {opts.class}", 2)
    return
  }
  let wanted = opts.record.upper()
  # The hosts file stands before the servers, as it does for every program.
  if server == "" and !opts.verbose and !opts.all and wanted in ["", "A", "AAAA"] and local_answer(typed, wanted) { return }
  let servers = servers_or_exit(server, opts.port, if opts.ipv4 { 4 } else if opts.ipv6 { 6 } else { 0 })
  let limit = if opts.forever { 86400s } else { opts.wait * 1s }
  let policy = policy_of(limit, if opts.retries < 1 { 2 } else { opts.retries + 1 }, opts.tcp)
  let reverse = if wanted in ["", "PTR"] { dns_message.reverse_name(typed) } else { null }
  let verbose = opts.verbose or opts.all
  let records = if opts.all {
    ["ANY"]
  } else if wanted != "" {
    [wanted]
  } else if reverse != null {
    ["PTR"]
  } else {
    ["A", "AAAA", "MX"]
  }
  var names = if let name = reverse { [name] } else { dns_client.search_names(typed) }
  var headed = false
  var found = false
  var seen = []
  for record in records {
    if verbose { gnu.write_text(f"Trying \"{without_dot(names[0])}\"\n") }
    guard let exchanged = first_answer(names, record, if opts.class == "" { "IN" } else { opts.class }, !opts.norecurse, servers, policy) else {
      bad_name(typed, 1)
      return
    }
    for line in exchanged.failures { gnu.write_text(line + "\n") }
    guard let reply = exchanged.reply else {
      gnu.write_text(";; no servers could be reached\n")
      exit 1
    }
    let message = reply.message
    if !headed and server != "" {
      gnu.write_text(f"Using domain server:\nName: {server}\nAddress: {dns_client.endpoint_text(reply.endpoint)}\nAliases: \n\n")
    }
    headed = true
    if message.rcode != 0 {
      gnu.write_text(f"Host {if reverse != null { names[-1] } else if message.rcode == NXDOMAIN { typed } else { without_dot(message.questions[0].name) }} not found: {message.rcode}({dns_message.rcode_name(message.rcode)})\n")
      exit 1
    }
    if verbose {
      gnu.write_text(message_text(message, default_lookup()))
      gnu.write_text(f"Received {message.size} bytes from {dns_client.endpoint_text(reply.endpoint)} in {reply.elapsed_ms} ms\n")
      found = true
    } else {
      for item in message.answers {
        let line = host_line(item)
        continue when item.kind == dns_message.TYPE_CNAME and line in seen
        seen = [@seen, line]
        found = true
        gnu.write_text(line + "\n")
      }
    }
    names = [alias_end(message, message.questions[0].name)]
  }
  if !found and wanted != "" { gnu.write_text(f"{typed} has no {wanted} record\n") }
}

# Prints what the hosts file says of a name, and says whether it knew it.
proc local_answer(name: Str, wanted: Str) [fs, process, env, io] -> Bool {
  var found = false
  for line in p"/etc/hosts".read_text() ?? "" |> lines() {
    let words = line.split("#")[0].words().collect()
    continue when words.len() < 2 or name.lower() not in [word.lower() for word in words[1..]]
    let six = ":" in words[0]
    continue when wanted == (if six { "A" } else { "AAAA" })
    gnu.write_text(f"{name} has {if six { "IPv6 address" } else { "address" }} {words[0]}\n")
    found = true
  }
  found
}
