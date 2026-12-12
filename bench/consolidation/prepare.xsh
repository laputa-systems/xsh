##! Prepare a checksummed comparator overlay without changing Dockerfile.test.
##!
##! The XSH port of `prepare.py`. As a script:
##!
##!     xsh bench/consolidation/prepare.xsh -- DESTINATION [--arch amd64|arm64]
##!         [--base-image REF] [--tag TAG] [--build]
##!
##! It fetches the pinned sources with `fetch.xsh`, run by the same XSH, and
##! writes `preparation.json`; with `--build` it builds the overlay from a local
##! alias of the base image. It exits 1 when a step fails and 2 for a refused
##! command line.

use arguments
use fixtures

## The CPU quota of the overlay build, in microseconds per 100 ms.
export const BUILD_CPU_QUOTA = 400000

## The memory limit of the overlay build in bytes, and as `docker` reads it.
export const BUILD_MEMORY_BYTES = 8589934592

const BUILD_MEMORY = "8g"
const DESCRIPTION = "Prepare a checksummed comparator overlay without changing Dockerfile.test."
const IMMUTABLE_REFERENCE = "^(?:[^@]+@)?sha256:[0-9a-f]{64}$"

## The parsed command line of `prepare.xsh`.
export type Options = {destination: Path, arch: Str, base_image: Str?, tag: Str, build: Bool}

# One field of the receipt, kept in the order Python's dictionary held it.
type Field = {name: Str, value: Any}

# A JSON value as Python's `json.dumps` writes it with its default separators.
pure python_json(value: Any) -> Result[Str, Error] {
  if let fields is Map[Any] = value {
    let parts = [json.encode(key)? + ": " + python_json(fields.get(key)?)? for key in fields.keys()]
    return Ok("{" + parts.join(", ") + "}")
  }

  json.encode(value)
}

# The receipt as Python's `json.dumps(indent=2)` writes it, fields in order.
pure receipt_text(fields: List[Field]) -> Result[Str, Error] {
  let lines: List[Str] = collect {
    for field in fields {
      var text = json.encode(field.value, pretty: true)?
      text = text.replace("\n", with: "\n  ")
      yield f"  {json.encode(field.name)?}: {text}"
    }
  }
  Ok("{\n" + lines.join(",\n") + "\n}\n")
}

# The receipt as one sorted-key line, as `json.dumps(sort_keys=True)` prints it.
pure receipt_line(fields: List[Field]) -> Result[Str, Error] {
  var record = {field.name: field.value for field in fields}
  python_json(record)
}

# The first record of `docker image inspect` output.
pure inspected(text: Str) -> Result[Map[Any], Error] {
  let records = json.decode(text)?.require(List[Any])?
  guard ! records.is_empty() else { fail "docker image inspect returned no image" }
  records[0].require()
}

# Python's `Path.resolve()` that tolerates a missing tail.
proc resolved(name: Path) [fs, error] -> Result[Path, Error] {
  let absolute = if name.starts_with(p"/") { name } else { fp"{fs.cwd()?}/{name}" }
  if let Ok(real) = absolute.resolve() { return Ok(real) }
  let parent = absolute.parent()
  return Ok(absolute.normalize()) when parent.display() == absolute.display()
  Ok(fp"{resolved(parent)?}/{absolute.name()}")
}

## Prepare the overlay context described by `options` from the suite in
## `here`, running `fetch.xsh` with `xsh`. Returns the receipt line it prints.
export proc prepare(options: Options, here: Path, xsh: Path) [fs, process, env, error, io] -> Result[Str, Error] {
  let lock = json.decode(fp"{here}/versions.lock.json".read_text()?)?.require(Map[Any])?
  let pins = (lock.get("base_images") ?? null).require(Map[Any])?
  let pinned: Str? = if let Ok(value) = pins.get(options.arch) { value.require(Str)? } else { null }
  let base = options.base_image ?? pinned ?? ""
  guard base != "" and regex.compile(IMMUTABLE_REFERENCE)?.matches(base) else {
    fail "supply an immutable Dockerfile.test image reference or ID for this architecture"
  }
  if let committed = pinned {
    guard base == committed else { fail "base image differs from the committed architecture pin" }
  }

  var inspection = run.capture --text docker image inspect $base
  if ! inspection.status.ok and "@sha256:" in base {
    run docker pull --platform f"linux/{options.arch}" $base
    inspection = run.capture --text docker image inspect $base
  }

  guard inspection.status.ok else {
    fail f"Command '['docker', 'image', 'inspect', '{base}']' returned non-zero exit status {inspection.status.shell_code()?}."
  }
  let info = inspected(inspection.stdout)?
  let base_id = (info.get("Id") ?? null).require(Str)?
  let architecture = (info.get("Architecture") ?? null).require(Str)?
  if architecture != options.arch or (base.starts_with("sha256:") and base_id != base) {
    fail "base image identity or architecture differs from the requested target"
  }

  let context = resolved(options.destination)?
  let place = context.display()
  guard place != "/tmp" and ! place.starts_with("/tmp/") else {
    fail "preparation artifacts must live on disk outside /tmp"
  }
  context.mkdir()
  let program = xsh.display()
  run $program fp"{here}/fetch.xsh" -- fp"{here}/sources.lock.json" $context $options.arch
  for name in ["Dockerfile", "versions.lock.json", "sources.lock.json"] {
    fp"{context}/{name}".write(fp"{here}/{name}".read_bytes()?)
  }

  var fields = [
    Field(name: "base_image", value: base),
    Field(name: "base_image_id", value: base_id),
    Field(name: "architecture", value: options.arch),
    Field(name: "dockerfile_sha256", value: fixtures.digest(fp"{here}/Dockerfile")?),
    Field(name: "lock_sha256", value: fixtures.digest(fp"{here}/versions.lock.json")?),
    Field(name: "sources_lock_sha256", value: fixtures.digest(fp"{here}/sources.lock.json")?),
  ]
  let receipt = fp"{context}/preparation.json"
  receipt.write(receipt_text(fields)?)
  if options.build {
    let resources: Map[Any] = {cpu_quota: BUILD_CPU_QUOTA, memory_bytes: BUILD_MEMORY_BYTES}
    fields += [Field(name: "build_resources", value: resources)]
    # BuildKit parses an image ID in FROM as a registry tag, so resolve a local alias first.
    let reference = f"xsh-comparative-base:{options.arch}-{base_id.replace("sha256:", with: "")}"
    run docker image tag $base_id $reference
    let aliased = run.text docker image inspect --format "{{.Id}}" $reference
    guard aliased.trim() == base_id else { fail "comparator base alias differs from its pinned image ID" }
    run docker build --platform f"linux/{options.arch}" --resource f"cpu-quota={BUILD_CPU_QUOTA}" --resource \
      f"memory={BUILD_MEMORY}" --build-arg f"BASE_REFERENCE={reference}" --build-arg f"BASE_IMAGE={base}" --build-arg \
      f"TARGETARCH={options.arch}" --tag $options.tag $context
    let image = run.text docker image inspect --format "{{.Id}}" $options.tag
    fields += [Field(name: "image_id", value: image.trim())]
    receipt.write(receipt_text(fields)?)
  }

  receipt_line(fields)
}

## The usage text of `prepare.xsh`, as `argparse` wraps it.
export pure usage() -> Str {
  "usage: prepare.xsh [-h] [--arch {amd64,arm64}] [--base-image BASE_IMAGE]\n                  [--tag TAG] [--build]\n                  destination\n"
}

# The `--help` text of `prepare.xsh`.
pure help() -> Str {
  usage() + "\n" + DESCRIPTION + "\n\n" + [
    "positional arguments:",
    "  destination",
    "",
    "options:",
    "  -h, --help            show this help message and exit",
    "  --arch {amd64,arm64}",
    "  --base-image BASE_IMAGE",
    "  --tag TAG",
    "  --build               compile the overlay; coordinate the machine build",
    "                        queue first",
  ].join("\n") + "\n"
}

## Run `prepare.xsh` with `argv`; returns its exit status.
export proc prepare_main(argv: List[Str], here: Path, xsh: Path) [fs, process, env, error, io] -> Result[Int, Error] {
  let specs = [
    arguments.value("--arch", choices: ["amd64", "arm64"]),
    arguments.value("--base-image"),
    arguments.value("--tag"),
    arguments.flag("--build"),
  ]
  let parsed = arguments.parse(argv, specs, ["destination"], "prepare.xsh", usage(), help())
  guard let found = parsed.options else { return Ok(parsed.status) }
  let values = found.values
  let options = Options(
    destination: fp"{found.positional[0]}",
    arch: values.get("--arch") ?? "amd64",
    base_image: if let Ok(text) = values.get("--base-image") {
      text
    } else {
      null
    },
    tag: values.get("--tag") ?? "xsh-comparative:consolidation",
    build: "--build" in found.flags,
  )
  match prepare(options, here, xsh) {
    Ok(line) => {
      print $line
      Ok(0)
    }
    Err(failure) => {
      io.write_stderr(f"prepare.xsh: error: {failure.message}\n")
      Ok(1)
    }
  }
}

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  let script = process.script_path()?
  let absolute = if script.starts_with(p"/") { script } else { fp"{fs.cwd()?}/{script}" }
  exit prepare_main(argv, absolute.normalize().parent(), applet.current_exe()?)?
}
