test test_yaml_compose_documents_and_styles {
  assert yaml.compose("")? == []
  let docs = yaml.compose("%YAML 1.2\n--- [true, '01', \"a\\nb\"]\n---\n- |-\n  hi\n- >-\n  one\n  two\n")?
  assert docs.len() == 2
  let flow = docs[0]
  assert flow[0].kind == "sequence"
  assert flow[0].style == "flow"
  assert flow[0].items == [1, 2, 3]
  assert flow[0].line == 2 and flow[0].column == 5
  assert flow[0].end_line == 2 and flow[0].end_column == 25
  assert flow[1].kind == "scalar" and flow[1].style == "plain"
  assert flow[1].text == "true"
  assert flow[2].style == "single" and flow[2].text == "01"
  assert flow[3].style == "double" and flow[3].text == "a\nb"
  let block = docs[1]
  assert block[0].style == "block"
  assert block[1].style == "literal" and block[1].text == "hi"
  assert block[1].line == 4 and block[1].column == 3
  assert block[1].end_line == 6 and block[1].end_column == 1
  assert block[2].style == "folded" and block[2].text == "one two"
  assert block[2].line == 6 and block[2].column == 3
}

test test_yaml_compose_ordered_pairs_and_characters {
  let docs = yaml.compose("é: {run: x, run: y}\n? [a, b]\n: |\n  hi\n")?
  let nodes = docs[0]
  let root = nodes[0]
  assert root.kind == "mapping" and root.style == "block"
  assert root.line == 1 and root.column == 1 and root.end_line == 5 and root.end_column == 1
  assert root.entries.len() == 2
  let key = nodes[root.entries[0].key]
  assert key.text == "é" and key.column == 1 and key.end_column == 2
  let mapping = nodes[root.entries[0].value]
  assert mapping.style == "flow" and mapping.column == 4 and mapping.end_column == 20
  assert [nodes[pair.key].text for pair in mapping.entries] == ["run", "run"]
  assert [nodes[pair.value].text for pair in mapping.entries] == ["x", "y"]
  assert nodes[root.entries[1].key].kind == "sequence"
  let script = nodes[root.entries[1].value]
  assert script.line == 3 and script.column == 3
}

test test_yaml_compose_alias_identity_and_merge {
  let docs = yaml.compose("base: &a {x: 1}\ncopy: *a\napp: {<<: *a}\n")?
  let nodes = docs[0]
  let pairs = nodes[0].entries
  assert pairs[0].value == pairs[1].value
  let merge = nodes[pairs[2].value].entries[0]
  assert nodes[merge.key].text == "<<"
  assert merge.value == pairs[0].value
  assert nodes[merge.value].line == 1 and nodes[merge.value].column == 7
  let scalars = yaml.compose("[&x 'hi', *x, 'hi']")?
  assert scalars[0][0].items == [1, 1, 2]
  assert scalars[0][1].column == 5 and scalars[0][1].end_column == 9
  test.error_kind(yaml.compose("&loop [*loop]"), "CodecError.Syntax")
  let large = "[&a [1, 2]" + [", *a" for _ in range(2501)].join("") + "]"
  test.error_kind(yaml.compose(large), "CodecError.Limit")
  let document = "--- [&a x" + [", *a" for _ in range(5000)].join("") + "]\n"
  let repeated = yaml.compose(document + document)?
  assert repeated.len() == 2
  test.error_kind(yaml.compose(document + document + "--- [&a x, *a]"), "CodecError.Limit")
}

test test_yaml_compose_problem_marks {
  test.error_kind(yaml.compose("%YAML 1.1\n--- yes"), "CodecError.Syntax")
  if let Err(.Syntax {line, column, message, ..}) = yaml.compose("--- &a x\n---\né: *a") {
    assert line == 3 and column == 4
    assert "undefined alias" in message
  } else {
    return test.fail("expected undefined alias")
  }
  if let Err(.Syntax {line, column, message, ..}) = yaml.compose("ok: 1\né: ]") {
    assert line == 2 and column == 4
    assert "unexpected end of flow collection" in message
  } else {
    return test.fail("expected syntax error")
  }
}

test test_yaml_source_preserves_occurrences {
  let row = "é: {run: &build !local {shell: bash}, other: *build}"
  let nodes = yaml.source(row)?[0]
  let defaults = nodes[nodes[0].entries[0].value]
  let definition = defaults.entries[0].value
  let settings = nodes[definition]
  let other = nodes[defaults.entries[1].value]
  assert settings.anchor == "build" and settings.tag == "!local" and settings.target == null
  assert row[settings.column - 1..settings.end_column - 1] == "&build !local {shell: bash}"
  assert other.kind == "alias" and other.text == "build" and other.target == definition
  assert other.anchor == null and other.tag == null
  assert row[other.column - 1..other.end_column - 1] == "*build"
  let items = yaml.source("[&x !!str 'true', *x, &x [a], *x]")?[0]
  assert items[0].items == [1, 2, 3, 5]
  assert items[1].tag == "tag:yaml.org,2002:str" and items[1].text == "true"
  assert items[2].target == 1 and items[5].target == 3
  assert items[3].items == [4]
}

test test_yaml_source_checks_aliases {
  test.error_kind(yaml.source("&loop [*loop]"), "CodecError.Syntax")
  test.error_kind(yaml.source("--- &a x\n--- *a"), "CodecError.Syntax")
  let large = "[&a [1, 2]" + [", *a" for _ in range(2501)].join("") + "]"
  test.error_kind(yaml.source(large), "CodecError.Limit")
}
