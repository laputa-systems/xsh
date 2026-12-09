test test_bound_cache_arguments { |ctx|
  let output = test.expect(ctx, r"""pure identity(n: Int) -> Int { n }
let numbers: List[Any] = [17]
proc cached() -> Int { utils.cache(identity, numbers).require(Int)? }
print ${cached()}
print ${utils.cache(identity, numbers).require(Int)?}
""", status: 0)?
  assert output.stdout == "17\n17\n", output.stdout
}

test test_bound_process_wait_arguments { |ctx|
  for operation in ["wait_any(handles)", "wait_timeout(handles, 5s)", "wait_ready(handles)"] {
    for invocation in ["assert process.CALL is Ok(_)", "proc waited() -> Bool { process.CALL is Ok(_) }\nassert waited()"] {
      let source = "let child = spawn run true ?\nlet handles = [child]\n" + invocation.replace("CALL", with: operation)
      let output = test.expect(ctx, source + "\nprint \"done\"\n", status: 0)?
      assert output.stdout == "done\n", output.stdout
    }
  }
}
