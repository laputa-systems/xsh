use bench.codemode.harness_xsh.omlx
use bench.codemode.harness_xsh.model

const RAW = "{\"model\":\"example\",\"choices\":[{\"message\":{\"role\":\"assistant\",\"content\":\"print 1\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":17,\"prompt_tokens_details\":{\"cached_tokens\":6},\"completion_tokens\":10,\"completion_tokens_details\":{\"reasoning_tokens\":4}}}"

test loopback_usage_counts_cache_only_once {
  let parsed = omlx.parse_reply(RAW, 1.0)?
  assert parsed.text == "print 1"
  assert parsed.usage.input == 11
  assert parsed.usage.cache_read == 6
  assert parsed.usage.output == 10
  assert parsed.usage.reasoning == 4
  assert parsed.usage.total == 27
  assert parsed.thinking_level == null
  let wanted = model.Route(provider: "omlx", model: "example", reasoning: "low")
  assert model.attest_reply(wanted, null, parsed, .Loopback, .Loopback, false).status == .Attested
  let drift = omlx.parse_reply(RAW.replace("example", with: "other"), 1.0)?
  assert model.attest_reply(wanted, null, drift, .Loopback, .Loopback, false).status == .AttestationMismatch
}

test loopback_rejects_bad_usage_and_marks_tools {
  assert omlx.parse_reply(RAW.replace("completion_tokens", with: "unknown"), 1.0) is Err(_)
  assert omlx.parse_reply(RAW.replace("17", with: "1"), 1.0) is Err(_)
  assert omlx.parse_reply(RAW.replace(":4", with: ":11"), 1.0) is Err(_)
  let parsed = omlx.parse_reply(RAW.replace("content", with: "tool_calls\":[{}],\"content"), 1.0)?
  assert parsed.content_kinds == ["tool"]
}
