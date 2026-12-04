import Xsh.Effects.ModuleOrder

namespace Xsh.Semantics.Effects.SourceOrder

open Xsh.Syntax

abbrev Rows (Value : Type) := List (RawName × Value)

def Unambiguous (rows : Rows Value) : Prop :=
  ∀ name a b, (name,a) ∈ rows → (name,b) ∈ rows → a = b

private theorem lookup_mem (rows : Rows Value) (found : rows.lookup name = some value) :
    (name,value) ∈ rows := by
  obtain ⟨before,after,eq,_⟩ := List.lookup_eq_some_iff.mp found
  simp [eq]

private theorem lookup_eq_from_perm (a b : Rows Value) (p : a.Perm b) (unique : Unambiguous a)
    (name : RawName) : a.lookup name = b.lookup name := by
  cases ha : a.lookup name with
  | none =>
    symm
    exact List.lookup_eq_none_iff.mpr (fun row mem => List.lookup_eq_none_iff.mp ha row (p.mem_iff.mpr mem))
  | some va =>
    cases hb : b.lookup name with
    | none =>
      have missing := List.lookup_eq_none_iff.mp hb (name,va) (p.mem_iff.mp (lookup_mem a ha))
      simp at missing
    | some vb => exact congrArg some (unique name va vb (lookup_mem a ha) (p.mem_iff.mpr (lookup_mem b hb)))

def aliasRow (resolve : List RawName → Option Key) : Statement → Option (RawName × Key)
  | .use path alias => do
    let key ← resolve path
    let name ← alias.or path.getLast?
    return (name,key)
  | _ => none

def definitionRow : Statement → Option (RawName × Statement)
  | stmt@(.functionDef _ name _ _ _ _ _ _) => some (name,stmt)
  | _ => none

def exportedRow : Statement → Option (RawName × Statement)
  | .export stmt => definitionRow stmt
  | _ => none

def localRow (stmt : Statement) := (definitionRow stmt).or (exportedRow stmt)

structure Bundle (Key : Type) where
  source : Key → List Statement
  resolve : Key → List RawName → Option Key

def Admitted (b : Bundle Key) : Prop :=
  ∀ key, Unambiguous ((b.source key).filterMap (aliasRow (b.resolve key))) ∧
    Unambiguous ((b.source key).filterMap localRow)

private theorem unique_exports (rows : List Statement) (ok : Unambiguous (rows.filterMap localRow)) :
    Unambiguous (rows.filterMap exportedRow) := by
  have subset : ∀ pair, pair ∈ rows.filterMap exportedRow → pair ∈ rows.filterMap localRow := by
    intro pair member
    obtain ⟨stmt,hs,he⟩ := List.mem_filterMap.mp member
    refine List.mem_filterMap.mpr ⟨stmt,hs,?_⟩
    cases stmt <;> simp_all [exportedRow,localRow,definitionRow]
  exact fun name a b ha hb => ok name a b (subset _ ha) (subset _ hb)

def target (b : Bundle Key) (owner : Key) : Expr → Option (Key × Statement)
  | .ident name => ((b.source owner).filterMap localRow).lookup name |>.map (owner,·)
  | .field (.ident alias) name => do
    let key ← ((b.source owner).filterMap (aliasRow (b.resolve owner))).lookup alias
    let declaration ← ((b.source key).filterMap exportedRow).lookup name
    return (key,declaration)
  | _ => none

theorem static_target_reordered (before after : Bundle Key)
    (order : ∀ key, (before.source key).Perm (after.source key)) (names : before.resolve = after.resolve)
    (ok : Admitted before) (owner : Key) (callee : Expr) :
    target before owner callee = target after owner callee := by
  have locals (key : Key) (name : RawName) := lookup_eq_from_perm _ _ ((order key).filterMap localRow) (ok key).2 name
  have aliases (key : Key) (name : RawName) := lookup_eq_from_perm _ _ ((order key).filterMap (aliasRow (before.resolve key))) (ok key).1 name
  have exports (key : Key) (name : RawName) := lookup_eq_from_perm _ _ ((order key).filterMap exportedRow) (unique_exports _ (ok key).2) name
  cases callee with
  | ident name => simp only [target,locals]
  | field base name =>
    cases base with
    | ident alias =>
      simp only [target]
      rw [aliases owner alias, names]
      cases lookup : ((after.source owner).filterMap (aliasRow (after.resolve owner))).lookup alias with
      | none => rfl
      | some key => simp [exports]
    | _ => rfl
  | _ => rfl

def importedKeys (b : Bundle Key) (owner : Key) :=
  ((b.source owner).filterMap (aliasRow (b.resolve owner))).map Prod.snd

theorem imported_keys_perm (before after : Bundle Key)
    (order : ∀ key, (before.source key).Perm (after.source key)) (names : before.resolve = after.resolve)
    (owner : Key) : (importedKeys before owner).Perm (importedKeys after owner) := by
  unfold importedKeys
  rw [← names]
  exact ((order owner).filterMap _).map _

def sourceModule (b : Bundle Key) (owner : Key)
    (check : (Expr → Option (Key × Statement)) →
      ((dep : Key) → dep ∈ importedKeys b owner → Summary dep) → Summary owner) :
    ModuleOrder.Module Key Summary owner := ⟨importedKeys b owner,check (target b owner)⟩

theorem source_publication_agrees [DecidableEq Key] {Summary : Key → Type} (before after : Bundle Key)
    (order : ∀ key, (before.source key).Perm (after.source key)) (names : before.resolve = after.resolve)
    (ok : Admitted before)
    (check : (owner : Key) → (Expr → Option (Key × Statement)) →
      ((dep : Key) → dep ∈ importedKeys before owner → Summary dep) → Summary owner)
    {left right a b}
    (pa : ModuleOrder.Publishes (fun owner => sourceModule before owner (check owner)) left a)
    (pb : ModuleOrder.Publishes (fun owner => sourceModule after owner (fun resolve inputs =>
      check owner resolve (fun dep h => inputs dep ((imported_keys_perm _ _ order names owner).mem_iff.mp h)))) right b)
    (allA : ∀ key, ∃ value, a key = some value) (allB : ∀ key, ∃ value, b key = some value) : a = b := by
  refine ModuleOrder.reordered_imports_and_publication_agree (right := right) _ (importedKeys after)
    (fun owner => (imported_keys_perm _ _ order names owner).symm) pa ?_ allA allB
  have targets (key : Key) : target before key = target after key :=
    funext (static_target_reordered before after order names ok key)
  simpa only [sourceModule,ModuleOrder.Module.reorder,targets] using pb

private def memberName : RawName := ⟨0⟩
private def clockName : RawName := ⟨1⟩
private def clockAlias : RawName := ⟨2⟩
private def diskName : RawName := ⟨3⟩

private def declares (effect : Effect) : Statement :=
  .functionDef .proc memberName [] (some [effect]) none [] none false

private def exampleBundle (exposeDisk : Bool) : Bundle Nat where
  source
    | 0 => [.use [clockName] (some clockAlias),.use [diskName] none,declares .process]
    | 1 => [.export (declares .time)]
    | 2 => [if exposeDisk then .export (declares .fs) else declares .fs]
    | _ => []
  resolve := fun _ path =>
    if path = [clockName] then some 1 else if path = [diskName] then some 2 else none

private def promised (b : Bundle Nat) (expr : Expr) : Option (Nat × List Effect) := do
  let (key,.functionDef _ _ _ (some effects) _ _ _ _) ← target b 0 expr | none
  return (key,effects)

example :
    promised (exampleBundle true) (.ident memberName) = some (0,[.process]) ∧
    promised (exampleBundle true) (.field (.ident clockAlias) memberName) = some (1,[.time]) ∧
    promised (exampleBundle true) (.field (.ident clockName) memberName) = none ∧
    promised (exampleBundle true) (.field (.ident diskName) memberName) = some (2,[.fs]) ∧
    promised (exampleBundle false) (.field (.ident diskName) memberName) = none := by decide +kernel

end Xsh.Semantics.Effects.SourceOrder
