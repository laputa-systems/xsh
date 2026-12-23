import Xsh.Calls.AuthoredCallable

open Xsh.Core
open Xsh.Calls.AuthoredCallable
open Xsh.Calls.OrdinaryInvocation (Ty Datum Parameter Argument)
open Xsh.Semantics.Effects.Bounds (Context)

private def str : Ty := .primitive .string
private def int : Ty := .primitive .integer
private def path : Ty := .primitive .path
private def resultUnit : Ty := .result (.primitive .unit) (.primitive .error)

private def emit (label code message source : String) : IO Unit :=
  IO.println s!"\n{label}\t{code}\t{message}\n{source}"

private def formationCase (label source : String) (params : List ParameterSyntax) : IO Unit :=
  match formation [] params with
  | none => emit label "-" "-" source
  | some fault => emit label "check.callable-type" fault.message source

private def signature (policy : InvocationPolicy 0) (params : List (String × Ty × Bool))
    (ret : Ty) : SignatureType String :=
  .signature policy (params.foldr (fun (name, type, defaulted) rest =>
      .parameter (if defaulted then .defaulted else .required) name type rest) .argumentsEmpty) ret

private def joinSignature : SignatureType String :=
  signature .pure [("left", str, false), ("right", str, false)] str

private def known (effects : List Xsh.Syntax.Effect) : EffectBound 0 :=
  .known (.finite (EffectSet.ofList effects))

private def builderSignature (effects : List Xsh.Syntax.Effect) : SignatureType String :=
  signature (.procedure (known effects)) [("root", path, false)] resultUnit

private def joinHeader := "type Join = pure(left: Str, right: Str) -> Str\n"
private def joinDecl := "pure join(left: Str, right: Str = \"b\") -> Str { left + \"-\" + right }\n"

private def fitCase (label source : String) (actual : Source) (expected : SignatureType String) : IO Unit :=
  emit label (if fits actual expected then "-" else "check.callable-mismatch") "-" source

private def arg (value : String) (name : Option String := none) : Argument :=
  ⟨name, str, .str value⟩

private def params : List Parameter :=
  [⟨"left", str, none⟩, ⟨"right", str, some (.str "b")⟩]

private def callCase (label source expression : String) (surface : Surface)
    (args : List WrittenArgument) : IO Unit := do
  let source := source ++ "let observed = " ++ expression
  match bind surface params args with
  | .error fault => emit label fault "-" (source ++ "\nlet _ = observed")
  | .ok [.str left, .str right] =>
      emit label "-" "-" (source ++ "\nassert observed == " ++ reprStr (left ++ "-" ++ right))
  | .ok _ => throw (IO.userError s!"unexpected model slots in {label}")

private def contractCase (label source : String) (ctx : Context 0)
    (scopes : List (List Xsh.Syntax.Effect)) (contract : EffectBound 0) : IO Unit :=
  emit label (if charged ctx scopes contract then "-" else "check.effect-violation") "-" source

private def clause (effects : List Xsh.Syntax.Effect) : Context 0 :=
  ⟨some (.finite (EffectSet.ofList effects)), []⟩

private def unrestricted : Context 0 := ⟨none, []⟩

def main : IO Unit := do
  IO.println "# case, checker errors, exact message or -"
  formationCase "fixed-signature" joinHeader.trimAsciiEnd.toString [⟨"left",true,false,false⟩,⟨"right",true,false,false⟩]
  formationCase "rest" "type Bad = pure(...a: List[Int]) -> Int" [⟨"a",true,false,true⟩]
  formationCase "default" "type Bad = pure(a: Int = 1) -> Int" [⟨"a",true,true,false⟩]
  formationCase "untyped-default" "type Bad = pure(a = 1) -> Int" [⟨"a",false,true,false⟩]
  formationCase "duplicate" "type Bad = pure(a: Int, a: Int) -> Int" [⟨"a",true,false,false⟩,⟨"a",true,false,false⟩]
  formationCase "default-before-duplicate" "type Bad = pure(a: Int, a: Int = 1) -> Int" [⟨"a",true,false,false⟩,⟨"a",true,true,false⟩]
  formationCase "first-parameter" "type Bad = pure(a: Int = 1, ...b: List[Int]) -> Int" [⟨"a",true,true,false⟩,⟨"b",true,false,true⟩]
  fitCase "fit-source-default" (joinHeader ++ joinDecl ++ "let selected: Join = join") (.named (signature .pure [("left",str,false),("right",str,true)] str)) joinSignature
  fitCase "fit-alias" (joinHeader ++ joinDecl ++ "let alias = join\nlet selected: Join = alias") (.named (signature .pure [("left",str,false),("right",str,true)] str)) joinSignature
  fitCase "fit-dynamic" (joinHeader ++ "pure invoke(raw: Pure) -> Str { let selected: Join = raw; selected(\"a\", \"b\") }") .dynamic joinSignature
  fitCase "fit-label" (joinHeader ++ "pure join(first: Str, right: Str) -> Str { first + right }\nlet selected: Join = join") (.named (signature .pure [("first",str,false),("right",str,false)] str)) joinSignature
  fitCase "fit-type" (joinHeader ++ "pure join(left: Int, right: Str) -> Str { right }\nlet selected: Join = join") (.named (signature .pure [("left",int,false),("right",str,false)] str)) joinSignature
  fitCase "fit-return" (joinHeader ++ "pure join(left: Str, right: Str) -> Int { 1 }\nlet selected: Join = join") (.named (signature .pure [("left",str,false),("right",str,false)] int)) joinSignature
  fitCase "fit-arity" (joinHeader ++ "pure join(left: Str) -> Str { left }\nlet selected: Join = join") (.named (signature .pure [("left",str,false)] str)) joinSignature
  fitCase "fit-rest" (joinHeader ++ "pure join(left: Str, ...right: List[Str]) -> Str { left }\nlet selected: Join = join") (.named (.signature .pure (.parameter .required "left" str (.restParameter "right" str)) str)) joinSignature
  let builder := "type Builder = proc(root: Path) [fs, error] -> Result[Unit]\n"
  fitCase "fit-proc-kind" (builder ++ "pure build(root: Path) -> Result[Unit] { Ok() }\nlet selected: Builder = build") (.named (signature .pure [("root",path,false)] resultUnit)) (builderSignature [.fs,.error])
  fitCase "fit-effect-subset" (builder ++ "proc build(root: Path) [fs] -> Result[Unit] { return }\nlet selected: Builder = build") (.named (builderSignature [.fs])) (builderSignature [.fs,.error])
  fitCase "fit-effect-wider" (builder ++ "proc build(root: Path) [fs, net, error] -> Result[Unit] { return }\nlet selected: Builder = build") (.named (builderSignature [.fs,.net,.error])) (builderSignature [.fs,.error])
  let alias := joinHeader ++ joinDecl ++ "let selected = join\n"
  let authored := joinHeader ++ joinDecl ++ "let selected: Join = join\n"
  callCase "alias-default" alias "selected(\"a\")" .alias [.single (arg "a")]
  callCase "alias-named-default" alias "selected(left: \"a\")" .alias [.single (arg "a" (some "left"))]
  callCase "authored-no-default" authored "selected(\"a\")" .authored [.single (arg "a")]
  callCase "authored-no-named-default" authored "selected(left: \"a\")" .authored [.single (arg "a" (some "left"))]
  callCase "authored-positional" authored "selected(\"a\", \"c\")" .authored [.single (arg "a"),.single (arg "c")]
  callCase "authored-label-order" authored "selected(right: \"c\", left: \"a\")" .authored [.single (arg "c" (some "right")),.single (arg "a" (some "left"))]
  callCase "authored-spread" authored "selected(...{right: \"c\", left: \"a\"})" .authored [.recordSpread [("right",arg "c"),("left",arg "a")]]
  callCase "authored-record-variable" (authored ++ "let fields = {right: \"c\", left: \"a\"}\n") "selected(...fields)" .authored [.recordSpread [("right",arg "c"),("left",arg "a")]]
  callCase "authored-spread-mixed" authored "selected(\"a\", ...{right: \"c\"})" .authored [.single (arg "a"),.recordSpread [("right",arg "c")]]
  callCase "authored-spread-unknown" authored "selected(...{left: \"a\", middle: \"b\", right: \"c\"})" .authored [.recordSpread [("left",arg "a"),("middle",arg "b"),("right",arg "c")]]
  callCase "authored-spread-duplicate" authored "selected(\"a\", ...{left: \"b\", right: \"c\"})" .authored [.single (arg "a"),.recordSpread [("left",arg "b"),("right",arg "c")]]
  callCase "authored-splice" (authored ++ "let fields = [\"a\", \"c\"]\n") "selected(@fields)" .authored [.listSplice]
  let openType := "type Open = proc(root: Path) -> Result[Unit]\n"
  contractCase "charged-declared" (builder ++ "proc invoke(build: Builder, root: Path) [fs, error] -> Result[Unit] { build(root) }") (clause [.fs,.error]) [] (known [.fs,.error])
  contractCase "charged-wider-than-implementation" (builder ++ "proc build(root: Path) [fs] -> Result[Unit] { return }\nproc invoke(root: Path) [fs] -> Result[Unit] { let chosen: Builder = build; chosen(root) }") (clause [.fs]) [] (known [.fs,.error])
  contractCase "charged-excluded" (builder ++ "proc invoke(build: Builder, root: Path) -> Result[Unit] { without fs { build(root)? }; return }") unrestricted [[.fs]] (known [.fs,.error])
  contractCase "open-unrestricted-caller" (openType ++ "proc invoke(open: Open, root: Path) -> Result[Unit] { open(root) }") unrestricted [] (declaredBound none)
  contractCase "open-empty-caller" (openType ++ "proc invoke(open: Open, root: Path) [] -> Result[Unit] { open(root) }") (clause []) [] (declaredBound none)
  contractCase "open-without" (openType ++ "proc invoke(open: Open, root: Path) -> Result[Unit] { without fs { open(root)? }; return }") unrestricted [[.fs]] (declaredBound none)
