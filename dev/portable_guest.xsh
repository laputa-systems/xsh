##! PID 1 of the emulated Core 2 that `cargo dev release portable` boots. It runs what a portable
##! host needs from `xsh`, and proves that the cryptography this processor cannot run says so.
type Row = {name: Str, size: Int}

const abc_sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"

proc expect_missing(what: Str, outcome: Result[Unit, Error]) [error, io] {
  match outcome {
    Ok(_) => fail f"{what} ran without its processor features"
    Err(cause) => {
      print f"{what}: {cause.message}"
      for feature in ["aes", "pclmulqdq", "bmi1", "bmi2", "adx", "popcnt", "avx", "avx2"] {
        assert feature in cause.message, f"{what} does not name {feature}"
      }
    }
  }
}

proc files_and_processes() [fs, process, env, error, io] {
  let tree = p"/tmp/tree"
  let rows: List[Row] = collect {
    for index in range(200) {
      let file = fp"{tree}/{index % 7}/{index}.txt"
      file.parent().mkdir()
      file.write_atomic(f"line {index}\n".repeat(index + 1)?)
      yield Row(file.display(), file.metadata()?.size)
    }
  }
  let listing = p"/tmp/rows.json"
  listing.write(json.encode(rows)?)
  assert json.decode(listing.read_text()?)?.require(List[Row])? == rows
  let walked = [entry.path.display() for entry in fs.walk(tree)? if entry.kind == "file"] |> sort
  assert walked == (rows |> map .name |> sort)
  assert hash.sha256(b"abc").hex() == abc_sha256
  for suffix in ["gz", "xz", "zst", "bz2"] {
    let packed = fp"/tmp/tree.tar.{suffix}"
    archive.create(packed, p"/tmp", [p"tree"], .Tar)
    assert (archive.list(packed, .Tar)? |> count()) > 200, suffix
  }

  let program = p"/tmp/child.xsh"
  program.write("print f\"{args.len()} {hash.sha256(b\"abc\").hex()}\"\n")
  env ({XSH_PREPARED_CACHE: "/tmp/cache"}) {
    for _ in range(3) {
      let answer = run.text /xsh $program -- one two
      assert answer == f"2 {abc_sha256}\n"
    }
  }
  assert (fs.walk(p"/tmp/cache", hidden: true)? |> where .kind == "file" |> count()) > 0, "no prepared program"
  run /xsh --startup
}

proc xsht_check() [fs, process, io, error] {
  let work = p"/tmp/xsht-guest"
  fp"{work}/tests".mkdir()
  fp"{work}/tests/guest_test.xsh".write("test guest_one { |ctx|\n  assert 1 + 1 == 2\n  assert hash.sha256(b\"abc\").hex() == \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\"\n}\n")
  cd (work) {
    let ran = run.capture --text --timeout=2m /xsht test
    assert ran.status.ok and "1 passed" in ran.stdout, ran.stdout + ran.stderr
  }
}

proc check() [fs, process, env, net, error, io] {
  let flags = p"/proc/cpuinfo".read_text()?.fields().to_set()
  assert "sse4_1" in flags and "ssse3" in flags
  assert "sse4_2" not in flags and "avx" not in flags and "popcnt" not in flags, "the guest is not a Core 2"
  files_and_processes()
  xsht_check()

  expect_missing("HMAC", try { let _ = crypto.hmac_sha256(b"key", b"message")? })
  expect_missing("HTTPS", try { let _ = net.request({method: "GET", url: "https://127.0.0.1/"})? })
  let fingerprint = "SHA256:" + "A".repeat(43)?
  expect_missing("SSH", try {
    let _ = ssh.connect({host: "127.0.0.1", port: 22, user: "root", key: p"/tmp/key", host_key: fingerprint})?
  })
}

if args == ["check"] {
  check()
  print "portable guest passed"
} else {
  linux.mount(b"proc", p"/proc", fstype: "proc")
  linux.mount(b"dev", p"/dev", fstype: "devtmpfs")
  let _ = run.status /xsh /guest.xsh check > /dev/console 2> /dev/console
  linux.poweroff()
}
