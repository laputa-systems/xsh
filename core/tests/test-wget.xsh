use core.tests.support.closed_stdout
use core.tests.support.http_loopback
use core.tests.support.http_tls
type Ran = {status: Int, stdout: Str, stderr: Str, dir: Path}

const SKIP = "requires perl for the loopback HTTP fixture"

# Starts the fixture and waits for its port; null means this host cannot run
# it (no perl), which the caller reports as a skip.
# Runs core/wget.xsh by its real path in a fresh working directory, feeding
# `input` on stdin and capturing both streams.
proc wget(ctx: TestContext, args: List[Str], input = b"", dir: Path? = null, timeout = 30s) [fs, process, error] -> Result[Ran] {
  let root = dir ?? test.temp_dir(ctx, name: "wget")?
  let out = fp"{test.temp_dir(ctx, name: "wget-out")?}/stdout"
  let err = fp"{test.temp_dir(ctx, name: "wget-err")?}/stderr"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/wget.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, input, out, err, timeout:)
  let status = process.run(plan)?
  Ok({status: status.shell_code()?, stdout: out.read_bytes()?.utf8() ?? "", stderr: err.read_text()?, dir: root})
}

# Replaces the time stamps, rates and elapsed times, which vary run to run,
# so the rest of wget's wording can be compared exactly.
pure steady(text: Str) -> Str {
  var out = rx"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}".replace(text, with: "TS")
  out = rx"\([0-9.]+ [KMGT]?B/s\)".replace(out, with: "(RATE)")
  out = rx" +[0-9.]+[KMGT]?=[0-9.]+s".replace(out, with: " RATE=ELAPSED")
  out = rx" +[0-9.]+[KMGT]? 0s\n".replace(out, with: " RATE 0s\n")
  out = rx"clock time: [0-9.]+s".replace(out, with: "clock time: ELAPSED")
  rx"in [0-9.]+s \(".replace(out, with: "in ELAPSED (")
}

test test_wget_download_saves_under_the_remote_name { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let url = f"{fixture.base}/dir/name.txt"
  let result = wget(ctx, [url])?
  assert result.status == 0, result.stderr
  assert result.stdout == ""
  assert fp"{result.dir}/name.txt".read_text()? == "named name.txt\n"
  let host = fixture.base.byte_slice(7)
  let expected = f"--TS--  {url}\nConnecting to {host}... connected.\nHTTP request sent, awaiting response... 200 OK\nLength: 15 [text/plain]\nSaving to: 'name.txt'\n\n     0K                                                       100% RATE=ELAPSED\n\nTS (RATE) - 'name.txt' saved [15/15]\n\n"
  assert steady(result.stderr) == expected, steady(result.stderr)

  let again = wget(ctx, [url], dir: result.dir)?
  assert again.status == 0
  assert fp"{result.dir}/name.txt.1".read_text()? == "named name.txt\n"
  assert "Saving to: 'name.txt.1'\n" in again.stderr

  # A link that leads nowhere has the name too, and is not followed.
  fp"{result.dir}/name.txt.2".symlink(to: p"elsewhere")
  let third = wget(ctx, [url], dir: result.dir)?
  assert third.status == 0 and fp"{result.dir}/name.txt.3".exists()?, third.stderr
  assert ! fp"{result.dir}/elsewhere".exists()?
}

test test_wget_quiet_prints_nothing_but_keeps_exit_codes { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let ok = wget(ctx, ["-q", f"{fixture.base}/dir/quiet.txt"])?
  assert ok.status == 0
  assert ok.stderr == ""
  assert fp"{ok.dir}/quiet.txt".exists()?

  let missing = wget(ctx, ["-q", f"{fixture.base}/status/404"])?
  assert missing.status == 8
  assert missing.stderr == ""
}

test test_wget_output_document_and_stdout { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let file = wget(ctx, ["-O", "chosen.txt", f"{fixture.base}/ok"])?
  assert file.status == 0
  assert fp"{file.dir}/chosen.txt".read_text()? == "hello\n"
  assert "Saving to: 'chosen.txt'\n" in file.stderr
  assert steady(file.stderr).ends_with("TS (RATE) - 'chosen.txt' saved [6/6]\n\n")

  let stdout = wget(ctx, ["-qO-", f"{fixture.base}/ok"])?
  assert stdout.status == 0
  assert stdout.stdout == "hello\n"
  assert stdout.stderr == ""

  let verbose = wget(ctx, ["-O", "-", f"{fixture.base}/ok"])?
  assert verbose.stdout == "hello\n"
  assert "Saving to: 'STDOUT'\n" in verbose.stderr
  assert steady(verbose.stderr).ends_with("TS (RATE) - written to stdout [6/6]\n\n"), verbose.stderr
}

test test_wget_reports_a_closed_stdout { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let applet = fp"{ctx.core_dir}/wget.xsh".display()
  let result = closed_stdout.run_closed(ctx, [ctx.xsh_bin.display(), applet, "-O", "-", f"{fixture.base}/ok"])?
  assert result.status == "3", result.stderr
  assert "Cannot write to 'STDOUT' (Broken pipe).\n" in result.stderr, result.stderr
  assert "written to stdout" not in result.stderr
}

test test_wget_server_errors_exit_8 { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = wget(ctx, [f"{fixture.base}/status/404"])?
  assert result.status == 8
  assert fp"{result.dir}/404".exists()? == false
  assert steady(result.stderr).ends_with("HTTP request sent, awaiting response... 404 Not Found\nTS ERROR 404: Not Found.\n\n"), result.stderr

  let named = wget(ctx, ["-qO-", f"{fixture.base.replace("http://", with: "http://user:pw@")}/auth"])?
  assert named.stdout == "authorized\n", named.stderr
  let unauthorized = wget(ctx, [f"{fixture.base}/auth"])?
  assert unauthorized.status == 6
  assert unauthorized.stderr.ends_with("401 Unauthorized\n\nUsername/Password Authentication Failed.\n"), unauthorized.stderr
}

test test_wget_network_failures_exit_4 { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let refused = wget(ctx, ["http://127.0.0.1:1/x"])?
  assert refused.status == 4
  assert steady(refused.stderr) == "--TS--  http://127.0.0.1:1/x\nConnecting to 127.0.0.1:1... failed: Connection refused.\n", refused.stderr

  let missing = wget(ctx, ["http://nonexistent.invalid/x"])?
  assert missing.status == 4
  assert steady(missing.stderr) == "--TS--  http://nonexistent.invalid/x\nResolving nonexistent.invalid (nonexistent.invalid)... failed: Name does not resolve.\nwget: unable to resolve host address 'nonexistent.invalid'\n", missing.stderr

  let slow = wget(ctx, ["-t", "1", "-T", "1", f"{fixture.base}/slow"])?
  assert slow.status == 4
  assert steady(slow.stderr).ends_with("HTTP request sent, awaiting response... Read error (Operation timed out) in headers.\nGiving up.\n\n"), slow.stderr
}

test test_wget_retries_an_empty_reply_then_gives_up { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = wget(ctx, ["-t", "2", f"{fixture.base}/drop"])?
  assert result.status == 4
  let text = steady(result.stderr)
  assert "HTTP request sent, awaiting response... No data received.\nRetrying.\n\n--TS--  (try: 2)  " in text, text
  assert text.ends_with("No data received.\nGiving up.\n\n"), text
}

test test_wget_spider_checks_without_saving { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let found = wget(ctx, ["--spider", f"{fixture.base}/ok"])?
  assert found.status == 0
  assert found.stderr.starts_with("Spider mode enabled. Check if remote file exists.\n")
  assert found.stderr.ends_with("Remote file exists and could contain further links,\nbut recursion is disabled -- not retrieving.\n\n"), found.stderr
  assert fp"{found.dir}/ok".exists()? == false

  let missing = wget(ctx, ["--spider", f"{fixture.base}/status/404"])?
  assert missing.status == 8
}

test test_wget_prefix_creates_the_directory { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = wget(ctx, ["-P", "sub/dir", f"{fixture.base}/dir/third.txt"])?
  assert result.status == 0, result.stderr
  assert fp"{result.dir}/sub/dir/third.txt".read_text()? == "named third.txt\n"
  assert "Saving to: 'sub/dir/third.txt'\n" in result.stderr
}

test test_wget_continue_resumes_a_partial_file { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "wget-resume")?
  fp"{root}/range".write("abcdefghijklmnopqrstuvwxyzabcdefghijklmn")
  let result = wget(ctx, ["-c", f"{fixture.base}/range"], dir: root)?
  assert result.status == 0, result.stderr
  assert "awaiting response... 206 Partial Content\nLength: 100, 60 remaining [text/plain]\n" in result.stderr, result.stderr
  assert fp"{root}/range".read_bytes()?.len() == 100
  assert steady(result.stderr).ends_with("TS (RATE) - 'range' saved [100/100]\n\n"), result.stderr

  let complete = wget(ctx, ["-c", f"{fixture.base}/range"], dir: root)?
  assert complete.status == 0
  assert complete.stderr.ends_with("416 Range Not Satisfiable\n\n    The file is already fully retrieved; nothing to do.\n\n"), complete.stderr
  assert fp"{root}/range".read_bytes()?.len() == 100
}

test test_wget_goes_on_where_a_transfer_broke_off { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let alphabet = [bytes.from_ints([97 + at % 26])?.utf8()? for at in range(100)].join("")
  for name in ["again", "whole"] {
    let result = wget(ctx, [f"{fixture.base}/cut/{name}"])?
    assert result.status == 0, result.stderr
    assert fp"{result.dir}/{name}".read_text()? == alphabet
    assert "Connection closed at byte 40. Retrying.\n\n" in result.stderr, result.stderr
    if name == "again" {
      assert "206 Partial Content\nLength: 100, 60 remaining [text/plain]\n" in result.stderr
      assert "Connection closed at byte 80. Retrying.\n\n" in result.stderr
    }
  }

  # What arrived stays when the tries are used up, and -c takes it up again.
  let cut = wget(ctx, ["-t", "1", f"{fixture.base}/cut/again"])?
  assert cut.status == 4 and cut.stderr.ends_with("Connection closed at byte 40. Giving up.\n\n"), cut.stderr
  assert fp"{cut.dir}/again".read_text()? == alphabet.byte_slice(0, 40)
  assert wget(ctx, ["-q", "-c", f"{fixture.base}/cut/again"], dir: cut.dir)?.status == 0
  assert fp"{cut.dir}/again".read_text()? == alphabet

  # An error page, or a refused connection, leaves the part that is here alone.
  let kept = fp"{cut.dir}/404"; kept.write("part")
  assert wget(ctx, ["-q", "-c", f"{fixture.base}/status/404"], dir: cut.dir)?.status == 8
  assert kept.read_text()? == "part"

  let stalled = wget(ctx, ["-t", "1", "--read-timeout", "0.5", f"{fixture.base}/stall"])?
  assert stalled.status == 4 and "Read error at byte 3/10 (Operation timed out). Giving up." in stalled.stderr, stalled.stderr
}

test test_wget_takes_the_time_of_the_server_and_asks_for_newer_files { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let url = f"{fixture.base}/dated"
  let first = wget(ctx, ["-N", url])?
  assert first.status == 0, first.stderr
  let file = fp"{first.dir}/dated"
  assert fs.stat(file)?.mtime_ns == 1704448800000000000
  let again = wget(ctx, ["-N", url], dir: first.dir)?
  assert again.status == 0 and again.stderr.ends_with("304 Not Modified\nFile 'dated' not modified on server. Omitting download.\n\n"), again.stderr
  assert file.read_text()? == "dated\n" and ! fp"{first.dir}/dated.1".exists()?
  let plain = wget(ctx, ["-q", "--no-use-server-timestamps", url])?
  assert fs.stat(fp"{plain.dir}/dated")?.mtime_ns > 1704448800000000000
  let both = wget(ctx, ["-N", "-nc", url])?
  assert both.status == 1 and "Can't timestamp and not clobber old files at the same time." in both.stderr
}

test test_wget_names_files_by_the_query_and_the_server { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  for case in [
    {args: [f"{fixture.base}/ok?a=1&b=2"], name: "ok?a=1&b=2"},
    {args: [f"{fixture.base}/dir/a%20b%2Fc"], name: "a b%2Fc"},
    {args: [f"{fixture.base}/dir/two words"], name: "two words"},
    {args: ["--content-disposition", f"{fixture.base}/named"], name: "given name.txt"},
    {args: ["--trust-server-names", f"{fixture.base}/moved/302"], name: "echo"},
    {args: [f"{fixture.base}/moved/302"], name: "302"},
  ] {
    let result = wget(ctx, ["-q", @case.args])?
    assert result.status == 0 and [entry.name for entry in fs.children(result.dir)?] == [case.name], case.name
  }
}

test test_wget_writes_all_documents_to_one_file_and_messages_to_another { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let all = wget(ctx, ["-q", "-O", "all", f"{fixture.base}/ok", f"{fixture.base}/dir/x"])?
  assert all.status == 0 and fp"{all.dir}/all".read_text()? == "hello\nnamed x\n", all.stderr

  let logged = wget(ctx, ["-nv", "-o", "log", f"{fixture.base}/ok"])?
  assert logged.status == 0 and logged.stderr == ""
  assert wget(ctx, ["-nv", "-a", "log", f"{fixture.base}/ok"], dir: logged.dir)?.status == 0
  let lines = fp"{logged.dir}/log".read_lines()?
  assert lines.len() == 2 and lines[1].ends_with("-> \"ok.1\" [1]"), lines.join("\n")

  let shown = wget(ctx, ["-q", "--show-progress", "--progress=bar:force", f"{fixture.base}/ok"])?
  assert shown.stderr.starts_with("\n\rok                    0%[                    ]       0  --.-KB/s"), shown.stderr
  assert "\rok                  100%[===================>]       6  --.-KB/s    in " in shown.stderr, shown.stderr
}

test test_wget_sends_files_and_methods_and_keeps_to_a_rate { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let form = test.temp_file(ctx, name: "wget-form", contents: b"a=1")?
  let posted = wget(ctx, ["-qO-", "--post-file", f"{form}", f"{fixture.base}/echo"])?
  assert posted.stdout.starts_with("POST /echo\n") and posted.stdout.ends_with("--\na=1"), posted.stdout
  let deleted = wget(ctx, ["-qO-", "--no-cache", "--method=delete", f"{fixture.base}/echo"])?
  assert deleted.stdout.starts_with("DELETE /echo\n") and "Cache-Control: no-cache\n" in deleted.stdout, deleted.stdout
  let started = time.now()
  assert wget(ctx, ["-q", "--limit-rate=1k", f"{fixture.base}/bytes/512"])?.status == 0
  assert time.now() - started >= 500
  assert wget(ctx, ["-q", "--https-only", "--secure-protocol=TLSv1_2", f"{fixture.base}/ok"])?.status == 0
  assert wget(ctx, ["--secure-protocol=TLSv1_3", f"{fixture.base}/ok"])?.status == 2
}

test test_wget_request_options_reach_the_server { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = wget(ctx, ["-qO-", "--header=X-A: 1", "--header", "X-B: 2", "-U", "agent/9", "--referer=http://ref.test/", "--user=user", "--password=pw", f"{fixture.base}/echo"])?
  assert result.status == 0, result.stderr
  assert result.stdout.starts_with("GET /echo\n"), result.stdout
  assert "\nX-A: 1\n" in result.stdout
  assert "\nX-B: 2\n" in result.stdout
  assert "\nUser-Agent: agent/9\n" in result.stdout
  assert "\nReferer: http://ref.test/\n" in result.stdout
  assert "\nAuthorization: Basic dXNlcjpwdw==\n" in result.stdout

  let plain = wget(ctx, ["-qO-", f"{fixture.base}/echo"])?
  assert "\nUser-Agent: Wget/1.25.0\n" in plain.stdout, plain.stdout
  assert "\nAccept-Encoding: identity\n" in plain.stdout

  let post = wget(ctx, ["-qO-", "--post-data=a=1&b=2", f"{fixture.base}/echo"])?
  assert post.stdout.starts_with("POST /echo\n"), post.stdout
  assert post.stdout.ends_with("\n--\na=1&b=2"), post.stdout
}

test test_wget_server_response_and_no_verbose { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let shown = wget(ctx, ["-S", "-O", "-", f"{fixture.base}/ok"])?
  assert shown.stdout == "hello\n"
  assert "awaiting response... \n  HTTP/1.1 200 OK\n  X-Fixture: yes\n  Content-Type: text/plain\n  Content-Length: 6\n  Connection: close\nLength: 6 [text/plain]\n" in shown.stderr, shown.stderr

  let terse = wget(ctx, ["-nv", f"{fixture.base}/dir/terse.txt"])?
  assert terse.status == 0
  assert steady(terse.stderr) == f"TS URL:{fixture.base}/dir/terse.txt [16/16] -> \"terse.txt\" [1]\n", terse.stderr
}

test test_wget_dot_progress_rows { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = wget(ctx, ["-O", "/dev/null", f"{fixture.base}/bytes/200000"])?
  assert result.status == 0, result.stderr
  assert "Length: 200000 (195K) [application/octet-stream]\n" in result.stderr
  let rows = [line for line in result.stderr.lines() if line.ends_with(" 0s") or "=" in line]
  assert rows.len() == 4, result.stderr
  assert rx"^     0K \.{10} \.{10} \.{10} \.{10} \.{10} 25% +[0-9.]+[KMGT] 0s$".matches(rows[0]), rows[0]
  assert rx"^    50K \.{10} \.{10} \.{10} \.{10} \.{10} 51% +[0-9.]+[KMGT] 0s$".matches(rows[1]), rows[1]
  assert rx"^   100K \.{10} \.{10} \.{10} \.{10} \.{10} 76% +[0-9.]+[KMGT] 0s$".matches(rows[2]), rows[2]
  assert rx"^   150K \.{10} \.{10} \.{10} \.{10} \.{5} {5}100% +[0-9.]+[KMGT]=[0-9.]+s$".matches(rows[3]), rows[3]

  let small = wget(ctx, ["-O", "/dev/null", f"{fixture.base}/bytes/1500"])?
  assert "Length: 1500 (1.5K) [application/octet-stream]\n" in small.stderr
  assert "     0K .                                                     100% " in small.stderr, small.stderr
}

test test_wget_several_urls_report_totals_and_first_failure { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = wget(ctx, ["-O", "all.txt", f"{fixture.base}/status/404", f"{fixture.base}/ok"])?
  assert result.status == 8
  assert fp"{result.dir}/all.txt".read_text()? == "hello\n"
  let text = steady(result.stderr)
  assert "FINISHED --TS--\nTotal wall clock time: ELAPSED\nDownloaded: 1 files, 6 in ELAPSED (RATE)\n" in text, text
}

test test_wget_input_file_lists_urls { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "wget-input")?
  fp"{root}/urls".write(f"{fixture.base}/dir/one.txt\n{fixture.base}/dir/two.txt\n")
  let result = wget(ctx, ["-q", "-i", "urls"], dir: root)?
  assert result.status == 0, result.stderr
  assert fp"{root}/one.txt".read_text()? == "named one.txt\n"
  assert fp"{root}/two.txt".read_text()? == "named two.txt\n"
}

test test_wget_no_clobber_and_redirect_limit { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "wget-clobber")?
  fp"{root}/ok".write("old\n")
  let kept = wget(ctx, ["-nc", f"{fixture.base}/ok"], dir: root)?
  assert kept.status == 0
  assert kept.stderr == "File 'ok' already there; not retrieving.\n\n", kept.stderr
  assert fp"{root}/ok".read_text()? == "old\n"

  let followed = wget(ctx, ["-qO-", f"{fixture.base}/redir/2"])?
  assert followed.stdout == "arrived\n"

  let capped = wget(ctx, ["--max-redirect=1", "-O", "capped.txt", f"{fixture.base}/redir/3"])?
  assert capped.status == 8
  assert capped.stderr.ends_with("1 redirections exceeded.\n"), capped.stderr
}

test test_wget_announces_each_redirect_hop { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let host = fixture.base.byte_slice(7)
  let first = f"{fixture.base}/redir/2"
  let followed = wget(ctx, ["-O", "out.txt", first])?
  assert followed.status == 0, followed.stderr
  assert fp"{followed.dir}/out.txt".read_text()? == "arrived\n"
  let hop = "HTTP request sent, awaiting response... 302 Found\nLocation:"
  let expected = f"--TS--  {first}\nConnecting to {host}... connected.\n{hop} /redir/1 [following]\n--TS--  {fixture.base}/redir/1\nConnecting to {host}... connected.\n{hop} /redir/0 [following]\n--TS--  {fixture.base}/redir/0\nConnecting to {host}... connected.\nHTTP request sent, awaiting response... 200 OK\nLength: 8 [text/plain]\nSaving to: 'out.txt'\n\n     0K                                                       100% RATE=ELAPSED\n\nTS (RATE) - 'out.txt' saved [8/8]\n\n"
  assert steady(followed.stderr) == expected, steady(followed.stderr)

  let capped = wget(ctx, ["--max-redirect=1", "-O", "capped.txt", f"{fixture.base}/redir/3"])?
  assert capped.status == 8
  assert steady(capped.stderr).ends_with("302 Found\nLocation: /redir/1 [following]\n1 redirections exceeded.\n"), capped.stderr

  let spider = wget(ctx, ["--spider", f"{fixture.base}/redir/1"])?
  assert spider.status == 0, spider.stderr
  assert spider.stderr.starts_with("Spider mode enabled. Check if remote file exists.\n"), spider.stderr
  assert "Location: /redir/0 [following]\nSpider mode enabled. Check if remote file exists.\n" in spider.stderr, spider.stderr
}

test test_wget_post_data_follows_redirects_like_wget { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let rewritten = wget(ctx, ["-qO-", "--post-data=a=b", f"{fixture.base}/moved/302"])?
  assert rewritten.stdout.starts_with("GET /echo\n"), rewritten.stdout
  assert rewritten.stdout.ends_with("\n--\n"), rewritten.stdout
  assert "Content-Length" not in rewritten.stdout and "Content-Type" not in rewritten.stdout, rewritten.stdout

  let kept = wget(ctx, ["-qO-", "--post-data=a=b", f"{fixture.base}/moved/307"])?
  assert kept.stdout.starts_with("POST /echo\n"), kept.stdout
  assert kept.stdout.ends_with("\n--\na=b"), kept.stdout
}

test test_wget_usage_errors { |ctx|
  let missing = wget(ctx, [])?
  assert missing.status == 1
  assert missing.stderr == "wget: missing URL\nUsage: wget [OPTION]... [URL]...\n\nTry `wget --help' for more options.\n", missing.stderr

  let unknown = wget(ctx, ["--bogus", "http://x/"])?
  assert unknown.status == 2
  assert unknown.stderr == "wget: unrecognized option '--bogus'\nUsage: wget [OPTION]... [URL]...\n\nTry `wget --help' for more options.\n", unknown.stderr

  let unsupported = wget(ctx, ["-r", "http://x/"])?
  assert unsupported.status == 2
  assert unsupported.stderr == "wget: -r: this option is not supported by this implementation\n"

  let bad_number = wget(ctx, ["--tries=many", "http://x/"])?
  assert bad_number.status == 2
  assert bad_number.stderr == "wget: --tries: Invalid number 'many'.\n"

  let ftp = wget(ctx, ["ftp://127.0.0.1/file"])?
  assert ftp.status == 1
  assert ftp.stderr == "ftp://127.0.0.1/file: Unsupported scheme 'ftp'.\n"
}

test test_wget_unwritable_destinations { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let output = wget(ctx, ["-O", "/nonexistent/dir/out", f"{fixture.base}/ok"])?
  assert output.status == 1
  assert output.stderr == "/nonexistent/dir/out: No such file or directory\n", output.stderr
}

test test_wget_version_and_help { |ctx|
  let version = wget(ctx, ["--version"])?
  assert version.status == 0
  assert version.stdout.starts_with("GNU Wget 1.25.0 "), version.stdout

  let help = wget(ctx, ["-h"])?
  assert help.status == 0
  assert "Usage: wget [OPTION]... [URL]...\n" in help.stdout
}

test test_wget_tls_verification { |ctx|
  let tls = http_tls.start(ctx)?
  defer tls.handle.cancel(kill_after: 100ms)

  let untrusted = wget(ctx, ["-O", "/dev/null", tls.url])?
  assert untrusted.status == 5, untrusted.stderr
  assert "ERROR: cannot verify 127.0.0.1's certificate" in untrusted.stderr
  assert "To connect to 127.0.0.1 insecurely, use `--no-check-certificate'.\n" in untrusted.stderr

  let insecure = wget(ctx, ["--no-check-certificate", "-O", "-", tls.url])?
  if http_tls.trust_policy_installed() {
    assert insecure.status == 5, insecure.stderr
    assert http_tls.UNVERIFIED_REFUSED in insecure.stderr, insecure.stderr
    assert insecure.stdout == ""
  } else {
    assert insecure.status == 0, insecure.stderr
    assert insecure.stdout == "http-tls fixture\n"
  }

  let trusted = wget(ctx, [f"--ca-certificate={tls.ca}", "-q", "-O", "-", tls.url])?
  assert trusted.status == 0, trusted.stderr
  assert trusted.stdout == "http-tls fixture\n"
}
