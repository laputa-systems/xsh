proc sleeper() [time, error] -> Result[Int] {
  let requested_ms = 200
  let duration = time.millis(requested_ms)
  let started = time.monotonic()?
  time.sleep(duration)
  let elapsed = time.monotonic()? - started
  assert elapsed >= requested_ms * 1000000, f"sleep returned after only {elapsed} ns"
  1
}
print (sleeper()?)
