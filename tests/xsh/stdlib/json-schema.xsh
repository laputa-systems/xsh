enum SchemaLevel: Str { Low = "low", High = "high" }
type SchemaPort = Int range 1..=65535
type SchemaDigit = UInt range 0..=9
type SchemaArgs = {query: Str, limit: Int? = null}
type SchemaSized = {size: Int = 5}
type SchemaRow = {id: Int, level: SchemaLevel?}
type SchemaTree = {rows: NonEmpty[SchemaRow], ports: Map[SchemaPort]?, extra: Any}
type SchemaBox[T] = {value: T}
type SchemaMaybe = Int?
type SchemaNulls = {outer: SchemaMaybe?, only: Null?, any: Any?, level: SchemaLevel?}
nominal type SchemaNamed = {id: Int}
type SchemaCell = {a: SchemaLevel?}

const SAMPLES = [
  "null",
  "true",
  "0",
  "1",
  "-1",
  "9",
  "10",
  "65535",
  "65536",
  "1.5",
  "\"\"",
  "\"low\"",
  "\"Low\"",
  "[]",
  "[1]",
  "[0]",
  "[1,2]",
  "[1,1]",
  "[1.5]",
  "[null]",
  "[[1]]",
  "[\"a\"]",
  "[\"a\",\"a\"]",
  "{}",
  "{\"a\":1}",
  "{\"a\":0}",
  "{\"a\":null}",
  "{\"a\":\"low\"}",
  "{\"query\":\"q\"}",
  "{\"query\":\"q\",\"limit\":null}",
  "{\"query\":\"q\",\"limit\":3,\"more\":[]}",
  "{\"query\":\"q\",\"limit\":\"3\"}",
  "{\"query\":null}",
  "{\"limit\":3}",
  "{\"size\":1}",
  "{\"value\":[]}",
  "{\"value\":[1,65536]}",
  "{\"value\":[1,65535]}",
  "{\"id\":1}",
  "{\"id\":1,\"level\":\"high\"}",
  "{\"id\":1,\"level\":\"other\"}",
  "{\"rows\":[{\"id\":1}],\"extra\":null}",
  "{\"rows\":[{\"id\":1}]}",
  "{\"rows\":[],\"extra\":1}",
  "{\"rows\":[{\"id\":1,\"level\":\"low\"}],\"ports\":{\"a\":80},\"extra\":1}",
  "{\"rows\":[{\"id\":1}],\"ports\":{\"a\":0},\"extra\":1}",
  "{\"rows\":[{\"level\":\"low\"}],\"extra\":1}",
]

pure has_type(name: Str, value: Any) -> Bool {
  match name {
    "null" => value == null
    "boolean" => value is Bool
    "integer" => value is Int
    "number" => value is (Int | Float)
    "string" => value is Str
    "array" => value is List[Any]
    "object" => value is Map[Any]
    else => false
  }
}

proc satisfies(schema: Any, value: Any) -> Result[Bool] {
  for {key: keyword, value: rule} in schema.require(Map[Any])? {
    return false unless holds(keyword, rule, value)
  }
  true
}

proc each_satisfies(schema: Any, values: List[Any]) -> Result[Bool] {
  for value in values {
    return false unless satisfies(schema, value)
  }
  true
}

proc holds(keyword: Str, rule: Any, value: Any) -> Result[Bool] {
  match keyword {
    "type" => {
      let names = if rule is Str { [rule] } else { rule.require(List[Str])? }
      for name in names {
        return true when has_type(name, value)
      }
      false
    }
    "enum" => value in rule.require(List[Any])?
    "anyOf" => {
      for member in rule.require(List[Any])? {
        return true when satisfies(member, value)
      }
      false
    }
    "minimum" => if value is Int { value >= rule.require(Int)? } else { true }
    "maximum" => if value is Int { value <= rule.require(Int)? } else { true }
    "items" => if value is List[Any] { each_satisfies(rule, value)? } else { true }
    "minItems" => if value is List[Any] { value.len() >= rule.require(Int)? } else { true }
    "uniqueItems" => {
      if value is List[Any] {
        for {index, value: item} in value |> enumerate() {
          return false when item in value[0..index]
        }
      }
      true
    }
    "properties" => {
      if value is Map[Any] {
        for {key: name, value: schema} in rule.require(Map[Any])? {
          return false when name in value and !satisfies(schema, value.get(name)?)
        }
      }
      true
    }
    "required" => {
      if value is Map[Any] {
        for name in rule.require(List[Str])? {
          return false when name not in value
        }
      }
      true
    }
    "additionalProperties" => if value is Map[Any] { each_satisfies(rule, value.require(Map[Any])?.values())? } else { true }
    else => false
  }
}

proc agree(schema: Map[Any], required: List[Bool]) {
  assert true in required
  for {index, value: text} in SAMPLES |> enumerate() {
    let satisfied = satisfies(schema, json.decode(text)?)?
    assert satisfied == required[index], f"sample {text}: schema accepts {satisfied}, require accepts {required[index]}"
  }
}

proc matches(schema: Map[Any], document: Str) {
  assert schema == json.decode(document)?.require(Map[Any])?
}

test test_json_schema_renders_each_type {
  matches(json.schema(SchemaArgs), r"""{
    "type": "object",
    "properties": {"query": {"type": "string"}, "limit": {"type": ["integer", "null"]}},
    "required": ["query"]
  }""")
  matches(json.schema(SchemaTree), r"""{
    "type": "object",
    "properties": {
      "rows": {
        "type": "array",
        "items": {
          "type": "object",
          "properties": {
            "id": {"type": "integer"},
            "level": {"type": ["string", "null"], "enum": ["high", "low", null]}
          },
          "required": ["id"]
        },
        "minItems": 1
      },
      "ports": {
        "type": ["object", "null"],
        "additionalProperties": {"type": "integer", "minimum": 1, "maximum": 65535}
      },
      "extra": {}
    },
    "required": ["extra", "rows"]
  }""")
  matches(json.schema(SchemaBox[List[Float]]), r"""{
    "type": "object",
    "properties": {"value": {"type": "array", "items": {"type": "number"}}},
    "required": ["value"]
  }""")
  matches(json.schema(SchemaNulls), r"""{
    "type": "object",
    "properties": {
      "outer": {"type": ["integer", "null"]},
      "only": {"type": "null"},
      "any": {},
      "level": {"type": ["string", "null"], "enum": ["high", "low", null]}
    }
  }""")
  matches(json.schema(SchemaNamed), r"""{"type": "object", "properties": {"id": {"type": "integer"}}, "required": ["id"]}""")
  matches(json.schema(SchemaLevel), r"""{"type": "string", "enum": ["high", "low"]}""")
  matches(json.schema(SchemaDigit), r"""{"type": "integer", "minimum": 0, "maximum": 9}""")
  matches(json.schema(UInt), r"""{"type": "integer", "minimum": 0}""")
  matches(json.schema(Bool), r"""{"type": "boolean"}""")
  matches(json.schema(Null), r"""{"type": "null"}""")
  matches(json.schema(Any), "{}")
  matches(json.schema(Record), r"""{"type": "object"}""")
  matches(json.schema(Set[Str]), r"""{"type": "array", "items": {"type": "string"}, "uniqueItems": true}""")
  matches(json.schema(Union[Int, Str]?), r"""{"anyOf": [{"type": "integer"}, {"type": "string"}, {"type": "null"}]}""")
}

test test_json_schema_requires_a_defaulted_field_like_require {
  matches(json.schema(SchemaSized), r"""{"type": "object", "properties": {"size": {"type": "integer"}}, "required": ["size"]}""")
  test.error_kind(json.decode("{}")?.require(SchemaSized), "schema")
}

test test_json_schema_agrees_with_require {
  agree(json.schema(SchemaArgs), [json.decode(text)?.require(SchemaArgs) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaSized), [json.decode(text)?.require(SchemaSized) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaRow), [json.decode(text)?.require(SchemaRow) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaTree), [json.decode(text)?.require(SchemaTree) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaBox[List[SchemaPort]]), [json.decode(text)?.require(SchemaBox[List[SchemaPort]]) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaCell), [json.decode(text)?.require(SchemaCell) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaNulls), [json.decode(text)?.require(SchemaNulls) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaNamed), [json.decode(text)?.require(SchemaNamed) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaLevel), [json.decode(text)?.require(SchemaLevel) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaPort), [json.decode(text)?.require(SchemaPort) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaDigit), [json.decode(text)?.require(SchemaDigit) is Ok(_) for text in SAMPLES])
  agree(json.schema(Int), [json.decode(text)?.require(Int) is Ok(_) for text in SAMPLES])
  agree(json.schema(UInt), [json.decode(text)?.require(UInt) is Ok(_) for text in SAMPLES])
  agree(json.schema(Bool), [json.decode(text)?.require(Bool) is Ok(_) for text in SAMPLES])
  agree(json.schema(Str), [json.decode(text)?.require(Str) is Ok(_) for text in SAMPLES])
  agree(json.schema(Null), [json.decode(text)?.require(Null) is Ok(_) for text in SAMPLES])
  agree(json.schema(Any), [json.decode(text)?.require(Any) is Ok(_) for text in SAMPLES])
  agree(json.schema(Record), [json.decode(text)?.require(Record) is Ok(_) for text in SAMPLES])
  agree(json.schema(Int?), [json.decode(text)?.require(Int?) is Ok(_) for text in SAMPLES])
  agree(json.schema(SchemaLevel?), [json.decode(text)?.require(SchemaLevel?) is Ok(_) for text in SAMPLES])
  agree(json.schema(List[Int]), [json.decode(text)?.require(List[Int]) is Ok(_) for text in SAMPLES])
  agree(json.schema(List[Any]), [json.decode(text)?.require(List[Any]) is Ok(_) for text in SAMPLES])
  agree(json.schema(List[Int?]), [json.decode(text)?.require(List[Int?]) is Ok(_) for text in SAMPLES])
  agree(json.schema(NonEmpty[Int]), [json.decode(text)?.require(NonEmpty[Int]) is Ok(_) for text in SAMPLES])
  agree(json.schema(Set[Int]), [json.decode(text)?.require(Set[Int]) is Ok(_) for text in SAMPLES])
  agree(json.schema(Set[Str]), [json.decode(text)?.require(Set[Str]) is Ok(_) for text in SAMPLES])
  agree(json.schema(Map[Int]), [json.decode(text)?.require(Map[Int]) is Ok(_) for text in SAMPLES])
  agree(json.schema(Map[SchemaPort]?), [json.decode(text)?.require(Map[SchemaPort]?) is Ok(_) for text in SAMPLES])
  agree(json.schema(Union[Int, Float]), [json.decode(text)?.require(Union[Int, Float]) is Ok(_) for text in SAMPLES])
  agree(json.schema(Union[Int, Str]?), [json.decode(text)?.require(Union[Int, Str]?) is Ok(_) for text in SAMPLES])
  agree(json.schema(Union[SchemaArgs, List[Int]]), [json.decode(text)?.require(Union[SchemaArgs, List[Int]]) is Ok(_) for text in SAMPLES])
}

test test_json_schema_float_accepts_the_integer_spelling_require_rejects {
  matches(json.schema(Float), r"""{"type": "number"}""")
  assert json.decode("1.5")?.require(Float)? == 1.5
  test.error_kind(json.decode("1")?.require(Float), "schema")
  test.error_kind(json.decode("2.0")?.require(Int), "schema")
}

test test_json_schema_is_the_data_its_json_text_decodes_to {
  let schema = json.schema(SchemaTree)
  let text = json.encode(schema)?
  assert json.decode(text)?.require(Map[Any])? == schema
}

pure schema_of_args(unused) -> Map[Any] {
  let schema = json.schema(SchemaArgs)
  if unused == unused { schema } else { {} }
}

test test_json_schema_in_functions {
  assert schema_of_args(1) == json.schema(SchemaArgs)
  let tools = [{name: "search", input: json.schema(SchemaArgs)}]
  assert tools[0].input == schema_of_args("x")
}

test test_json_schema_rejects_types_without_json_form { |ctx|
  for {ty, place} in [
    {ty: "Path", place: "`Path` has"},
    {ty: "Bytes", place: "`Bytes` has"},
    {ty: "Duration", place: "`Duration` has"},
    {ty: "Unit", place: "`Unit` has"},
    {ty: "FsLock", place: "`FsLock` has"},
    {ty: "Plain", place: "`Plain` has"},
    {ty: "Map[Int, Str]", place: "`Map[Int, Str]` has"},
    {ty: "Nested", place: "`Path` at `$.files[].at[*]` has"},
  ] {
    let source = f"enum Plain {{ One, Two }}\ntype Item = {{at: Map[Path]}}\ntype Nested = {{files: List[Item]}}\nlet schema = json.schema({ty})\n"
    let result = test.expect(ctx, source, status: 2)?
    assert "check.json-compatible" in result.stderr
    assert place in result.stderr
  }
}

test test_json_schema_reads_imported_module_types { |ctx|
  let root = test.temp_dir(ctx, name: "schema-modules")?
  fp"{root}/shapes.xsh".write_atomic(r"""##! Tool argument shapes.
enum Level: Str { Low = "low" }
type Count = Int range 1..=3
## Arguments whose enum stays private to this module.
export type Args = {level: Level, count: Count}
## Derive the schema where the type is declared.
export pure own() -> Map[Any] { json.schema(Args) }
""")
  let output = test.expect(ctx, r"""use shapes as s
assert json.schema(s.Args) == s.own()
print (json.encode(s.own())?)
""", status: 0, args: [], env: {XSH_MODULE_PATH: root})?
  matches(json.decode(output.stdout)?.require()?, r"""{
    "type": "object",
    "properties": {
      "level": {"type": "string", "enum": ["low"]},
      "count": {"type": "integer", "minimum": 1, "maximum": 3}
    },
    "required": ["count", "level"]
  }""")
}
