(* Observations for strict writes, stated over mathematical sets. *)
From Coq Require Import List ZArith.
Open Scope Z_scope.
Definition denotes (xs:list (Z*Z)) z :=
  exists l h, In (l,h) xs /\ l <= z <= h.
Inductive decision := Allowed | Disjoint | Uncertain | Unexpected.
Inductive decides (X Y:Z -> Prop) : decision -> Prop :=
| Safe : (forall z, X z -> Y z) -> decides X Y Allowed
| Impossible : (exists z, X z /\ ~ Y z) -> (~ exists z, X z /\ Y z) ->
    decides X Y Disjoint
| Mixed : (exists z, X z /\ ~ Y z) -> (exists z, X z /\ Y z) ->
    decides X Y Uncertain.
Theorem unique_decision X Y a b : decides X Y a -> decides X Y b -> a=b.
Proof. intros A B. inversion A; inversion B; subst; firstorder. Qed.
Definition opaque {Secret Public:Type} (view:Secret -> Public) :=
  forall a b, view a = view b.
