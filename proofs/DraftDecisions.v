(* Reference order on a stream of obligations already in source order.
   The prefix clause excludes all earlier failures of equal priority. *)
From Coq Require Import List Arith Lia ZArith.
Import ListNotations.
Section Primary.
Context {A:Type} (p:A -> nat).
Definition firstMinimum (xs:list A) a :=
  exists l r, xs = l ++ a::r /\
    Forall (fun b => p a < p b) l /\ Forall (fun b => p a <= p b) r.
Lemma minimum_bound xs a : firstMinimum xs a ->
  forall b, In b xs -> p a <= p b.
Proof.
  intros [l [r [-> [L R]]]] b H. rewrite Forall_forall in L,R.
  apply in_app_or in H as [I|[<-|I]];[apply Nat.lt_le_incl,L,I|auto|auto].
Qed.
Lemma minimum_cons x xs a :
  firstMinimum (x::xs) a <->
  (x=a /\ Forall (fun b => p x <= p b) xs) \/ (p a < p x /\ firstMinimum xs a).
Proof.
  split.
  - intros [[|z l] [r [E [L R]]]];inversion E;subst.
    + left;auto.
    + inversion L;subst. right. split;auto. exists l,r;auto.
  - intros [[-> H]|[H [l [r [-> [L R]]]]]].
    + exists [],xs;auto.
    + exists (x::l),r. repeat split;auto.
Qed.
Theorem minimum_unique xs a b :
  firstMinimum xs a -> firstMinimum xs b -> a=b.
Proof.
  induction xs as [|x xs IH].
  - intros [[|u l] [r [E _]]];discriminate.
  - intros A1 B1.
    assert (E:p a=p b).
    { apply Nat.le_antisymm.
      - apply (minimum_bound _ _ A1). destruct B1 as [l [r [-> _]]]. apply in_or_app. right;now left.
      - apply (minimum_bound _ _ B1). destruct A1 as [l [r [-> _]]]. apply in_or_app. right;now left. }
    apply minimum_cons in A1,B1. destruct A1 as [[-> _]|[H L]],B1 as [[F _]|[K R]];subst;auto;lia.
Qed.
End Primary.

(* Each rule visits exactly the next integer rank. The relation stops
   when a body returns or a required obligation fails. *)
Section Finite.
Context {S:Type} (normal:S -> bool) (step:Z -> S -> S -> Prop).
Inductive visit : nat -> Z -> S -> S -> Prop :=
| Empty j s : visit 0 j s s
| Stop n j s : normal s = false -> visit (Datatypes.S n) j s s
| Next n j s t u : normal s = true -> step j s t ->
    visit n (j+1)%Z t u -> visit (Datatypes.S n) j s u.
Lemma stopped n j x y : normal x = false -> (visit n j x y <-> y=x).
Proof.
  split;[inversion 1;congruence|intros ->;destruct n;constructor;auto].
Qed.
Theorem visit_split m n j x y :
  visit (m+n) j x y <->
    exists z, visit m j x z /\ visit n (j+Z.of_nat m)%Z z y.
Proof.
  revert j x. induction m;intros j x.
  - replace (j+Z.of_nat 0)%Z with j by lia. split.
    + intros H. exists x. split;[constructor|auto].
    + intros [z [E H]]. inversion E;subst;auto.
  - destruct (normal x) eqn:N.
    + replace (j+Z.of_nat (Datatypes.S m))%Z with (j+1+Z.of_nat m)%Z by lia.
      split.
      * intros H. cbn [Nat.add] in H. inversion H;subst;try congruence.
        match goal with V:visit (m+n) _ _ _ |- _ => apply IHm in V as [z [P Q]] end.
        exists z. split;[econstructor 3;eauto|auto].
      * intros [z [P Q]]. inversion P;subst;try congruence.
        econstructor 3;[eassumption|eassumption|apply IHm;eauto].
    + rewrite stopped by auto. split.
      * intros ->. exists x. split;apply stopped;auto.
      * intros [z [A B]]. apply stopped in A;subst;auto. apply stopped in B;auto.
Qed.
End Finite.
