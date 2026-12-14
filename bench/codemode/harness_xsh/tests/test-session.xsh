use bench.codemode.harness_xsh.model
use bench.codemode.harness_xsh.session

pure letters(letter: Str, count: Int) -> Str {
  [letter for _ in range(count)].join("")
}

pure encoded(action: session.Action) -> Result[Str, Error] {
  json.encode(session.arguments_of(action))
}

test a_reply_holds_its_actions_in_order_and_unknown_blocks_are_ignored { |_|
  let reply = """
    Plan first.
    ```api
    language:core  api:fs.walk
    search:retry
    ```
    ```xsh file=helper.xsh
    let a = 1
    ```
    ```xsh
    print 1
    ```
    ```text
    not an action
    ```
    ```check
    ```
    ```run
    --flag
    
    value
    ```
    
    """
  let actions = session.parse_actions(reply)
  let tools = actions |> map(session.tool_of)
  assert tools == ["api", "edit", "edit", "check", "run"]
  assert encoded(actions[0])? == "{\"query\":[\"language:core\",\"api:fs.walk\",\"search:retry\"]}"
  assert encoded(actions[1])? == "{\"content\":\"let a = 1\\n\",\"path\":\"helper.xsh\"}"
  assert encoded(actions[2])? == "{\"content\":\"print 1\\n\",\"path\":\"main.xsh\"}"
  assert encoded(actions[3])? == "{}"
  assert encoded(actions[4])? == "{\"args\":[\"--flag\",\"value\"]}"
  assert session.parse_actions("DONE").is_empty()
  assert session.parse_actions("tool_call(check)").is_empty()
}

test an_unclosed_block_is_not_an_action { |_|
  assert session.parse_actions("\x60\x60\x60xsh file=main.xsh\nprint 1\n").is_empty()
}

test each_turn_prompt_repeats_the_replies_and_their_results { |_|
  let turns = [session.Exchange(reply: "  one\n", results: "### api\nfacts"), session.Exchange(reply: "two", results: "No action")]
  let text = session.turn_prompt("task text\n\n", turns)
  assert text == "task text\n\n## Your reply 1\n\none\n\n## Results of reply 1\n\n### api\nfacts\n\n## Your reply 2\n\ntwo\n\n## Results of reply 2\n\nNo action\n\nReply with your next actions, or DONE.\n"
  assert session.turn_prompt("task", []) == "task\n\nReply with your next actions, or DONE.\n"
}

test an_edit_may_only_name_an_xsh_file_directly_in_the_workspace { |_|
  assert session.edit_target("main.xsh").name == "main.xsh"
  assert session.edit_target("./lib.xsh").name == "lib.xsh" and session.edit_target("./lib.xsh").display == "lib.xsh"
  assert session.edit_target("a/../main.xsh").name == "main.xsh" and session.edit_target("a/../main.xsh").display == "a/../main.xsh"
  assert session.edit_target("sub/main.xsh").name == null
  assert session.edit_target("../main.xsh").name == null
  assert session.edit_target("/etc/main.xsh").name == null and session.edit_target("/etc/main.xsh").display == "/etc/main.xsh"
  assert session.edit_target("").name == null
}

test usage_is_summed_per_field_with_the_unreported_counted { |_|
  let known = model.Usage(input: 10, output: 5, cache_read: 2, cache_write: 0, reasoning: 1, total: 15, cost_estimate: 0.5, cost_from_provider: false)
  let partial = model.Usage(input: 7, output: null, cache_read: null, cache_write: 1, reasoning: null, total: null, cost_estimate: null, cost_from_provider: null)
  let base = model.Reply(
    text: "", usage: known, stop_reason: "stop", error: null, provider_interruption: false, model: null, provider: null,
    thinking_level: "medium", duration_ms: null, wall_seconds: 1.0, exit: 0, content_kinds: ["text"], events: 1,
  )
  var second = base
  second.usage = partial
  second.thinking_level = "high"
  var third = base
  third.usage = known
  third.thinking_level = null
  let totals = session.usage_totals([base, second, third])
  assert totals.input == 27 and totals.output == 10 and totals.cache_read == 4 and totals.cache_write == 1
  assert totals.reasoning == 2 and totals.total == 30
  assert totals.unknown.output == 1 and totals.unknown.cache_read == 1 and totals.unknown.input == 0
  assert totals.cost_estimate == 1.0 and !totals.cost_from_provider
  assert totals.thinking_levels == ["high", "medium"]
}

test a_tool_result_is_clipped_at_twelve_thousand_characters { |_|
  let short = letters("x", 12000)
  assert session.clip(short) == short
  let long = letters("y", 12001)
  assert session.clip(long) == letters("y", 12000) + "\n[output truncated]"
}
