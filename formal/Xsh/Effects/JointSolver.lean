import Xsh.Effects.RecursiveSymbolic

namespace Xsh.Semantics.Effects.JointSolver

open Xsh.Core (EffectExpression SymbolicContract)
open RecursiveSymbolic (Graph Visit Callee Call)
open Solver.DiagnosticChain (Chain NoWorse choose noWorse_refl noWorse_trans noWorse_antisymm choice_bounds choice_source)

abbrev Diagnostics (n : Nat) := Solver.DiagnosticChain.State n

structure State (g : Graph n) where
  known : RecursiveSymbolic.State g.scope
  reasons : Diagnostics n

def Below {g : Graph n} (a b : State g) : Prop :=
  RecursiveSymbolic.Below a.known b.known ∧ ∀ i, NoWorse (b.reasons i) (a.reasons i)

private theorem choice_greatest {a b c : Option Chain} (ab : NoWorse a b) (ac : NoWorse a c) :
    NoWorse a (choose b c) := by
  rcases choice_source b c with left | right <;> simp_all

private theorem choice_mono {a b c d : Option Chain} (ac : NoWorse a c) (bd : NoWorse b d) :
    NoWorse (choose a b) (choose c d) :=
  choice_greatest (noWorse_trans (choice_bounds _ _).1 ac) (noWorse_trans (choice_bounds _ _).2 bd)

private theorem prefix_mono (name : String) {a b : Option Chain} (h : NoWorse a b) :
    NoWorse (a.map (Chain.prepend name)) (b.map (Chain.prepend name)) := by
  cases a <;> cases b <;> simp_all [NoWorse]
  exact Solver.DiagnosticChain.prepend_preferred name h

def readReason (s : Diagnostics n) : Callee n → Option Chain
  | .local i => s i
  | .external _ summary => summary.diagnostic
  | .declared _ => none

def localName (g : Graph n) : Callee n → Option String
  | .local i => some (g.names i)
  | _ => none

def reason (g : Graph n) (s : State g) (e : Call g.scope owner) : Option Chain :=
  let fromTarget := readReason s.reasons e.target
  let source : Specialization.Summary (e.target.parameters g.scope) :=
    ⟨e.target.expression _ s.known,fromTarget⟩
  (Specialization.acrossCall (Specialization.applyArguments source e.argument (g.names owner))
    (localName g e.target) e.capturesError).diagnostic

private theorem nonempty_mono {a b : Xsh.Core.EffectSet}
    (le : ∀ e, a.contains e = true → b.contains e = true) (ha : a ≠ .empty) : b ≠ .empty := by
  intro hb
  subst b
  apply ha
  apply Xsh.Core.EffectSet.ext_contains
  intro e
  cases h : a.contains e with
  | false => simp
  | true => exact (by simpa using le e h : False).elim

private theorem unknown_mono (g : Graph n) {a b : State g} (le : Below a b) (e : Call g.scope owner)
    (active : Specialization.specializesUnknown (e.target.expression _ a.known) e.argument = true) :
    Specialization.specializesUnknown (e.target.expression _ b.known) e.argument = true := by
  obtain ⟨i,mask,unknown⟩ := (Specialization.specializes_unknown_iff _ _).mp active
  exact (Specialization.specializes_unknown_iff _ _).mpr ⟨i,nonempty_mono
    (RecursiveSymbolic.target_mono g le.1 e.target (some i)) mask,unknown⟩

private theorem reason_mono (g : Graph n) {a b : State g} (le : Below a b) (e : Call g.scope owner) :
    NoWorse (reason g b e) (reason g a e) := by
  have target : NoWorse (readReason b.reasons e.target) (readReason a.reasons e.target) := by
    cases e.target with
    | «local» i => exact le.2 i
    | external => exact noWorse_refl _
    | declared => exact noWorse_refl _
  have proposal : NoWorse
      (if Specialization.specializesUnknown (e.target.expression _ b.known) e.argument then some ⟨g.names owner,[]⟩ else none)
      (if Specialization.specializesUnknown (e.target.expression _ a.known) e.argument then some ⟨g.names owner,[]⟩ else none) := by
    cases ha : Specialization.specializesUnknown (e.target.expression _ a.known) e.argument with
    | true => simp [unknown_mono g le e ha,noWorse_refl]
    | false => cases Specialization.specializesUnknown (e.target.expression _ b.known) e.argument <;> trivial
  have selected := choice_mono target proposal
  cases h : localName g e.target with
  | none => simpa [reason,Specialization.acrossCall,Specialization.applyArguments,h] using selected
  | some name => simpa [reason,Specialization.acrossCall,Specialization.applyArguments,h] using prefix_mono name selected

def update (g : Graph n) (s : State g) (v : Visit g) : State g :=
  ⟨RecursiveSymbolic.update g s.known v,
   fun i => if i = v.1 then choose (s.reasons i) (reason g s v.2) else s.reasons i⟩

private theorem refl (g : Graph n) (s : State g) : Below s s :=
  ⟨RecursiveSymbolic.below_refl _,fun _ => noWorse_refl _⟩

private theorem trans {g : Graph n} {a b c : State g} (ab : Below a b) (bc : Below b c) : Below a c :=
  ⟨RecursiveSymbolic.below_trans ab.1 bc.1,fun i => noWorse_trans (bc.2 i) (ab.2 i)⟩

private theorem antisymm {g : Graph n} {a b : State g} (ab : Below a b) (ba : Below b a) : a = b := by
  have k := RecursiveSymbolic.below_antisymm ab.1 ba.1
  have d : a.reasons = b.reasons := funext fun i => noWorse_antisymm (ba.2 i) (ab.2 i)
  cases a; cases b; simp_all

private theorem update_extends (g : Graph n) (s : State g) (v : Visit g) : Below s (update g s v) := by
  refine ⟨RecursiveSymbolic.update_extends g _ _,?_⟩
  intro i
  by_cases eq : i = v.1
  · simpa [update,eq] using (choice_bounds (s.reasons v.1) (reason g s v.2)).1
  · simp [update,eq,noWorse_refl]

def sourceReasons (target : Callee n) : List Chain :=
  match target with
  | .external _ summary => summary.diagnostic.toList
  | _ => []

def roots (g : Graph n) (seed : Diagnostics n) : List Chain :=
  (List.finRange n).flatMap fun i => [⟨g.names i,[]⟩] ++ (seed i).toList ++ (g.calls i).flatMap (fun e => sourceReasons e.target)

def vocabulary (g : Graph n) (seed : Diagnostics n) := (roots g seed).flatMap Chain.names

private def Allowed (words : List String) (bound : Nat) (c : Chain) : Prop :=
  c.names.length ≤ bound ∧ ∀ x ∈ c.names, x ∈ words

private theorem root_allowed (g : Graph n) (seed : Diagnostics n) (member : c ∈ roots g seed) :
    Allowed (vocabulary g seed) (vocabulary g seed).length c := by
  have sub : List.Sublist c.names (vocabulary g seed) := by
    generalize hr : roots g seed = rs at member
    unfold vocabulary
    rw [hr]
    clear hr
    induction rs with
    | nil => simp at member
    | cons first rest ih =>
      rw [List.flatMap_cons]
      rcases List.mem_cons.mp member with rfl | later
      · exact List.sublist_append_left ..
      · exact (ih later).trans (List.sublist_append_right ..)
  exact ⟨sub.length_le,sub.subset⟩

private theorem name_root (g : Graph n) (seed : Diagnostics n) (i : Fin n) : (⟨g.names i,[]⟩ : Chain) ∈ roots g seed := by
  apply List.mem_flatMap.mpr
  exact ⟨i,List.mem_finRange _,by simp⟩

private theorem seed_root (g : Graph n) (seed : Diagnostics n) (i : Fin n) (h : seed i = some c) : c ∈ roots g seed := by
  apply List.mem_flatMap.mpr
  exact ⟨i,List.mem_finRange _,by simp [h]⟩

private theorem external_root (g : Graph n) (seed : Diagnostics n) (e : Call g.scope i) (member : e ∈ g.calls i)
    (h : c ∈ sourceReasons e.target) : c ∈ roots g seed := by
  apply List.mem_flatMap.mpr
  exact ⟨i,List.mem_finRange _,List.mem_append_right _ (List.mem_flatMap.mpr ⟨e,member,h⟩)⟩

def present (d : Diagnostics n) := (List.finRange n).countP fun i => (d i).isSome

private def Admissible (g : Graph n) (seed : Diagnostics n) (d : Diagnostics n) : Prop :=
  ∀ i c, d i = some c → Allowed (vocabulary g seed) ((vocabulary g seed).length + present d) c

private theorem allowed_weaken {words : List String} {a b : Nat} (ok : Allowed words a c) (bound : a ≤ b) :
    Allowed words b c := ⟨Nat.le_trans ok.1 bound,ok.2⟩

private theorem seed_admissible (g : Graph n) (seed : Diagnostics n) : Admissible g seed seed := by
  intro i c h
  exact allowed_weaken (root_allowed g seed (seed_root g seed i h)) (by omega)

private theorem candidate_allowed (g : Graph n) (seed : Diagnostics n) (s : State g)
    (good : Admissible g seed s.reasons) (e : Call g.scope owner) (member : e ∈ g.calls owner)
    (got : reason g s e = some c) :
    Allowed (vocabulary g seed) ((vocabulary g seed).length + present s.reasons + 1) c := by
  let cap := (vocabulary g seed).length + present s.reasons
  let original := readReason s.reasons e.target
  let proposed : Option Chain := if Specialization.specializesUnknown (e.target.expression _ s.known) e.argument
    then some ⟨g.names owner,[]⟩ else none
  let chosen := choose original proposed
  have first (w : Chain) (h : original = some w) : Allowed (vocabulary g seed) cap w := by
    cases ht : e.target with
    | «local» i => exact good _ _ (by simpa [original,readReason,ht] using h)
    | declared => simp [original,readReason,ht] at h
    | external p summary =>
      have ext : w ∈ sourceReasons e.target := by
        simpa [sourceReasons,original,readReason,ht,Option.mem_toList] using h
      exact allowed_weaken (root_allowed g seed (external_root g seed e member ext)) (by simp [cap])
  have found (w : Chain) (h : chosen = some w) : Allowed (vocabulary g seed) cap w := by
    rcases choice_source original proposed with ha | hb
    · exact first w (ha.symm.trans h)
    · have eq : proposed = some w := hb.symm.trans h
      dsimp only [proposed] at eq
      split at eq
      · cases eq
        exact allowed_weaken (root_allowed g seed (name_root g seed owner)) (by simp [cap])
      · contradiction
  have passed : (match localName g e.target with
      | none => chosen | some name => chosen.map (Chain.prepend name)) = some c := got
  cases ht : e.target with
  | «local» i =>
    have pref : chosen.map (Chain.prepend (g.names i)) = some c := by simpa [localName,ht] using passed
    obtain ⟨w,atW,rfl⟩ := Option.map_eq_some_iff.mp pref
    have ok := found w atW
    have named := (root_allowed g seed (name_root g seed i)).2 (g.names i) (by simp [Chain.names])
    refine ⟨Nat.succ_le_succ ok.1,?_⟩
    intro x hx
    rcases List.mem_cons.mp hx with rfl | old
    · exact named
    · exact ok.2 x old
  | external | declared =>
    exact allowed_weaken (found _ (by simpa [localName,ht] using passed)) (by simp [cap])

private theorem present_imp {a b : Option Chain} (better : NoWorse b a) (h : a.isSome) : b.isSome := by
  cases a <;> cases b <;> simp_all [NoWorse]

private theorem update_admissible (g : Graph n) (seed : Diagnostics n) (s : State g)
    (v : Visit g) (valid : v.2 ∈ g.calls v.1) (ok : Admissible g seed s.reasons) :
    Admissible g seed (update g s v).reasons := by
  let next := (update g s v).reasons
  have more (i : Fin n) : (s.reasons i).isSome → (next i).isSome :=
    present_imp ((update_extends g s v).2 i)
  have count : present s.reasons ≤ present next := List.countP_mono_left (fun i _ => more i)
  intro i c result
  by_cases owner : i = v.1
  · subst i
    have eq : choose (s.reasons v.1) (reason g s v.2) = some c := by simpa [update] using result
    have legal : Allowed (vocabulary g seed) ((vocabulary g seed).length + present s.reasons + 1) c := by
      rcases choice_source (s.reasons v.1) (reason g s v.2) with h | h
      · exact allowed_weaken (ok _ _ (h.symm.trans eq)) (by omega)
      · exact candidate_allowed g seed s ok v.2 valid (h.symm.trans eq)
    cases old : s.reasons v.1 with
    | none =>
      have increased : present s.reasons < present next := Solver.countP_strict_of_member
        (fun j _ => more j) (List.mem_finRange v.1) (by simp [old]) (by change ((update g s v).reasons v.1).isSome = true; rw [result]; rfl)
      exact allowed_weaken legal (by change _ ≤ (vocabulary g seed).length + present next; omega)
    | some previous =>
      have le := (update_extends g s v).2 v.1
      rw [old,result] at le
      have len : c.names.length ≤ previous.names.length := by rcases le with short | same; exact Nat.le_of_lt short; exact Nat.le_of_eq same.1
      exact ⟨Nat.le_trans len (Nat.le_trans (ok _ _ old).1 (Nat.add_le_add_left count _)),legal.2⟩
  · exact allowed_weaken (ok _ _ (by simpa [update,owner] using result)) (Nat.add_le_add_left count _)

private def chains (words : List String) : Nat → List Chain
  | 0 => []
  | k+1 =>
    words.map (fun w => ⟨w,[]⟩) ++ words.flatMap (fun w => (chains words k).map (Chain.prepend w))

private theorem chains_complete (words : List String) (k : Nat) (c : Chain) (allowed : Allowed words k c) :
    c ∈ chains words k := by
  induction k generalizing c with
  | zero => obtain ⟨bound,_⟩ := allowed; simp [Chain.names] at bound
  | succ k ih =>
    obtain ⟨first,tail⟩ := c
    have firstIn := allowed.2 first List.mem_cons_self
    cases tail with
    | nil => exact List.mem_append_left _ (List.mem_map.mpr ⟨first,firstIn,rfl⟩)
    | cons second rest =>
      let inner : Chain := ⟨second,rest⟩
      have inside : Allowed words k inner := ⟨Nat.le_of_succ_le_succ allowed.1,fun x h => allowed.2 x (List.mem_cons_of_mem _ h)⟩
      exact List.mem_append_right _ (List.mem_flatMap.mpr ⟨first,firstIn,List.mem_map.mpr ⟨inner,ih _ inside,rfl⟩⟩)

def pool (g : Graph n) (seed : Diagnostics n) := chains (vocabulary g seed) ((vocabulary g seed).length + n)

private theorem in_pool (g : Graph n) (seed d : Diagnostics n) (allowed : Admissible g seed d) (atNode : d i = some c) :
    c ∈ pool g seed := by
  have limit : present d ≤ n := by simpa [present] using (List.countP_le_length (p := fun j => (d j).isSome) (l := List.finRange n))
  exact chains_complete _ _ _ (allowed_weaken (allowed i c atNode) (Nat.add_le_add_left limit _))

private def comparisons (g : Graph n) (seed : Diagnostics n) :=
  (List.finRange n).flatMap fun i => (pool g seed).map (Prod.mk i)

private noncomputable def covered (d : Diagnostics n) (pair : Fin n × Chain) : Bool := by
  classical exact decide (NoWorse (d pair.1) (some pair.2))

private theorem covered_iff (d : Diagnostics n) (pair : Fin n × Chain) :
    covered d pair = true ↔ NoWorse (d pair.1) (some pair.2) := by
  classical simp [covered]

private noncomputable def rank (g : Graph n) (seed : Diagnostics n) (s : State g) :=
  Solver.stateRank (RecursiveSymbolic.asFacts g.scope s.known) + (comparisons g seed).countP (covered s.reasons)

def limit (g : Graph n) (seed : Diagnostics n) :=
  RecursiveSymbolic.limit g + (comparisons g seed).length

private theorem rank_bound (g : Graph n) (seed : Diagnostics n) (s : State g) : rank g seed s ≤ limit g seed :=
  Nat.add_le_add (Solver.stateRank_bounded _) List.countP_le_length

private theorem rank_strict (g : Graph n) (seed : Diagnostics n) {a b : State g} (ab : Below a b)
    (ok : Admissible g seed b.reasons) (different : a ≠ b) : rank g seed a < rank g seed b := by
  classical
  have yes (pair : Fin n × Chain) : covered a.reasons pair = true → covered b.reasons pair = true :=
    fun h => (covered_iff _ _).mpr (noWorse_trans (ab.2 _) ((covered_iff _ _).mp h))
  have fm := RecursiveSymbolic.facts_mono _ ab.1
  by_cases same : a.known = b.known
  · have witness : ∃ i, ¬ NoWorse (a.reasons i) (b.reasons i) := by
      apply Classical.byContradiction
      intro no
      have rev : Below b a := ⟨by rw [same]; exact RecursiveSymbolic.below_refl _,fun i => Classical.byContradiction (fun h => no ⟨i,h⟩)⟩
      exact different (antisymm ab rev)
    obtain ⟨i,missing⟩ := witness
    cases hb : b.reasons i with
    | none => cases ha : a.reasons i <;> simp_all [NoWorse]
    | some c =>
      have mem : (i,c) ∈ comparisons g seed := List.mem_flatMap.mpr ⟨i,List.mem_finRange _,List.mem_map.mpr ⟨c,in_pool g seed _ ok hb,rfl⟩⟩
      have bad : covered a.reasons (i,c) = false := by
        cases h : covered a.reasons (i,c) with
        | false => rfl
        | true => exact (missing (by simpa [hb] using (covered_iff _ _).mp h)).elim
      have good : covered b.reasons (i,c) = true := (covered_iff _ _).mpr (by simpa [hb] using noWorse_refl (some c))
      have inc := Solver.countP_strict_of_member (fun pair _ => yes pair) mem bad good
      simpa [rank,same] using inc
  · have inc := Solver.stateRank_strict_of_ne fm (fun h => same (RecursiveSymbolic.faithful _ h))
    exact Nat.add_lt_add_of_lt_of_le inc (List.countP_mono_left (fun pair _ => yes pair))

def initial (g : Graph n) (seed : Diagnostics n) : State g := ⟨g.direct,seed⟩

def sweep (g : Graph n) (s : State g) (visits : List (Visit g)) := visits.foldl (update g) s

def runs (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g)) : Nat → State g
  | 0 => initial g seed
  | k+1 => sweep g (runs g seed order k) (order k)

private theorem sweep_valid (g : Graph n) (seed : Diagnostics n) (visits : List (Visit g)) (s : State g)
    (valid : ∀ v ∈ visits, v.2 ∈ g.calls v.1) (ok : Admissible g seed s.reasons) :
    Admissible g seed (sweep g s visits).reasons := by
  induction visits generalizing s with
  | nil => exact ok
  | cons v rest ih =>
    exact ih _ (fun w h => valid w (List.mem_cons_of_mem _ h)) (update_admissible g seed s v (valid _ List.mem_cons_self) ok)

private theorem runs_valid (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) (k : Nat) : Admissible g seed (runs g seed order k).reasons := by
  induction k with
  | zero => exact seed_admissible g seed
  | succ k ih => exact sweep_valid g seed _ _ (fun v hv => (all k _ _).mp hv) ih

private theorem sweep_extends (g : Graph n) (s : State g) (visits : List (Visit g)) : Below s (sweep g s visits) := by
  induction visits generalizing s with
  | nil => exact refl _ _
  | cons v rest ih => exact trans (update_extends g s v) (ih _)

private theorem update_mono (g : Graph n) {a b : State g} (ab : Below a b) (v : Visit g) :
    Below (update g a v) (update g b v) := by
  constructor
  · intro i pos ef h
    by_cases eq : v.1 = i
    · subst i
      simp [update,RecursiveSymbolic.update,RecursiveSymbolic.union_slot] at h ⊢
      rcases h with old | fresh
      · exact .inl (ab.1 _ _ _ old)
      · exact .inr (RecursiveSymbolic.contribution_mono g ab.1 v.2 _ _ fresh)
    · simpa [update,RecursiveSymbolic.update,eq] using ab.1 i pos ef (by simpa [update,RecursiveSymbolic.update,eq] using h)
  · intro i
    by_cases eq : i = v.1
    · subst i
      simpa [update] using choice_mono (ab.2 v.1) (reason_mono g ab v.2)
    · simpa [update,eq] using ab.2 i

def Closed (g : Graph n) (seed : Diagnostics n) (s : State g) : Prop :=
  Below (initial g seed) s ∧ ∀ v : Visit g, v.2 ∈ g.calls v.1 → update g s v = s

def Least (g : Graph n) (seed : Diagnostics n) (s : State g) : Prop :=
  Closed g seed s ∧ ∀ other, Closed g seed other → Below s other

private theorem prefix_fixed (g : Graph n) (s : State g) (visits : List (Visit g)) (eq : sweep g s visits = s)
    (v : Visit g) (member : v ∈ visits) : update g s v = s := by
  induction visits generalizing s with
  | nil => simp at member
  | cons head tail ih =>
    have above := sweep_extends g (update g s head) tail
    change Below (update g s head) (sweep g s (head :: tail)) at above
    rw [eq] at above
    have fixed := antisymm above (update_extends g s head)
    rcases List.mem_cons.mp member with rfl | later
    · exact fixed
    · apply ih s _ later
      change sweep g (update g s head) tail = s at eq
      simpa [fixed] using eq

private theorem below_closed (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) {other} (closed : Closed g seed other) (k : Nat) :
    Below (runs g seed order k) other := by
  have fold (visits : List (Visit g)) (valid : ∀ v ∈ visits, v.2 ∈ g.calls v.1) (s : State g) (sub : Below s other) :
      Below (sweep g s visits) other := by
    induction visits generalizing s with
    | nil => exact sub
    | cons head tail ih =>
      have next := update_mono g sub head
      rw [closed.2 head (valid _ List.mem_cons_self)] at next
      exact ih (fun w hw => valid w (List.mem_cons_of_mem _ hw)) _ next
  induction k with
  | zero => exact closed.1
  | succ k ih => exact fold _ (fun v h => (all k _ _).mp h) _ ih

private theorem runs_mono (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g)) (i j : Nat) (ij : i ≤ j) :
    Below (runs g seed order i) (runs g seed order j) := by
  induction ij with
  | refl => exact refl _ _
  | step h ih => exact trans ih (sweep_extends g _ _)

theorem complete_passes_solve (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) :
    (∀ k, runs g seed order (k+1) = runs g seed order k → Least g seed (runs g seed order k)) ∧
    ∀ k, limit g seed ≤ k → Least g seed (runs g seed order k) := by
  have early (k : Nat) (stop : runs g seed order (k+1) = runs g seed order k) : Least g seed (runs g seed order k) :=
    ⟨⟨runs_mono g seed order 0 k (Nat.zero_le _),fun v hv =>
      prefix_fixed g _ _ stop v ((all k _ _).mpr hv)⟩,fun _ closed => below_closed g seed order all closed k⟩
  refine ⟨early,?_⟩
  intro k enough
  have stops : ∃ i ≤ limit g seed, runs g seed order (i+1) = runs g seed order i := by
    apply Classical.byContradiction
    intro absent
    let value := fun i => rank g seed (runs g seed order i)
    have grows (i : Nat) (hi : i ≤ limit g seed + 1) : i ≤ value i := by
      induction i with
      | zero => omega
      | succ i ih =>
        have strict : value i < value (i+1) := rank_strict g seed (sweep_extends g _ _) (runs_valid g seed order all (i+1))
          (fun eq => absent ⟨i,by omega,eq.symm⟩)
        have prev := ih (by omega)
        omega
    have high := grows (limit g seed+1) (Nat.le_refl _)
    have low : value (limit g seed+1) ≤ limit g seed := rank_bound g seed _
    omega
  obtain ⟨i,within,stop⟩ := stops
  have least := early i stop
  have eq := antisymm (below_closed g seed order all least.1 k) (runs_mono g seed order i k (Nat.le_trans within enough))
  rw [eq]
  exact least

theorem complete_orders_agree (g : Graph n) (seed : Diagnostics n) (a b : Nat → List (Visit g))
    (ca : ∀ k, RecursiveSymbolic.Complete g (a k)) (cb : ∀ k, RecursiveSymbolic.Complete g (b k))
    (i j : Nat) (hi : limit g seed ≤ i) (hj : limit g seed ≤ j) : runs g seed a i = runs g seed b j := by
  have left := (complete_passes_solve g seed a ca).2 i hi
  have right := (complete_passes_solve g seed b cb).2 j hj
  exact antisymm (left.2 _ right.1) (right.2 _ left.1)

private def label (name : Option String) (d : Option Chain) :=
  match name with
  | none => d
  | some s => d.map (Chain.prepend s)

private theorem label_mono (name : Option String) {a b : Option Chain} (h : NoWorse a b) :
    NoWorse (label name a) (label name b) := by
  cases name with
  | none => exact h
  | some s => exact prefix_mono s h

private theorem label_choice (name : Option String) (s a b : Option Chain) :
    NoWorse s (label name (choose a b)) ↔ NoWorse s (label name a) ∧ NoWorse s (label name b) := by
  constructor
  · intro h
    exact ⟨noWorse_trans h (label_mono _ (choice_bounds _ _).1),noWorse_trans h (label_mono _ (choice_bounds _ _).2)⟩
  · intro pair
    rcases choice_source a b with eq | eq <;> simp_all

def Respects (g : Graph n) (seed : Diagnostics n) (s : State g) : Prop :=
  Below (initial g seed) s ∧ ∀ (i : Fin n) (e : Call g.scope i), e ∈ g.calls i →
    (∀ pos effect, (e.capturesError = false ∨ effect ≠ .error) →
      ((pos = none ∧ (e.target.expression _ s.known).direct.contains effect = true) ∨
        ∃ j expr, e.argument j = .known expr ∧ ((e.target.expression _ s.known).coefficients.get j).contains effect = true ∧
          (Specialization.slot expr pos).contains effect = true) → (Specialization.slot (s.known i) pos).contains effect = true) ∧
    NoWorse (s.reasons i) (label (localName g e.target) (readReason s.reasons e.target)) ∧
    (∀ j, (e.target.expression _ s.known).coefficients.get j ≠ Xsh.Core.EffectSet.empty → e.argument j = .unknown →
      NoWorse (s.reasons i) (label (localName g e.target) (some ⟨g.names i,[]⟩)))

private theorem known_requirement (g : Graph n) (s : State g) (e : Call g.scope i) :
    RecursiveSymbolic.LeExpr (RecursiveSymbolic.contribution g s.known e) (s.known i) ↔
    ∀ pos effect, (e.capturesError = false ∨ effect ≠ .error) →
      ((pos = none ∧ (e.target.expression _ s.known).direct.contains effect = true) ∨
        ∃ j expr, e.argument j = .known expr ∧ ((e.target.expression _ s.known).coefficients.get j).contains effect = true ∧
          (Specialization.slot expr pos).contains effect = true) → (Specialization.slot (s.known i) pos).contains effect = true := by
  let source : Specialization.Summary _ := ⟨e.target.expression _ s.known,none⟩
  have rule := (Specialization.checked_call_transfer source (fun j => some (e.argument j)) e.argument (g.names i)
    (List.finRange _) List.mem_finRange (fun _ _ => rfl) none e.capturesError).2
  exact ⟨fun h p ef cap src => h p ef ((rule p ef).mpr ⟨cap,src⟩),
    fun h p ef member => let ⟨cap,src⟩ := (rule p ef).mp member; h p ef cap src⟩

private theorem diagnostic_requirement (g : Graph n) (s : State g) (e : Call g.scope i) :
    NoWorse (s.reasons i) (reason g s e) ↔
      NoWorse (s.reasons i) (label (localName g e.target) (readReason s.reasons e.target)) ∧
      (∀ j, (e.target.expression _ s.known).coefficients.get j ≠ Xsh.Core.EffectSet.empty → e.argument j = .unknown →
        NoWorse (s.reasons i) (label (localName g e.target) (some ⟨g.names i,[]⟩))) := by
  change NoWorse _ (label _ (choose _ (if Specialization.specializesUnknown _ _ then _ else _))) ↔ _
  rw [label_choice]
  apply and_congr_right
  intro _
  cases h : Specialization.specializesUnknown (e.target.expression _ s.known) e.argument with
  | true =>
    obtain ⟨j,mask,unknown⟩ := (Specialization.specializes_unknown_iff _ _).mp h
    exact ⟨fun x _ _ _ => x, fun all => all j mask unknown⟩
  | false =>
    refine ⟨fun _ j mask unknown => ?_,fun _ => ?_⟩
    · have contradiction := (Specialization.specializes_unknown_iff _ _).mpr ⟨j,mask,unknown⟩
      simp [h] at contradiction
    · cases localName g e.target <;> cases s.reasons i <;> trivial

theorem closed_iff_respects (g : Graph n) (seed : Diagnostics n) (s : State g) :
    Closed g seed s ↔ Respects g seed s := by
  constructor
  · rintro ⟨direct,fixed⟩
    refine ⟨direct,fun i e valid => ?_⟩
    have eq := fixed ⟨i,e⟩ valid
    have known := congrFun (congrArg State.known eq) i
    simp [update,RecursiveSymbolic.update] at known
    have le : RecursiveSymbolic.LeExpr (RecursiveSymbolic.contribution g s.known e) (s.known i) := by
      intro p ef h
      have u := (RecursiveSymbolic.union_slot (s.known i) _ p ef).mpr (.inr h)
      rwa [known] at u
    have diag := congrFun (congrArg State.reasons eq) i
    simp [update] at diag
    have d := (choice_bounds (s.reasons i) (reason g s e)).2
    rw [diag] at d
    exact ⟨(known_requirement _ _ _).mp le,(diagnostic_requirement _ _ _).mp d⟩
  · rintro ⟨direct,requirements⟩
    refine ⟨direct,fun v valid => antisymm ?_ (update_extends g s v)⟩
    obtain ⟨known,diag⟩ := requirements v.1 v.2 valid
    constructor
    · intro i p ef h
      by_cases eq : v.1 = i
      · subst i
        simp [update,RecursiveSymbolic.update,RecursiveSymbolic.union_slot] at h
        exact h.elim id ((known_requirement _ _ _).mpr known p ef)
      · simpa [update,RecursiveSymbolic.update,eq] using h
    · intro i
      by_cases eq : i = v.1
      · subst i
        simpa [update] using choice_greatest (noWorse_refl (s.reasons v.1)) ((diagnostic_requirement _ _ _).mpr diag)
      · simp [update,eq,noWorse_refl]

theorem inferred_summary_contract (g : Graph n) (seed : Diagnostics n)
    (order : Nat → List (Visit g)) (complete : ∀ k, RecursiveSymbolic.Complete g (order k)) :
    let answer := runs g seed order (limit g seed)
    Respects g seed answer ∧
    (∀ s, Respects g seed s → Below answer s) ∧
    (∀ k, runs g seed order (k+1) = runs g seed order k → runs g seed order k = answer) ∧
    ∀ k, limit g seed ≤ k → runs g seed order (k+1) = runs g seed order k := by
  dsimp only
  have solved := complete_passes_solve g seed order complete
  have answer := solved.2 _ (Nat.le_refl _)
  refine ⟨(closed_iff_respects _ _ _).mp answer.1,fun s legal => answer.2 s ((closed_iff_respects _ _ _).mpr legal),?_,?_⟩
  · intro k stop
    have atK := solved.1 k stop
    exact antisymm (atK.2 _ answer.1) (answer.2 _ atK.1)
  · intro k enough
    exact complete_orders_agree g seed order order complete complete _ _ (by omega) enough

def callChain (g : Graph n) (target : Callee n) (tail : Chain) : Chain :=
  match target with
  | .local j => tail.prepend (g.names j)
  | _ => tail

inductive DiagnosticRoute (g : Graph n) (seed : Diagnostics n) (known : RecursiveSymbolic.State g.scope) :
    Fin n → Chain → Prop where
  | direct : seed i = some c → DiagnosticRoute g seed known i c
  | follows (e : Call g.scope i) : e ∈ g.calls i → e.target = .local j →
      DiagnosticRoute g seed known j c → DiagnosticRoute g seed known i (c.prepend (g.names j))
  | imported (e : Call g.scope i) : e ∈ g.calls i → e.target = .external p summary →
      summary.diagnostic = some c → DiagnosticRoute g seed known i c
  | unknownArgument (e : Call g.scope i) : e ∈ g.calls i →
      Specialization.specializesUnknown (e.target.expression _ known) e.argument = true →
      DiagnosticRoute g seed known i (callChain g e.target ⟨g.names i,[]⟩)

private theorem label_some (g : Graph n) (t : Callee n) (c : Chain) :
    label (localName g t) (some c) = some (callChain g t c) := by cases t <;> rfl

private theorem no_worse_than_route (g : Graph n) (seed : Diagnostics n) (s : State g)
    (respects : Respects g seed s) {i c} (route : DiagnosticRoute g seed s.known i c) :
    NoWorse (s.reasons i) (some c) := by
  induction route with
  | @direct i c h => simpa only [initial,h] using respects.1.2 i
  | follows e member target _ ih =>
    have edge := (respects.2 _ e member).2.1
    rw [target] at edge
    exact noWorse_trans edge (prefix_mono _ ih)
  | imported e member target source =>
    have edge := (respects.2 _ e member).2.1
    simpa [target,readReason,localName,label,source] using edge
  | unknownArgument e member active =>
    obtain ⟨j,mask,arg⟩ := (Specialization.specializes_unknown_iff _ _).mp active
    simpa only [label_some] using (respects.2 _ e member).2.2 j mask arg

private def Attained (g : Graph n) (seed : Diagnostics n) (final : State g) (s : State g) :=
  Below s final ∧ ∀ i c, s.reasons i = some c → DiagnosticRoute g seed final.known i c

private theorem reason_attained (g : Graph n) (seed : Diagnostics n) {s final : State g}
    (ok : Attained g seed final s) (e : Call g.scope i) (member : e ∈ g.calls i) (c : Chain)
    (produced : reason g s e = some c) : DiagnosticRoute g seed final.known i c := by
  let inherited := readReason s.reasons e.target
  let proposal : Option Chain := if Specialization.specializesUnknown (e.target.expression _ s.known) e.argument then some ⟨g.names i,[]⟩ else none
  change label (localName g e.target) (choose inherited proposal) = some c at produced
  rcases choice_source inherited proposal with fromTarget | fromOpaque
  · rw [fromTarget] at produced
    cases target : e.target with
    | «local» j =>
      cases reason : s.reasons j with
      | none => simp [inherited,target,localName,readReason,reason,label] at produced
      | some d =>
        simp [inherited,target,localName,readReason,reason,label] at produced
        exact produced ▸ DiagnosticRoute.follows e member target (ok.2 _ _ reason)
    | external p summary =>
      exact .imported e member target (by simpa [inherited,target,localName,readReason,label] using produced)
    | declared => simp [inherited,target,localName,readReason,label] at produced
  · rw [fromOpaque] at produced
    by_cases active : Specialization.specializesUnknown (e.target.expression _ s.known) e.argument = true
    · have same : callChain g e.target ⟨g.names i,[]⟩ = c := by simpa [proposal,active,label_some] using produced
      exact same ▸ DiagnosticRoute.unknownArgument e member (unknown_mono g ok.1 e active)
    · cases h : localName g e.target <;> simp [proposal,active,h,label] at produced

private theorem update_attained (g : Graph n) (seed : Diagnostics n) {s final : State g}
    (closed : Closed g seed final) (ok : Attained g seed final s) (v : Visit g)
    (member : v.2 ∈ g.calls v.1) : Attained g seed final (update g s v) := by
  refine ⟨closed.2 v member ▸ update_mono g ok.1 v,?_⟩
  intro i c produced
  by_cases same : i = v.1
  · subst i
    change (if v.1 = v.1 then _ else _) = some c at produced
    simp only [ite_true] at produced
    rcases choice_source (s.reasons v.1) (reason g s v.2) with old | fresh
    · exact ok.2 _ c (old.symm.trans produced)
    · exact reason_attained g seed ok v.2 member c (fresh.symm.trans produced)
  · exact ok.2 _ c (by simpa [update,same] using produced)

theorem inferred_diagnostic_routes (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) :
    let answer := runs g seed order (limit g seed)
    (∀ i c, answer.reasons i = some c → DiagnosticRoute g seed answer.known i c) ∧
    (∀ i c, DiagnosticRoute g seed answer.known i c → NoWorse (answer.reasons i) (some c)) := by
  let answer := runs g seed order (limit g seed)
  have closed : Closed g seed answer := ((complete_passes_solve g seed order all).2 _ (Nat.le_refl _)).1
  have iterate (k : Nat) : Attained g seed answer (runs g seed order k) := by
    induction k with
    | zero => exact ⟨closed.1,fun _ _ h => .direct h⟩
    | succ k ih =>
      have sweep_ok (visits : List (Visit g)) (valid : ∀ v ∈ visits, v.2 ∈ g.calls v.1)
          (s : State g) (ok : Attained g seed answer s) : Attained g seed answer (sweep g s visits) := by
        induction visits generalizing s with
        | nil => exact ok
        | cons v rest next =>
          exact next (fun w hw => valid w (List.mem_cons_of_mem _ hw)) _ (update_attained g seed closed ok v (valid v List.mem_cons_self))
      exact sweep_ok (order k) (fun v hv => (all k _ _).mp hv) _ ih
  exact ⟨(iterate _).2,fun _ _ => no_worse_than_route g seed answer ((closed_iff_respects _ _ _).mp closed)⟩

theorem diagnostic_iff_preferred_route (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) (i : Fin n) :
    let answer := runs g seed order (limit g seed)
    (answer.reasons i = none ↔ ∀ c, ¬ DiagnosticRoute g seed answer.known i c) ∧
    (∀ c, answer.reasons i = some c ↔ DiagnosticRoute g seed answer.known i c ∧
      ∀ d, DiagnosticRoute g seed answer.known i d → Solver.DiagnosticChain.Preferred c d) := by
  dsimp only
  obtain ⟨attained,best⟩ := inferred_diagnostic_routes g seed order all
  cases selected : (runs g seed order (limit g seed)).reasons i with
  | none =>
    have absent c (route : DiagnosticRoute g seed (runs g seed order (limit g seed)).known i c) : False := by
      simpa [selected,NoWorse] using best i c route
    exact ⟨⟨fun _ => absent,fun _ => rfl⟩,fun c => ⟨by simp,fun h => (absent c h.1).elim⟩⟩
  | some found =>
    have actual := attained i found selected
    refine ⟨⟨by simp,fun h => (h found actual).elim⟩,fun c => ⟨?_,?_⟩⟩
    · intro same
      have equal : found = c := Option.some.inj same
      subst c
      exact ⟨actual,fun d route => by simpa [selected,NoWorse] using best i d route⟩
    · intro h
      exact noWorse_antisymm (by simpa [selected] using best i c h.1) (h.2 found actual)

private def controlGraph (forward : Bool) : Graph 3 where
  scope := fun _ => 1
  names := fun i => if i = 0 then "consumer" else if i = 1 then "middle" else "leaf"
  direct := fun i => if i = 2 then (EffectExpression.parameter 0).union (.finite (Xsh.Core.EffectSet.ofList [.time,.error])) else .finite .empty
  calls := fun i =>
    if i = 0 then [⟨.local 1, fun _ => .unknown,true⟩]
    else if i = 1 ∧ forward then [⟨.local 2, fun _ => .known (.parameter 0),false⟩]
    else []

private def controlRun (forward : Bool) (rounds : Nat) :=
  runs (controlGraph forward) (fun _ => none)
    (fun _ => RecursiveSymbolic.visitsByNode _ [0,1,2]) rounds

theorem late_unknown_after_specialization :
    (controlRun true 1).reasons 0 = none ∧
    (controlRun true 2).reasons 0 = some ⟨"middle",["consumer"]⟩ ∧
    ((controlRun true 2).known 0).direct.contains .time = true ∧
    ((controlRun true 2).known 0).direct.contains .error = false ∧
    (controlRun false 2).reasons 0 = none ∧
    ((controlRun false 2).known 0).direct.contains .time = false := by decide +kernel

end Xsh.Semantics.Effects.JointSolver

namespace Xsh.Effects.JointSolver

open Xsh.Semantics.Effects
open Xsh.Semantics.Effects.JointSolver
open RecursiveSymbolic (Graph Visit)

theorem recursive_summary_least_solution (graph : Graph n) (seed : Diagnostics n) :
    ∃ solution : State graph,
      Respects graph seed solution ∧
      (∀ candidate, Respects graph seed candidate → Below solution candidate) ∧
      ∀ (visits : Nat → List (Visit graph)), (∀ k, RecursiveSymbolic.Complete graph (visits k)) →
        (∀ k, limit graph seed ≤ k → runs graph seed visits k = solution) ∧
        (∀ k, runs graph seed visits (k+1) = runs graph seed visits k → runs graph seed visits k = solution) := by
  let baseline := fun (_ : Nat) => RecursiveSymbolic.visitsByNode graph (List.finRange n)
  have complete : ∀ k, RecursiveSymbolic.Complete graph (baseline k) :=
    fun _ => RecursiveSymbolic.complete_declarations _ _ List.mem_finRange
  obtain ⟨respects,least,_,_⟩ := inferred_summary_contract graph seed baseline complete
  refine ⟨_,respects,least,fun visits all => ?_⟩
  have bounded := fun k (enough : limit graph seed ≤ k) =>
    complete_orders_agree graph seed visits baseline all complete k _ enough (Nat.le_refl _)
  exact ⟨bounded,fun k stop => ((inferred_summary_contract graph seed visits all).2.2.1 k stop).trans
    (bounded _ (Nat.le_refl _))⟩

end Xsh.Effects.JointSolver
