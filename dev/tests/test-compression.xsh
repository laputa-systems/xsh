use performance.compression.campaign
use performance.compression.reference
use performance.compression.report
use performance.core_bench

# The oracles with the host's GNU gzip; no zstd decode runs here.
proc gzip_oracles() -> Result[reference.Oracles, Error] {
  let gzip = process.which("gzip") ?? { |_| fail "gzip is not installed" }
  Ok(reference.Oracles(gzip:, ruzstd: p"/nonexistent/ruzstd"))
}

test test_independent_gzip_rejects_wrong_output_and_crc { |ctx|
  let oracles = gzip_oracles()?
  let plain = bytes.from_text("laputa package\nlaputa package\nlaputa package\nlaputa package\n")
  let file = fp"{ctx.temp_root}/plain"
  file.write(plain)
  let encoded = reference.reference_stream("gzip", file, oracles, ctx.temp_root)?
  let header = reference.validate("gzip", encoded, plain, oracles, ctx.temp_root)?
  assert header["mtime"].require(Int)? == 0
  assert header["has_filename"].require(Bool)? == false
  assert header["size_mod_2_32"].require(Int)? == plain.len()
  let short = try { reference.validate("gzip", encoded, plain.slice(0, plain.len() - 1), oracles, ctx.temp_root)? }
  match short {
    Ok(_) => assert false
    Err(problem) => assert "independent decode differs" in problem.message
  }

  let crc = encoded.byte_at(encoded.len() - 8) ?? 0
  let flipped = if crc % 2 == 0 { crc + 1 } else { crc - 1 }
  let damaged = bytes.concat(
    [encoded.slice(0, encoded.len() - 8), bytes.from_ints([flipped])?, encoded.slice(encoded.len() - 7)],
  )
  assert try { reference.validate("gzip", damaged, plain, oracles, ctx.temp_root)? } is Err(_)
  assert (fs.children(ctx.temp_root)? |> map .name |> sort) == ["plain"]
}

test test_headers_read_gzip_and_zstd_frames {
  let gzip = bytes.from_ints([31, 139, 8, 8, 1, 0, 0, 0, 0, 3, 97, 0, 3, 0, 1, 2, 3, 4, 5, 0, 0, 0])?
  let fields = reference.headers("gzip", gzip)?
  assert fields["flags"].require(Int)? == 8
  assert fields["mtime"].require(Int)? == 1
  assert fields["os"].require(Int)? == 3
  assert fields["has_filename"].require(Bool)?
  assert fields["crc32"].require(Str)? == "01020304"
  assert fields["size_mod_2_32"].require(Int)? == 5
  # Single segment, checksum, one content-size byte of 5.
  let single = reference.headers("zstd", bytes.from_ints([40, 181, 47, 253, 36, 5, 0, 0])?)?
  assert single["checksum"].require(Bool)?
  assert single["content_size"].require(Int)? == 5
  assert single["window_bytes"].require(Int)? == 5
  assert single["dict_id"].require(Int)? == 0
  # A window descriptor of 2^20 bytes, no checksum, a two-byte content size.
  let windowed = reference.headers("zstd", bytes.from_ints([40, 181, 47, 253, 64, 80, 0, 1, 0])?)?
  assert ! windowed["checksum"].require(Bool)?
  assert windowed["window_bytes"].require(Int)? == 1048576
  assert windowed["content_size"].require(Int)? == 512
  assert try { reference.headers("gzip", b"not gzip at all, not gzip")? } is Err(_)
  assert try { reference.headers("zstd", b"(\xb5/")? } is Err(_)
}

test test_publication_rejects_changed_access_time { |ctx|
  let published = fp"{ctx.temp_root}/output"
  campaign.timestamp_file(published, b"data")
  let original = campaign.check_publication(published)?
  assert original.mode == 0o640
  fs.set_times(published, atime_ns: original.atime_ns - 1000000000, mtime_ns: original.mtime_ns)
  let changed = try { campaign.check_publication(published)? }
  match changed {
    Ok(_) => assert false
    Err(problem) => assert "published mode, atime or mtime" in problem.message
  }
}

test test_fast_level_must_fit_every_tuning_file {
  var budgets: Map[Int] = {}
  var tune: Map[List[campaign.Tuned]] = {}
  for codec_name in ["gzip", "zstd"] {
    for name in ["fast", "large", "held"] {
      budgets[f"{name}/{codec_name}"] = 100
      for level in campaign.LEVELS[codec_name] {
        let size = if name == "large" and level < 6 { 101 } else { 100 }
        tune[f"xsh/{codec_name}/{level}/{name}"] = [campaign.Tuned(output_bytes: size, wall_ns: level)]
      }
    }
  }

  let selected = campaign.select(["xsh"], ["fast", "large"], budgets, tune)?
  assert selected["xsh/gzip"] == 6 and selected["xsh/zstd"] == 6
  budgets["large/gzip"] = 0
  assert campaign.select(["xsh"], ["fast", "large"], budgets, tune)?["xsh/gzip"] == null
}

test test_pin_cpu_pins_children_and_restores_the_mask {
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: macOS has no CPU affinity"); return }
  let host = core_bench.available_cpus()?
  if host.len() < 2 {
    test.skip("requires two available CPUs")
  }

  let chosen = host[-1]
  assert try { core_bench.available_cpus(-1)? } is Err(_)
  let previous = core_bench.pin_cpu(chosen)?
  let child = run.capture --text grep Cpus_allowed_list /proc/self/status
  core_bench.unpin(previous)
  assert child.stdout.trim().ends_with(f"\t{chosen}")
  assert core_bench.available_cpus()? == host
  assert core_bench.pin_cpu(null)? == null
}

test test_window_lock_excludes_a_second_holder { |ctx|
  let lock_file = fp"{ctx.temp_root}/window.lock"
  let held = core_bench.window(lock_file)?
  assert held != null
  let other = fs.lock(lock_file, nonblocking: true)
  assert other is Err(_)
  assert core_bench.window(null)? == null
}

# A completed run with two rows of one operation and a level choice.
proc completed_run(directory: Path) {
  fp"{directory}/complete.json".write("{}\n")
  fp"{directory}/inputs.json".write(r"""{"size_budgets": {"tiny": {"gzip": 434, "zstd": 443}}}""")
  fp"{directory}/choices.json".write(r"""{"xsh": {"gzip": 5, "zstd": null}, "bun": {"gzip": 4, "zstd": 1}}""")
  let rows = [
    r"""{"kind": "parity", "rep": 0, "product": "xsh", "fixture": "tiny", "codec": "gzip", "action": "compress", "mode": "stream", "level": "1", "source": "plain", "output_bytes": 1}""",
    r"""{"kind": "sample", "rep": 1, "product": "bun", "fixture": "tiny", "codec": "zstd", "action": "decompress", "mode": "repeat-file", "level": "default", "source": "reference", "output_bytes": 828, "wall_ns": 2000000, "first_ns": 1500000, "warm_ns": [100000, 300000]}""",
    r"""{"kind": "sample", "rep": 1, "product": "xsh", "fixture": "tiny", "codec": "gzip", "action": "compress", "mode": "stream", "level": "1", "source": "plain", "output_bytes": 462, "wall_ns": 3000000}""",
    r"""{"kind": "sample", "rep": 2, "product": "xsh", "fixture": "tiny", "codec": "gzip", "action": "compress", "mode": "stream", "level": "1", "source": "plain", "output_bytes": 461, "wall_ns": 1000001}""",
    r"""{"kind": "rss", "rep": 0, "product": "xsh", "fixture": "tiny", "codec": "gzip", "action": "compress", "mode": "stream", "level": "1", "source": "plain", "output_bytes": 462, "rss_kib": 25001}""",
    r"""{"kind": "rss", "rep": 1, "product": "xsh", "fixture": "tiny", "codec": "gzip", "action": "compress", "mode": "stream", "level": "1", "source": "plain", "output_bytes": 462, "rss_kib": 25002}""",
    r"""{"kind": "rss", "rep": 0, "product": "bun", "fixture": "tiny", "codec": "zstd", "action": "decompress", "mode": "repeat-file", "level": "default", "source": "reference", "output_bytes": 828, "rss_kib": 40000}""",
  ]
  fp"{directory}/samples.jsonl".write_lines(rows)
}

test test_report_keeps_first_sample_order_and_python_formatting { |ctx|
  completed_run(ctx.temp_root)
  let lines = report.report(ctx.temp_root)?
  assert lines[2] == "| tiny | decompress | zstd | repeat-file | reference | default | bun | 1 | 2.000 [2.000, 2.000] | 828 | — | 40000 | 1.500 [1.500, 1.500], n=1 / 0.200 [0.100, 0.300], n=2 |"
  assert lines[3] == "| tiny | compress | gzip | stream | plain | 1 | xsh | 2 | 2.000 [1.000, 3.000] | 461, 462 | 434 | 25001.5 | — |"
  assert lines[4..] == [
    "",
    "Selected explicit levels from the tuning files",
    "",
    "- xsh gzip 5, zstd None",
    "- bun gzip 4, zstd 1",
  ]
}

test test_report_requires_a_completed_run { |ctx|
  completed_run(ctx.temp_root)
  fp"{ctx.temp_root}/complete.json".remove()
  let missing = try { report.report(ctx.temp_root)? }
  match missing {
    Ok(_) => assert false
    Err(problem) => assert "requires a complete run" in problem.message
  }
}
