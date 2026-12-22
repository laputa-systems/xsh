use bench.codemode.guest.imports

const PAIR = ["work/cache.xsh", "work/cache_test.xsh"]

test stages_only_the_selected_files_in_pair_order {
  tempdir payload {
    tempdir staging {
      assert imports.stage_pair(payload, staging)? == []
      let selection = "system/image.xsh\ninstaller/rootfs_size.xsh"
      fp"{payload}/pair".write(selection)
      fp"{payload}/work/system".mkdir()
      fp"{payload}/work/installer".mkdir()
      fp"{payload}/work/system/image.xsh".write(bytes.zero(32768)?)
      fp"{payload}/work/system/other.xsh".write("other")
      fp"{payload}/work/installer/rootfs_size.xsh".write("b")
      assert imports.stage_pair(payload, staging)? == ["work/system/image.xsh", "work/installer/rootfs_size.xsh"]
      assert fp"{staging}/pair".read_text()? == selection
      assert fp"{staging}/work/system/image.xsh".metadata()?.size == 32768
      assert fp"{staging}/work/installer/rootfs_size.xsh".read_text()? == "b"
      assert !fp"{staging}/work/system/other.xsh".exists()?
    }
  }
}

test preserves_sibling_tests_and_rejects_ambiguous_selections {
  tempdir payload {
    fp"{payload}/work".mkdir()
    fp"{payload}/work/cache.xsh".write("first")
    fp"{payload}/work/cache_test.xsh".write("second")
    fp"{payload}/work/x/y".mkdir()
    for name in ["x/a.xsh", "x/b.xsh", "x/c.xsh", "x/a.txt", "x/y/a.xsh", "solution.xsh", "solution_test.xsh"] {
      fp"{payload}/work/{name}".write("ignored")
    }
    let pair = payload / "pair"
    pair.write("cache")
    tempdir staging {
      assert imports.stage_pair(payload, staging)? == PAIR
      assert fp"{staging}/pair".read_text()? == "cache.xsh\ncache_test.xsh"
    }
    for text in ["solution", "cache\n", "cache.xsh\ncache_test.xsh", "x/a.xsh\nx/a.xsh",
                 "x/a.xsh\nx/b.xsh\nx/c.xsh", "x/a.xsh\n../cache.xsh", "x/y/a.xsh\nx/b.xsh",
                 "x/a.txt\nx/b.xsh", "/x/a.xsh\nx/b.xsh"] {
      pair.write(text)
      tempdir staging {
        assert imports.stage_pair(payload, staging) is Err(_)
      }
    }
  }
}

test rejects_indirect_empty_and_oversized_editable_files {
  tempdir payload {
    fp"{payload}/pair".write("x/a.xsh\nx/b.xsh")
    let source = payload / "source"
    source.mkdir()
    fp"{source}/a.xsh".write("first")
    fp"{source}/b.xsh".write("second")
    let package = fp"{payload}/work/x"
    package.parent().mkdir()
    package.symlink(to: source)
    tempdir staging {
      assert imports.stage_pair(payload, staging) is Err(_)
    }
    package.remove()
    package.mkdir()
    let first = package / "a.xsh"
    fp"{package}/b.xsh".write("second")
    first.symlink(to: source / "a.xsh")
    tempdir staging {
      assert imports.stage_pair(payload, staging) is Err(_)
    }
    first.remove()
    for size in [0, 32769] {
      first.write(bytes.zero(size)?)
      tempdir staging {
        assert imports.stage_pair(payload, staging) is Err(_)
      }
    }
  }
}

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
