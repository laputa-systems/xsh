import Xsh.Proofs.Core.Control
import Xsh.Core.CleanupOrder

namespace Xsh.Proofs.Core.DeferredSelection

open Xsh.Core Xsh.Core.CleanupOrder Xsh.Semantics.CoreControl Xsh.Semantics.CoreWorld

variable {Declaration Identity Source : Type}

private def kindOf (entry : Deferred Declaration Identity Source) : Kind :=
  match entry.kind with
  | .exit => .always
  | .error => .onError

variable (outcome : Deferred Declaration Identity Source → Outcome)

def actionsOf (entries : List (Deferred Declaration Identity Source)) : List Action :=
  entries.reverse.map fun entry => ⟨kindOf entry, outcome entry⟩

private def skip (flag : Bool) (entry : Deferred Declaration Identity Source) : Bool :=
  decide (entry.kind = .error ∧ flag = false)

private theorem nextDue_prefix (older suffix : List Action) (next : Nat) (bound : next ≤ older.length) (flag : Bool) :
    nextDue (older ++ suffix) next flag = nextDue older next flag := by
  induction next with
  | zero => rfl
  | succ n ih =>
    have small : n < older.length := by omega
    simp only [nextDue, List.getElem?_append_left small]
    split
    · rfl
    · exact ih (by omega)

private theorem nextDue_suffix (entries : List (Deferred Declaration Identity Source)) (flag : Bool) :
    nextDue (actionsOf outcome entries) entries.length flag =
      ((entries.dropWhile (skip flag)).head?).map (fun _ => (entries.dropWhile (skip flag)).tail.length) := by
  induction entries with
  | nil => rfl
  | cons entry rest ih =>
    have size : (actionsOf outcome rest).length = rest.length := by simp [actionsOf]
    have last : (actionsOf outcome rest ++ [⟨kindOf entry, outcome entry⟩])[rest.length]? = some ⟨kindOf entry, outcome entry⟩ := by
      rw [← size, List.getElem?_append_right (by omega)]
      simp
    change nextDue (actionsOf outcome (entry :: rest)) (rest.length + 1) flag = _
    have append : actionsOf outcome (entry :: rest) = actionsOf outcome rest ++ [⟨kindOf entry, outcome entry⟩] := by simp [actionsOf]
    rw [append, nextDue, last]
    cases kind : entry.kind <;> cases flag <;>
      simp [kindOf, kind, skip, nextDue_prefix (actionsOf outcome rest) _ rest.length (by omega), ih] at *

private theorem runDeferred_selected [DecidableEq Declaration] {world : World Declaration Identity Source}
    (machine : Machine world) (entries : List (Deferred Declaration Identity Source)) (fuel : Nat) (status : Exec world) :
    runDeferred machine (fuel + (entries.takeWhile (skip (exitsWithError status))).length) status entries =
      runDeferred machine fuel status (entries.dropWhile (skip (exitsWithError status))) := by
  induction entries with
  | nil => simp
  | cons entry rest ih =>
    by_cases skipped : entry.kind = .error ∧ exitsWithError status = false
    · have skippedEntry : skip (exitsWithError status) entry = true := by simp [skip, skipped]
      simp only [List.takeWhile_cons, List.dropWhile_cons, skippedEntry, ↓reduceIte, List.length_cons, Nat.add_succ]
      rw [Control.errdefer_skipped machine _ status entry rest skipped.1 skipped.2]
      exact ih
    · simp [skip, skipped]

theorem runDeferred_at_selected_cursor [DecidableEq Declaration] {world : World Declaration Identity Source}
    (machine : Machine world) (entries : List (Deferred Declaration Identity Source)) (fuel : Nat) (status : Exec world) :
    let cursor := nextDue (actionsOf outcome entries) entries.length (exitsWithError status)
    let skipped := entries.length - (cursor.map Nat.succ).getD 0
    runDeferred machine (fuel + skipped) status entries = runDeferred machine fuel status (entries.drop skipped) := by
  dsimp only
  let clean := skip (Declaration := Declaration) (Identity := Identity) (Source := Source) (exitsWithError status)
  have splitStack : entries.takeWhile clean ++ entries.dropWhile clean = entries := List.takeWhile_append_dropWhile
  have lengths := congrArg List.length splitStack
  simp only [List.length_append] at lengths
  have remaining : ((nextDue (actionsOf outcome entries) entries.length (exitsWithError status)).map Nat.succ).getD 0 =
      (entries.dropWhile clean).length := by
    rw [nextDue_suffix]
    change (((entries.dropWhile clean).head?.map _).map Nat.succ).getD 0 = _
    cases entries.dropWhile clean <;> rfl
  rw [remaining, show entries.length - (entries.dropWhile clean).length = (entries.takeWhile clean).length by omega]
  have drop : entries.drop (entries.takeWhile clean).length = entries.dropWhile clean := by
    calc
      _ = (entries.takeWhile clean ++ entries.dropWhile clean).drop (entries.takeWhile clean).length :=
        congrArg (List.drop (entries.takeWhile clean).length) splitStack.symm
      _ = _ := List.drop_left
  rw [drop]
  exact runDeferred_selected machine entries fuel status

end Xsh.Proofs.Core.DeferredSelection
