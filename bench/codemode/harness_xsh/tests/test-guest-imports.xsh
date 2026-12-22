use bench.codemode.guest.imports

const PAIR = ["work/cache.xsh", "work/cache_test.xsh", "pair"]

proc refused(payload: Path, pair: List[Str]) -> Result[Unit, Error] {
  match imports.members(payload, pair) {
    Err(_) => Ok()
    Ok(_) => { fail "expected the payload to be refused" }
  }
}

test accepts_only_bounded_sibling_modules {
  tempdir payload {
    assert imports.members(payload, [])? == []
    let modules = payload / "modules"
    modules.mkdir()
    let source = modules / "codec.xsh"
    source.write(bytes.zero(32768)?)
    assert imports.members(payload, PAIR)? == ["modules/codec.xsh"]
    refused(payload, [])
    source.write(bytes.zero(32769)?)
    refused(payload, PAIR)
    source.write("")
    refused(payload, PAIR)
    source.write("print 1")
    for n in range(11) {
      fp"{modules}/a{n}.xsh".write("print 2")
    }
    assert imports.members(payload, PAIR)?.len() == 12
    fp"{modules}/one_more.xsh".write("print 3")
    refused(payload, PAIR)
  }
}

test rejects_shadowing_hidden_and_nonmodule_inputs {
  tempdir payload {
    let modules = payload / "modules"
    modules.mkdir()
    for name in ["cache.xsh", "other_test.xsh", "solution.xsh", ".hidden.xsh", "a.txt", "x-1.xsh", "a.xsh.b"] {
      let source = modules / name
      source.write("print 1")
      refused(payload, PAIR)
      source.remove()
    }
    fp"{modules}/inner.xsh".mkdir()
    refused(payload, PAIR)
  }
}

test rejects_indirect_imports {
  tempdir payload {
    let modules = payload / "modules"
    let original = payload / "original"
    original.mkdir()
    fp"{original}/data.xsh".write("print 1")
    modules.symlink(to: original)
    refused(payload, PAIR)
    modules.remove()
    modules.mkdir()
    fp"{modules}/entry.xsh".symlink(to: fp"{original}/data.xsh")
    refused(payload, PAIR)
  }
}
