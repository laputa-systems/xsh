type State = {queue: List[Int], limit: Int, dropped: Int, next: Int}

pure sampled(state: State) -> State {
  let full = state.queue.len() == state.limit
  let kept = if full { state.queue |> drop(1) } else { state.queue }
  {...state, queue: kept + [state.next], dropped: state.dropped + (if full { 1 } else { 0 }), next: state.next + 1}
}

proc now_ms() [time, error] -> Result[Int, Error] { Ok(time.boottime()? / 1000000) }

unix.signal_setup(["TERM", "INT"])?
var state = State(queue: [], limit: 2, dropped: 0, next: 1)
var sample_at = 0
while unix.take_signals()?.is_empty() {
  if now_ms()? >= sample_at {
    state = sampled(state)
    sample_at = now_ms()? + 5
    # Stands in for the service manager.
    if state.next == 4 { process.kill(process.current_pid()?, "TERM")? }
  }
  let idle = sample_at - now_ms()?
  if idle > 0 { let _ = unix.poll_fds([], timeout: time.millis(idle))? }
}
print f"stopped with {state.queue.len()} queued and {state.dropped} dropped"
