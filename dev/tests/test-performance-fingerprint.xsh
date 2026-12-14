use performance.fingerprint
use performance.fingerprint_oracle as oracle

# Recorded XSH-241 medians (dev/performance/README.md, base `bcd270924`): shape, row, instructions, CPU, peak RSS, scratch written.
const RECORDED = [
  ["single-16", "path-hash", "50060460", "0.02", "27076", "0"],
  ["single-16", "spool", "57671111", "0.03", "28896", "16777282"],
  ["single-16", "stream", "58143133", "0.03", "29456", "0"],
  ["single-16", "confined-read", "53909291", "0.03", "61448", "0"],
  ["single-16", "confined-stream", "54263326", "0.02", "29188", "0"],
  ["single-150", "path-hash", "410370383", "0.18", "27008", "0"],
  ["single-150", "spool", "417980970", "0.30", "29272", "157286468"],
  ["single-150", "stream", "425363428", "0.20", "29072", "0"],
  ["single-150", "confined-read", "414056891", "0.38", "336004", "0"],
  ["single-150", "confined-stream", "416037454", "0.19", "29188", "0"],
  ["many-2400", "path-hash", "466256326", "0.24", "31172", "0"],
  ["many-2400", "spool", "988052345", "0.77", "29724", "157402192"],
  ["many-2400", "stream", "907536685", "0.48", "29968", "0"],
  ["many-2400", "confined-read", "770993544", "0.39", "29768", "0"],
  ["many-2400", "confined-stream", "797121522", "0.41", "31868", "0"],
]

# A stand-in for `perf stat ... -- /usr/bin/time ... -- CMD...` (neither is installed on every host):
# it runs CMD and writes fixed counters in both tools' formats; FAKE_PERF_MODE=silent writes no instruction line.
const FAKE_PERF = r"""#!/bin/sh
[ "$1 $2 $3 $4 $5 $7 $8 $9 ${11} ${13}" = "stat -x, -e instructions:u -o -- /usr/bin/time -f -o --" ] || { echo "fake perf: $*" >&2; exit 97; }
stat_file=$6
time_file=${12}
shift 13
"$@"
status=$?
if [ "${FAKE_PERF_MODE:-}" = silent ]; then
  printf '<not counted>,,instructions:u,0,0.00,,\n' > "$stat_file"
else
  printf '# started\n\n1000000,,instructions:u,100,100.00,,\n' > "$stat_file"
fi
printf '0.01 0.02 0.03 20480\n' > "$time_file"
exit $status
"""

pure median_of(instructions: Float, rss: Float, spooled: Float) -> fingerprint.Median {
  fingerprint.Median(instructions:, cpu: 0.0, wall: 0.0, peak_rss_kib: rss, spooled:, scratch_written: 0.0, scratch_apparent: 0.0, scratch_allocated: 0.0)
}

pure decision_row(shape: Str, name: Str, instructions: Float, rss: Float, spooled: Float = 0.0, logical: Int = 100) -> fingerprint.Row {
  fingerprint.Row(shape:, row: name, logical_bytes: logical, samples: [], median: median_of(instructions, rss, spooled))
}

proc recorded_rows() [error] -> Result[List[fingerprint.Row]] {
  let tree_logical: Map[Int] = {"single-16": 16777249, "single-150": 157286434, "many-2400": 157344296}
  let body_logical: Map[Int] = {"single-16": 16777216, "single-150": 157286400, "many-2400": 157286400}
  let headers: Map[Int] = {"single-16": 33, "single-150": 34, "many-2400": 57896}
  collect {
    for fields in RECORDED {
      let shape = fields[0]
      let written = fields[5] as Int
      let spooled = if written == 0 { 0 } else { written - headers.get(shape)? }
      let logical = if fields[1] in ["spool", "stream"] { tree_logical.get(shape)? } else { body_logical.get(shape)? }
      let seconds = fields[3] as Float
      yield fingerprint.Row(
        shape:,
        row: fields[1],
        logical_bytes: logical,
        samples: [],
        median: fingerprint.Median(instructions: (fields[2] as Int).float(), cpu: seconds, wall: seconds, peak_rss_kib: (fields[4] as Int).float(), spooled: spooled.float(), scratch_written: written.float(), scratch_apparent: spooled.float(), scratch_allocated: 0.0),
      )
    }
  }
}

proc checkout(ctx: TestContext) [fs, error] -> Result[Path] {
  ctx.file.parent().parent().parent()
}

proc fake_bin(ctx: TestContext) [fs, error] -> Result[Path] {
  let bin = test.temp_dir(ctx, name: "bin")?
  fp"{bin}/perf".write(FAKE_PERF, mode: 0o755)
  bin
}

test test_tree_encoding_is_pre_order_sorted_lstat_and_masked { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let root = fp"{test.temp_dir(ctx, name: "tree")?}/root"
  root.mkdir()
  fp"{root}/b".write("xy", mode: 0o4755)
  fp"{root}/a".mkdir()
  fp"{root}/a/f".write("", mode: 0o600)
  fp"{root}/a".chmod(0o2750)
  fp"{root}/L".symlink(to: p"../outside")
  root.chmod(0o755)
  let encoded = "D . 755\nL ./L 777 ../outside\nD ./a 2750\nF ./a/f 600 0\nF ./b 4755 2\nxy"
  let tree = oracle.tree_fingerprint(root)?
  assert tree.digest == bytes.from_text(encoded).sha256().hex(), tree.digest
  assert tree.logical == encoded.byte_len()
  let empty = bytes.from_text("").sha256().hex()
  let xy = bytes.from_text("xy").sha256().hex()
  let expected = f"L\tlink\t777\t../outside\t\na\tdir\t2750\t\t\na/f\tfile\t600\t\t{empty}\nb\tfile\t4755\t\t{xy}\n"
  assert oracle.manifest(root)? == expected, oracle.manifest(root)?
  assert oracle.file_digests([fp"{root}/b", fp"{root}/a/f"])? == f"{xy}\n{empty}\n"
}

test test_children_sort_by_name_bytes_not_by_full_path { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let root = fp"{test.temp_dir(ctx, name: "order")?}/root"
  fp"{root}/a".mkdir()
  fp"{root}/a/x".write("")
  fp"{root}/a-b".write("")
  let labels = oracle.walk(root)? |> map .label
  assert labels == [".", "./a", "./a/x", "./a-b"], labels.join(" ")
}

test test_sparse_claim_hashes_only_the_header { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let image = fp"{test.temp_dir(ctx, name: "sparse")?}/image"
  image.write("")
  image.truncate(1048576)
  image.chmod(0o644)
  let tree = oracle.tree_fingerprint(image, sparse: true)?
  assert tree.digest == bytes.from_text("F . 644 1048576\n").sha256().hex()
  assert tree.logical == 16
}

test test_special_files_are_unverifiable { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let root = test.temp_dir(ctx, name: "fifo")?
  run mkfifo fp"{root}/pipe"
  let refused = oracle.tree_fingerprint(root)
  assert refused is Err(oracle.OracleError.Unverifiable {..})
}

test test_witness_mutations_change_the_oracle { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let fixtures = fingerprint.generate(test.temp_dir(ctx, name: "witness")?, ["metadata"])?
  let root = fixtures[0].root
  var seen = [oracle.tree_fingerprint(root)?.digest]
  fp"{root}/share/README".chmod(0o644)
  seen += [oracle.tree_fingerprint(root)?.digest]
  fp"{root}/etc/app/config".write("key = other\n")
  seen += [oracle.tree_fingerprint(root)?.digest]
  fp"{root}/link-internal".remove()
  fp"{root}/link-internal".symlink(to: p"etc/app/empty")
  seen += [oracle.tree_fingerprint(root)?.digest]
  let distinct = seen |> unique-by { . }
  assert distinct.len() == 4, seen.join(" ")
}

test test_metadata_fixture_covers_the_required_entries { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let fixtures = fingerprint.generate(test.temp_dir(ctx, name: "metadata")?, ["metadata"])?
  var kinds: Map[List[Str]] = {}
  for line in oracle.manifest(fixtures[0].root)?.lines() {
    let fields = line.split("\t")
    kinds[fields[0]] = fields[1..4]
  }
  assert kinds.get("link-outside")? == ["link", "777", "/etc/hostname"]
  assert kinds.get("link-dangling")?[0] == "link"
  assert kinds.get("share/empty-dir")? == ["dir", "755", ""]
  assert kinds.get("bin/tool")?[0..2] == ["file", "755"]
  assert kinds.get("bin/setuid")?[0..2] == ["file", "4755"]
  assert kinds.get("etc/app/conf.d")?[0..2] == ["dir", "2750"]
  assert kinds.get("share/sticky")?[0..2] == ["dir", "1777"]
  assert kinds.get("etc/app/empty")?[0..2] == ["file", "600"]
}

test test_generated_blocks_rotate_the_byte_ramp { |ctx|
  let fixtures = fingerprint.generate(test.temp_dir(ctx, name: "payload")?, ["single-16"])?
  let payload = fp"{fixtures[0].root}/payload"
  assert fs.stat(payload)?.size == 16 * fingerprint.MIB
  let head = bytes.read_at(payload, 0, 3)?
  assert head == bytes.from_ints([0, 1, 2])?
  let rotated = fingerprint.block(255)?
  assert rotated.len() == 65536
  assert rotated[..2] == bytes.from_ints([255, 0])?
  assert fingerprint.regular_files(fixtures[0].root)? == [payload]
}

test test_no_condition_holds_for_a_bounded_streaming_consumer {
  let rows = [decision_row(shape, "path-hash", 100.0, 30000.0) for shape in fingerprint.PAYLOAD_SHAPES]
    + [decision_row(shape, "confined-read", 149.0, 31000.0) for shape in fingerprint.PAYLOAD_SHAPES]
  assert fingerprint.decide(rows).is_empty()
}

test test_each_condition_is_reported {
  let rows = [decision_row(shape, "path-hash", 100.0, 30000.0) for shape in fingerprint.PAYLOAD_SHAPES] + [
    decision_row("single-16", "spool", 100.0, 30000.0, spooled: 100.0),
    decision_row("single-150", "spool", 100.0, 30000.0, spooled: 99.0),
    decision_row("many-2400", "confined-read", 150.0, 30000.0),
    decision_row("single-16", "confined-read", 100.0, 60000.0),
    decision_row("single-150", "confined-read", 100.0, 330000.0),
  ]
  let held = fingerprint.decide(rows)
  assert held == [
    "many-2400/confined-read: 1.50x native path-hash instructions",
    "confined-read: peak RSS 60000 KiB at 16 MiB, 330000 KiB at 150 MiB",
    "single-16/spool: spooled 100 bytes for 100 logical",
  ], held.join("\n")
}

test test_recorded_measurement_reproduces_the_material_decision {
  let rows = recorded_rows()?
  assert fingerprint.decide(rows) == [
    "many-2400/spool: 2.12x native path-hash instructions",
    "many-2400/confined-read: 1.65x native path-hash instructions",
    "many-2400/stream: 1.95x native path-hash instructions",
    "many-2400/confined-stream: 1.71x native path-hash instructions",
    "confined-read: peak RSS 61448 KiB at 16 MiB, 336004 KiB at 150 MiB",
    "single-16/spool: spooled 16777249 bytes for 16777249 logical",
    "single-150/spool: spooled 157286434 bytes for 157286434 logical",
    "many-2400/spool: spooled 157344296 bytes for 157344296 logical",
  ]
  let lines = fingerprint.table(rows[0..2]).lines()
  assert lines[0] == "| Shape | Row | Instructions | CPU s | Peak RSS KiB | Logical bytes hashed | Scratch written | Scratch allocated |"
  assert lines[2] == "| single-16 | path-hash | 50,060,460 | 0.02 | 27,076 | 16,777,216 | 0 | 0 |", lines[2]
  assert lines[3] == "| single-16 | spool | 57,671,111 | 0.03 | 28,896 | 16,777,249 | 16,777,282 | 0 |", lines[3]
}

test test_medians_rows_and_separators_follow_python {
  assert fingerprint.median([3.0, 1.0, 2.0]) == 2.0
  assert fingerprint.median([4.0, 1.0, 2.0, 3.0]) == 2.5
  assert fingerprint.ROWS == fingerprint.TREE_ROWS + fingerprint.MANIFEST_ROWS
  assert fingerprint.commas(0) == "0"
  assert fingerprint.commas(999) == "999"
  assert fingerprint.commas(1000) == "1,000"
  assert fingerprint.commas(-1234567) == "-1,234,567"
}

test test_command_line_matches_the_argparse_entry {
  let root = p"/checkout"
  let defaults = fingerprint.parse_args([], root)?
  assert defaults.xsh == p"/checkout/target/x86_64-unknown-linux-musl/verification/xsh"
  assert defaults.repeats == 3
  assert defaults.shapes == fingerprint.SHAPES
  assert defaults.rows == fingerprint.ROWS
  assert defaults.json == null
  let chosen = fingerprint.parse_args(["--xsh", "x", "--repeats=1", "--shape", "sparse", "--shape", "metadata", "--row", "stream", "--json", "out.json"], root)?
  assert chosen.xsh == p"x"
  assert chosen.repeats == 1
  assert chosen.shapes == ["sparse", "metadata"]
  assert chosen.rows == ["stream"]
  assert chosen.json == p"out.json"
  let refusals: Map[List[Str]] = {
    "--repeats must be positive": ["--repeats", "0"],
    "argument --shape: invalid choice: 'bogus' (choose from 'single-16', 'single-150', 'many-2400', 'metadata', 'sparse')": ["--shape", "bogus"],
    "unrecognized arguments: extra more": ["extra", "--repeats", "2", "more"],
    "argument --repeats: invalid int value: 'x'": ["--repeats", "x"],
    "argument --xsh: expected one argument": ["--xsh"],
    "argument --json: expected one argument": ["--json", "--row", "stream"],
  }
  for {key, value} in refusals {
    match fingerprint.parse_args(value, root) {
      Ok(_) => assert false, key
      Err(error) => assert error.message == key, error.message
    }
  }
}

test test_oracle_mode_refuses_unknown_commands {
  for argv in [[], ["tree"], ["tree", "a", "--dense"], ["manifest"], ["files"], ["walk", "a"]] {
    let refused = fingerprint.oracle_output(argv)
    assert refused is Err(fingerprint.FingerprintError.Usage {..}), argv.join(" ")
  }
}

test test_run_case_rejects_wrong_output_and_missing_counters { |ctx|
  let bin = fake_bin(ctx)?
  let scratch = test.temp_dir(ctx, name: "scratch")?
  let work = test.temp_dir(ctx, name: "work")?
  fp"{scratch}/stale".write("old")
  let ok = fingerprint.Case(shape: "s", row: "r", argv: ["printf", "abc"], expected: bytes.from_text("abc"), logical_bytes: 3, header_bytes: 0)
  let wrong = fingerprint.Case(shape: "s", row: "r", argv: ["printf", "abd"], expected: bytes.from_text("abc"), logical_bytes: 3, header_bytes: 0)
  let failing = fingerprint.Case(shape: "s", row: "r", argv: ["sh", "-c", "printf abc; echo oops >&2"], expected: bytes.from_text("abc"), logical_bytes: 3, header_bytes: 0)
  let original = env.get("PATH")?
  env ({PATH: f"{bin}:{original}"}) {
    let sample = fingerprint.run_case(ok, scratch, work)?
    assert sample.instructions == 1000000
    assert sample.wall == 0.01
    assert sample.cpu > 0.049 and sample.cpu < 0.051
    assert sample.peak_rss_kib == 20480
    assert sample.spooled == 0 and sample.scratch_written == 0 and sample.scratch_apparent == 0
    assert !fp"{scratch}/stale".exists()?
    let mismatch = fingerprint.run_case(wrong, scratch, work)
    assert mismatch is Err(fingerprint.FingerprintError.Mismatch {..})
    if let Err(error) = mismatch {
      assert error.message == "s/r: exit 0, stderr '', stdout matches oracle: False", error.message
    }
    let noisy = fingerprint.run_case(failing, scratch, work)
    if let Err(error) = noisy {
      assert error.message == "s/r: exit 0, stderr 'oops\n', stdout matches oracle: True", error.message
    } else {
      assert false, "stderr output was accepted"
    }
  }
  env ({PATH: f"{bin}:{original}", FAKE_PERF_MODE: "silent"}) {
    let silent = fingerprint.run_case(ok, scratch, work)
    if let Err(error) = silent {
      assert error.message == "perf stat reported no user instructions", error.message
    } else {
      assert false, "a run without counters was accepted"
    }
  }?
}

test test_harness_runs_end_to_end_through_a_perf_seam { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the fingerprint oracle reads entries with GNU `stat -c`"); return }
  let bin = fake_bin(ctx)?
  let root = checkout(ctx)?
  let original = env.get("PATH")?
  let measured = cd (root) {
    env ({PATH: f"{bin}:{original}"}) {
      fingerprint.measure(ctx.xsh_bin, ["metadata", "sparse"], fingerprint.ROWS, 2, root)?
    }?
  }?
  assert measured.witnesses.len() == 12, measured.witnesses.join(", ")
  assert measured.witnesses[0] == "mode/spool"
  assert measured.witnesses[11] == "link target/confined-stream"
  let names = [f"{row.shape}/{row.row}" for row in measured.rows]
  assert names == [
    "metadata/oracle-tree", "metadata/spool", "metadata/stream", "metadata/oracle-manifest", "metadata/path-hash",
    "metadata/confined-read", "metadata/confined-stream", "sparse/oracle-tree", "sparse/spool", "sparse/stream",
  ], names.join(" ")
  for row in measured.rows {
    assert row.samples.len() == 2
    assert row.median.instructions == 1000000.0
  }
  let spool = measured.rows[1]
  assert spool.logical_bytes == 131454
  assert spool.median.spooled == 131454.0
  assert spool.median.scratch_written == 131817.0
  assert measured.rows[3].logical_bytes == 131091
  assert measured.rows[8].median.scratch_written == 34.0
  assert fingerprint.decide(measured.rows).is_empty()
  let report = fingerprint.table(measured.rows)
  assert "| metadata | spool | 1,000,000 | 0.05 | 20,480 | 131,454 | 131,817 |" in report, report
}
