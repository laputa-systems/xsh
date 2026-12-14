##! Prepares a checksummed comparator overlay for the consolidation benchmark
##! without changing `Dockerfile.test`. Ported from
##! `bench/consolidation/prepare.py`; `consolidation-prepare.xsh` is its entry.
##!
##! The base image comes from `--base-image` or from the committed pin of the
##! architecture, and must be immutable. A published digest that is missing
##! locally is pulled. The source archives are fetched by
##! `bench/consolidation/fetch.xsh`, the build inputs are copied beside them
##! and `preparation.json` records the checksums. With `--build` the overlay is
##! compiled from a local alias of the pinned image ID.
##!
##! Differences from the Python program, all in how results are written:
##! `preparation.json` and the final line hold the same fields with sorted keys,
##! the final line without the spaces after `:` and `,`, and a refusal is
##! `consolidation-prepare.xsh: message` on stderr with exit 1, not a traceback.

use cli_options as options

const BUILD_CPU_QUOTA = 400000
const BUILD_MEMORY_BYTES = 8589934592
const BUILD_MEMORY = "8g"

## The program name usage errors carry.
export const PROGRAM = "consolidation-prepare.xsh"

## The usage text.
export const USAGE = "usage: consolidation-prepare.xsh [-h] [--arch {amd64,arm64}]\n                                 [--base-image BASE_IMAGE] [--tag TAG]\n                                 [--build]\n                                 destination\n"

## The help text.
export const HELP = "usage: consolidation-prepare.xsh [-h] [--arch {amd64,arm64}]\n                                 [--base-image BASE_IMAGE] [--tag TAG]\n                                 [--build]\n                                 destination\n\nPrepare a checksummed comparator overlay without changing Dockerfile.test.\n\npositional arguments:\n  destination\n\noptions:\n  -h, --help            show this help message and exit\n  --arch {amd64,arm64}\n  --base-image BASE_IMAGE\n  --tag TAG\n  --build               compile the overlay; coordinate the machine build\n                        queue first\n"

## What the command line asks for.
export type Request = {destination: Path, arch: Str, base_image: Str?, tag: Str, build: Bool}

## Why a command line did not give a request: `Help` carries the help text,
## `Usage` the usage text and error to print on stderr.
export error CommandLine = Help(message: Str) | Usage(message: Str)

pure option_list() -> List[options.Option] {
  [
    options.choice("--arch", ["amd64", "arm64"]),
    options.single("--base-image"),
    options.single("--tag"),
    options.switch("--build"),
  ]
}

# Whether `word` can be an option's value, as `argparse` decides: it does not
# start with a minus sign, or it is `-`, a number or a word with a space.
pure value_like(word: Str) -> Bool {
  ! word.starts_with("-") or word == "-" or " " in word or rx"^-[0-9]+$|^-[0-9]*\.[0-9]+$".matches(word)
}

# The first word that is not an option or an option's value, and the others:
# `options.parse` reports them as unrecognized, so the destination is taken out
# before it reads the rest.
type Split = {destination: Str?, rest: List[Str]}

pure split_destination(argv: List[Str]) -> Result[Split, Error] {
  let names = ["--arch", "--base-image", "--tag"]
  var destination = null
  var index = 0
  let rest: List[Str] = collect {
    while index < argv.len() {
      let word = argv[index]
      index += 1
      if word == "--" {
        for later in argv[index..] {
          if destination == null { destination = later } else { yield later }
        }

        break
      }

      let leading = word.split("=")[0]
      let takes_value = [
        name
        for name in names
        if name.starts_with(leading) and leading.starts_with("--") and leading.byte_len() > 2
      ]
      if takes_value.len() == 1 and ! ("=" in word) and index < argv.len() and value_like(argv[index]) {
        yield @[word, argv[index]]
        index += 1
      } else if word.starts_with("-") and word != "-" and ! value_like(word) {
        yield word
      } else if destination == null {
        destination = word
      } else {
        yield word
      }
    }
  }

  Ok(Split(destination:, rest:))
}

## Reads the command line as the Python entry's `argparse` parser did.
export pure parse_request(argv: List[Str]) -> Result[Request, Error] {
  let split = split_destination(argv)?
  let values = match options.parse(option_list(), split.rest) {
    Ok(found) => found,
    Err(options.Refusal.Help {..}) => { return Err(CommandLine.Help(HELP)) },
    Err(options.Refusal.Invalid {message}) => {
      let missing = split.destination == null
      let text = if missing and message.starts_with("unrecognized arguments") {
        f"the following arguments are required: destination"
      } else {
        message
      }
      return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: {text}\n"))
    },
    else => { return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: unreadable command line\n")) },
  }
  guard let destination = split.destination else {
    return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: the following arguments are required: destination\n"))
  }

  Ok(
    Request(
      destination: options.normalized(destination),
      arch: options.last(values, "--arch") ?? "amd64",
      base_image: options.last(values, "--base-image"),
      tag: options.last(values, "--tag") ?? "xsh-comparative:consolidation",
      build: "--build" in values,
    ),
  )
}

# The path made absolute against the working directory with its existing
# prefix resolved: Python's `Path.resolve()`, which accepts a path that does not
# exist yet.
proc resolved(path: Path) [fs, error] -> Result[Path, Error] {
  let absolute = if path.starts_with(p"/") { path } else { fp"{fs.cwd()?}/{path}" }
  var tail = []
  var head = options.normalized(f"{absolute}")
  while ! head.exists() and head != p"/" {
    tail = [head.name(), @tail]
    head = head.parent()
  }

  let base = head.resolve()?
  if tail.is_empty() { Ok(base) } else { Ok(fp"{base}/{tail.join("/")}") }
}

# Whether `path` is /tmp or below it.
pure in_tmp(path: Path) -> Bool {
  path == p"/tmp" or path.starts_with(p"/tmp/")
}

proc digest(file: Path) [fs, error] -> Result[Str, Error] {
  Ok(hash.sha256(file)?.hex())
}

type Inspection = {ok: Bool, stdout: Str}

proc inspected(base: Str) [process, error] -> Result[Inspection, Error] {
  let result = run.capture --text docker image inspect $base
  Ok(Inspection(result.status.ok, result.stdout))
}

proc alias_id(reference: Str) [process, error] -> Result[Str, Error] {
  let text = run.text docker image inspect --format "{{.Id}}" $reference
  Ok(text.trim())
}

proc write_receipt(context: Path, request: Map[Any]) [fs, error] {
  let text = json.encode(request, pretty: true)?
  fp"{context}/preparation.json".write(text + "\n")
}

## Prepares the overlay inputs of `request` in its destination: `suite` is the
## `bench/consolidation` directory that holds the locks, the Dockerfile and
## `fetch.xsh`, and `xsh` the interpreter that runs `fetch.xsh`. Returns the
## receipt that was also written to `preparation.json`.
export proc prepare(request: Request, suite: Path, xsh: Path) [fs, net, process, error] -> Result[Map[Any], Error] {
  let lock = json.decode(fp"{suite}/versions.lock.json".read_text()?)?.require(Map[Any])?
  let pins = (lock.get("base_images") ?? null).require(Map[Any])?
  let pinned = (pins.get(request.arch) ?? null).require(Str) ?? ""
  let named = request.base_image ?? ""
  let base = if named != "" { named } else { pinned }
  guard rx"^(?:[^@]+@)?sha256:[0-9a-f]{64}$".matches(base) else {
    fail "supply an immutable Dockerfile.test image reference or ID for this architecture"
  }

  fail "base image differs from the committed architecture pin" when request.arch in pins and base != pinned
  var inspection = inspected(base)?
  if ! inspection.ok and "@sha256:" in base {
    run docker pull --platform f"linux/{request.arch}" $base
    inspection = inspected(base)?
  }

  fail f"docker image inspect {base} failed" unless inspection.ok
  let info = json.decode(inspection.stdout)?.require(List[Map[Any]])?[0]
  let base_id = (info.get("Id") ?? null).require(Str)?
  let architecture = (info.get("Architecture") ?? null).require(Str)?
  if architecture != request.arch or (base.starts_with("sha256:") and base_id != base) {
    fail "base image identity or architecture differs from the requested target"
  }

  let context = resolved(request.destination)?
  fail "preparation artifacts must live on disk outside /tmp" when in_tmp(context) or in_tmp(
    options.normalized(f"{request.destination}"),
  )
  context.mkdir() unless context.exists()
  let fetch = [f"{xsh}", f"{suite}/fetch.xsh", "--", f"{suite}/sources.lock.json", f"{context}", request.arch]
  run @fetch
  for filename in ["Dockerfile", "versions.lock.json", "sources.lock.json"] {
    fp"{suite}/{filename}".copy(to: fp"{context}/{filename}")
  }

  var receipt: Map[Any] = {
    base_image: base,
    base_image_id: base_id,
    architecture: request.arch,
    dockerfile_sha256: digest(fp"{suite}/Dockerfile")?,
    lock_sha256: digest(fp"{suite}/versions.lock.json")?,
    sources_lock_sha256: digest(fp"{suite}/sources.lock.json")?,
  }
  write_receipt(context, receipt)
  if request.build {
    receipt["build_resources"] = {cpu_quota: BUILD_CPU_QUOTA, memory_bytes: BUILD_MEMORY_BYTES}
    # BuildKit parses an image ID in FROM as a registry tag, so resolve a local alias first.
    let reference = f"xsh-comparative-base:{request.arch}-{base_id.replace("sha256:", with: "")}"
    run docker image tag $base_id $reference
    fail "comparator base alias differs from its pinned image ID" when alias_id(reference)? != base_id
    run docker build --platform f"linux/{request.arch}" --resource f"cpu-quota={BUILD_CPU_QUOTA}" --resource \
      f"memory={BUILD_MEMORY}" --build-arg f"BASE_REFERENCE={reference}" --build-arg f"BASE_IMAGE={base}" --build-arg \
      f"TARGETARCH={request.arch}" --tag $request.tag $context
    receipt["image_id"] = alias_id(request.tag)?
    write_receipt(context, receipt)
  }

  Ok(receipt)
}

## The command: reads `argv`, prepares the overlay of the `bench/consolidation`
## directory `suite` with `xsh`, prints the receipt and returns the exit status.
export proc run_main(suite: Path, xsh: Path, argv: List[Str]) [fs, net, process, error, io] -> Result[Int, Error] {
  let request = match parse_request(argv) {
    Ok(found) => found,
    Err(CommandLine.Help {message}) => {
      io.write_stdout(message)
      return Ok(0)
    },
    Err(CommandLine.Usage {message}) => {
      io.write_stderr(message)
      return Ok(2)
    },
    Err(failure) => { return Err(failure) },
  }
  match prepare(request, suite, xsh) {
    Ok(receipt) => {
      io.write_stdout(json.encode(receipt)? + "\n")
      Ok(0)
    }
    Err(failure) => {
      io.write_stderr(f"{PROGRAM}: {failure.message}\n")
      Ok(1)
    }
  }
}
