# scripts/check-ssh-crypto.sh keeps the vendored Graviola the only crypto
# provider of the SSH client. It runs here on the real dependency graph, and on
# a copy whose `cargo tree` answer the case writes.

const CHECK = p"scripts/check-ssh-crypto.sh"
const VENDOR = p"crates/oxish-client/vendor"
const GRAVIOLA = "laputa-graviola v0.4.5 (/src/crates/oxish-client/vendor/graviola)"

test test_the_ssh_client_has_one_crypto_provider {
  let out = run.capture --text sh $CHECK
  assert out.status.exited_with(0), out.stderr
}

test test_a_second_crypto_provider_fails_the_ssh_check { |ctx|
  let root = test.temp_dir(ctx, name: "ssh-crypto")?
  for relative in [CHECK, p"Cargo.lock", @[fp"{VENDOR}/{name}" for name in ["ORIGIN.md", "LICENSE-APACHE", "LICENSE-MIT", "LICENSE-GRAVIOLA"]]] {
    let target = fp"{root}/{relative}"
    target.parent().mkdir()
    relative.copy(to: target)
  }
  fp"{root}/bin".mkdir()
  let cargo = fp"{root}/bin/cargo"
  cargo.write(f"#!/bin/sh\nexec cat '{root}/bin/graph'\n", mode: 0o755)
  let lock = fp"{root}/Cargo.lock"
  let pinned = lock.read_text()?
  let second = "\n[[package]]\nname = \"graviola\"\nversion = \"0.4.4\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
  for row in [
    {graph: GRAVIOLA, extra: "", error: ""},
    {graph: f"{GRAVIOLA}\nring v0.17.14", extra: "", error: "prohibited crates in the oxish-client release graph: ring"},
    {graph: f"{GRAVIOLA}\nsha2 v0.11.0", extra: "", error: "prohibited crates in the oxish-client release graph: sha2"},
    {graph: "laputa-graviola v0.4.5 (registry `mycrates`)", extra: "", error: "does not resolve to the vendored copy"},
    {graph: GRAVIOLA, extra: second, error: "a second copy of graviola"},
  ] {
    fp"{root}/bin/graph".write(f"oxish-client v0.1.0 (/src/crates/oxish-client)\n{row.graph}\n")
    lock.write(pinned + row.extra)
    let out = env ({PATH: f"{root}/bin:{env.get("PATH")?}"}) { run.capture --text sh fp"{root}/{CHECK}" }
    assert out.status.exited_with(if row.error == "" { 0 } else { 1 }), f"{row.graph}: {out.stderr}"
    assert row.error in out.stderr, out.stderr
  }
}
