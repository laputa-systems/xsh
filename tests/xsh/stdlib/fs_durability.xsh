const SYNCS = """proc main(...argv: List[Str]) {
  let dir = fp"{argv[0]}"
  let file = fp"{dir}/file"
  file.write("data")
  let root = fs.open_root(dir)?
  fs.fsync(file, durability: .Barrier)
  fs.fsync(file, durability: .Full)
  fs.fsync(file)
  root.fsync(p"file", durability: .Barrier)
  root.fsync(p"file", durability: .Full)
  root.fsync(p"file")
  fp"{dir}/path".write_atomic("one", durability: .Barrier)
  fp"{dir}/path".write_atomic(b"two", durability: .Full)
  fp"{dir}/path".write_atomic("three")
  root.write_atomic(p"rooted", "one", durability: .Barrier)
  root.write_atomic(p"rooted", b"two", mode: 0o600, durability: .Full)
  root.write_atomic(p"rooted", "three")
}
"""

const EXPECTED = [
  "barrier", "full", "full",
  "barrier", "full", "full",
  "barrier", "full", "full",
  "barrier", "barrier", "full", "full", "full", "full",
]

const INTERPOSER = """#include <fcntl.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void record(const char *event) {
  const char *path = getenv("XSH_SYNC_TRACE");
  if (path == NULL) return;
  int fd = open(path, O_WRONLY | O_APPEND | O_CREAT | O_CLOEXEC, 0600);
  if (fd < 0) return;
  write(fd, event, strlen(event));
  close(fd);
}

static int traced_fcntl(int fd, int command, ...) {
  if (command == F_FULLFSYNC) {
    record("full\\n");
    return fcntl(fd, command);
  }
  if (command == F_BARRIERFSYNC) {
    record("barrier\\n");
    return fcntl(fd, command);
  }
  va_list arguments;
  va_start(arguments, command);
  void *argument = va_arg(arguments, void *);
  va_end(arguments);
  return fcntl(fd, command, argument);
}

static int traced_fsync(int fd) {
  record("fsync\\n");
  return fsync(fd);
}

__attribute__((used, section("__DATA,__interpose"))) static const void *interposed[][2] = {
  {(const void *)traced_fcntl, (const void *)fcntl},
  {(const void *)traced_fsync, (const void *)fsync},
};
"""

proc run_checked(plan: Command, err: Path) [fs, process, error] {
  let status = process.run(plan)?
  assert status.shell_code()? == 0, err.read_text()?
}

test test_fs_durability_reaches_the_requested_macos_fcntl { |ctx|
  guard system.uname()?.sysname == "Darwin" else {
    test.skip("F_BARRIERFSYNC and F_FULLFSYNC are macOS requests")
    return
  }
  let dir = test.temp_dir(ctx, name: "durability-macos")?
  let source = fp"{dir}/sync-trace.c"
  source.write(INTERPOSER)
  let library = fp"{dir}/sync-trace.dylib"
  let err = fp"{dir}/.err"
  let compile = ["zig", "cc", "-dynamiclib", "-o", library.display(), source.display()]
  run_checked(process.command_argv("zig", compile, dir, {}, b"", fp"{dir}/.out", err, timeout: 60s), err)
  let script = fp"{dir}/syncs.xsh"
  script.write(SYNCS)
  let trace = fp"{dir}/trace"
  let work = fp"{dir}/work"
  work.mkdir()
  let environment = {DYLD_INSERT_LIBRARIES: library, XSH_SYNC_TRACE: trace, XSH_PREPARED_CACHE: "off"}
  let argv = [ctx.xsh_bin, script, work]
  run_checked(process.command_argv(ctx.xsh_bin, argv, dir, environment, b"", fp"{dir}/.out", err, timeout: 60s), err)
  assert trace.read_lines()? == EXPECTED
}

# Strace can emit this trailer when it detaches a thread without decoding
# a syscall. Keep every other row subject to the count and syscall checks.
pure strace_detach_trailer(line: Str) -> Bool {
  let fields = line.fields()
  return false unless fields.len() == 4 and fields[1..] == ["???(", "<detached", "...>"]
  guard let pid = fields[0].parse_int_decimal() else { return false }
  pid > 0 and fields[0] == f"{pid}"
}

pure fsync_trace_calls(trace: Str) -> List[Str] {
  [line for line in trace.lines() if !strace_detach_trailer(line)]
}

test test_fsync_trace_ignores_only_the_strace_detach_trailer {
  let fsync = "7770  fsync(4)                          = 0"
  let detached = "7773  ???( <detached ...>"
  let fdatasync = "7770  fdatasync(4)                      = 0"
  let named_detach = "7773  fsync(5 <detached ...>"
  let non_pid = "worker  ???( <detached ...>"
  let extra_fields = "7773  ???( <detached ...> extra"
  let rows = [fsync, detached, fdatasync, named_detach, non_pid, extra_fields]
  assert fsync_trace_calls(rows.join("\n") + "\n") == [fsync, fdatasync, named_detach, non_pid, extra_fields]
}

test test_fs_durability_is_fsync_on_linux { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("strace traces Linux system calls")
    return
  }
  let dir = test.temp_dir(ctx, name: "durability-linux")?
  let script = fp"{dir}/syncs.xsh"
  script.write(SYNCS)
  let trace = fp"{dir}/trace"
  let work = fp"{dir}/work"
  work.mkdir()
  let err = fp"{dir}/.err"
  let argv = [p"strace", p"-f", p"-qq", p"-o", trace, p"-e", p"trace=fsync,fdatasync,syncfs,sync_file_range,sync", ctx.xsh_bin, script, work]
  run_checked(process.command_argv(p"strace", argv, dir, {XSH_PREPARED_CACHE: "off"}, b"", fp"{dir}/.out", err, timeout: 60s), err)
  let traced = trace.read_text()?
  let calls = fsync_trace_calls(traced)
  assert calls.len() == EXPECTED.len(), traced
  for call in calls {
    assert "fsync(" in call, traced
  }
}
