(* Keys consist of phase, start, end, the outer-to-inner rank tuple
   terminated by -1, then code. Rank components are nonnegative. *)
From Coq Require Import List ZArith Lia.
Import ListNotations.
Open Scope Z_scope.
Inductive precedes : list Z -> list Z -> Prop :=
| First ys : precedes [] ys
| Lower x y xs ys : x < y -> precedes (x::xs) (y::ys)
| Same x xs ys : precedes xs ys -> precedes (x::xs) (x::ys).
Lemma key_refl x : precedes x x.
Proof. induction x;[apply First|apply Same;auto]. Qed.
Lemma key_trans x y z : precedes x y -> precedes y z -> precedes x z.
Proof.
  intros H. revert z. induction H;intros z H2;[constructor| |];
    inversion H2;subst;try solve [apply Lower;lia]. apply Same;auto.
Qed.
Lemma key_unique x y : precedes x y -> precedes y x -> x=y.
Proof.
  induction 1;inversion 1;subst;try lia;auto. f_equal;auto.
Qed.
Section Candidates.
Context {A:Type} (key:A -> list Z).
Definition primaryKey (xs:list A) k :=
  In k (map key xs) /\ forall a, In a xs -> precedes k (key a).
Theorem unique_key xs k l : primaryKey xs k -> primaryKey xs l -> k=l.
Proof.
  intros [K H] [L G]. apply in_map_iff in K as [a [<- U]].
  apply in_map_iff in L as [b [<- V]]. apply key_unique;auto.
Qed.
End Candidates.
