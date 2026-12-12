##! Recreates the codec corpus from ordinary Git blobs, independent of the
##! checked-out trees.
##!
##! Three tuning files (a tiny recipe, about one MiB of generated JSON and log
##! lines, and the first eight MiB of the unpacked Mesa Venus generated tar)
##! and two held-out files (a USTAR archive of XSH and Laputa sources and an
##! already-compressed Mesa bundle) come from pinned XSH and Laputa revisions.
##! `materialize` writes them and checks them against `PINNED`.

# The XSH revision whose blobs the corpus reads.
const XSH_REVISION = "bc6a40dacc7a9ca18523b772dd78852bafa3109f"

# The Laputa revision whose blobs the corpus reads.
const LAPUTA_REVISION = "caabb6706ebb6b4e6646dcb9de126de28f4865ca"

## One corpus file as `PINNED` records it.
export type Fact = {sha256: Str, bytes: Int, held_out: Bool}

## Each corpus file's pinned length, SHA-256 and held-out flag.
export const PINNED: Map[Fact] = {
  "tiny-recipe": Fact(
    sha256: "b334202a7811be1781dab636be7850c6f6eca299e70abeeb612b9a2722ca5f2b",
    bytes: 828,
    held_out: false,
  ),
  "mixed-logs": Fact(
    sha256: "5a53605b8030af21ffb636a590267316e2d8b2c5829fd784d57cd96422af69a5",
    bytes: 1048748,
    held_out: false,
  ),
  "mesa-tar-prefix": Fact(
    sha256: "6fe5f79f4c12c9598c3e3a2c9fa8ecfc742ab0a715d9840c8f938803151e917d",
    bytes: 8388608,
    held_out: false,
  ),
  "source-package": Fact(
    sha256: "e32d3df97b23b38a6001ad73157b7355cca00d455c97129425bdc152b4d971f8",
    bytes: 552960,
    held_out: true,
  ),
  "mesa-packed": Fact(
    sha256: "213259fbfd304e5c92f478b3e649b26c9ae95bd920173e2f7a468643202eebf6",
    bytes: 1551984,
    held_out: true,
  ),
}

## One materialized corpus file, in corpus order.
export type Fixture = {name: Str, sha256: Str, bytes: Int, held_out: Bool}

# The source package's entries: project, checkout and revision, then paths.
type Project = {name: Str, repository: Path, revision: Str, paths: List[Str]}

const MIB = 1048576

# The bytes of `path` at `revision` in the Git repository `repository`.
proc blob(repository: Path, revision: Str, file: Str) -> Result[Bytes, Error] {
  let object = f"{revision}:{file}"
  let result = run.capture --bytes --timeout=120s git -C $repository cat-file blob $object
  let code = result.status.shell_code()?
  guard code == 0 else {
    let message = result.stderr.utf8() ?? "Git wrote a message that is not UTF-8"
    fail f"git cat-file blob {object} exited with status {code}: {message.trim()}"
  }

  Ok(result.stdout)
}

# `value` in octal, zero-padded to `width` digits.
pure octal(value: Int, width: Int) -> Str {
  var digits = ""
  var rest = value
  while rest > 0 {
    digits = f"{rest % 8}{digits}"
    rest = rest / 8
  }

  while digits.count_chars() < width {
    digits = f"0{digits}"
  }

  digits
}

# `text` as a NUL-padded field of `width` bytes.
proc field(text: Str, width: Int) -> Result[Bytes, Error] {
  let data = bytes.from_text(text)
  guard data.len() <= width else { fail f"tar field `{text}` is longer than {width} bytes" }
  Ok(bytes.concat([data, bytes.zero(width - data.len())?]))
}

# The USTAR header of a regular file, with the fields Python's `tarfile`
# writes for a bare `TarInfo`: mode 0644, owner 0:0 without names and time 0.
proc ustar_header(name: Str, size: Int) -> Result[Bytes, Error] {
  let before = [
    field(name, 100)?,
    field("0000644", 8)?,
    field("0000000", 8)?,
    field("0000000", 8)?,
    field(octal(size, 11), 12)?,
    field(octal(0, 11), 12)?,
  ]
  let after = [
    b"0",
    bytes.zero(100)?,
    b"ustar\0",
    b"00",
    bytes.zero(32 + 32 + 8 + 8 + 155 + 12)?,
  ]
  let blank = bytes.concat([@before, b"        ", @after])
  var sum = 0
  for index in range(blank.len()) {
    sum += blank.byte_at(index) ?? 0
  }

  Ok(bytes.concat([@before, field(octal(sum, 6), 7)?, b" ", @after]))
}

# A USTAR archive of XSH and Laputa sources, metadata, a PNG and a PDF, laid
# out as Python's `tarfile` writes it: 512-byte blocks, two zero blocks at the
# end and the whole padded to 20-block records.
proc source_package(xsh: Path, laputa: Path) -> Result[Bytes, Error] {
  let projects = [
    Project(
      name: "xsh",
      repository: xsh,
      revision: XSH_REVISION,
      paths: [
        "core/lib/compress.xsh",
        "core/lib/checksums.xsh",
        "core/tests/data/uutils/sha256sum/binary.png",
        "src/modules/compression.rs",
      ],
    ),
    Project(
      name: "laputa",
      repository: laputa,
      revision: LAPUTA_REVISION,
      paths: [
        "pm/plan.xsh",
        "pm/payload_archive.xsh",
        "pm/recipe.xsh",
        "infra/asterinas/a0-baseline.json",
        "ntpd-rs/docs/algorithm/algorithm.pdf",
      ],
    ),
  ]
  var blocks = []
  var size = 0
  for project in projects {
    for file in project.paths {
      let data = blob(project.repository, project.revision, file)?
      let padding = (512 - data.len() % 512) % 512
      blocks += [ustar_header(f"{project.name}/{file}", data.len())?]
      blocks += [data]
      blocks += [bytes.zero(padding)?]
      size += 512 + data.len() + padding
    }
  }

  size += 1024
  let record = 20 * 512
  blocks += [bytes.zero(1024 + (record - size % record) % record)?]
  Ok(bytes.concat(blocks))
}

# About one MiB of generated JSON rows and log lines.
proc mixed_logs() -> Result[Bytes, Error] {
  var size = 0
  var index = 0
  let lines: List[Str] = collect {
    while size < MIB {
      let artifact = bytes.from_text(f"{index}").sha256().hex()
      let package = index % 109
      let generation = index / 109
      let row = f"{{\"package\":\"lib-{package}\",\"artifact\":\"{artifact}\",\"bytes\":{173 * index},\"generation\":{generation}}}\n"
      let log = f"build[{index % 13}] verify package {package} generation {generation} accepted\n"
      yield row
      yield log
      size += row.byte_len() + log.byte_len()
      index += 1
    }
  }

  Ok(bytes.from_text(lines.join("")))
}

# The first eight MiB of the xz stream `packed`, decoded.
proc unpacked_prefix(packed: Bytes) -> Result[Bytes, Error] {
  tempdir work {
    let source = fp"{work}/packed.tar.xz"
    let plain = fp"{work}/packed.tar"
    source.write(packed)
    compression.transform(source:, destination: plain, format: "xz", decode: true)
    bytes.read_at(plain, 0, 8 * MIB)?
  }
}

# One corpus file before it is written.
type Content = {name: Str, held_out: Bool, data: Bytes}

# Each corpus file's name, held-out flag and bytes, in corpus order.
proc contents(xsh: Path, laputa: Path) -> Result[List[Content], Error] {
  let venus = "packages/mesa-venus/files/generated/mesa-venus-26.2.4-generated.tar.xz"
  let mesa = "packages/mesa/files/generated/mesa-26.2.4-generated.tar.xz"
  Ok(
    [
      Content("tiny-recipe", false, blob(laputa, LAPUTA_REVISION, "packages/build-essential-native/PKGBUILD.xsh")?),
      Content("mixed-logs", false, mixed_logs()?),
      Content("mesa-tar-prefix", false, unpacked_prefix(blob(laputa, LAPUTA_REVISION, venus)?)?),
      Content("source-package", true, source_package(xsh, laputa)?),
      Content("mesa-packed", true, blob(laputa, LAPUTA_REVISION, mesa)?),
    ],
  )
}

## Writes the corpus files into the new directory `directory` from the XSH
## checkout `xsh` and the Laputa checkout `laputa`, checks them against
## `PINNED` and returns them in corpus order.
export proc materialize(directory: Path, xsh: Path, laputa: Path) -> Result[List[Fixture], Error] {
  directory.mkdir()
  let expected = PINNED
  let fixtures = collect {
    for item in contents(xsh, laputa)? {
      fp"{directory}/{item.name}".write(item.data)
      yield Fixture(name: item.name, sha256: item.data.sha256().hex(), bytes: item.data.len(), held_out: item.held_out)
    }
  }
  let names = fixtures |> map .name |> sort
  guard names == expected.keys() else { fail "compression corpus differs from its pinned manifest" }
  for fixture in fixtures {
    let pinned = expected[fixture.name]
    guard pinned == Fact(fixture.sha256, fixture.bytes, fixture.held_out) else {
      fail "compression corpus differs from its pinned manifest"
    }
  }

  Ok(fixtures)
}
