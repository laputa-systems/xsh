import Xsh.Semantics.CoreEval

namespace Xsh.Semantics.CoreExtrema

open Xsh.Values Xsh.Values.FloatOps Xsh.Core Xsh.Semantics.CoreWrites

inductive Key where
  | integer (value : Int)
  | float (bits : FloatBits)
  | duration (millis : Nat)
  | boolean (value : Bool)
  | string (value : String)
  | path (bytes : List UInt8)
  | record (fields : List (String × Key))

def valueType {D I S : Type} : Value D I S → String
  | .scalar .null => "Null"
  | .scalar (.boolean _) => "Bool"
  | .scalar (.integer _) => "Int"
  | .scalar (.float _) => "Float"
  | .scalar (.duration _) => "Duration"
  | .scalar (.string _) => "Str"
  | .scalar (.bytes _) => "Bytes"
  | .scalar (.digest _) => "Digest"
  | .scalar (.regex _) => "Regex"
  | .scalar (.path _) => "Path"
  | .scalar .unit => "Unit"
  | .list _ => "List"
  | .record _ => "Record"
  | .map _ => "Map"
  | .set _ => "Set"
  | .stream _ => "Stream"
  | .ok _ | .err _ => "Result"
  | .filesystemEntry _ => "Record"
  | .module _ _ => "Module"
  | .status _ => "Status"
  | .environmentPaths _ => "List"
  | .error _ | .processError _ => "Error"
  | .callable _ .pure => "Pure"
  | .callable _ .procedure => "Proc"
  | .callable _ .producer => "StreamProducer"
  | .command _ => "Command"
  | .processHandle _ => "ProcessHandle"
  | .networkJob _ => "NetJob"
  | .filesystemRoot _ => "FsRoot"
  | .filesystemLock _ => "FsLock"
  | .filesystemFile _ => "FsFile"
  | .filesystemSharedMap _ => "SharedMap"
  | .sshSession _ => "SshSession"
  | .tagged _ _ _ => "Tag"
  | .nominal _ value => valueType value

def keyType : Key → String
  | .integer _ => "Int"
  | .float _ => "Float"
  | .duration _ => "Duration"
  | .boolean _ => "Bool"
  | .string _ => "Str"
  | .path _ => "Path"
  | .record _ => "Record"

def beforeText (left right : String) : Bool := lexBefore (left.toList.map Char.toNat) (right.toList.map Char.toNat)

def insertField (field : String × Key) : List (String × Key) → List (String × Key)
  | [] => [field]
  | first :: rest =>
    if beforeText first.1 field.1 then first :: insertField field rest else field :: first :: rest

def sortedFields (fields : List (String × Key)) : List (String × Key) :=
  fields.foldr insertField []

mutual
  def key {D I S : Type} : Value D I S → Except String Key
    | .scalar (.integer value) => .ok (.integer value.val)
    | .scalar (.float value) =>
      if floatIsNaNB value then .error "min/max cannot order NaN" else .ok (.float value)
    | .scalar (.duration value) => .ok (.duration value.val)
    | .scalar (.boolean value) => .ok (.boolean value)
    | .scalar (.string value) => .ok (.string value)
    | .scalar (.path value) => .ok (.path value.bytes)
    | .record fields => do
      let keys ← keyFields fields
      .ok (.record (sortedFields keys))
    | .nominal _ value => key value
    | value => .error ("min/max cannot order " ++ valueType value)
  termination_by value => sizeOf value

  def keyFields {D I S : Type} : List (String × Value D I S) → Except String (List (String × Key))
    | [] => .ok []
    | (name, value) :: rest => do
      let field ← key value
      let fields ← keyFields rest
      .ok ((name, field) :: fields)
  termination_by fields => sizeOf fields
end

mutual
  def compatible : Key → Key → Except String Unit
    | .integer _, .integer _ | .float _, .float _ | .duration _, .duration _
    | .boolean _, .boolean _ | .string _, .string _ | .path _, .path _ => .ok ()
    | .record left, .record right => compatibleFields left right
    | left, right => .error ("min/max cannot compare " ++ keyType left ++ " and " ++ keyType right)
  termination_by left right => sizeOf left + sizeOf right

  def compatibleFields : List (String × Key) → List (String × Key) → Except String Unit
    | [], _ | _, [] => .ok ()
    | (name, value) :: left, (other, next) :: right =>
      if beforeText name other then compatibleFields left ((other, next) :: right)
      else if beforeText other name then compatibleFields ((name, value) :: left) right
      else do
        compatible value next
        compatibleFields left right
  termination_by left right => sizeOf left + sizeOf right
end

def compareBool (less greater : Bool) : Ordering := if less then .lt else if greater then .gt else .eq

def compareNatList (left right : List Nat) : Ordering :=
  compareBool (lexBefore left right) (lexBefore right left)

mutual
  def compareKeys : Key → Key → Except String Ordering
    | .integer left, .integer right => .ok (compare left right)
    | .float left, .float right => .ok (compareBool (floatCompare .less left right) (floatCompare .greater left right))
    | .duration left, .duration right => .ok (compare left right)
    | .boolean left, .boolean right => .ok (compareBool (!left && right) (left && !right))
    | .string left, .string right => .ok (compareBool (beforeText left right) (beforeText right left))
    | .path left, .path right => .ok (compareNatList (left.map UInt8.toNat) (right.map UInt8.toNat))
    | .record left, .record right => compareFields left right
    | left, right => .error ("min/max cannot compare " ++ keyType left ++ " and " ++ keyType right)
  termination_by left right => sizeOf left + sizeOf right

  def compareFields : List (String × Key) → List (String × Key) → Except String Ordering
    | [], [] => .ok .eq
    | [], _ => .ok .lt
    | _, [] => .ok .gt
    | (name, value) :: left, (other, next) :: right =>
      match compareBool (beforeText name other) (beforeText other name) with
      | .lt => .ok .lt
      | .gt => .ok .gt
      | .eq => do
        match ← compareKeys value next with
        | .lt => .ok .lt
        | .gt => .ok .gt
        | .eq => compareFields left right
  termination_by left right => sizeOf left + sizeOf right
end

def choose {D I S : Type} (largest : Bool) (held next : Value D I S) : Except String (Value D I S) := do
  let previousKey ← key held
  let nextKey ← key next
  compatible previousKey nextKey
  let ordering ← compareKeys nextKey previousKey
  .ok (if ordering = (if largest then .gt else .lt) then next else held)

def validateSequence {D I S : Type} (largest : Bool) : List (Value D I S) → Except String Unit
  | [] => .ok ()
  | first :: rest => do
    let _ ← key first
    let _ ← rest.foldl (fun selected item => selected.bind fun previous => choose largest previous item) (.ok first)
    .ok ()

end Xsh.Semantics.CoreExtrema
