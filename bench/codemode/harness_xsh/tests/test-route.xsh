use bench.codemode.harness_xsh.config
use bench.codemode.harness_xsh.luna
use bench.codemode.harness_xsh.model
use bench.codemode.harness_xsh.plan
use bench.codemode.harness_xsh.prompts

proc recorded(test_file: Path) -> Result[Str, Error] {
  fp"{test_file.parent()}/muse-reply.jsonl".read_text()
}

pure status(route: config.AuthorRoute, found: model.Reply) -> Str {
  f"{model.attestation(route, found, .ProviderResponse, false).status}"
}

test a_recorded_muse_run_reads_as_an_attested_reply { |ctx|
  let found = model.muse_reply_from(recorded(ctx.file)?, "", 0, 2.5)
  assert found.text == "\x60\x60\x60sh\necho hello\n\x60\x60\x60"
  assert found.usage == model.Usage(input: 12545, output: 154, cache_read: 0, cache_write: 0, reasoning: 138, total: 12699, cost_estimate: null, cost_from_provider: null)
  assert found.stop_reason == "stop" and found.error == null and !found.provider_interruption
  assert found.model == "muse-ember-1.1" and found.provider == "meta" and found.thinking_level == null
  assert found.content_kinds == ["thinking", "text"] and found.events == 7 and found.wall_seconds == 2.5
  assert status(.MuseEmber, found) == "attested"
  assert status(.Luna, found) == "attestation-mismatch"
}

pure with_output(found: model.Reply, output: Int) -> model.Reply {
  {...found, usage.output: output}
}

test each_route_holds_a_reply_to_its_own_output_limit { |ctx|
  let found = model.muse_reply_from(recorded(ctx.file)?, "", 0, 2.5)
  assert status(.MuseEmber, with_output(found, 8193)) == "attested"
  assert status(.MuseEmber, with_output(found, 32768)) == "attested"
  assert status(.MuseEmber, with_output(found, 32769)) == "author-budget-error"
  assert status(.Luna, with_output(found, 8193)) == "author-budget-error"
}

test muse_attestation_refuses_another_or_a_missing_model { |ctx|
  let text = recorded(ctx.file)?
  let other = model.muse_reply_from(text.replace("muse-ember-1.1", with: "muse-spark-1.3"), "", 0, 1.0)
  assert other.model == "muse-spark-1.3" and status(.MuseEmber, other) == "attestation-mismatch"
  let served = model.muse_reply_from(text.replace("\"model\":\"muse-ember-1.1\",\"provider\"", with: "\"model\":\"muse-spark-1.3\",\"provider\""), "", 0, 1.0)
  assert served.model == "muse-spark-1.3,muse-ember-1.1" and status(.MuseEmber, served) == "attestation-mismatch"
  let unnamed = model.muse_reply_from(text.replace("\"model\":\"muse-ember-1.1\"", with: "\"name\":\"x\""), "", 0, 1.0)
  assert unnamed.model == null and status(.MuseEmber, unnamed) == "attestation-unavailable"
  var effort = model.muse_reply_from(text, "", 0, 1.0)
  effort.thinking_level = "medium"
  assert status(.MuseEmber, effort) == "attestation-mismatch"
  let slow = model.muse_reply_from(text, "", 0, 180.5)
  assert status(.MuseEmber, slow) == "author-budget-error"
}

test a_muse_tool_call_or_failure_is_not_a_reply { |ctx|
  let text = recorded(ctx.file)?
  let tooled = model.muse_reply_from(text + "{\"payload_type\":\"tool.call.started\",\"payload\":{}}\n", "", 0, 1.0)
  assert tooled.content_kinds == ["thinking", "tool.call.started", "text"]
  let task = "{\"payload_type\":\"task.lifecycle.proposed\",\"payload\":{\"event\":{\"task_kind\":\"shell.exec\"}}}\n"
  assert "shell.exec" in model.muse_reply_from(text + task, "", 0, 1.0).content_kinds
  let failed = "{\"payload_type\":\"run.terminal.failed\",\"payload\":{\"terminal\":\"failed\",\"text\":\"\",\"reason\":\"model gone\"}}\n"
  let refused = model.muse_reply_from(failed, "", 1, 1.0)
  assert refused.error == "muse ended failed: model gone" and refused.provider_interruption and refused.stop_reason == "failed"
  assert status(.MuseEmber, refused) == "provider-unavailable"
  let silent = model.muse_reply_from("", "  no login  ", 1, 1.0)
  assert silent.error == "muse exited 1: no login" and status(.MuseEmber, silent) == "provider-unavailable"
}

test a_muse_model_access_failure_backs_off_as_provider_unavailable { |ctx|
  let text = fp"{ctx.file.parent()}/muse-unavailable.jsonl".read_text()?
  let stderr = "run ended with Failed: model \x60muse-ember-1.1\x60 does not exist or you lack access"
  let found = model.muse_reply_from(text, stderr, 1, 1.5)
  assert found.stop_reason == "failed" and found.provider_interruption and found.text == ""
  assert "does not exist or you lack access" in (found.error ?? "")
  assert status(.MuseEmber, found) == "provider-unavailable"
}

test a_backoff_past_its_budget_fails_and_releases_its_lock {
  tempdir scratch {
    let shared = model.new_backoff(fp"{scratch}/backoff.json", 60)?
    assert model.interrupted(shared, "gone")? == 60
    assert model.interrupted(shared, "gone") is Err(_)
    model.succeeded(shared)
    assert model.interrupted(shared, "gone") is Err(_)
  }?
}

test the_muse_call_sets_the_system_prompt_and_no_tools {
  let argv = model.muse_argv("muse", p"/room", p"/capture/prompt.md")?
  assert argv[..3] == ["muse", "exec", "--json"]
  assert "empty" in argv and "--disable-shell" in argv and "--no-foreign-personal-context" in argv
  assert "skills.activation.default=\"off\"" in argv
  assert f"run.system_prompt={json.encode(config.SYSTEM_PROMPT)?}" in argv
  assert argv[-2..] == ["--prompt-file", "/capture/prompt.md"]
}

test the_muse_call_sees_the_login_and_no_other_personal_configuration {
  tempdir scratch {
    let user = fp"{scratch}/user"
    user.mkdir()
    for name in ["auth.json", ".auth.json.lock", "AGENTS.md", "settings.json"] {
      fp"{user}/{name}".write(name)
    }
    let muse = fp"{scratch}/muse"
    muse.write(
      "#!/bin/sh\ncd \"$XDG_CONFIG_HOME/muse\" || exit 1\nprintf '{\"payload_type\":\"run.terminal.completed\",\"payload\":{\"terminal\":\"completed\",\"text\":\"%s\"}}\\n' \"$(ls -A | tr '\\n' ' ')$(cat auth.json) $MUSE_NO_AUTO_UPDATE\"\n",
      mode: 0o755,
    )
    let config_home = cd (scratch) { model.muse_config_home(user, p"run")? }?
    assert model.muse_config_home(user, fp"{scratch}/run")? == config_home
    let caller = model.MuseCaller(muse: muse.display(), config_home:)
    let authored = model.ask_muse(caller, "prompt", fp"{scratch}/room", fp"{scratch}/events.jsonl")?
    assert authored.reply.text == ".auth.json.lock auth.json auth.json 1"
    assert model.muse_config_home(fp"{scratch}/absent", fp"{scratch}/other") is Err(_)
    fp"{config_home}/muse/auth.json".remove()
    fp"{config_home}/muse/auth.json".write("{}")
    assert model.muse_config_home(user, config_home) is Err(_)
  }?
}

pure route_text(found: Result[config.AuthorRoute, Error]) -> Str {
  if let Ok(route) = found { f"{route}" } else { "refused" }
}

test only_an_exploratory_plan_takes_the_muse_route {
  let splits: List[plan.Split] = [.Dev, .Pre, .Pre2, .Pre3]
  for split in splits {
    assert route_text(plan.plan_route(split, .MuseEmber)) == "refused"
    assert route_text(plan.plan_route(split, .Luna)) == "luna"
  }
  assert route_text(plan.plan_route(.Explore, .MuseEmber)) == "muse-ember"
}

test a_muse_plan_records_its_route_and_rebuilds_from_it { |ctx|
  let paths = config.paths(ctx.file.parent().parent())?
  let only = ["dev-config-set", "held-log-rotate"]
  let inputs = plan.read_inputs(paths, .Explore, only, 1, 2, .XshLuna, .MuseEmber)?
  let text = plan.luna_plan(inputs, plan.xsh_of(inputs, .XshLuna)?)?
  assert plan.stored_route(text)? == .MuseEmber
  assert json.get(json.decode(text)?, ["requested"])? == json.decode("{\"provider\": \"meta\", \"model\": \"muse-ember-1.1\", \"reasoning\": \"medium\"}")?
  let again = plan.read_inputs(paths, .Explore, only, 1, 2, .XshLuna, plan.stored_route(text)?)?
  assert plan.luna_plan(again, plan.xsh_of(again, .XshLuna)?)? == text
  let luna_inputs = plan.read_inputs(paths, .Explore, only, 1, 2, .XshLuna, .Luna)?
  let luna_text = plan.luna_plan(luna_inputs, plan.xsh_of(luna_inputs, .XshLuna)?)?
  assert plan.stored_route(luna_text)? == .Luna and json.get(json.decode(luna_text)?, ["route"], null) == null
  assert json.get(json.decode(text)?, ["budget", "output_tokens_per_call"])? == json.decode("32768")?
  assert json.get(json.decode(luna_text)?, ["budget", "output_tokens_per_call"])? == json.decode("8192")?
  assert plan.read_inputs(paths, .Pre3, [], 1, 1, .XshLuna, .MuseEmber) is Err(_)
}

test the_report_names_the_muse_route {
  let route = luna.Route(provider: "meta", model: "muse-ember-1.1", reasoning: "medium")
  let item = luna.Item(cell: "t/ts/0", task: "t", condition: "ts", sample: 0)
  let stored = luna.Plan(
    route: .MuseEmber, requested: route, required_evidence: "provider-response", budget: luna.Budget(3),
    contexts: {}, tasks: {t: "d"}, schedule: [item], conditions: ["xsh-luna", "ts"],
  )
  let rendered = luna.render(stored, [luna.Found(item:, record: null)], null, false)?
  assert rendered.text.starts_with("# muse-ember-1.1 medium exploratory report (route muse-ember)\n\nRequested meta \x60muse-ember-1.1\x60 at \x60medium\x60 through muse exec.")
  assert "- t/ts/0: missing\n\n1 cells have no trial record yet: luna-trials has not reached them" in rendered.text
}
