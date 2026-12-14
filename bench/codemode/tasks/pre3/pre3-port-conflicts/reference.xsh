type Host = {host: Str, protocol: Str?}

type Service = {name: Str, ports: List[Any]}

error InvalidFile = Bad

type Range = {lo: Int, hi: Int}

type Span = {name: Str, protocol: Str, lo: Int, hi: Int}

type Hit = {first: Str, second: Str, protocol: Str, lo: Int, hi: Int}

pure number(text: Str) -> Int? {
  match text.parse_int_decimal() {
    Ok(n) => {
      if n >= 1 and n <= 65535 {
        return n
      }

      null
    }
    Err(_) => null
  }
}

pure range_of(host: Str) -> Range? {
  let parts = host.split("-")
  if parts.len() == 1 {
    let only = number(parts[0])
    if only == null {
      return null
    }

    return Range(lo: only, hi: only)
  }

  if parts.len() == 2 {
    let lo = number(parts[0])
    let hi = number(parts[1])
    if lo == null or hi == null or lo > hi {
      return null
    }

    return Range(lo: lo, hi: hi)
  }

  null
}

proc read_spans() -> Result[List[Span]] {
  let services = json.read(p"/work/services.json")?.require(List[Service])?
  var found: List[Span] = []
  for service in services {
    for port in service.ports {
      let item = port.require(Host)?
      let host = item.host
      let protocol = item.protocol ?? "tcp"
      let range = range_of(host)
      if range == null or (protocol != "tcp" and protocol != "udp") {
        return Err(InvalidFile.Bad(f"{service.name} publishes {host} over {protocol}"))
      }

      found += [Span(name: service.name, protocol: protocol, lo: range.lo, hi: range.hi)]
    }
  }

  found
}

let spans = match read_spans() {
  Ok(found) => found
  Err(failure) => {
    eprint f"services.json is not valid: {failure.message}"
    exit 2
  }
}

var hits: List[Hit] = []
for a in spans {
  for b in spans {
    if a.name < b.name and a.protocol == b.protocol {
      let lo = if a.lo > b.lo { a.lo } else { b.lo }
      let hi = if a.hi < b.hi { a.hi } else { b.hi }
      if lo <= hi {
        hits += [Hit(first: a.name, second: b.name, protocol: a.protocol, lo: lo, hi: hi)]
      }
    }
  }
}

let ordered = hits
  |> sort-by { |h| {k1: h.first, k2: h.second, k3: h.protocol, k4: h.lo, k5: h.hi} }
  |> unique-by { |h| f"{h.first} {h.second} {h.protocol} {h.lo} {h.hi}" }
for hit in ordered {
  let shared = if hit.lo == hit.hi { f"{hit.lo}" } else { f"{hit.lo}-{hit.hi}" }
  print f"{hit.first} {hit.second} {hit.protocol} {shared}"
}

exit 4 unless ordered.is_empty()
