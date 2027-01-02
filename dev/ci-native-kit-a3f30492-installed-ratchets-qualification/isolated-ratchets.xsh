##! Guard the isolated installed-kit route, then execute the exact selected command.

proc main(...argv: List[Str]) {
  guard !argv.is_empty() and argv[0] in ["install", "ratchets"] else { fail "expected install or ratchets mode" }
  guard !p"/kit-producer-source".exists() and !p"/kit-producer".exists() and !p"/root/.cargo/registry".exists() else {
    fail "producer source, work tree or Cargo registry leaked into isolated consumer"
  }
  guard process.which("cargo") is Err(_) else { fail "unexpected Cargo access" }
  if argv[0] == "install" {
    let child = ["/installer-xsh", "/install-kit.xsh", "--", "/kit-pin.json", "/expected-identity.json", "/install/archive", "/install/installed"]
    guard process.run(process.command_argv(child[0], child))?.ok else { fail "offline verified kit install failed" }
  } else {
    guard !p"/install".exists() else { fail "installer cache leaked into qualification container" }
    let revision = e"XSH_SOURCE_REVISION"?
    let head = run.capture --text git rev-parse HEAD
    let status = run.capture --text git status --porcelain --untracked-files=no
    guard head.status.ok and head.stdout == revision + "\n" and status.status.ok and status.stdout.is_empty() else { fail "consumer source does not match the exact clean staged revision" }
    let child = ["/relocated-kit/bin/xsh", "/consumer-source/dev/ci_native_program.xsh", "--", "measure-kit",
      "--repo", "/consumer-source", "--work", "/qualification", "--interpreter", "/relocated-kit/bin/xsh",
      "--inventory", "/real-xsh.json", "--kit-dir", "/relocated-kit", "--kit-manifest", e"KIT_MANIFEST_SHA"?,
      "--kit-envelope", e"KIT_ENVELOPE"?, "--kit-revision", revision, "--kit-translator", e"KIT_TRANSLATOR"?,
      "--kit-require-proof", "--rounds", "3"]
    guard process.run(process.command_argv(child[0], child))?.ok else { fail "canonical installed-kit ratchet failed" }
  }
}
