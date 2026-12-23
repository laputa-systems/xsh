import Xsh.Calls.DefaultParameters
import Xsh.Calls.ArgumentOrder

open Xsh.Calls.DefaultParameters
open Xsh.Calls.OrdinaryInvocation (Ty)

private def int : Evidence := .primitive .integer
private def str : Evidence := .primitive .string
private def any : Evidence := .primitive .any
private def null : Evidence := .primitive .null
private def error : Evidence := .primitive .error
private def recordOne (value : Evidence) : Evidence := .record (.field value .empty)

private def emit (label source : String) (errors : List Diagnostic) : IO Unit := do
  let codes := if errors.isEmpty then "-" else String.intercalate "," (errors.map Diagnostic.code)
  IO.println s!"\n{label}\t{codes}"
  IO.println source

private def anchor (label source : String) (annotation : Bool) (evidence : Evidence) :
    IO Unit := emit label source (defaultErrors annotation evidence)

private def layoutCase (label source : String) (parameters : List Parameter) : IO Unit :=
  emit label source (layout [] false parameters)

private def nameCase (label source name : String) (annotation : Bool)
    (declarations : List (String × Evidence)) : IO Unit :=
  emit label source (nameDefaultErrors annotation name declarations)

private def required (name : String) : Parameter := ⟨name, false, false, false⟩
private def defaulted (name : String) : Parameter := ⟨name, true, false, false⟩
private def rest (name : String) (list : Bool := true) : Parameter := ⟨name, false, true, list⟩

def main : IO Unit := do
  IO.println "# case, checker errors"
  anchor "null" "pure choose(value = null) -> Int { 1 }" false null
  anchor "empty-list" "pure choose(value = []) -> Int { 1 }" false (.list .unresolved)
  anchor "empty-record" "pure choose(value = {}) -> Int { 1 }" false (.record .empty)
  anchor "empty-map" "pure choose(value = map.empty()) -> Int { 1 }" false (.map .unresolved .unresolved)
  anchor "any" "pure known() -> Any { 1 }\npure choose(value = known()) -> Int { 1 }" false any
  anchor "nested-null" "pure choose(value = {name:null}) -> Int { 1 }" false (recordOne null)
  anchor "nested-empty-record" "pure choose(value = {nested:{}}) -> Int { 1 }" false (recordOne (.record .empty))
  anchor "nested-empty-list" "pure choose(value = {nested:[]}) -> Int { 1 }" false (recordOne (.list .unresolved))
  anchor "nested-any" "pure known() -> Any { 1 }\npure choose(value = {field:known()}) -> Int { 1 }" false (recordOne any)
  anchor "optional-any" "pure known() -> Any? { null }\npure choose(value=known()) -> Int { 1 }" false (.optional any)
  anchor "list-any" "pure known() -> List[Any] { [1] }\npure choose(value=known()) -> Int { 1 }" false (.list any)
  anchor "map-any" "pure known() -> Map[Str,Any] { map.empty() }\npure choose(value=known()) -> Int { 1 }" false (.map str any)
  anchor "result-any" "pure known() -> Result[Any] { Ok(1) }\npure choose(value=known()) -> Int { 1 }" false (.result any error)
  anchor "result-any-error" "pure known() -> Result[Int,Any] { Ok(1) }\npure choose(value=known()) -> Int { 1 }" false (.result int any)
  anchor "list-empty-record" "pure choose(value=[{}]) -> Int { 1 }" false (.list (.record .empty))
  anchor "body-not-anchor" "pure choose(value = []) -> Int { let checked:List[Int]=value; checked.len() }" false (.list .unresolved)
  anchor "caller-not-anchor" "pure choose(value = []) -> Int { 1 }\nassert choose([1])==1" false (.list .unresolved)
  anchor "ground-int" "pure choose(value=1) -> Int { value }\nassert choose()==1\nassert choose(9)==9" false int
  anchor "ground-record" "pure choose(value={nested:{name:\"n\"}}) -> Str { value.nested.name }\nassert choose()==\"n\"" false (recordOne (recordOne str))
  anchor "ground-list" "pure choose(value=[1,2]) -> Int { value[0] }\nassert choose()==1" false (.list int)
  anchor "ground-optional" "pure known() -> Int? { null }\npure choose(value=known()) -> Int? { value }\nassert choose()==null" false (.optional int)
  anchor "ground-result" "pure known() -> Result[Int] { Ok(1) }\npure choose(value=known()) -> Result[Int] { value }\nassert choose()==Ok(1)" false (.result int error)
  anchor "typed-empty-list" "pure known() -> List[Int] { [] }\npure choose(value=known()) -> Int { value.len() }\nassert choose()==0" false (.list int)
  anchor "typed-empty-map" "pure known() -> Map[Str,Int] { map.empty() }\npure choose(value=known()) -> Int { value.len() }\nassert choose()==0" false (.map str int)
  anchor "typed-empty-set" "pure known() -> Set[Int] { set.from([]) }\npure choose(value=known()) -> Int { value.len() }\nassert choose()==0" false (.set int)
  anchor "record-optional-null" "pure known() -> Int? { null }\npure choose(value={field:known()}) -> Int? { value.field }\nassert choose()==null" false (recordOne (.optional int))
  anchor "annotated-null" "pure choose(value:Int?=null) -> Int? { value }\nassert choose()==null" true null
  anchor "annotated-list" "pure choose(value:List[Int]=[]) -> Int { value.len() }\nassert choose()==0" true (.list .unresolved)
  anchor "annotated-map" "pure choose(value:Map[Str,Int]=map.empty()) -> Int { value.len() }\nassert choose()==0" true (.map .unresolved .unresolved)
  anchor "annotated-any" "pure choose(value:Any=1) -> Int { 1 }\nassert choose()==1" true any
  emit "annotated-mismatch" "pure choose(value:Int=\"wrong\") -> Int { value }" (annotatedErrors (.primitive .integer) (.primitive .string))
  anchor "known-declaration-later" "pure choose(value=known()) -> Int { value }\npure known() -> Int { 9 }\nassert choose()==9" false int
  nameCase "parameter-hidden" "pure choose(left:Int,right:Int=left) -> Int { right }" "left" true []
  nameCase "defaulted-parameter-hidden" "pure choose(left:Int=1,right=left) -> Int { right }" "left" false []
  nameCase "self-parameter-hidden" "pure choose(left=left) -> Int { left }" "left" false []
  nameCase "declaration-name-selected" "let left=5\npure choose(left:Int=1,right=left) -> Int { right }\nassert choose(3)==5" "left" false [("left",int)]
  nameCase "declaration-caller-shadow" "let value=5\npure choose(value=value) -> Int { value }\n{let value=9; assert choose()==5 }" "value" false [("value",int)]
  nameCase "declaration-live-binding" "var source=5\nproc choose(value=source) -> Int { value }\nsource=9\nassert choose()==9" "source" false [("source",int)]
  nameCase "later-binding-hidden" "pure choose(value:Int=outer)->Int { value }\nlet outer=5" "outer" true []
  layoutCase "duplicate" "pure choose(a:Int=1,a:Int=2) -> Int { a }" [defaulted "a", defaulted "a"]
  layoutCase "required-after-default" "pure choose(a:Int=1,b:Int) -> Int { b }" [defaulted "a", required "b"]
  layoutCase "rest-not-last" "pure choose(...a:List[Int],b:Int) -> Int { b }" [rest "a", required "b"]
  layoutCase "rest-not-list" "pure choose(...a:Int) -> Int { 1 }" [rest "a" false]
  layoutCase "two-rest" "pure choose(...a:List[Int],...b:List[Int]) -> Int { 1 }" [rest "a", rest "b"]
  layoutCase "faults-independent" "pure choose(a:Int=1,...a:Int,b:Int) -> Int { b }" [defaulted "a", rest "a" false, required "b"]
  layoutCase "rest-after-default" "pure choose(a:Int=1,...b:List[Int]) -> Int { a+b.len() }\nassert choose()==1\nassert choose(2,3,4)==4" [defaulted "a", rest "b"]
  layoutCase "inferred-rest-list" "pure choose(...b) -> Int { b.len() }\nassert choose(2,3,4)==3" [rest "b"]
  -- Check existing argument-order model as an actual runtime trace rather than
  -- defining another ordering function.
  let params : List Xsh.Calls.ArgumentOrder.Parameter := [⟨1,some 1⟩,⟨2,some 2⟩]
  let traceOf (arguments : List Xsh.Calls.ArgumentOrder.ArgumentSource) :=
    (Xsh.Calls.ArgumentOrder.evaluationEvents ⟨none,params,arguments⟩).foldl (fun acc event => acc*10+event) 0
  let namedTrace := traceOf [.single 3 ⟨2,some 3⟩]
  let omittedTrace := traceOf []
  let suppliedTrace := traceOf [.single 8 ⟨1,some 8⟩,.single 9 ⟨2,some 9⟩]
  emit "ordered-default-execution" ("var trace=0\nproc mark(value:Int) -> Int { trace=trace*10+value; value }\nproc choose(a=mark(1), b=mark(2)) -> Int { a+b }\nassert choose(b:mark(3))==4\n" ++
    s!"assert trace=={namedTrace}\ntrace=0\nassert choose()==3\nassert trace=={omittedTrace}\ntrace=0\nassert choose(mark(8),mark(9))==17\nassert trace=={suppliedTrace}\ntrace=0\nassert choose(8,9)==17\nassert trace==0") []
