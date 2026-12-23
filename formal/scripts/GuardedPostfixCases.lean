import Xsh.Results.GuardedPostfix
open Xsh.Results.GuardedPostfix
open Xsh.Results.Propagation

private def prelude : String := "var trace=0\nerror Local=Bad(message:Str)\nproc mark(v:Int) -> Int { trace=trace*10+v; v }\nproc textArg(v:Int) -> Str { let _=mark(v); if v==2 { \"x\" } else { \"y\" } }\nproc textResult(present:Bool) -> Result[Str,Local] {\n  let _=mark(1)\n  if !present { return Err(Local.Bad(\"base failed\")) }\n  \"x\"\n}\nproc textOptional(present:Bool) -> Str? {\n  let _=mark(1)\n  if present { \"x\" } else { null }\n}\nproc listResult(present:Bool) -> Result[List[Int],Local] {\n  let _=mark(1)\n  if !present { return Err(Local.Bad(\"base failed\")) }\n  [7,8,9,10]\n}\nproc listOptional(present:Bool) -> List[Int]? {\n  let _=mark(1)\n  if present { [7,8,9,10] } else { null }\n}\nproc failArg() -> Result[Str,Local] { let _=mark(2); Err(Local.Bad(\"argument failed\")) }\n"
private def err : Receiver := .error "base failed"
private def trace (events : List Nat) : String :=
  toString (events.foldl (fun n event => n * 10 + event) 0)
private def emit (label : String) (events : List (List Nat)) (body : String) : IO Unit := do
  IO.println s!"\n{label}\t{String.intercalate "," (events.map trace)}"
  IO.println (prelude ++ body).trimAsciiEnd.toString
private def resultBoundary : Boundary String String :=
  .resultFunction ⟨id⟩
private inductive Capture
  | tryQuestion
  | retryQuestion
  | procedureCall
  | function
private def finish (boundary : BoundaryStack String String) (observation : Observation)
    (capture : Capture) (continuation : List Nat) : List Nat :=
  match capture, resolve boundary observation with
  | .tryQuestion, some (.tryError "base failed" .question)
  | .retryQuestion, some (.retryFailure "base failed" .question)
  | .procedureCall, some (.tryError "base failed" .plainProcedureCall)
  | .function, some (.functionError "base failed") => observation.events ++ continuation
  | _, _ => observation.events ++ [9]

def main : IO Unit := do
  IO.println "# Guarded postfix observations v1"
  emit "method-result-success" [continueEvents (observe .resultHop 1 .present [⟨2, none⟩, ⟨3, none⟩]) 4] "proc selected(flag:Bool)->Result[Str,Local] {\n  let value=textResult(flag)?.replace(from:textArg(2),with:textArg(3))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(true)\nassert outcome==Ok(\"y\")\nprint $trace\n"
  emit "method-result-error" [continueEvents (observe .resultHop 1 err [⟨2, none⟩, ⟨3, none⟩]) 4] "proc selected(flag:Bool)->Result[Str,Local] {\n  let value=textResult(flag)?.replace(from:textArg(2),with:textArg(3))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(false)\nassert outcome is Err(Local.Bad)\nprint $trace\n"
  emit "method-result-auto-error" [continueEvents (observe .resultHop 1 err [⟨2, none⟩, ⟨3, none⟩]) 4] "proc selected(flag:Bool)->Result[Str,Local] {\n  let value=textResult(flag).replace(from:textArg(2),with:textArg(3))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(false)\nassert outcome is Err(Local.Bad)\nprint $trace\n"
  emit "method-optional-null" [continueEvents (observe .optionalHop 1 .absent [⟨2, none⟩, ⟨3, none⟩]) 4] "let observed=textOptional(false)?.replace(from:textArg(2),with:textArg(3))\nlet _=mark(4)\nassert observed==null\nprint $trace\n"
  emit "method-optional-present" [continueEvents (observe .optionalHop 1 .present [⟨2, none⟩, ⟨3, none⟩]) 4] "let observed=textOptional(true)?.replace(from:textArg(2),with:textArg(3))\nlet _=mark(4)\nassert observed==\"y\"\nprint $trace\n"
  emit "method-argument-fails" [continueEvents (observe .resultHop 1 .present [⟨2, some "argument failed"⟩, ⟨3, none⟩]) 4] "proc selected()->Result[Str,Local] {\n let value=textResult(true)?.replace(from:failArg()?,with:textArg(3))\n let _=mark(4)\n value\n}\nlet outcome=selected()\nassert outcome is Err(Local.Bad)\nif let Err(problem)=outcome { assert problem.message==\"argument failed\" } else { assert false }\nprint $trace\n"
  emit "owned-method-on-error" [continueEvents (observe .ordinary 1 err [⟨2, none⟩]) 4] "let input=textResult(false)\nlet selected=input.context(textArg(2))\nlet _=mark(4)\nassert selected is Err(Local.Bad)\nprint $trace\n"
  emit "nearest-try" [finish (.push .tryBlock (.push resultBoundary .topLevel)) (observe .resultHop 1 err [⟨2, none⟩, ⟨3, none⟩]) .tryQuestion [5]] "proc selected()->Result[Str] {\n let captured=try {\n   let value=textResult(false)?.replace(from:textArg(2),with:textArg(3))\n   let _=mark(4)\n   value\n }\n assert captured is Err(Local.Bad)\n let _=mark(5)\n \"after\"\n}\nassert selected()==Ok(\"after\")\nprint $trace\n"
  emit "plain-call-unwinds-through-result" [finish (.push .plainProcedure (.push resultBoundary (.push .tryBlock .topLevel))) (observe .resultHop 1 err [⟨2, none⟩, ⟨3, none⟩]) .procedureCall []] "proc plain()->Str {\n textResult(false)?.replace(from:textArg(2),with:textArg(3))\n}\nproc caller()->Result[Str] { plain() }\nlet captured=try {\n let value=caller()\n let _=mark(4)\n value\n}\nassert captured is Err(Local.Bad)\nprint $trace\n"
  emit "result-return-data-in-capture" [finish (.push resultBoundary (.push .tryBlock .topLevel)) (observe .resultHop 1 err [⟨2, none⟩, ⟨3, none⟩]) .function [4]] "proc selected()->Result[Str,Local] {\n textResult(false)?.replace(from:textArg(2),with:textArg(3))\n}\nlet captured=try {\n let value=selected()\n let _=mark(4)\n value\n}\nassert captured is Ok(Err(Local.Bad))\nprint $trace\n"
  emit "nearest-retry" [finish (.push .retryAttempt (.push resultBoundary .topLevel)) (observe .resultHop 1 err [⟨2, none⟩, ⟨3, none⟩]) .retryQuestion [5]] "proc selected()->Result[Str] {\n let captured=retry [] {\n  let value=textResult(false)?.replace(from:textArg(2),with:textArg(3))\n  let _=mark(4)\n  value\n }\n assert captured is Err(Local.Bad)\n let _=mark(5)\n \"after\"\n}\nassert selected()==Ok(\"after\")\nprint $trace\n"
  emit "named-reordered-success" [continueEvents (observe .resultHop 1 .present [⟨3, none⟩, ⟨2, none⟩]) 4] "proc selected(flag:Bool)->Result[Str,Local] {\n  let value=textResult(flag)?.replace(with:textArg(3),from:textArg(2))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(true)\nassert outcome==Ok(\"y\")\nprint $trace\n"
  emit "named-reordered-error" [continueEvents (observe .resultHop 1 err [⟨3, none⟩, ⟨2, none⟩]) 4] "proc selected(flag:Bool)->Result[Str,Local] {\n  let value=textResult(flag)?.replace(with:textArg(3),from:textArg(2))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(false)\nassert outcome is Err(Local.Bad)\nprint $trace\n"
  emit "positional-success" [continueEvents (observe .resultHop 1 .present [⟨2, none⟩]) 4] "proc selected(flag:Bool)->Result[Bool,Local] {\n  let value=textResult(flag)?.starts_with(textArg(2))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(true)\nassert outcome ==Ok(true)\nprint $trace\n"
  emit "positional-error" [continueEvents (observe .resultHop 1 err [⟨2, none⟩]) 4] "proc selected(flag:Bool)->Result[Bool,Local] {\n  let value=textResult(flag)?.starts_with(textArg(2))\n  let _=mark(4)\n  value\n}\nlet outcome=selected(false)\nassert outcome is Err(Local.Bad)\nprint $trace\n"
  emit "receiver-error-before-failing-argument" [continueEvents (observe .resultHop 1 err [⟨2, some "argument failed"⟩, ⟨3, none⟩]) 4] "proc selected()->Result[Str,Local] {\n let value=textResult(false)?.replace(from:failArg()?,with:textArg(3))\n let _=mark(4)\n value\n}\nlet outcome=selected()\nassert outcome is Err(Local.Bad)\nif let Err(problem)=outcome { assert problem.message==\"base failed\" } else { assert false }\nprint $trace\n"
  emit "path-named" [continueEvents (observe .resultHop 1 .present [⟨2, none⟩]) 4, continueEvents (observe .resultHop 1 err [⟨2, none⟩]) 4] "proc pathResult(flag:Bool)->Result[Path,Local] { let _=mark(1); if !flag { return Err(Local.Bad(\"base failed\")) }; p\".\" }\nproc arg()->Bool { let _=mark(2); false }\nproc selected(flag:Bool)->Result[Bool] { let v=pathResult(flag)?.exists(follow_symlinks:arg())?; let _=mark(4); v }\nassert selected(true)==Ok(true)\nprint $trace\ntrace=0\nassert selected(false) is Err(Local.Bad)\nprint $trace\n"
  emit "bytes-named" [continueEvents (observe .resultHop 1 .present [⟨2, none⟩, ⟨0, none⟩]) 4, continueEvents (observe .resultHop 1 err [⟨2, none⟩, ⟨0, none⟩]) 4] "proc bytesResult(flag:Bool)->Result[Bytes,Local] { let _=mark(1); if !flag { return Err(Local.Bad(\"base failed\")) }; b\"xyz\" }\nproc selected(flag:Bool)->Result[Bytes,Local] { let v=bytesResult(flag)?.slice(length:mark(2),offset:mark(0)); let _=mark(4); v }\nassert selected(true)==Ok(b\"xy\")\nprint $trace\ntrace=0\nassert selected(false) is Err(Local.Bad)\nprint $trace\n"
  emit "int-named" [continueEvents (observe .resultHop 1 .present [⟨2, none⟩]) 4, continueEvents (observe .resultHop 1 err [⟨2, none⟩]) 4] "proc intResult(flag:Bool)->Result[Int,Local] { let _=mark(1); if !flag { return Err(Local.Bad(\"base failed\")) }; 7 }\nproc selected(flag:Bool)->Result[Int,Local] { let v=intResult(flag)?.bit_and(mask:mark(2)); let _=mark(4); v }\nassert selected(true)==Ok(2)\nprint $trace\ntrace=0\nassert selected(false) is Err(Local.Bad)\nprint $trace\n"
