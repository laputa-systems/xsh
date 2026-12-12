##! Generates and audits the expected stdin digests that the checksum test shards compare against.
##!
##! Run from the repository root:
##!   xsh core/tests/data/checksum/generate.xsh -- write   # rewrite md5sum.txt ... sha512sum.txt, then check
##!   xsh core/tests/data/checksum/generate.xsh -- check   # verify the files, aggregates and test declarations
##! Line N of each file is the digest of the first N bytes of the block, as `TOOL -` prints it for stdin.

const chunk_size = 100
const input_count = 1000
const tools = ["md5sum", "sha1sum", "sha256sum", "sha512sum"]

# The digest of the 1,000 outputs joined together, which the original single test asserted.
pure aggregate(tool: Str) -> Str {
  match tool {
    "md5sum" => "efe30c482e0b687e0cca0612f42ca29b"
    "sha1sum" => "d41337e834377140ae7f98460d71d908598ef04f"
    "sha256sum" => "8e1d3ed57ebc130f0f72508446559eeae06451ae6d61b1e8ce46370cfb8963c3"
    else => "fe413e0f177324d1353893ca0772ceba83fd41512ba63895a0eebb703ef9feac2fb4e92b2cb430b3bda41b46b0cb4ea8307190a5cc795157cfb680a9cd635d0f"
  }
}

pure digest(tool: Str, data: Bytes) -> Str {
  match tool {
    "md5sum" => hash.md5(data).hex()
    "sha1sum" => hash.sha1(data).hex()
    "sha256sum" => hash.sha256(data).hex()
    else => hash.sha512(data).hex()
  }
}

pure block() -> Bytes {
  bytes.from_text(["The quick brown fox jumps over the lazy dog\n" for copy in range(24)].join(""))
}

pure expected_output(tool: Str) -> Str {
  let data = block()
  var lines = [f"{digest(tool, data[0..length])}  -\n" for length in range(input_count)]
  lines.join("")
}

proc data_path(tool: Str) [fs, error] -> Result[Path] {
  Ok(fp"{fs.cwd()?}/core/tests/data/checksum/{tool}.txt")
}

# Each test-bb-TOOL.xsh declares one shard per 100 inputs, in order, and one aggregate assertion.
proc verify_test_declarations() [fs, error] {
  const chunk = rx"""^test test_bb_([a-z0-9]+)_([a-z0-9]+)_chunk_([0-9]{3}) \{ \|ctx\| checksum\.check_chunk\(ctx, "([a-z0-9]+)", ([0-9]+)\) \}$"""
  const whole = rx"""^test test_bb_([a-z0-9]+)_([a-z0-9]+)_original_aggregate \{ \|ctx\| checksum\.check_original_aggregate\(ctx, "([a-z0-9]+)", "([0-9a-f]+)"\) \}$"""
  for tool in tools {
    let source = fp"{fs.cwd()?}/core/tests/test-bb-{tool}.xsh".read_text()?
    var aggregates = 0
    let actual: List[Str] = collect {
      for line in source.split("\n") {
        if chunk.matches(line) {
          let parts = chunk.captures(line)
          if parts[1] == tool and parts[2] == tool and parts[4] == tool {
            yield f"{parts[3]}:{parts[5]}"
          }
        }

        if whole.matches(line) {
          let parts = whole.captures(line)
          if parts[1] == tool and parts[2] == tool and parts[3] == tool and parts[4] == aggregate(tool) {
            aggregates += 1
          }
        }
      }
    }
    let wanted = [f"{index:03}:{index * chunk_size}" for index in range(input_count / chunk_size)]
    assert actual == wanted, f"{tool}: checksum chunks differ from exact input coverage: {actual.join(" ")}"
    assert aggregates == 1, f"{tool}: missing or duplicate original aggregate assertion"
  }
}

proc check_files() [fs, error] {
  for tool in tools {
    let expected = expected_output(tool)
    let file = data_path(tool)?
    let present = file.exists()? and file.read_text()? == expected
    assert present, f"{tool}: expected-output fixture is stale"
    assert digest(tool, bytes.from_text(expected)) == aggregate(tool), f"{tool}: concatenated 1,000 fixture outputs do not match the original aggregate"
  }

  verify_test_declarations()
  print f"verified {tools.len() * input_count} checksum inputs and all original aggregate goldens"
}

cli main write() {
  for tool in tools { data_path(tool)?.write(expected_output(tool)) }
  verify_test_declarations()
  check_files()
}

cli main check() {
  check_files()
}
