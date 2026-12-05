const READER = """##! Script argument reader.
## Counts the script arguments.
export proc count() -> Int { args.len() }
## Names the script argument element type.
export proc kind() -> Str {
  let a: Any = args
  match a {
    _ is List[Bytes] => "bytes"
    _ is List[Str] => "strs"
    else => "other"
  }
}
## Returns the first script argument as text.
export proc first() -> Str {
  let a: Any = args
  match a {
    words is List[Bytes] => words[0].utf8() ?? "invalid"
    words is List[Str] => words[0]
    else => "other"
  }
}
"""

const CONTRACT = """type Reader = module {
  export proc count() -> Int
  export proc kind() -> Str
  export proc first() -> Str
}
"""

const BYTE_ENTRY = CONTRACT + """proc main(...argv: List[Bytes]) {
  let reader = module.load(Path(argv[0].utf8()?))?.require(Reader)?
  print f"{reader.count()} {reader.kind()} {reader.first()} {argv.len()}"
}
"""

const TEXT_ENTRY = CONTRACT + """let reader = module.load(Path(args[0]))?.require(Reader)?
print f"{reader.count()} {reader.kind()} {reader.first()}"
"""

const TEXT_MAIN_ENTRY = CONTRACT + """proc main(...argv: List[Str]) {
  let reader = module.load(Path(argv[0]))?.require(Reader)?
  print f"{reader.count()} {reader.kind()} {reader.first()} {argv.len()}"
}
"""

test test_loaded_module_reads_byte_script_arguments_under_a_byte_entry { |ctx|
  let root = test.temp_dir(ctx, name: "module-load-byte-args")?
  let reader = fp"{root}/reader.xsh"
  reader.write(READER)
  let output = test.expect(ctx, BYTE_ENTRY, status: 0, args: [f"{reader}", "x"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == f"2 bytes {reader} 2\n", output.stdout
}

test test_loaded_module_reads_text_script_arguments_under_a_text_entry { |ctx|
  let root = test.temp_dir(ctx, name: "module-load-text-args")?
  let reader = fp"{root}/reader.xsh"
  reader.write(READER)
  let script = test.expect(ctx, TEXT_ENTRY, status: 0, args: [f"{reader}", "x"], env: {XSH_MODULE_PATH: root})?
  assert script.stdout == f"2 strs {reader}\n", script.stdout
  let main = test.expect(ctx, TEXT_MAIN_ENTRY, status: 0, args: [f"{reader}", "x"], env: {XSH_MODULE_PATH: root})?
  assert main.stdout == f"2 strs {reader} 2\n", main.stdout
}
