##! The fixed inference workloads: annotated and reduced source maps for nine
##! inference families at 64, 128, 256 and 512 units, 52 cases in all.
##!
##! Each workload names its entry, both source maps, the units it scales, the
##! logical output and evidence shapes, and the exact standard output its program
##! prints. `frontend_cases` and the matrix read them; `inference_measurement`
##! writes their source maps.

## The unit counts every family is generated at.
export const SCALING_SIZES = [64, 128, 256, 512]

## The deepest record nesting the checker accepts; deeper records are expected
## to reach the semantic type-depth rejection.
export const RECORD_DEPTH_LIMIT = 256

## The inference families, in generation order.
export const FAMILIES = ["alias-chain", "dependency-chain", "records", "higher-order-composition",
  "generic-stream", "recursive-effect-component", "module-diamond", "finite-overload-chain",
  "named-generic-constructors"]

# The shapes of the named generic constructor family, in generation order.
const CONSTRUCTOR_SHAPES = ["independent", "shared-default", "ground-carrier", "phantom-context"]

## One generated workload. `annotated_sources` and `reduced_sources` map a
## relative file name to its text; both hold the same names. `expected_stdout`
## is what the entry prints, and `frontend_expectation` is `unprobed`,
## `boundary-pending` or `expected-type-depth-rejection`.
export type InferenceWorkload = {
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
  expected_stdout: Bytes,
  frontend_expectation: Str,
}

## The number of bytes the workload's program prints.
export pure expected_runtime_bytes(workload: InferenceWorkload) -> Int {
  workload.expected_stdout.len()
}

# The output the family's program prints at `size`.
pure expected_output(family: Str, shape: Str, size: Int) -> Str {
  match family {
    "named-generic-constructors" => if shape == "shared-default" { "9\n" } else { "7\n" }
    "alias-chain" | "recursive-effect-component" => "42\n"
    "records" => "7\n"
    "finite-overload-chain" => "1\n"
    "generic-stream" => f"{size}\n{size}\n"
    "module-diamond" => f"{2 * size}\n"
    else => f"{size}\n"
  }
}

# The logical type of the value the program prints.
pure output_shape(family: Str, shape: Str) -> Str {
  match family {
    "named-generic-constructors" => match shape {
      "independent" => "size independently parameterized Box fields"
      "shared-default" => "size Box fields with shared input and checked defaults"
      "ground-carrier" => "size Branded fields carrying a closed Brand"
      else => "Int payload after size context-anchored Phantom constructors"
    }
    "records" => if shape == "wide" { "Int field projection" } else { "Int leaf projection" }
    "generic-stream" => "List[Int] for inputs 7 and 9"
    "module-diamond" => "Int sum"
    "finite-overload-chain" => "List[Int]"
    else => "Int"
  }
}

# The logical evidence the checker builds for the workload.
pure evidence_shape(family: Str, shape: Str) -> Str {
  match family {
    "named-generic-constructors" => match shape {
      "independent" => "size independent generic parameters and size Box constructor instances"
      "shared-default" => "one shared generic parameter and size defaulted Box constructor instances"
      "ground-carrier" => "one generic parameter and size Branded instances with ground return schema carriers"
      else => "one generic payload parameter and size context-anchored Phantom[Int] instances"
    }
    "alias-chain" => "size callable aliases and one Int specialization"
    "dependency-chain" => "size direct function dependencies"
    "records" => if shape == "wide" { "one projection from a size-field record" } else { "one projection through a size-level record shape" }
    "higher-order-composition" => "size applications of one Int callback contract"
    "generic-stream" => "one Int item type at two inputs and size yielded items each"
    "recursive-effect-component" => "one size-function recursive component with a time edge"
    "module-diamond" => "size two-branch diamonds sharing one identity export"
    else => "size selected List[Int] map overloads"
  }
}

pure workload(family: Str, shape: Str, size: Int, annotated: Map[Str], reduced: Map[Str], frontend_expectation = "unprobed") -> InferenceWorkload {
  InferenceWorkload(name: f"{family}-{shape}-{size}", family:, shape:, size:, entry: "main.xsh",
    annotated_sources: annotated, reduced_sources: reduced, expected_units: size,
    logical_output_shape: output_shape(family, shape), logical_evidence_shape: evidence_shape(family, shape),
    expected_stdout: bytes.from_text(expected_output(family, shape, size)), frontend_expectation:)
}

# The text after `annotation` when annotated, or nothing.
pure typed(annotated: Bool, annotation: Str) -> Str {
  if annotated { annotation } else { "" }
}

pure main_source(lines: List[Str]) -> Map[Str] {
  {"main.xsh": lines.join("\n")}
}

pure alias_chain_source(size: Int, annotated: Bool) -> Map[Str] {
  var lines = ["pure identity(value) { value }", ""]
  for index in range(size) {
    lines += [f"let alias_{index} = " + (if index == 0 { "identity" } else { f"alias_{index - 1}" })]
  }

  lines += ["", f"let answer{typed(annotated, ": Int")} = alias_{size - 1}(42)", "print $answer", ""]
  main_source(lines)
}

pure dependency_chain_source(size: Int, annotated: Bool) -> Map[Str] {
  let lines: List[Str] = collect {
    for index in range(size) {
      let body = if index == 0 { "value + 1" } else { f"step_{index - 1}(value) + 1" }
      yield f"pure step_{index}(value{typed(annotated, ": Int")}){typed(annotated, " -> Int")} {{ {body} }}"
    }

    yield @["", f"let answer{typed(annotated, ": Int")} = step_{size - 1}(0)", "print $answer", ""]
  }
  main_source(lines)
}

pure wide_record_source(size: Int, annotated: Bool) -> Map[Str] {
  let fields = [f"field_{index}: Int" for index in range(size)].join(", ")
  let values = [f"field_{index}: " + (if index == 0 { "7" } else { "1" }) for index in range(size)].join(", ")
  let lines: List[Str] = collect {
    if annotated {
      yield @[f"type Wide = {{{fields}}}", "", "pure project(value: Wide) -> Int { value.field_0 }"]
    } else {
      yield "pure project(value) { value.field_0 }"
    }

    yield @["", f"let answer = project({{{values}}})", "print $answer", ""]
  }
  main_source(lines)
}

pure deep_record_source(size: Int, annotated: Bool) -> Map[Str] {
  var lines = ["type Deep_0 = {leaf: Int}"]
  for index in range(1, size + 1) { lines += [f"type Deep_{index} = {{next: Deep_{index - 1}}}"] }
  lines += ["", if annotated { "pure make_0(value: Int) -> Deep_0 { {leaf: value} }" } else { "pure make_0(value) { {leaf: value} }" }]
  for index in range(1, size + 1) {
    if annotated {
      lines += [f"pure make_{index}(value: Int) -> Deep_{index} {{ {{next: make_{index - 1}(value)}} }}"]
    } else {
      lines += [f"pure make_{index}(value) {{ {{next: make_{index - 1}(value)}} }}"]
    }
  }

  lines += ["", if annotated { "pure project_0(value: Deep_0) -> Int { value.leaf }" } else { "pure project_0(value) { value.leaf }" }]
  for index in range(1, size + 1) {
    if annotated {
      lines += [f"pure project_{index}(value: Deep_{index}) -> Int {{ project_{index - 1}(value.next) }}"]
    } else {
      lines += [f"pure project_{index}(value) {{ project_{index - 1}(value.next) }}"]
    }
  }

  lines += ["", f"let answer{typed(annotated, ": Int")} = project_{size}(make_{size}(7))", "print $answer", ""]
  main_source(lines)
}

pure higher_order_source(size: Int, annotated: Bool) -> Map[Str] {
  var lines = []
  if annotated {
    lines += ["type Unary = pure(value: Int) -> Int", "pure increment(value: Int) -> Int { value + 1 }", ""]
  } else {
    lines += ["pure increment(value) { value + 1 }", ""]
  }

  let signature = if annotated { "(callback: Unary, value: Int) -> Int" } else { "(callback, value)" }
  for index in range(size) {
    let body = if index == 0 { "callback(value)" } else { f"callback(compose_{index - 1}(callback, value))" }
    lines += [f"pure compose_{index}{signature} {{ {body} }}"]
  }

  lines += ["", f"let answer{typed(annotated, ": Int")} = compose_{size - 1}(increment, 0)", "print $answer", ""]
  main_source(lines)
}

pure generic_stream_source(size: Int, annotated: Bool) -> Map[Str] {
  let signature = if annotated { "(value: Int, count: Int) -> Stream[Int]" } else { "(value, count)" }
  let list_type = typed(annotated, ": List[Int]")
  main_source([f"stream repeated{signature} {{", "  for _ in range(count) {", "    yield value", "  }", "}", "",
    f"let sevens{list_type} = repeated(7, {size}) |> collect()",
    f"let nines{list_type} = repeated(9, {size}) |> collect()",
    "print $sevens.len()", "print $nines.len()", ""])
}

pure recursive_effect_source(size: Int, annotated: Bool) -> Map[Str] {
  let lines: List[Str] = collect {
    for index in range(size) {
      let recursive_call = f"effect_step_{(index + 1) % size}(value - 1)"
      let body = if index == size - 1 {
        f"if value <= 0 {{ 42 }} else {{ let _ = time.now(); {recursive_call} }}"
      } else {
        f"if value <= 0 {{ 42 }} else {{ {recursive_call} }}"
      }
      yield f"proc effect_step_{index}(value{typed(annotated, ": Int")}){typed(annotated, " [time]")}{typed(annotated, " -> Result[Int]")} {{ {body} }}"
    }

    yield @["", f"let answer{typed(annotated, ": Int")} = effect_step_0({size})?", "print $answer", ""]
  }
  main_source(lines)
}

pure module_diamond_sources(size: Int, annotated: Bool) -> Map[Str] {
  var result: Map[Str] = {"identity.xsh": "##! Shared identity module.\n## Returns its input unchanged.\nexport pure identity(value) { value }\n"}
  var imports = []
  var terms = []
  for index in range(size) {
    for branch in ["left", "right"] {
      let name = f"diamond_{index}_{branch}"
      result[f"{name}.xsh"] = """
        ##! Branch of the shared identity workload.
        use identity as shared
        ## Exposes the value returned by the identity function.
        
        """
        + f"export let value{typed(annotated, ": Int")} = shared.identity(1)\n"
      imports += [f"use {name} as {branch}_{index}"]
      terms += [f"{branch}_{index}.value"]
    }
  }

  var totals = [f"let total_0 = {terms[0]} + {terms[1]}"]
  for index in range(1, size) {
    totals += [f"let total_{index} = total_{index - 1} + {terms[2 * index]} + {terms[2 * index + 1]}"]
  }

  result["main.xsh"] = [@imports, "", @totals, f"let answer{typed(annotated, ": Int")} = total_{size - 1}", "print $answer", ""].join("\n")
  result
}

pure finite_overload_source(size: Int, annotated: Bool) -> Map[Str] {
  let list_type = typed(annotated, ": List[Int]")
  var lines = [if annotated { "pure identity(value: Int) -> Int { value }" } else { "pure identity(value) { value }" }, f"let items_0{list_type} = [1]"]
  for index in range(1, size + 1) { lines += [f"let items_{index}{list_type} = items_{index - 1} |> map(identity)"] }
  lines += ["", f"print $items_{size}.len()", ""]
  main_source(lines)
}

pure boxes(size: Int) -> Str {
  "  {" + [f"box_{index}" for index in range(size)].join(", ") + "}"
}

pure independent_lines(size: Int, annotated: Bool) -> List[Str] {
  let types = [if index % 2 == 0 { "Int" } else { "Str" } for index in range(size)]
  let values = [if ty == "Int" { "7" } else { "\"kept\"" } for ty in types]
  let parameters = [f"value_{index}" + typed(annotated, f": {types[index]}") for index in range(size)].join(", ")
  var lines = ["type Box[T] = {value: T}", f"pure build({parameters}) {{"]
  for index in range(size) { lines += [f"  let box_{index} = Box(value: value_{index})"] }
  lines += [boxes(size), "}", "let result = build(" + values.join(", ") + ")"]
  for index in range(size) { lines += [f"assert result.box_{index}.value == {values[index]}"] }
  lines += [r"print $result.box_0.value"]
  lines
}

pure phantom_lines(size: Int, annotated: Bool) -> List[Str] {
  var lines = ["type Phantom[T] = {value: Int}", f"pure build(payload{typed(annotated, ": Int")}) {{"]
  for index in range(size) {
    lines += [f"  let item_{index}: Phantom[Int] = Phantom(value: {index})", f"  assert item_{index}.value == {index}"]
  }

  lines += ["  Ok(payload)", "}", "let result = build(7)?", "assert result == 7", r"print $result"]
  lines
}

pure carrier_lines(size: Int, shape: Str, annotated: Bool) -> List[Str] {
  let shared = shape == "shared-default"
  var lines = if shared {
    ["type Box[T] = {value: T, extra: Int = 9, items: List[T] = []}"]
  } else {
    ["nominal type Brand = {value: Int}", "type Tagged[T] = Brand", "type Branded[T] = {payload: T, tag: Tagged[T]}",
      "pure closed_brand() -> Brand { Brand(value: 7) }"]
  }
  let constructor = if shared { "Box(value:)" } else { "Branded(payload: value, tag: closed_brand())" }
  lines += [f"pure build(value{typed(annotated, ": Int")}) {{"]
  for index in range(size) { lines += [f"  let box_{index} = {constructor}"] }
  lines += [boxes(size), "}", "let result = build(7)"]
  for index in range(size) {
    if shared {
      lines += [f"assert result.box_{index}.value == 7", f"assert result.box_{index}.extra == 9",
        f"assert result.box_{index}.items.len() == 0"]
    } else {
      lines += [f"assert result.box_{index}.payload == 7", f"assert result.box_{index}.tag.value == 7"]
    }
  }

  lines += [r"print $result.box_0." + (if shared { "extra" } else { "tag.value" })]
  lines
}

pure constructor_source(size: Int, shape: Str, annotated: Bool) -> Map[Str] {
  let lines = match shape {
    "independent" => independent_lines(size, annotated)
    "phantom-context" => phantom_lines(size, annotated)
    else => carrier_lines(size, shape, annotated)
  }
  main_source([@lines, ""])
}

# The source map of one family and shape at `size`.
pure family_sources(family: Str, shape: Str, size: Int, annotated: Bool) -> Map[Str] {
  match family {
    "alias-chain" => alias_chain_source(size, annotated)
    "dependency-chain" => dependency_chain_source(size, annotated)
    "records" => if shape == "wide" { wide_record_source(size, annotated) } else { deep_record_source(size, annotated) }
    "higher-order-composition" => higher_order_source(size, annotated)
    "generic-stream" => generic_stream_source(size, annotated)
    "recursive-effect-component" => recursive_effect_source(size, annotated)
    "module-diamond" => module_diamond_sources(size, annotated)
    "finite-overload-chain" => finite_overload_source(size, annotated)
    else => constructor_source(size, shape, annotated)
  }
}

pure generated(family: Str, shape: Str, size: Int) -> InferenceWorkload {
  let expectation = if family == "records" and shape == "deep" {
    if size > RECORD_DEPTH_LIMIT { "expected-type-depth-rejection" } else { "boundary-pending" }
  } else {
    "unprobed"
  }
  workload(family, shape, size, family_sources(family, shape, size, true), family_sources(family, shape, size, false),
    frontend_expectation: expectation)
}

## Every fixed workload: for each size, the families in `FAMILIES` order
## (records wide, then deep) followed by the four named constructor shapes.
export pure fixed_inference_workloads() -> List[InferenceWorkload] {
  let workloads: List[InferenceWorkload] = collect {
    for size in SCALING_SIZES { yield @sized_workloads(size) }
  }
  workloads
}

## The 13 fixed workloads at one of `SCALING_SIZES`, in the order
## `fixed_inference_workloads` lists them.
export pure sized_workloads(size: Int) -> List[InferenceWorkload] {
  let workloads: List[InferenceWorkload] = collect {
    for family in FAMILIES {
      if family == "records" {
        yield @[generated(family, "wide", size), generated(family, "deep", size)]
      } else if family != "named-generic-constructors" {
        yield generated(family, family_shape(family), size)
      }
    }

    for shape in CONSTRUCTOR_SHAPES { yield generated("named-generic-constructors", shape, size) }
  }
  workloads
}

# The single shape of a family that has one.
pure family_shape(family: Str) -> Str {
  match family {
    "generic-stream" => "items"
    "recursive-effect-component" => "component"
    "module-diamond" => "diamonds"
    else => "chain"
  }
}
