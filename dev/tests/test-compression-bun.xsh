# The Bun codec adapter of the compression shootout keeps a destination and
# leaves no temporary file when a decode fails or a signal stops it. Set
# BUN_CODEC_TEST_BINARY to the Bun executable to run these tests.

const SIGNALS: Map[Int] = {INT: 2, TERM: 15, HUP: 1, QUIT: 3}

# The Bun executable, or a skip.
proc bun_binary() -> Result[Str, Error] {
  let configured = env.get_or("BUN_CODEC_TEST_BINARY", "")?
  if configured == "" {
    test.skip("set BUN_CODEC_TEST_BINARY to the Bun executable")
  }

  Ok(configured)
}

proc adapter() -> Result[Str, Error] {
  Ok(f"{fs.cwd()?}/dev/performance/compression/bun/adapter.mjs")
}

# `text` repeated `count` times, as bytes.
pure repeated(text: Str, count: Int) -> Bytes {
  let parts = collect {
    for _ in range(count) {
      yield text
    }
  }
  bytes.from_text(parts.join(""))
}

# The names in `directory`, sorted.
proc names(directory: Path) -> Result[List[Str], Error] {
  Ok(fs.children(directory)? |> map .name |> sort)
}

test test_failed_decode_preserves_destination_and_removes_temporary_file { |ctx|
  let bun = bun_binary()?
  let script = adapter()?
  let plain = fp"{ctx.temp_root}/plain"
  plain.write(repeated("data", 100))
  for algorithm in ["gzip", "zstd"] {
    let encoded = run.capture --bytes --timeout=20s $bun $script stream compress $algorithm default - - < $plain
    assert encoded.status.shell_code()? == 0
    let truncated = encoded.stdout.slice(0, encoded.stdout.len() - 3)
    for mode in ["file", "repeat-file"] {
      for bad in [b"invalid frame", truncated] {
        tempdir root at fp"{ctx.temp_root}/case" {
          let source = fp"{root}/source"
          let destination = fp"{root}/destination"
          source.write(bad)
          destination.write(b"preserve this")
          let repeat = if mode == "repeat-file" { ["2"] } else { [] }
          let result = run.capture --bytes --timeout=20s $bun $script $mode decompress $algorithm default $source \
            $destination @repeat
          guard result.status.shell_code()? != 0 else {
            fail f"{algorithm} {mode} decode of {bad.len()} bad bytes exited 0"
          }
          assert destination.read_bytes()? == b"preserve this"
          assert names(root)? == ["destination", "source"]
          assert result.stdout.is_empty()
        }?
      }
    }
  }
}

test test_help_and_usage {
  let bun = bun_binary()?
  let script = adapter()?
  for argument in ["-h", "--help"] {
    let result = run.capture --text --timeout=20s $bun $script $argument
    assert result.status.shell_code()? == 0
    assert "Usage:" in result.stdout
  }

  let refused = [
    [],
    ["file", "compress", "gzip", "default", "-", "-"],
    ["file", "compress", "brotli", "default", "in", "out"],
  ]
  for arguments in refused {
    let result = run.capture --text --timeout=20s $bun $script @arguments
    assert result.status.shell_code()? == 2
    assert ! ("    at " in result.stderr)
  }
}

# Starts the adapter without core dumps, so a QUIT leaves no core file.
proc start(
  bun: Str,
  script: Str,
  arguments: List[Str],
  stdin: Path,
  stdout: Path,
  stderr: Path,
) -> Result[ProcessHandle, Error] {
  let quiet = "ulimit -c 0; input=\"$1\"; shift; exec \"$@\" < \"$input\""
  Ok(spawn run sh -c $quiet sh $stdin $bun $script @arguments > $stdout 2> $stderr?)
}

test test_file_stream_signal_death_and_interrupt_cleanup { |ctx|
  let bun = bun_binary()?
  let script = adapter()?
  for name in SIGNALS.keys() {
    for algorithm in ["gzip", "zstd"] {
      tempdir root at fp"{ctx.temp_root}/case" {
        tempdir logs at fp"{ctx.temp_root}/logs" {
          let source = fp"{root}/source"
          let destination = fp"{root}/destination"
          fs.mkfifo(source, 0o600)
          destination.write(b"preserve this")
          # The writer holds the FIFO open after a partial input.
          let partial = "exec > \"$1\"; printf 'partial input'; sleep 10"
          let writer = spawn run sh -c $partial sh $source ?
          let child = start(bun, script, ["file", "compress", algorithm, "default", f"{source}", f"{destination}"], p"/dev/null", fp"{logs}/stdout", fp"{logs}/stderr")?
          wait until names(root)? |> any { |entry| entry.starts_with(".destination.codec-") } within 5s every 10ms
          process.kill(child.pid, signal: name)
          let status = wait child?
          writer.cancel(signal: "TERM", kill_after: 1s)
          assert status.signal_number()? == SIGNALS[name]
          assert fp"{logs}/stdout".read_bytes()?.is_empty()
          assert destination.read_bytes()? == b"preserve this"
          assert names(root)? == ["destination", "source"]
        }?
      }?
    }
  }
}

test test_interrupt_while_streaming_stdin_preserves_signal_death { |ctx|
  let bun = bun_binary()?
  let script = adapter()?
  let data = fp"{ctx.temp_root}/data"
  data.write(repeated("a", 262144))
  for name in SIGNALS.keys() {
    for algorithm in ["gzip", "zstd"] {
      tempdir root at fp"{ctx.temp_root}/case" {
        let feed = fp"{root}/stdin"
        fs.mkfifo(feed, 0o600)
        let stdout = fp"{root}/stdout"
        let stderr = fp"{root}/stderr"
        let hold = "exec > \"$2\"; cat \"$1\"; sleep 10"
        let writer = spawn run sh -c $hold sh $data $feed ?
        let child = start(bun, script, ["stream", "compress", algorithm, "default", "-", "-"], feed, stdout, stderr)?
        wait until stdout.exists() and fs.stat(stdout)?.size > 0 within 5s every 10ms
        process.kill(child.pid, signal: name)
        let status = wait child?
        writer.cancel(signal: "TERM", kill_after: 1s)
        assert status.signal_number()? == SIGNALS[name]
        assert "interrupted" in stderr.read_text()?
      }?
    }
  }
}
