use bench.codemode.harness_xsh.model

const REPLY_STOP = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"OK\"}],\"usage\":{\"input\":5,\"output\":1,\"cacheRead\":0,\"cacheWrite\":0,\"totalTokens\":6},\"stopReason\":\"stop\",\"model\":\"m\",\"provider\":\"p\"}}"
const REPLY_LIMIT = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[],\"usage\":{\"input\":1,\"output\":0,\"cacheRead\":0,\"cacheWrite\":0,\"totalTokens\":1},\"stopReason\":\"error\",\"errorMessage\":\"Rate limit exceeded\",\"model\":\"m\",\"provider\":\"p\"}}"

proc fake_pi(directory: Path, event: Str) [fs, error] -> Result[Path, Error] {
  let pi = fp"{directory}/pi"
  pi.write("#!/bin/sh\ncat > /dev/null\nprintf '%s\\n' '" + event + "'\n", mode: 0o755)
  Ok(pi)
}

test an_error_reads_as_a_provider_outage_only_when_it_names_one { |_|
  assert model.looks_like_provider("HTTP 429: Rate limit exceeded")
  assert model.looks_like_provider("fetch failed: ECONNRESET")
  assert model.looks_like_provider("Insufficient balance on the free tier")
  assert !model.looks_like_provider("the model stopped with error: kaput")
  assert !model.looks_like_provider("")
}

test a_pilot_call_asks_in_the_trial_directory_and_reads_the_reply { |_|
  let reply = tempdir scratch {
    let pi = fake_pi(scratch, REPLY_STOP)?
    let state = fp"{scratch}/backoff.json"
    let shared = model.new_backoff(state, 60)?
    let asked = model.ask_pilot_with_backoff(pi, "Reply with OK.", fp"{scratch}/room", fp"{scratch}/room/events.jsonl", shared)?
    assert fp"{scratch}/room/events.jsonl".exists()?
    asked
  }
  let asked = reply?
  assert asked.reply.text == "OK" and asked.reply.error == null and asked.interruptions.is_empty()
  assert asked.reply.usage.input == 5 and asked.reply.model == "m"
}

test a_provider_outage_past_the_backoff_budget_stops_the_call { |_|
  let stopped = tempdir scratch {
    let pi = fake_pi(scratch, REPLY_LIMIT)?
    let shared = model.new_backoff(fp"{scratch}/backoff.json", 0)?
    let asking = model.ask_pilot_with_backoff(pi, "go", fp"{scratch}/room", fp"{scratch}/room/events.jsonl", shared)
    match asking {
      Ok(_) => ""
      Err(failure is model.AuthorError) => failure.message
      Err(failure) => {
        return Err(failure)
      }
    }
  }
  let message = stopped?
  assert "stayed unavailable" in message and "rate limit" in message.lower()
}

type Delay = {delay_s: Int}

proc record_wait(shared: model.Backoff) [fs, time, error] {
  let turns = fp"{shared.state}.wait"
  let before = if turns.exists() { turns.read_text()? } else { "" }
  turns.write(before + "turn\n")
}

test a_third_unexplained_interruption_returns_the_last_reply_without_another_backoff { |_|
  let result = tempdir scratch {
    let pi = fake_pi(scratch, REPLY_LIMIT.replace("Rate limit exceeded", with: "kaput"))?
    let shared = model.new_backoff(fp"{scratch}/backoff.json", 180)?
    let asked = model.pilot_waiting(pi, "go", fp"{scratch}/room", fp"{scratch}/room/events.jsonl", shared, record_wait)?
    assert fp"{shared.state}.wait".read_text()? == "turn\nturn\nturn\n"
    let log = json.decode(model.backoff_log(shared)?)?.require(List[Delay])?
    assert (log |> map .delay_s) == [60, 120]
    asked
  }
  let asked = result?
  assert asked.reply.provider_interruption and asked.reply.error == "the model stopped with error: kaput"
  assert asked.interruptions.len() == 3 and (asked.interruptions |> all { |entry| entry.error == asked.reply.error })
  assert asked.interruptions[-1].usage.input == 1
}
