From Coq Require Import ZArith List.
Open Scope Z_scope.
(* Apply the stride before clipping, including when its origin is
   outside the storage type. No representation as an interval list. *)
Definition progression a b stride z :=
  z <= b /\ exists n:Z, 0 <= n /\ z = a+n*stride.
Definition withinType lo hi a upper stride z :=
  lo <= z <= hi /\ progression a (match upper with Some b => b | None => hi end) stride z.
Definition allConditions {A} (conditions:list (A -> Prop)) (v:A) :=
  forall P, In P conditions -> P v.
Definition startsWith {A} (p s:list A) := exists r, s = p ++ r.
Definition endsWith {A} (p s:list A) := exists l, s = l ++ p.
Definition containsPart {A} (p s:list A) := exists l r, s = l ++ p ++ r.

Record clause := Clause {
  leftEnd : option Z; rightEnd : option Z;
  includeLeft : bool; includeRight : bool; stepSize : Z }.
Definition origin lo c :=
  match leftEnd c with None => lo | Some x => if includeLeft c then x else x+1 end.
Definition ceiling hi c :=
  match rightEnd c with None => hi | Some x => if includeRight c then x else x-1 end.
Definition alternative lo hi c z := progression (origin lo c) (ceiling hi c) (stepSize c) z.
Definition alternatives lo hi cs z :=
  lo <= z <= hi /\ exists c, In c cs /\ alternative lo hi c z.
