proc returns_a_list() [fs, error] -> Result[List[Str], Error] {
  tempdir dir {
    let text = dir.name
    return Ok([text])
  }
}

proc returns_on_each_branch(target: Path, first: Bool) [fs, error] -> Result[Int, Error] {
  tempdir dir at target {
    if first {
      return 1
    } else {
      fail dir.name
    }
  }
}

proc returns_from_the_inner_scope(target: Path) [fs, error] -> Result[Int, Error] {
  tempdir outer at target {
    tempdir inner at fp"{outer}/inner" {
      fp"{inner}/file".write("x")
      return 3
    }?
  }
}

proc propagates_the_scope(target: Path) [fs, error] -> Result[Str, Error] {
  tempdir dir at target {
    defer { fp"{target}.seen".write("deferred") }
    return dir.name
  }?
}

proc fails(target: Path) [fs, error] -> Result[Int, Error] {
  tempdir _ at target { fail "no" }
}

test test_tempdir_body_that_returns_on_every_path_ends_the_function { |ctx|
  let target = fp"{test.temp_dir(ctx, name: "tempdir-returns")?}/scratch"
  assert returns_a_list()?.len() == 1
  assert returns_on_each_branch(target, true)? == 1
  assert returns_on_each_branch(target, false) is Err(_)
  assert returns_from_the_inner_scope(target)? == 3
  assert propagates_the_scope(target)? == "scratch"
  assert fp"{target}.seen".read_text()? == "deferred"
  assert fails(target) is Err(_)
  assert ! target.exists()?
}

test test_tempdir_that_cannot_be_made_fails_a_function_that_returns_in_its_body { |ctx|
  let file = fp"{test.temp_dir(ctx, name: "tempdir-refused")?}/file"
  file.write("x")
  let refused = fp"{file}/scratch"
  assert returns_on_each_branch(refused, true) is Err(_)
  assert returns_from_the_inner_scope(refused) is Err(_)
  assert propagates_the_scope(refused) is Err(_)
}

test test_propagated_tempdir_body_leaves_a_loop { |ctx|
  let target = fp"{test.temp_dir(ctx, name: "tempdir-loop")?}/scratch"
  var rounds = 0
  for round in [1, 2, 3] {
    rounds += 1
    tempdir dir at target {
      fp"{dir}/file".write("x")
      if round == 2 { break } else { continue }
    }?
  }

  assert rounds == 2
  assert ! target.exists()?
}
