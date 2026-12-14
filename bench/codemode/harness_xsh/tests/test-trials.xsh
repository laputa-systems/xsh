use bench.codemode.harness_xsh.config
use bench.codemode.harness_xsh.luna
use bench.codemode.harness_xsh.model
use bench.codemode.harness_xsh.plan
use bench.codemode.harness_xsh.prompts
use bench.codemode.harness_xsh.pyjson
use bench.codemode.harness_xsh.tasks
use bench.codemode.harness_xsh.trial

const DEV_TASKS = ["dev-audit-errors", "dev-config-set", "dev-config-sync", "dev-file-inventory", "dev-restock", "dev-run-jobs"]

pure reply(output: Int?, wall: Float, stop: Str?, error: Str?, interrupted: Bool, model_id: Str?, level: Str?) -> model.Reply {
  model.Reply(
    text: "x", usage: model.Usage(input: null, output:, cache_read: null, cache_write: null, reasoning: null, total: null, cost_estimate: null, cost_from_provider: null),
    stop_reason: stop, error:, provider_interruption: interrupted, model: model_id, provider: "openai", thinking_level: level,
    duration_ms: null, wall_seconds: wall, exit: 0, content_kinds: ["text"], events: 1,
  )
}

pure status(found: model.Reply, source: model.Source, synthetic: Bool) -> Str {
  f"{model.luna_attestation(found, source, synthetic).status}"
}

test the_dev_schedule_is_the_shuffle_python_draws {
  let conditions: List[prompts.ConditionName] = [.XshLuna, .Ts]
  let cells = plan.schedule(DEV_TASKS, conditions, 1, 20261211)?
  assert (cells |> map .cell) == ["dev-run-jobs/ts/0","dev-audit-errors/xsh-luna/0","dev-run-jobs/xsh-luna/0","dev-restock/ts/0","dev-file-inventory/xsh-luna/0","dev-config-set/ts/0","dev-config-sync/ts/0","dev-restock/xsh-luna/0","dev-config-sync/xsh-luna/0","dev-audit-errors/ts/0","dev-config-set/xsh-luna/0","dev-file-inventory/ts/0"]
  assert (cells |> map .order) == [index for index in range(12)]
}

test the_preregistered_schedule_alternates_the_first_arm {
  let cells = plan.alternating_schedule(["b", "a"], .XshLuna5, 2)
  assert (cells |> map .cell) == ["a/xsh-luna5/0", "a/ts/0", "b/ts/0", "b/xsh-luna5/0", "a/ts/1", "a/xsh-luna5/1", "b/xsh-luna5/1", "b/ts/1"]
  assert (cells |> map .order) == [index for index in range(8)]
}

pure guide(found: Result[prompts.ConditionName, Error]) -> Str {
  if let Ok(name) = found { f"{name}" } else { "refused" }
}

test only_explore_may_choose_a_guide_and_preregistration_fixes_it {
  assert guide(plan.plan_xsh(.Explore, .XshLuna5, null)) == "xsh-luna5"
  assert guide(plan.plan_xsh(.Dev, .XshLuna, null)) == "xsh-luna"
  assert guide(plan.plan_xsh(.Dev, .XshLuna3, null)) == "refused"
  let registration = plan.Registration(
    aids: {xsh: plan.Aid(file: "contexts/luna-5.md", sha256: "a"), ts: plan.Aid(file: "contexts/typescript-sx.md", sha256: "b")},
    tasks: {split: .Pre2, native: 1, shared_capability: 1}, design: {samples_per_arm: 3}, digest: "d",
  )
  assert guide(plan.plan_xsh(.Pre2, .XshLuna, registration)) == "xsh-luna5"
  assert guide(plan.plan_xsh(.Pre2, .XshLuna5, registration)) == "xsh-luna5"
  assert guide(plan.plan_xsh(.Pre2, .XshLuna2, registration)) == "refused"
}

test plans_are_laid_out_as_python_indents_them {
  let compact = "{\"a\": [], \"b\": {}, \"c\": [1, {\"d\": \"é😀\u{2028}x\"}], \"e\": null, \"f\": true}"
  assert pyjson.indented(compact)? == "{\n  \"a\": [],\n  \"b\": {},\n  \"c\": [\n    1,\n    {\n      \"d\": \"\\u00e9\\ud83d\\ude00\\u2028x\"\n    }\n  ],\n  \"e\": null,\n  \"f\": true\n}"
  let members = [pyjson.Member(key: "z", value: "1"), pyjson.Member(key: "a", value: "\"q\\\",:{}[\"")]
  assert pyjson.indented(pyjson.object(members)?)? == "{\n  \"z\": 1,\n  \"a\": \"q\\\",:{}[\"\n}"
}

test extraction_prefers_the_arm_tag_then_any_fence_then_the_reply {
  let mixed = "x\n\x60\x60\x60ts\nlet a\n\x60\x60\x60\n\x60\x60\x60xsh extra\n  print 1  \n\x60\x60\x60"
  assert prompts.extract(mixed, .Xsh) == prompts.Extracted(code: "print 1", rule: "fence:xsh")
  assert prompts.extract("\x60\x60\x60\nbody\n\x60\x60\x60", .Ts) == prompts.Extracted(code: "body", rule: "first-fence:untagged")
  assert prompts.extract("\x60\x60\x60Python\nb\n\x60\x60\x60", .Xsh) == prompts.Extracted(code: "b", rule: "first-fence:python")
  assert prompts.extract("  plain  ", .Ts) == prompts.Extracted(code: "plain", rule: "whole-reply")
  assert prompts.extract("\x60\x60\x60TypeScript x\nt\n\x60\x60\x60", .Ts) == prompts.Extracted(code: "t", rule: "fence:typescript")
  let inner = "\x60\x60\x60xsh\nconst F = \"\x60\x60\x60\"\nprint F\n\x60\x60\x60\n"
  assert prompts.extract(inner, .Xsh) == prompts.Extracted(code: "const F = \"\x60\x60\x60\"\nprint F", rule: "fence:xsh")
  assert trial.fenced(.Xsh, "print 1  \n\n") == "\x60\x60\x60xsh\nprint 1\n\x60\x60\x60\n"
}

test attestation_enforces_budgets_before_provider_evidence {
  let live: model.Source = .ProviderResponse
  assert status(reply(10, 1.0, "stop", null, false, "gpt-6-luna", "medium"), live, false) == "attested"
  assert status(reply(8193, 1.0, "stop", null, false, "gpt-6-luna", "medium"), live, false) == "author-budget-error"
  assert status(reply(8192, 1.0, "stop", null, false, "gpt-6-luna", "medium"), live, false) == "attested"
  assert status(reply(10, 180.5, "stop", null, false, "gpt-6-luna", "medium"), live, false) == "author-budget-error"
  assert status(reply(10, 1.0, "timeout", "t", false, "gpt-6-luna", "medium"), live, false) == "author-budget-error"
  assert status(reply(10, 1.0, "stop", "boom", true, "gpt-6-luna", "medium"), live, false) == "provider-unavailable"
  assert status(reply(10, 1.0, "length", "len", false, "gpt-6-luna", "medium"), live, false) == "attested"
  assert status(reply(10, 1.0, "stop", null, false, "gpt-6-luna", "medium"), .Fixture, false) == "attestation-unavailable"
  assert status(reply(null, 1.0, "stop", null, false, "gpt-6-luna", "medium"), .Fixture, true) == "attested"
  assert status(reply(10, 1.0, "stop", null, false, "gpt-5", "medium"), live, false) == "attestation-mismatch"
  assert status(reply(10, 1.0, "stop", null, false, "gpt-6-luna", null), live, false) == "attestation-unavailable"
  assert status(reply(null, 1.0, "stop", null, false, "gpt-6-luna", "medium"), live, false) == "attestation-unavailable"
}

test replies_are_read_from_the_last_assistant_message {
  let events = "{\"type\":\"message_update\",\"x\":1}\nnot json\n{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"thinking\"},{\"type\":\"text\",\"text\":\"a\"},{\"type\":\"text\",\"text\":\"b\"}],\"usage\":{\"input\":5,\"output\":7.9,\"cost\":{\"total\":0.5,\"totalFromProvider\":true}},\"stopReason\":\"stop\",\"model\":\"gpt-6-luna\",\"provider\":\"openai\",\"thinkingLevel\":\"medium\",\"durationMs\":12}}\n"
  let found = model.reply_from(events, "", 0, 2.0)
  assert found.text == "ab"
  assert found.content_kinds == ["thinking", "text", "text"]
  assert found.usage == model.Usage(input: 5, output: 7, cache_read: null, cache_write: null, reasoning: null, total: null, cost_estimate: 0.5, cost_from_provider: true)
  assert found.stop_reason == "stop" and found.model == "gpt-6-luna" and found.provider == "openai" and found.thinking_level == "medium"
  assert found.error == null and !found.provider_interruption and found.events == 2
  assert model.kept_events(events) == "not json\n" + events.split("\n")[2] + "\n"
  let refused = model.reply_from("", "  bad key  ", 1, 2.0)
  assert refused.error == "pi exited 1: bad key" and refused.provider_interruption
  let limited = model.reply_from("{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[],\"stopReason\":\"error\",\"errorMessage\":\"429\"}}", "", 1, 2.0)
  assert limited.error == "the model stopped with error: 429" and limited.provider_interruption
}

test a_run_reads_its_key_once_and_a_locked_vault_blocks_it {
  tempdir scratch {
    let answers = fp"{scratch}/answers"
    answers.write("#!/bin/sh\n[ \"$1 $2\" = \"get CODEX_API_KEY\" ] && echo sk-test\n", mode: 0o755)
    let refuses = fp"{scratch}/refuses"
    refuses.write("#!/bin/sh\nexit 1\n", mode: 0o755)
    let waits = fp"{scratch}/waits"
    waits.write("#!/bin/sh\nexec sleep 30\n", mode: 0o755)
    assert model.vault_key(answers.display(), "CODEX_API_KEY", 10s)? == "sk-test"
    assert model.vault_key(refuses.display(), "CODEX_API_KEY", 10s)? == null
    assert model.vault_key(waits.display(), "CODEX_API_KEY", 200ms)? == null
  }?
}

test pi_takes_the_run_key_from_its_environment_and_no_auth_profile {
  tempdir scratch {
    let pi = fp"{scratch}/pi"
    pi.write("#!/bin/sh\nprintf '{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"%s\"}],\"stopReason\":\"stop\"}}\\n' \"$OPENAI_API_KEY\"\n", mode: 0o755)
    let agent = model.luna_agent_dir(fp"{scratch}/agent")?
    let authored = model.ask_luna(pi, "prompt", fp"{scratch}/room", fp"{scratch}/events.jsonl", agent, "sk-test")?
    assert authored.reply.text == "sk-test" and authored.reply.error == null
    fp"{agent}/auth.json".write("{}")
    assert model.luna_agent_dir(agent) is Ok(_)
    fp"{agent}/auth.json".write("{\"openai\":{\"type\":\"api_key\",\"key\":\"!vault get CODEX_API_KEY\"}}")
    assert model.luna_agent_dir(agent) is Err(_)
  }?
}

test every_xsh_guide_but_the_baseline_is_authored {
  assert prompts.authored_guides() == ["candidate.md", "revised.md", "selected.md", "luna.md", "luna-2.md", "luna-3.md", "luna-4.md", "luna-5.md", "luna-6.md", "luna-7.md", "luna-8.md", "luna-9.md"]
  assert prompts.explore_xsh(.XshLuna6)
  assert !prompts.explore_xsh(.XshSelected)
}
