proc draw(count: Int) [env] -> Result[Bytes] {
  random.bytes(count)
}

test test_random_bytes {
  assert (draw(0)?).is_empty()
  assert (draw(1)?).len() == 1
  assert (draw(4096)?).len() == 4096
  assert draw(32)? != draw(32)?
  match draw(-1) {
    Ok(_) => assert false
    Err(error) => assert error.message == "count cannot be negative"
  }
}

proc draw_secure(count: Int) [env] -> Result[Bytes] {
  random.secure_bytes(count)
}

test test_random_secure_bytes {
  assert (draw_secure(0)?).is_empty()
  for count in [1, 255, 256, 257, 100000] {
    assert (draw_secure(count)?).len() == count
  }
  assert draw_secure(32)? != draw_secure(32)?

  # Every part of a long request is filled, not only the first system call.
  let long = draw_secure(4096)?
  for chunk in range(16) {
    let start = chunk * 256
    assert long[start..start + 256] != bytes.zero(256)?
  }

  match draw_secure(-1) {
    Ok(_) => assert false
    Err(error) => assert error.message == "count cannot be negative"
  }
  assert draw_secure(9223372036854775807) is Err(_)
}

test test_random_effect { |ctx|
  test.expect(ctx, "pure draw() -> Result[Bytes] { random.secure_bytes(1) }\n", status: 2, stderr: ["check.pure-effect"])?
  test.expect(ctx, "pure draw() -> Result[Bytes] { random.bytes(1) }\n", status: 2, stderr: ["check.pure-effect"])?
  test.expect(ctx, "proc draw() [env] -> Result[Bytes] { random.bytes(1) }\nlet _ = draw()\n", status: 0)?
}
