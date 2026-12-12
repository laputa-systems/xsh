# host-trace {"section": "11.8", "model": {"check": "scope-exit", "owned": ["handle", "root"], "defers": 2}}
proc alive(pid: Int) [process] -> Str {
  if process.kill(pid, signal: "0") is Ok(_) { "live" } else { "done" }
}
proc present(dir: Path) [fs] -> Str {
  if dir.exists() ?? false { "live" } else { "done" }
}
var pid = 0
var dir = p"none"
{
  let child = spawn run sleep 5 ?
  pid = child.pid
  let root = fs.tempdir()?
  dir = root.host_path()?
  defer {
    print "defer:0"
    print f"handle:{alive(pid)}"
    print f"root:{present(dir)}"
  }
  defer {
    print "defer:1"
    print f"handle:{alive(pid)}"
    print f"root:{present(dir)}"
  }
}
print f"handle:{alive(pid)}"
print f"root:{present(dir)}"
