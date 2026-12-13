use performance.inference_workloads as workloads

# The SHA-256 of the canonical dump of all 52 workloads that the Python
# generator (`dev/performance/inference_workloads.py`, removed at the port)
# produced: a JSON list in generation order of objects with sorted keys, the
# two source maps as objects and the expected output as text, encoded compactly
# without ASCII escaping.
const PYTHON_DUMP_SHA256 = "aea56ad56c55879dbc38caa962a1acba5fb9eeae2d0830b1330e186626e0dd92"

type DumpRow = {
  name: Str,
  family: Str,
  shape: Str,
  size: Int,
  entry: Str,
  annotated_sources: Map[Str],
  reduced_sources: Map[Str],
  expected_units: Int,
  logical_output_shape: Str,
  logical_evidence_shape: Str,
  expected_stdout: Str,
  expected_runtime_bytes: Int,
  frontend_expectation: Str,
}

pure semantic_stdout(case: workloads.InferenceWorkload) -> Str {
  match case.family {
    "alias-chain" => "42\n"
    "recursive-effect-component" => "42\n"
    "records" => "7\n"
    "dependency-chain" => f"{case.size}\n"
    "higher-order-composition" => f"{case.size}\n"
    "generic-stream" => f"{case.size}\n{case.size}\n"
    "module-diamond" => f"{2 * case.size}\n"
    "finite-overload-chain" => "1\n"
    else => if case.shape == "shared-default" { "9\n" } else { "7\n" }
  }
}

# The number of lines of `text` that match `pattern`.
proc matching_lines(text: Str, pattern: Str) [error] -> Result[Int, Error] {
  let compiled = regex.compile(pattern)?
  Ok(text.split("\n") |> where { |line| compiled.matches(line) } |> count())
}

# The number of matches of `pattern` in `text`.
proc matches(text: Str, pattern: Str) [error] -> Result[Int, Error] {
  Ok(regex.compile(pattern)?.find(text).len())
}

# The number of nonoverlapping occurrences of `needle` in `text`, as Python's
# `str.count` gives it.
pure occurrences(text: Str, needle: Str) -> Int {
  text.split(needle).len() - 1
}

pure main(sources: Map[Str]) -> Str {
  sources.get("main.xsh") ?? ""
}

test test_generated_sources_equal_the_python_generator {
  let rows = [DumpRow(name: w.name, family: w.family, shape: w.shape, size: w.size, entry: w.entry,
    annotated_sources: w.annotated_sources, reduced_sources: w.reduced_sources, expected_units: w.expected_units,
    logical_output_shape: w.logical_output_shape, logical_evidence_shape: w.logical_evidence_shape,
    expected_stdout: w.expected_stdout as Str, expected_runtime_bytes: workloads.expected_runtime_bytes(w),
    frontend_expectation: w.frontend_expectation) for w in workloads.fixed_inference_workloads()]
  assert bytes.from_text(json.encode(rows)?).sha256().hex() == PYTHON_DUMP_SHA256
}

test test_existing_families_and_named_constructors_retain_every_requested_size {
  let all = workloads.fixed_inference_workloads()
  assert workloads.FAMILIES.len() == 9
  assert workloads.SCALING_SIZES == [64, 128, 256, 512]
  assert all.len() == 52
  for size in workloads.SCALING_SIZES {
    let cases = all |> where .size == size
    assert cases.len() == 13
    assert workloads.sized_workloads(size) == cases
    let families = cases |> map .family
    assert workloads.FAMILIES |> all { |family| family in families }
    assert families |> all { |family| family in workloads.FAMILIES }
    assert (cases |> where .family == "records" |> map .shape) == ["wide", "deep"]
    for family in workloads.FAMILIES {
      let family_cases = cases |> where .family == family
      let expected = if family == "records" { 2 } else if family == "named-generic-constructors" { 4 } else { 1 }
      assert family_cases.len() == expected, family
      assert family_cases |> all { .expected_units == size }
    }
  }
}

test test_logical_outputs_and_runtime_byte_counts_are_semantic {
  let all = workloads.fixed_inference_workloads()
  for case in all {
    let output = semantic_stdout(case)
    assert case.expected_stdout == bytes.from_text(output), case.name
    assert workloads.expected_runtime_bytes(case) == output.byte_len()
    assert case.logical_output_shape != "" and case.logical_evidence_shape != ""
  }

  let generic = (all |> where .family == "generic-stream")[0]
  assert "List[Int]" in generic.logical_output_shape
  assert "7 and 9" in generic.logical_output_shape
  assert "List[Str]" not in generic.logical_output_shape
}

test test_each_annotation_pair_retains_the_same_entry_and_output_operations {
  for case in workloads.fixed_inference_workloads() {
    assert case.entry in case.annotated_sources.keys() and case.entry in case.reduced_sources.keys()
    assert case.annotated_sources.keys() == case.reduced_sources.keys()
    assert case.annotated_sources != case.reduced_sources
    let annotated = main(case.annotated_sources).split("\n") |> where .starts_with("print ")
    let reduced = main(case.reduced_sources).split("\n") |> where .starts_with("print ")
    assert annotated == reduced, case.name
    var expected = "unprobed"
    if case.family == "records" and case.shape == "deep" {
      expected = if case.size == 512 { "expected-type-depth-rejection" } else { "boundary-pending" }
    }

    assert case.frontend_expectation == expected, case.name
  }
}

test test_alias_and_dependency_unit_counts_match_the_fixed_inputs {
  for case in workloads.fixed_inference_workloads() {
    for sources in [case.annotated_sources, case.reduced_sources] {
      if case.family == "alias-chain" {
        assert matching_lines(main(sources), r"^let alias_[0-9]+ =")? == case.size
      }

      if case.family == "dependency-chain" {
        assert matching_lines(main(sources), r"^pure step_[0-9]+\(")? == case.size
      }
    }
  }
}

# The nesting depth of `source`'s braces never goes below zero, ends at zero
# and stays at most two.
pure shallow(source: Str) -> Bool {
  var depth = 0
  var deepest = 0
  for line in source.split("\n") {
    depth += occurrences(line, "{") - occurrences(line, "}")
    deepest = if depth > deepest { depth } else { deepest }
    return false when depth < 0
  }

  depth == 0 and deepest <= 2
}

test test_record_shapes_retain_wide_and_depth_inputs {
  for case in workloads.fixed_inference_workloads() |> where .family == "records" {
    let annotated = main(case.annotated_sources)
    let reduced = main(case.reduced_sources)
    if case.shape == "wide" {
      assert matches(annotated, r"field_[0-9]+: Int")? == case.size
      assert matches(reduced, r"field_[0-9]+: [0-9]+")? == case.size
      assert "value.field_0" in annotated and "value.field_0" in reduced
      assert "field projection" in case.logical_output_shape
    } else {
      assert matching_lines(annotated, r"^type Deep_[0-9]+ =")? == case.size + 1
      for source in [annotated, reduced] {
        assert matching_lines(source, r"^pure make_[0-9]+\(")? == case.size + 1
        assert matching_lines(source, r"^pure project_[0-9]+\(")? == case.size + 1
        assert shallow(source), case.name
        assert matches(source, r"\.next{2,}")? == 0
        assert f"project_{case.size}(make_{case.size}(7))" in source
      }

      assert "leaf projection" in case.logical_output_shape
    }
  }
}

test test_higher_order_stream_effect_and_overload_sources_retain_operations {
  for case in workloads.fixed_inference_workloads() {
    let annotated = main(case.annotated_sources)
    let reduced = main(case.reduced_sources)
    match case.family {
      "higher-order-composition" => {
        for source in [annotated, reduced] {
          assert occurrences(source, "pure compose_") == case.size
          assert occurrences(source, "callback(") == case.size
        }
      }
      "generic-stream" => {
        for source in [annotated, reduced] {
          assert "yield value" in source
          assert f"repeated(7, {case.size})" in source and f"repeated(9, {case.size})" in source
          assert "repeated(\"x\"" not in source
        }

        assert "(value: Int, count: Int) -> Stream[Int]" in annotated
        assert "value: Int" not in reduced
        let normalized = annotated.replace("(value: Int, count: Int) -> Stream[Int]", with: "(value, count)").replace(": List[Int]", with: "")
        assert normalized == reduced
      }
      "recursive-effect-component" => {
        for source in [annotated, reduced] {
          assert occurrences(source, "proc effect_step_") == case.size
          assert occurrences(source, "time.now()") == 1
          assert "effect_step_0(value - 1)" in source
          assert f"= effect_step_0({case.size})?\n" in source
        }
      }
      "finite-overload-chain" => {
        assert occurrences(annotated, "|> map(identity)") == case.size
        assert occurrences(reduced, "|> map(identity)") == case.size
      }
      else => {}
    }
  }
}

test test_named_constructors_keep_independent_binders_and_observable_values {
  for case in workloads.fixed_inference_workloads() |> where .family == "named-generic-constructors" {
    let constructor = match case.shape {
      "independent" => "Box(value: value_"
      "shared-default" => "Box(value:)"
      "ground-carrier" => "Branded(payload:"
      else => "Phantom(value:"
    }
    for source in [main(case.annotated_sources), main(case.reduced_sources)] {
      assert occurrences(source, constructor) == case.size, case.name
      match case.shape {
        "independent" => {
          let signature = (source.split("\n") |> where .starts_with("pure build("))[0]
          assert matches(signature, r"value_[0-9]+")? == case.size
          assert matching_lines(source, r"^assert result.box_[0-9]+\.value ==")? == case.size
          assert "== \"kept\"" in source
        }
        "shared-default" => {
          assert occurrences(source, ".items.len() == 0") == case.size
          assert occurrences(source, ".extra == 9") == case.size
        }
        "ground-carrier" => {
          assert occurrences(source, "tag: closed_brand()") == case.size
          assert occurrences(source, ".tag.value == 7") == case.size
        }
        else => {
          assert occurrences(source, ": Phantom[Int] =") == case.size
          assert matches(source, r"assert item_[0-9]+\.value ==")? == case.size
        }
      }
    }
  }
}

test test_module_diamonds_are_sourcefile_maps_with_shared_imports {
  for case in workloads.fixed_inference_workloads() |> where .family == "module-diamond" {
    for sources in [case.annotated_sources, case.reduced_sources] {
      assert sources.len() == 2 * case.size + 2
      let identity = sources.get("identity.xsh")?
      assert identity.starts_with("##! ") and "\n## " in identity
      let branches = sources.keys() |> where .starts_with("diamond_")
      assert branches.len() == 2 * case.size
      for name in branches {
        let branch = sources.get(name)?
        assert "##! " in branch and "use identity as shared" in branch and "\n## " in branch
      }

      let text = main(sources)
      let totals = text.split("\n") |> where .starts_with("let total_")
      assert totals.len() == case.size
      assert occurrences(text, ".value") == 2 * case.size
      assert occurrences(text, " + ") == 2 * case.size - 1
      assert totals |> all { |line| occurrences(line, " + ") <= 2 }
    }

    assert main(case.annotated_sources).replace("let answer: Int = ", with: "let answer = ") == main(case.reduced_sources)
    assert case.annotated_sources.keys() == case.reduced_sources.keys()
  }
}
